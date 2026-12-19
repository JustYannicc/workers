//! A command line over [`crate::run`], for a caller that execs rather than links:
//!
//! ```text
//! netns-run [--nested-userns] [--mask PATH]... [--forward 127.0.0.1:PORT=TARGET]...
//!           [--dynamic-forwards fd:N] -- ARGV...
//! ```
//!
//! `TARGET` is `unix:/path`, `fd:N` or `tcp:HOST:PORT`, as [`crate::Target`] parses it. It exits
//! as the child did (its code, or 128 plus the signal that ended it), or with [`EXIT_USAGE`],
//! [`EXIT_UNSUPPORTED`], [`EXIT_SETUP`] or [`EXIT_REFUSED`], having run nothing (but for an error
//! [`crate::may_have_run`] marks, which exits [`EXIT_SETUP`] and says so).

use std::ffi::OsString;
use std::process::ExitCode;

use crate::{Forward, NetnsSpec};

/// The arguments are wrong (EX_USAGE).
pub const EXIT_USAGE: u8 = 64;
/// Not Linux (EX_UNAVAILABLE).
pub const EXIT_UNSUPPORTED: u8 = 69;
/// The namespace could not be made (EX_SOFTWARE).
pub const EXIT_SETUP: u8 = crate::EXIT_SETUP;
/// The spec cannot be followed (a mask or a target that is not there, a working folder under a
/// mask), or this runs as root or with a capability (EX_CONFIG).
pub const EXIT_REFUSED: u8 = 78;

/// The usage line, after the program's name.
pub const USAGE: &str = "[--nested-userns] [--mask PATH]... [--forward 127.0.0.1:PORT=unix:/path|fd:N|tcp:HOST:PORT]... [--dynamic-forwards fd:N] -- ARGV...";

/// Reads the arguments after the program's name.
pub fn parse(
    args: impl IntoIterator<Item = OsString>,
) -> Result<(NetnsSpec, Vec<OsString>), String> {
    let mut spec = NetnsSpec::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let Some(flag) = arg.to_str() else {
            return Err(format!("unexpected argument {arg:?}"));
        };
        match flag {
            "--nested-userns" => spec.nested_userns = true,
            "--mask" => spec
                .masks
                .push(args.next().ok_or("--mask needs a path")?.into()),
            "--forward" => {
                let forward = args
                    .next()
                    .and_then(|f| f.into_string().ok())
                    .ok_or("--forward needs 127.0.0.1:PORT=TARGET")?;
                spec.forwards.push(forward.parse::<Forward>()?);
            }
            "--dynamic-forwards" => {
                let fd = args
                    .next()
                    .and_then(|f| f.into_string().ok())
                    .ok_or("--dynamic-forwards needs fd:N")?;
                match fd.parse::<crate::Target>()? {
                    crate::Target::Fd(fd) => spec.dynamic_forwards = Some(fd),
                    _ => return Err(format!("--dynamic-forwards `{fd}`: it takes fd:N")),
                }
            }
            "--" => {
                let argv: Vec<OsString> = args.collect();
                if argv.is_empty() {
                    return Err("no command after `--`".to_string());
                }
                return Ok((spec, argv));
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    Err("the command goes after `--`".to_string())
}

/// Parses `args` (after the program's name), runs, and returns the exit code; says why on
/// standard error, prefixed with `program`, when it ran nothing.
pub fn main(program: &str, args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    let separator = args.iter().position(|a| a == "--").unwrap_or(args.len());
    if args[..separator].iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: {program} {USAGE}");
        return ExitCode::SUCCESS;
    }
    // A port twice, or too many forwards, is the command line's own mistake.
    let parsed = parse(args).and_then(|(spec, argv)| {
        crate::spec::check(&spec, &argv).map_err(|error| error.to_string())?;
        Ok((spec, argv))
    });
    let (spec, argv) = match parsed {
        Ok(parsed) => parsed,
        Err(reason) => {
            eprintln!("{program}: {reason}\nusage: {program} {USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match crate::run(&spec, &argv, &[]) {
        Ok(status) => crate::exit_code(status),
        Err(error) => {
            let ran = if crate::may_have_run(&error) {
                "it may have run, and was stopped"
            } else {
                "nothing was run"
            };
            eprintln!("{program}: {error}; {ran}");
            ExitCode::from(match error.kind() {
                std::io::ErrorKind::InvalidInput | std::io::ErrorKind::PermissionDenied => {
                    EXIT_REFUSED
                }
                std::io::ErrorKind::Unsupported => EXIT_UNSUPPORTED,
                _ => EXIT_SETUP,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Target;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_command_line_reads_into_a_spec() {
        let (spec, argv) = parse(args(&[
            "--nested-userns",
            "--mask",
            "/srv/secrets",
            "--forward",
            "127.0.0.1:8080=unix:/run/a.sock",
            "--forward",
            "127.0.0.1:9000=fd:4",
            "--",
            "chromium",
            "--headless",
        ]))
        .unwrap();
        assert!(spec.nested_userns);
        assert_eq!(spec.dynamic_forwards, None);
        assert_eq!(spec.masks, vec![std::path::PathBuf::from("/srv/secrets")]);
        assert_eq!(spec.forwards.len(), 2);
        assert_eq!(spec.forwards[1].target, Target::Fd(4));
        assert_eq!(argv, args(&["chromium", "--headless"]));
    }

    #[test]
    fn a_command_line_without_a_command_or_with_a_bad_forward_is_refused() {
        assert!(parse(args(&["--forward", "127.0.0.1:1=fd:4"])).is_err());
        assert!(parse(args(&["--"])).is_err());
        assert!(parse(args(&["--forward", "8080=fd:4", "--", "true"])).is_err());
        assert!(parse(args(&["--mask"])).is_err());
        assert!(parse(args(&["--net", "--", "true"])).is_err());
        assert!(parse(args(&["--dynamic-forwards", "unix:/a", "--", "true"])).is_err());
        let (spec, _) = parse(args(&["--dynamic-forwards", "fd:5", "--", "true"])).unwrap();
        assert_eq!(spec.dynamic_forwards, Some(5));
    }
}
