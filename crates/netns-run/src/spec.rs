//! What [`crate::run`] is asked for, and the checks made before anything starts.

use std::ffi::OsString;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// A descriptor number.
#[cfg(unix)]
pub type RawFd = std::os::fd::RawFd;
/// A descriptor number.
#[cfg(not(unix))]
pub type RawFd = i32;

/// The most forwards one namespace serves.
pub const MAX_FORWARDS: usize = 64;

/// Always covered inside, when they exist: where a socket or file of the host or of another
/// process of the same user is opened by path (`/run` holds D-Bus, `nscd` and
/// `systemd-resolved`; `/dev/log` is the host's syslog). The scratch folders (`/tmp`, `/var/tmp`,
/// `/dev/shm`) come back empty and writable by anyone (`1777`), the rest empty (`0755`).
pub const BUILT_IN_MASKS: [&str; 6] = [
    "/run", "/var/run", "/tmp", "/var/tmp", "/dev/shm", "/dev/log",
];

/// Folders the child may use as scratch: their masks take anyone's files (`1777`).
pub(crate) const SCRATCH: [&str; 3] = ["/tmp", "/var/tmp", "/dev/shm"];

/// The namespace to make.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetnsSpec {
    /// The loopback ports served inside, each sent somewhere outside.
    pub forwards: Vec<Forward>,
    /// Paths covered inside besides [`BUILT_IN_MASKS`]: a folder by an empty private one, a file
    /// by `/dev/null`. Each must exist, must not be `/`, and must be its own real path: absolute,
    /// with no symlink along it (one is refused, never followed).
    pub masks: Vec<PathBuf>,
    /// `false` (the default): nothing inside can make a namespace of any kind, and the child runs
    /// as uid 0 of the namespace with no capability. `true`: the child runs in a user namespace
    /// of its own as the launcher's uid and gid outside (65534 for a 0), and may make nested user
    /// namespaces (and the other kinds inside them), up to [`NESTED_LIMIT`] of each, as a
    /// sandboxing program such as Chromium does. Either way the launcher inside holds no
    /// capability once the child starts, and the child holds none over the network, the mounts
    /// or the processes it was given. The crate's README says why a nested namespace opens no
    /// way out.
    pub nested_userns: bool,
    /// The [`Target::Fd`] socket that takes dynamic forwards ([`crate::add_forward`],
    /// [`crate::remove_forward`]), or `None` for none. Every static forward to a descriptor
    /// must go to this same one, and dynamic ports count against [`MAX_FORWARDS`] with the
    /// static ones. Its pair must keep messages whole (`SOCK_SEQPACKET`, as
    /// [`crate::handoff_pair`] makes on Linux).
    pub dynamic_forwards: Option<RawFd>,
}

/// How many namespaces of each kind the child may make with [`NetnsSpec::nested_userns`].
pub const NESTED_LIMIT: u32 = 1024;

/// A port served on the namespace's loopback, and where its connections go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forward {
    /// Served at `127.0.0.1:<inner_port>`, and at `[::1]:<inner_port>` where IPv6 is on.
    pub inner_port: u16,
    pub target: Target,
}

/// Where a connection accepted inside goes, outside the namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Connected to this Unix stream socket, which must exist when [`crate::run`] starts.
    Unix(PathBuf),
    /// Handed over this Unix socket of the calling process (above standard error, open while
    /// [`crate::run`] runs, made close-on-exec by it): each connection is one message, the inner
    /// port as two bytes big-endian with the connected socket in `SCM_RIGHTS`, sent without
    /// waiting (a connection the socket has no room for is closed). [`crate::handoff_pair`]
    /// makes such a socket; [`crate::receive_connection`] reads one.
    Fd(RawFd),
    /// Connected to this TCP address.
    Tcp(SocketAddr),
}

fn invalid(message: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message)
}

impl FromStr for Target {
    type Err = String;

    /// `unix:/path`, `fd:N` or `tcp:HOST:PORT` (a name is resolved now, to its first address).
    fn from_str(text: &str) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("unix:") {
            if !path.starts_with('/') {
                return Err(format!("`{text}`: the socket path must be absolute"));
            }
            return Ok(Self::Unix(PathBuf::from(path)));
        }
        if let Some(fd) = text.strip_prefix("fd:") {
            return match fd.parse::<RawFd>() {
                Ok(fd) if fd > 2 => Ok(Self::Fd(fd)),
                _ => Err(format!(
                    "`{text}`: the descriptor must be a number above 2 (0 to 2 are standard input, output and error)"
                )),
            };
        }
        if let Some(address) = text.strip_prefix("tcp:") {
            let resolved = address
                .to_socket_addrs()
                .map_err(|error| format!("`{text}`: {error}"))?
                .next();
            return resolved
                .map(Self::Tcp)
                .ok_or_else(|| format!("`{text}`: resolves to no address"));
        }
        Err(format!(
            "`{text}`: a target is unix:/path, fd:N or tcp:HOST:PORT"
        ))
    }
}

