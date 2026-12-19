//! What the outer launcher hands the inner one, as the arguments after [`crate::INNER_ARG`]:
//! written by one side ([`Handover::args`]) and read by the other ([`Handover::parse`]).

use std::ffi::OsString;
use std::os::fd::RawFd;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    /// The inherited socket to the outer launcher.
    pub channel: RawFd,
    /// The inherited standard error the child writes to.
    pub stderr: RawFd,
    /// The caller's signal mask, as bits ([`crate::sigmask`]).
    pub sigmask: u64,
    /// Which handled signals the caller ignores, as bits.
    pub ignored: u64,
    /// The nested profile, with the uid and gid the launcher has outside.
    pub nested: Option<(u32, u32)>,
    /// The masks besides the built-in ones.
    pub masks: Vec<PathBuf>,
    /// The forwarded ports, by forward index.
    pub ports: Vec<u16>,
    pub argv: Vec<OsString>,
}

impl Handover {
    /// The arguments that carry it.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = Vec::new();
        let mut pair = |flag: &str, value: String| {
            args.push(flag.into());
            args.push(value.into());
        };
        pair("--channel", self.channel.to_string());
        pair("--stderr", self.stderr.to_string());
        pair("--sigmask", self.sigmask.to_string());
        pair("--ignored", self.ignored.to_string());
        if let Some((uid, gid)) = self.nested {
            pair("--nested-uid", uid.to_string());
            pair("--nested-gid", gid.to_string());
        }
        for port in &self.ports {
            pair("--port", port.to_string());
        }
        for mask in &self.masks {
            args.push("--mask".into());
            args.push(mask.into());
        }
        args.push("--".into());
        args.extend(self.argv.iter().cloned());
        args
    }

    /// Reads what [`Handover::args`] wrote.
    pub fn parse(args: Vec<OsString>) -> Result<Self, String> {
        let mut parsed = Self {
            channel: -1,
            stderr: -1,
            sigmask: 0,
            ignored: 0,
            nested: None,
            masks: Vec::new(),
            ports: Vec::new(),
            argv: Vec::new(),
        };
        let (mut uid, mut gid) = (None, None);
        let mut args = args.into_iter();
        let number = |value: Option<OsString>| -> Result<u64, String> {
            value
                .and_then(|v| v.into_string().ok())
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| "a number is missing".to_string())
        };
        let narrow = |value: u64| u32::try_from(value).map_err(|_| "a number out of range");
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--channel") => parsed.channel = narrow(number(args.next())?)? as RawFd,
                Some("--stderr") => parsed.stderr = narrow(number(args.next())?)? as RawFd,
                Some("--sigmask") => parsed.sigmask = number(args.next())?,
                Some("--ignored") => parsed.ignored = number(args.next())?,
                Some("--nested-uid") => uid = Some(narrow(number(args.next())?)?),
                Some("--nested-gid") => gid = Some(narrow(number(args.next())?)?),
                Some("--mask") => parsed
                    .masks
                    .push(args.next().ok_or("--mask without a path")?.into()),
                Some("--port") => parsed
                    .ports
                    .push(u16::try_from(number(args.next())?).map_err(|_| "a port out of range")?),
                Some("--") => {
                    parsed.argv = args.collect();
                    break;
                }
                _ => return Err(format!("unexpected argument {arg:?}")),
            }
        }
        parsed.nested = match (uid, gid) {
            (Some(uid), Some(gid)) => Some((uid, gid)),
            (None, None) => None,
            _ => return Err("the nested profile needs both its uid and gid".to_string()),
        };
        if parsed.argv.is_empty() {
            return Err("no command".to_string());
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_one_launcher_writes_the_other_reads_back() {
        let handover = Handover {
            channel: 5,
            stderr: 6,
            sigmask: 512,
            ignored: 4,
            nested: Some((1000, 100)),
            masks: vec!["/srv/a b".into()],
            ports: vec![8080, 9],
            argv: ["sh", "-c", "--port 1"].map(OsString::from).to_vec(),
        };
        assert_eq!(Handover::parse(handover.args()), Ok(handover.clone()));
        let strict = Handover {
            nested: None,
            ..handover
        };
        assert_eq!(Handover::parse(strict.args()), Ok(strict));
    }

    #[test]
    fn a_handover_that_is_not_one_is_refused() {
        let parse = |args: &[&str]| Handover::parse(args.iter().map(OsString::from).collect());
        assert!(parse(&["--port", "70000", "--", "x"]).is_err());
        assert!(parse(&["--channel", "5"]).is_err());
        assert!(parse(&["--nested-uid", "1", "--", "x"]).is_err());
        assert!(parse(&["--surprise", "--", "x"]).is_err());
    }
}
