//! Which files a pull request changes that the workflows which check it run: a hint
//! for the person who reads the line, as far as the text of these workflows shows
//! it. It decides nothing, and it is not complete: what a script calls in turn is
//! not seen.

use serde_yaml_ng::Value as Yaml;

use super::super::workflows;
use super::around::Around;
use super::edits::runs;

/// A tool, and where it finds what it is to do.
const TOOLS: [(&str, &[&str]); 6] = [
    ("npm", &["package.json"]),
    ("pnpm", &["package.json"]),
    ("yarn", &["package.json"]),
    ("bun", &["package.json"]),
    ("make", &["Makefile", "makefile", "GNUmakefile"]),
    ("just", &["justfile", "Justfile", ".justfile"]),
];
/// The root of the repository, as a script can write it.
const ROOTS: [&str; 2] = ["$GITHUB_WORKSPACE/", "${GITHUB_WORKSPACE}/"];

/// Those that a script names first, then those of the tools that one calls.
pub(super) fn files(around: &Around) -> Vec<String> {
    let flows = workflows::read(around.into());
    let (Some(flows), Some(checks)) = (flows, around.at_base()) else {
        return Vec::new();
    };
    let mut named = Vec::new();
    let mut of_tools = Vec::new();
    for file in checks.files.keys() {
        let called = runs(file, &flows).flows;
        let all = flows
            .iter()
            .filter(|(name, _)| name == file || called.iter().any(|called| called == name));
        for flow in all.filter_map(|(_, flow)| flow.as_ref()) {
            for (script, folder) in scripts(flow) {
                add(script, &folder, &mut named, &mut of_tools);
            }
        }
    }
    let changed = |of: &[String]| {
        let files = around.files.iter().filter(|file| of.contains(file));
        files.cloned().collect::<Vec<_>>()
    };
    let mut all = changed(&named);
    let more = changed(&of_tools);
    all.extend(more.into_iter().filter(|file| !named.contains(file)));
    all
}

/// Each script of a workflow with the folder that it runs in, from the root.
fn scripts(flow: &Yaml) -> Vec<(&str, String)> {
    let folder = |of: &Yaml| of.get("working-directory")?.as_str().map(str::to_string);
    let default = |of: &Yaml| folder(of.get("defaults")?.get("run")?);
    let jobs = flow.get("jobs").and_then(Yaml::as_mapping);
    let mut all = Vec::new();
    for (_, job) in jobs.into_iter().flatten() {
        let of_job = default(job).or_else(|| default(flow)).unwrap_or_default();
        let steps = job.get("steps").and_then(Yaml::as_sequence);
        for step in steps.into_iter().flatten() {
            if let Some(script) = step.get("run").and_then(Yaml::as_str) {
                all.push((script, folder(step).unwrap_or_else(|| of_job.clone())));
            }
        }
    }
    all
}

/// Adds the paths that a script names, and those of the tools that it calls.
fn add(script: &str, folder: &str, named: &mut Vec<String>, of_tools: &mut Vec<String>) {
    let is_end = |c: char| c.is_whitespace() || "'\"`;&|()<>=,:".contains(c);
    for word in script.split(is_end).filter(|word| !word.is_empty()) {
        let from_root = ROOTS.iter().find_map(|root| word.strip_prefix(root));
        named.extend(match from_root {
            Some(path) => path_of("", path),
            None => path_of(folder, word),
        });
        let tool = TOOLS.iter().find(|(tool, _)| *tool == word);
        for file in tool.into_iter().flat_map(|(_, files)| *files) {
            of_tools.extend(path_of(folder, file));
        }
    }
}

/// From the root, without `.` and `..`: none for one outside of it, or in a folder
/// that only the run knows.
fn path_of(folder: &str, path: &str) -> Option<String> {
    if folder.contains('$') || path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::around;
    use super::*;

    fn of(flow: &str, files: &[&str]) -> Vec<String> {
        let all = [("ci.yml", flow)];
        super::files(&around([&all, &all, &[]], files))
    }

    #[test]
    fn what_a_script_names_is_found() {
        let step = |more: &str| format!("on: push\njobs:\n  a:\n    steps:\n      - {more}\n");
        for (more, path, wants) in [
            ("run: ./scripts/test.sh", "scripts/test.sh", true),
            ("run: node scripts/check.ts --all", "scripts/check.ts", true),
            ("run: 'bash \"scripts/a.sh\"; echo'", "scripts/a.sh", true),
            ("run: $GITHUB_WORKSPACE/scripts/a.sh", "scripts/a.sh", true),
            ("run: node scripts/check.ts", "scripts/other.ts", false),
            ("run: echo scripts", "scripts/check.ts", false),
            // From the folder that it runs in.
            (
                "{ run: ./test.sh, working-directory: web }",
                "web/test.sh",
                true,
            ),
            (
                "{ run: ../test.sh, working-directory: ./web/ }",
                "test.sh",
                true,
            ),
            (
                "{ run: ./test.sh, working-directory: web }",
                "test.sh",
                false,
            ),
            (
                "{ run: ../../test.sh, working-directory: web }",
                "test.sh",
                false,
            ),
            (
                "{ run: ./test.sh, working-directory: '${{ matrix.at }}' }",
                "test.sh",
                false,
            ),
            (
                "{ run: ../test.sh, working-directory: '${{ matrix.at }}' }",
                "test.sh",
                false,
            ),
            // A tool, by the file that says what it does.
            ("run: npm test", "package.json", true),
            ("run: pnpm -r build", "package.json", true),
            ("run: cd web && make test", "Makefile", true),
            ("run: just", "justfile", true),
            (
                "{ run: npm test, working-directory: web }",
                "web/package.json",
                true,
            ),
            (
                "{ run: npm test, working-directory: web }",
                "package.json",
                false,
            ),
            ("run: cargo test", "package.json", false),
            ("run: ./npm-check.sh", "package.json", false),
            ("uses: actions/checkout@v5", "package.json", false),
        ] {
            let wants: Vec<_> = wants.then(|| path.to_string()).into_iter().collect();
            assert_eq!(of(&step(more), &["docs/a.md", path]), wants, "{more}");
        }
        let default = "on: push\ndefaults: { run: { working-directory: web } }\njobs: { a: { steps: [{ run: ./a.sh }] }, b: { defaults: { run: { working-directory: api } }, steps: [{ run: ./b.sh }] } }";
        let files = ["web/a.sh", "web/b.sh", "api/a.sh", "api/b.sh"];
        assert_eq!(of(default, &files), ["web/a.sh", "api/b.sh"]);
    }

    #[test]
    fn only_what_checks_it_counts() {
        let run = "jobs: { a: { steps: [{ run: npm test }, { run: ./a.sh }] } }";
        let files = ["package.json", "a.sh"];
        // The one that is named comes first.
        assert_eq!(
            of(&format!("on: push\n{run}"), &files),
            ["a.sh", "package.json"]
        );
        assert_eq!(
            of(&format!("on: workflow_dispatch\n{run}"), &files),
            [""; 0]
        );
        // Behind another one, and at the branch it goes into alone.
        let ci = "on: push\njobs: { a: { uses: ./.github/workflows/b.yml } }";
        let second = format!("on: workflow_call\n{run}");
        let all = [("b.yml", second.as_str()), ("ci.yml", ci)];
        assert_eq!(super::files(&around([&[], &all, &[]], &files)).len(), 2);
        assert_eq!(super::files(&around([&all, &[], &[]], &files)), [""; 0]);
        assert_eq!(super::files(&Around::default()), [""; 0]);
    }
}