impl FromStr for Forward {
    type Err = String;

    /// `127.0.0.1:PORT=TARGET`, `TARGET` as [`Target`] parses it.
    fn from_str(text: &str) -> Result<Self, String> {
        let shape = || format!("`{text}`: a forward is 127.0.0.1:PORT=TARGET");
        let (inner, target) = text.split_once('=').ok_or_else(shape)?;
        let inner_port = inner
            .strip_prefix("127.0.0.1:")
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port != 0)
            .ok_or_else(shape)?;
        Ok(Self {
            inner_port,
            target: target.parse()?,
        })
    }
}

/// The checks that need nothing but the spec: an `argv`, at most [`MAX_FORWARDS`] forwards, each
/// port once and none 0.
pub(crate) fn check(spec: &NetnsSpec, argv: &[OsString]) -> std::io::Result<()> {
    if argv.is_empty() || argv[0].is_empty() {
        return Err(invalid("no command to run".to_string()));
    }
    if spec.forwards.len() > MAX_FORWARDS {
        return Err(invalid(format!(
            "{} forwards; at most {MAX_FORWARDS}",
            spec.forwards.len()
        )));
    }
    if let Some(fd) = spec.dynamic_forwards {
        if fd <= 2 {
            return Err(invalid(format!(
                "dynamic forwards to fd:{fd}: the descriptor must be above 2"
            )));
        }
        if let Some(other) = spec
            .forwards
            .iter()
            .find_map(|forward| match forward.target {
                Target::Fd(other) if other != fd => Some(other),
                _ => None,
            })
        {
            return Err(invalid(format!(
                "dynamic forwards go to fd:{fd}, and a forward to fd:{other}: a spec with dynamic forwards hands every connection to its one descriptor"
            )));
        }
    }
    let mut seen = Vec::new();
    for forward in &spec.forwards {
        if forward.inner_port == 0 {
            return Err(invalid("a forward on port 0".to_string()));
        }
        if seen.contains(&forward.inner_port) {
            return Err(invalid(format!(
                "port {} is forwarded twice",
                forward.inner_port
            )));
        }
        seen.push(forward.inner_port);
    }
    Ok(())
}

/// A path to cover, by its real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mask {
    pub path: PathBuf,
    pub folder: bool,
}

/// The masks to mount: the built-in ones that exist, by their real paths (so `/var/run` as a
/// link to `/run` is `/run`), and every one of `given`, which must exist and be its own real path
/// (absolute, with no symlink along it), without those another one covers.
pub(crate) fn masks(given: &[PathBuf]) -> std::io::Result<Vec<Mask>> {
    let mut all = Vec::new();
    for path in BUILT_IN_MASKS {
        if let Ok(real) = Path::new(path).canonicalize() {
            all.push(real);
        }
    }
    for path in given {
        let real = path
            .canonicalize()
            .map_err(|error| invalid(format!("{} cannot be masked: {error}", path.display())))?;
        if real.parent().is_none() {
            return Err(invalid(format!("{} would mask everything", path.display())));
        }
        // What is covered is the path named: one that leads elsewhere through a symlink (or is
        // relative, or has `.` or `..` in it) is refused rather than followed.
        if real != *path {
            return Err(invalid(format!(
                "{} cannot be masked: it is not its own real path ({}), and a mask is never followed through a symlink; name the real path",
                path.display(),
                real.display()
            )));
        }
        all.push(real);
    }
    all.sort();
    all.dedup();
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in all {
        if !kept.iter().any(|outer| path.starts_with(outer)) {
            kept.push(path);
        }
    }
    Ok(kept
        .into_iter()
        .map(|path| Mask {
            folder: path.is_dir(),
            path,
        })
        .collect())
}

/// The mask that covers `here`: one of `masks` that is `here` or a folder above it. `here` is
/// taken by its real path when it has one.
pub(crate) fn under_mask<'a>(here: &Path, masks: &'a [Mask]) -> Option<&'a Mask> {
    let real = here.canonicalize().unwrap_or_else(|_| here.to_path_buf());
    masks.iter().find(|mask| real.starts_with(&mask.path))
}

