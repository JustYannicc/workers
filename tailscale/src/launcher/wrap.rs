//! How a deployment's definition wraps a worker's run line, so the whole line runs inside the
//! launcher.
//!
//! Compose runs a run line with `sh -c`. Wrapped unquoted (`tailscale egress-run -- node a.js &&
//! node b.js`), that shell splits it first: `node b.js` runs after the launcher, outside it, and
//! `;`, `|`, `&&`, `||`, `&`, redirections and the like all escape the same way. So the run line
//! goes to the launcher as ONE argument, in single quotes, which the shell hands over untouched;
//! the launcher runs it with `sh -c`, exactly as Compose would have. The launcher refuses
//! more than one argument after `--` (exit 64) rather than guess at a line the shell has already
//! taken apart.
//!
//! Each wrap starts with `exec`: some shells (Debian's dash among them) do not replace
//! themselves with the last command of `sh -c`, so without it Compose's shell would stay as one
//! more process above the launcher. With it, the launcher takes Compose's shell's place, and a
//! worker run in place ends at the same depth as without the wrap: one `sh -c '<run line>'`,
//! then the worker.

use std::path::Path;

/// The quoting rule, as the launcher states it when it refuses.
pub const QUOTING_RULE: &str = "put the whole run line in single quotes and write each ' inside it as '\\'' (`node -e 'go()'` becomes 'node -e '\\''go()'\\''')";

/// `text` as one word for a POSIX shell: in single quotes, each `'` inside it written `'\''`
/// (end the quote, an escaped quote, start a new one). Nothing else is special inside single
/// quotes.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The run line Compose runs for a worker the assignments file decides: `exec <launcher>
/// egress-run --assignments '<file>' [--mask '<path>']… -- '<run line>'`.
pub fn wrap_run_line(
    launcher: &str,
    assignments: &Path,
    masks: &[&Path],
    run_line: &str,
) -> String {
    let mut out = format!(
        "exec {} egress-run --assignments {}",
        shell_quote(launcher),
        shell_quote(&assignments.to_string_lossy())
    );
    for mask in masks {
        out.push_str(" --mask ");
        out.push_str(&shell_quote(&mask.to_string_lossy()));
    }
    out.push_str(" -- ");
    out.push_str(&shell_quote(run_line));
    out
}

/// The tailscale worker's own run line: `exec <launcher> egress-run --self -- '<run line>'`,
/// which runs in place without reading the file, so its Compose key never has to match a name.
pub fn wrap_own_run_line(launcher: &str, run_line: &str) -> String {
    format!(
        "exec {} egress-run --self -- {}",
        shell_quote(launcher),
        shell_quote(run_line)
    )
}

/// The run line of a worker that is never routed and must start without the assignments file
/// (one the tailscale worker starts after): `exec <launcher> egress-run --unrouted
/// --assignments '<file>' -- '<run line>'`, `assignments` being the same file the routed wraps
/// name. It runs in place without waiting for the file, so a lost file cannot hold it up; a file
/// there that has an assignment for the worker (other than one listing it in
/// `egress.unroutable`), or that is there and cannot be read, refuses it.
pub fn wrap_unrouted_run_line(launcher: &str, assignments: &Path, run_line: &str) -> String {
    format!(
        "exec {} egress-run --unrouted --assignments {} -- {}",
        shell_quote(launcher),
        shell_quote(&assignments.to_string_lossy()),
        shell_quote(run_line)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_follows_the_rule() {
        assert_eq!(shell_quote("node dist/index.js"), "'node dist/index.js'");
        assert_eq!(shell_quote("node -e 'go()'"), "'node -e '\\''go()'\\'''");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(
            wrap_run_line(
                "workers/tailscale/tailscale",
                Path::new("/srv/data/tailscale/egress-assignments.json"),
                &[Path::new("/home/me/.ssh")],
                "cd app && node -e 'go()'"
            ),
            "exec 'workers/tailscale/tailscale' egress-run --assignments '/srv/data/tailscale/egress-assignments.json' --mask '/home/me/.ssh' -- 'cd app && node -e '\\''go()'\\'''"
        );
        assert_eq!(
            wrap_own_run_line("./tailscale", "./tailscale --config x.yaml"),
            "exec './tailscale' egress-run --self -- './tailscale --config x.yaml'"
        );
        assert_eq!(
            wrap_unrouted_run_line(
                "./tailscale",
                Path::new("/srv/data/tailscale/egress-assignments.json"),
                "node dist/index.js"
            ),
            "exec './tailscale' egress-run --unrouted --assignments '/srv/data/tailscale/egress-assignments.json' -- 'node dist/index.js'"
        );
    }

    /// The shell hands the quoted line over as one argument, byte for byte.
    #[cfg(unix)]
    #[test]
    fn the_shell_hands_the_whole_line_over_as_one_argument() {
        for line in [
            "node a.js && node b.js",
            "echo 'it''s' \"$HOME\" `id` $(id); exit 3 | cat > /tmp/x &",
            "printf '%s\\n' 'a'\\''b'",
            "tab\there\nnewline",
            "",
        ] {
            let script = format!("printf '%s' {}", shell_quote(line));
            let out = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(&script)
                .output()
                .unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), line, "{script}");
        }
    }
}
