//! `adb`, through a server of this worker's own.
//!
//! The usual server (port 5037) belongs to Android Studio and whoever else uses
//! it, and it knows every phone this machine was ever paired with. Ours listens
//! elsewhere and is told to look for nothing by itself: no phone on a cable, no
//! paired phone on the network, no emulator somebody else started. An emulator
//! this worker starts reports to it. So a real phone does not exist here, and
//! every call names its emulator.

use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Adb {
    pub program: PathBuf,
    /// The port of our own server.
    pub port: u16,
}

/// What an emulator and our server are told, so that they find each other and
/// nobody else.
pub fn environment(port: u16) -> [(&'static str, String); 5] {
    [
        ("ANDROID_ADB_SERVER_PORT", port.to_string()),
        ("ADB_USB", "0".into()),
        ("ADB_EMU", "0".into()),
        ("ADB_MDNS", "0".into()),
        ("ADB_MDNS_AUTO_CONNECT", "0".into()),
    ]
}

/// What would lead a call or an emulator to another server or device, set
/// outside for other programs.
pub const NOT_FOR_US: [&str; 4] = [
    "ANDROID_SERIAL",
    "ADB_SERVER_SOCKET",
    "ANDROID_ADB_SERVER_ADDRESS",
    "ADBHOST",
];

pub const GONE: &str = "the emulator is not running any more";

/// An emulator by the console port this worker gave it.
pub fn serial(port: u16) -> String {
    format!("emulator-{port}")
}

impl Adb {
    /// A call for our server. Any of them may be the one that starts it, so
    /// each carries the whole environment, and none a serial from outside.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        for name in NOT_FOR_US {
            command.env_remove(name);
        }
        command
            .envs(environment(self.port))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    async fn output(&self, args: &[&str]) -> Result<Output, String> {
        tokio::time::timeout(TIMEOUT, self.command(args).output())
            .await
            .map_err(|_| "adb did not answer in 30s".to_string())?
            .map_err(|e| format!("adb: {e}"))
    }

    /// Run to the end: its output, or why not in one line.
    async fn run(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let out = self.output(args).await?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        // A program on the device complains where it writes everything else.
        let complaint = if out.stderr.is_empty() {
            out.stdout
        } else {
            out.stderr
        };
        Err(reason(&String::from_utf8_lossy(&complaint)))
    }

    pub async fn start_server(&self) -> Result<(), String> {
        self.run(&["start-server"]).await.map(|_| ())
    }

    /// Run `args` on an emulator. Our server forgets it when somebody ends the
    /// server (`killall adb`): the next one is told of it, once.
    async fn on(&self, port: u16, args: &[&str]) -> Result<Vec<u8>, String> {
        let serial = serial(port);
        let args = [&["-s", serial.as_str()][..], args].concat();
        let first = self.run(&args).await;
        if first.as_ref().is_err_and(|e| e == GONE) && self.introduce(port).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(500)).await;
            return self.run(&args).await;
        }
        first
    }

    /// Whether our server knows the emulator, now that it was asked.
    pub async fn meet(&self, port: u16) -> Result<(), String> {
        self.on(port, &["get-state"]).await.map(|_| ())
    }

    /// Run `line` in the emulator's own shell.
    pub async fn shell(&self, port: u16, line: &str) -> Result<String, String> {
        let out = self.on(port, &["shell", line]).await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// The screen as it is, uncompressed. What `screencap` warns of would land
    /// in the middle of it.
    pub async fn screen(&self, port: u16) -> Result<Vec<u8>, String> {
        self.on(port, &["exec-out", "screencap 2>/dev/null"]).await
    }

    /// Whether Android runs, not only the emulator: the last thing to come up
    /// is the package manager, and nothing can be opened before it.
    pub async fn is_up(&self, port: u16) -> bool {
        let line = "getprop sys.boot_completed; pm path android";
        self.shell(port, line).await.is_ok_and(|out| came_up(&out))
    }

    /// The virtual device behind `port`, as the emulator itself says: this and
    /// [`Self::kill_emulator`] go to its console, past any server.
    pub async fn avd_name(&self, port: u16) -> Result<String, String> {
        let args = ["-s", &serial(port), "emu", "avd", "name"];
        let out = self.run(&args).await?;
        let out = String::from_utf8_lossy(&out);
        Ok(out.lines().next().unwrap_or_default().trim().to_string())
    }

    pub async fn kill_emulator(&self, port: u16) -> Result<(), String> {
        let args = ["-s", &serial(port), "emu", "kill"];
        self.run(&args).await.map(|_| ())
    }

    /// Tell our server of an emulator it lost sight of, as the emulator itself
    /// does when it starts. For one that outlived the server.
    pub async fn introduce(&self, port: u16) -> Result<(), String> {
        let ask = async {
            let mut server = TcpStream::connect(("127.0.0.1", self.port)).await?;
            let words = format!("host:emulator:{}", port + 1);
            let message = format!("{:04x}{words}", words.len());
            server.write_all(message.as_bytes()).await?;
            // It says nothing, and closes.
            let mut rest = Vec::new();
            server.read_to_end(&mut rest).await?;
            Ok::<_, std::io::Error>(())
        };
        tokio::time::timeout(Duration::from_secs(3), ask)
            .await
            .map_err(|_| "adb's server did not answer".to_string())?
            .map_err(|e| format!("adb's server: {e}"))
    }
}