/// Refuses a working folder that a mask covers: the child would start in an empty folder.
pub(crate) fn check_working_folder(here: &Path, masks: &[Mask]) -> std::io::Result<()> {
    match under_mask(here, masks) {
        Some(mask) => Err(invalid(format!(
            "the working folder {} is {} a masked path ({}), which is empty inside the namespace",
            here.display(),
            if here == mask.path { "itself" } else { "under" },
            mask.path.display()
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forward_names_its_port_and_where_it_goes() {
        assert_eq!(
            "127.0.0.1:8080=unix:/run/a.sock".parse::<Forward>(),
            Ok(Forward {
                inner_port: 8080,
                target: Target::Unix("/run/a.sock".into())
            })
        );
        assert_eq!(
            "127.0.0.1:9=fd:3".parse::<Forward>().map(|f| f.target),
            Ok(Target::Fd(3))
        );
        assert_eq!(
            "127.0.0.1:9=tcp:127.0.0.1:49134"
                .parse::<Forward>()
                .map(|f| f.target),
            Ok(Target::Tcp("127.0.0.1:49134".parse().unwrap()))
        );
        assert_eq!(
            "127.0.0.1:9=tcp:[::1]:80"
                .parse::<Forward>()
                .map(|f| f.target),
            Ok(Target::Tcp("[::1]:80".parse().unwrap()))
        );
    }

    #[test]
    fn a_forward_that_cannot_be_followed_is_refused() {
        for bad in [
            "8080=unix:/a",
            "0.0.0.0:8080=unix:/a",
            "127.0.0.1:0=unix:/a",
            "127.0.0.1:70000=unix:/a",
            "127.0.0.1:8080",
            "127.0.0.1:8080=unix:relative.sock",
            "127.0.0.1:8080=fd:2",
            "127.0.0.1:8080=fd:x",
            "127.0.0.1:8080=tcp:nowhere",
            "127.0.0.1:8080=http://x",
        ] {
            assert!(bad.parse::<Forward>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_spec_without_a_command_or_with_a_port_twice_is_refused() {
        let forward = |port| Forward {
            inner_port: port,
            target: Target::Fd(3),
        };
        let argv = [OsString::from("true")];
        let spec = |forwards| NetnsSpec {
            forwards,
            ..NetnsSpec::default()
        };
        assert!(check(&spec(vec![forward(1), forward(2)]), &argv).is_ok());
        let kind = |result: std::io::Result<()>| result.unwrap_err().kind();
        assert_eq!(
            kind(check(&spec(vec![forward(1), forward(1)]), &argv)),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(check(&spec(vec![forward(0)]), &argv)),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(check(&spec(vec![]), &[])),
            std::io::ErrorKind::InvalidInput
        );
        let many = (1..=MAX_FORWARDS as u16 + 1).map(forward).collect();
        assert_eq!(
            kind(check(&spec(many), &argv)),
            std::io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn dynamic_forwards_take_one_descriptor_above_standard_error() {
        let argv = [OsString::from("true")];
        let to = |fd| Forward {
            inner_port: 9,
            target: Target::Fd(fd),
        };
        let spec = |dynamic, forwards| NetnsSpec {
            forwards,
            dynamic_forwards: Some(dynamic),
            ..NetnsSpec::default()
        };
        assert!(check(&spec(5, vec![]), &argv).is_ok());
        assert!(check(&spec(5, vec![to(5)]), &argv).is_ok());
        assert_eq!(
            check(&spec(5, vec![to(6)]), &argv).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            check(&spec(2, vec![]), &argv).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn a_mask_must_exist_and_cannot_be_the_root() {
        let gone = std::env::temp_dir().join(format!("netns-run-gone-{}", std::process::id()));
        assert_eq!(
            masks(&[gone]).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            masks(&["/".into()]).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn a_working_folder_that_is_a_mask_or_under_one_is_refused() {
        let mask = |path: &str| Mask {
            path: path.into(),
            folder: true,
        };
        let all = [mask("/tmp-x"), mask("/srv/state")];
        assert!(check_working_folder(Path::new("/tmp-x"), &all).is_err());
        assert!(check_working_folder(Path::new("/srv/state/home"), &all).is_err());
        assert!(check_working_folder(Path::new("/srv/stateful"), &all).is_ok());
        assert!(check_working_folder(Path::new("/srv"), &all).is_ok());
    }

    #[test]
    fn masks_covered_by_another_are_dropped() {
        // Not under the temporary folder, which is a built-in mask on Linux.
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("netns-run-masks-{}", std::process::id()));
        let inside = root.join("inside");
        std::fs::create_dir_all(&inside).unwrap();
        let found = masks(&[inside.clone(), root.clone()]).unwrap();
        let real = root.canonicalize().unwrap();
        assert!(found.iter().any(|m| m.path == real && m.folder));
        assert!(
            !found
                .iter()
                .any(|m| m.path == inside.canonicalize().unwrap())
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_mask_named_through_a_symlink_or_relatively_is_refused_not_followed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("netns-run-mask-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("real/inner")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
        let root = root.canonicalize().unwrap();
        for path in [
            root.join("link"),
            root.join("link/inner"),
            root.join("real/../real"),
        ] {
            let error = masks(std::slice::from_ref(&path)).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{path:?}");
            assert!(
                error.to_string().contains("not its own real path"),
                "{error}"
            );
        }
        assert!(masks(&[PathBuf::from("target")]).is_err(), "relative");
        assert!(masks(&[root.join("real/inner")]).is_ok());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
