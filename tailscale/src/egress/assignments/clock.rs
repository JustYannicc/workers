//! The times in the assignments file that the tailscale worker only ever writes in the past
//! (`written_at`, `previous_unknown_since`, each retired port's `since`), checked as the file is
//! read: one later than now by more than [`CLOCK_ALLOWANCE_SECONDS`] is read as now, so a
//! planted or stale time in the future cannot hold a port or a route back indefinitely. Whoever
//! reads it says so: the worker logs it, and `assignments::list` lists it under `clamped`.
//!
//! Launchers read none of these times.

use schemars::JsonSchema;
use serde::Serialize;

use super::file::AssignmentsFile;

/// How far past now such a time may be and still be read as written, in seconds. The file is
/// written and read on one host, by one clock, so only that clock being stepped back between
/// the write and the read (an NTP correction, typically well under a minute) puts a true time
/// ahead of now; 60 s covers that, and is a tenth of the shortest window these times bound
/// (a retired port's ten minutes).
pub const CLOCK_ALLOWANCE_SECONDS: u64 = 60;

/// A time in the assignments file later than the allowance permits, read as now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ClampedTime {
    /// Which time: `written_at`, `previous_unknown_since` or `retired_ports.since`.
    pub field: String,
    /// For a retired port, which one: `<route>/<role>/<port>` (`unknown` for a role left out);
    /// null otherwise.
    pub entry: Option<String>,
    /// The time as the file has it, Unix seconds.
    pub value: u64,
    /// What it was read as: the reader's now, Unix seconds.
    pub read_as: u64,
}

/// Reads each past-only time of `file` later than `now` plus the allowance as `now`, and says
/// which.
pub fn clamp_future_times(file: &mut AssignmentsFile, now: u64) -> Vec<ClampedTime> {
    let limit = now.saturating_add(CLOCK_ALLOWANCE_SECONDS);
    let mut clamped = Vec::new();
    let mut check = |time: &mut u64, field: &str, entry: Option<String>| {
        if *time > limit {
            clamped.push(ClampedTime {
                field: field.to_string(),
                entry,
                value: *time,
                read_as: now,
            });
            *time = now;
        }
    };
    check(&mut file.written_at, "written_at", None);
    if let Some(since) = file.previous_unknown_since.as_mut() {
        check(since, "previous_unknown_since", None);
    }
    for retired in &mut file.retired_ports {
        let role = retired.role.map_or("unknown", |role| match role {
            super::retired::Role::Socks5 => "socks5",
            super::retired::Role::Http => "http",
            super::retired::Role::DirectSocks5 => "direct_socks5",
            super::retired::Role::DirectHttp => "direct_http",
        });
        let entry = format!("{}/{role}/{}", retired.route, retired.port);
        check(&mut retired.since, "retired_ports.since", Some(entry));
    }
    clamped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::assignments::retired::{Holders, RETIRE_SECONDS, RetiredPort, Role};

    fn with_retired(since: u64) -> AssignmentsFile {
        AssignmentsFile {
            written_at: 1_000,
            retired_ports: vec![RetiredPort {
                port: 1055,
                route: "home".into(),
                role: Some(Role::Socks5),
                since,
                workers: Vec::new(),
            }],
            ..AssignmentsFile::default()
        }
    }

    const NOBODY: Holders = Holders {
        pending: &[],
        in_use: &[],
    };

    #[test]
    fn a_future_since_is_read_as_now_and_retires_after_its_window() {
        let now = 1_000;
        let mut file = with_retired(now + 1_000_000);
        let clamped = clamp_future_times(&mut file, now);
        assert_eq!(
            clamped,
            [ClampedTime {
                field: "retired_ports.since".into(),
                entry: Some("home/socks5/1055".into()),
                value: now + 1_000_000,
                read_as: now,
            }]
        );
        let retired = &file.retired_ports[0];
        assert_eq!(retired.since, now);
        assert!(retired.active(now + RETIRE_SECONDS - 1, NOBODY));
        assert!(
            !retired.active(now + RETIRE_SECONDS, NOBODY),
            "retired normally"
        );
    }

    #[test]
    fn a_time_within_the_allowance_is_left_alone() {
        let now = 1_000;
        let mut file = with_retired(now + CLOCK_ALLOWANCE_SECONDS);
        file.previous_unknown_since = Some(now + 30);
        assert!(clamp_future_times(&mut file, now).is_empty());
        assert_eq!(file.retired_ports[0].since, now + CLOCK_ALLOWANCE_SECONDS);
        assert_eq!(file.previous_unknown_since, Some(now + 30));
        // One second past it, and the other times too.
        let mut file = with_retired(now + CLOCK_ALLOWANCE_SECONDS + 1);
        file.written_at = now + 5_000;
        file.previous_unknown_since = Some(now + 5_000);
        let fields: Vec<String> = clamp_future_times(&mut file, now)
            .into_iter()
            .map(|c| c.field)
            .collect();
        assert_eq!(
            fields,
            [
                "written_at",
                "previous_unknown_since",
                "retired_ports.since"
            ]
        );
        assert_eq!(file.previous_unknown_since, Some(now));
    }
}