/// `1` from the property, and the framework's own package.
fn came_up(out: &str) -> bool {
    let mut lines = out.lines().map(str::trim);
    lines.next() == Some("1") && lines.any(|line| line.starts_with("package:"))
}

/// adb's complaint in words a person can use.
fn reason(stderr: &str) -> String {
    let line = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !line.starts_with('*'))
        .unwrap_or("adb failed");
    if line.contains("not found") || line.contains("no devices") {
        GONE.into()
    } else if line.contains("offline") {
        "the emulator does not answer (it is starting, or it hangs)".into()
    } else {
        line.trim_start_matches("adb: ")
            .trim_start_matches("error: ")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_server_looks_for_nothing_by_itself() {
        let adb = Adb {
            program: "/sdk/platform-tools/adb".into(),
            port: 5137,
        };
        let command = adb.command(&["start-server"]);
        let env: Vec<(String, Option<String>)> = command
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                let text = |s: &std::ffi::OsStr| s.to_string_lossy().into_owned();
                (text(k), v.map(text))
            })
            .collect();
        let set = |name: &str, value: &str| env.contains(&(name.into(), Some(value.into())));
        assert!(set("ANDROID_ADB_SERVER_PORT", "5137"));
        assert!(set("ADB_USB", "0"), "a phone on a cable");
        assert!(set("ADB_MDNS_AUTO_CONNECT", "0"), "a paired phone");
        assert!(set("ADB_MDNS", "0"), "looking for one at all");
        assert!(set("ADB_EMU", "0"), "somebody else's emulator");
        // Set outside, they would lead a call to a phone or another server.
        for name in NOT_FOR_US {
            assert!(env.contains(&(name.into(), None)), "{name}");
        }
    }

    #[test]
    fn android_is_up_when_the_package_manager_answers() {
        assert!(came_up("1\npackage:/system/framework/framework-res.apk\n"));
        assert!(came_up(
            "1\r\npackage:/system/framework/framework-res.apk\r\n"
        ));
        // After a snapshot the property is true too early.
        assert!(!came_up("1\ncmd: Can't find service: package\n"));
        assert!(!came_up("\npackage:/system/framework/framework-res.apk\n"));
        assert!(!came_up(""));
    }

    #[test]
    fn complaints_are_told_in_words() {
        assert_eq!(reason("adb: device 'emulator-5586' not found\n"), GONE);
        assert_eq!(reason("adb: no devices/emulators found\n"), GONE);
        assert!(reason("error: device offline\n").contains("does not answer"));
        assert_eq!(
            reason("* daemon started successfully\nadb: failed to stat x\n"),
            "failed to stat x"
        );
        assert_eq!(reason(""), "adb failed");
    }
}
