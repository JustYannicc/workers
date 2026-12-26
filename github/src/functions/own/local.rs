//! What a `uses:` of a workflow means: something of the same repository, or not.

/// The path of what is in the same repository, from its root. None for all else.
/// Within that, none for one that leads out of it: nobody can tell what it is then.
pub(super) fn path_in(uses: &str) -> Option<Option<String>> {
    let path = uses.strip_prefix("./").or_else(|| uses.strip_prefix("$/"));
    path.map(|path| in_order([path]))
}

/// Whether it is a workflow that is not in the same repository, or may not be.
pub(super) fn is_workflow_elsewhere(uses: &str) -> bool {
    uses.contains(".github/workflows/") && !matches!(path_in(uses), Some(Some(_)))
}

/// Whether it is a file that nobody reads here: a workflow of another repository, or
/// an action of the same one. The workflows of the same one are read themselves, and
/// an action of another one is somebody else's.
pub(super) fn is_unread(uses: &str) -> bool {
    match path_in(uses) {
        Some(Some(path)) => !path.starts_with(".github/workflows/"),
        Some(None) => true,
        None => uses.contains(".github/workflows/"),
    }
}

/// Folders and a path one after the other, without `.`, `..` and slashes that say
/// nothing. The root is an empty text, and what is outside of it none.
pub(super) fn in_order<const N: usize>(paths: [&str; N]) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in paths.into_iter().flat_map(|path| path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_in_the_same_repository_is_put_in_order() {
        for (uses, path) in [
            ("./.github/actions/x", ".github/actions/x"),
            ("$/.github/actions/x", ".github/actions/x"),
            ("$//.github/actions/x/", ".github/actions/x"),
            (".///tools/lint", "tools/lint"),
            ("././tools/./lint", "tools/lint"),
            ("$/tools/../tools/lint", "tools/lint"),
            ("./", ""),
            ("$/", ""),
        ] {
            assert_eq!(path_in(uses), Some(Some(path.into())), "{uses}");
        }
        for out in ["./../x", "$/tools/../../x"] {
            assert_eq!(path_in(out), Some(None), "{out}");
        }
        for other in ["actions/checkout@v5", "docker://alpine", "$x/y", "..", ""] {
            assert_eq!(path_in(other), None, "{other}");
        }
    }

    #[test]
    fn a_workflow_is_here_or_elsewhere() {
        for (uses, is) in [
            ("./.github/workflows/a.yml", false),
            ("$/.github/workflows/a.yml", false),
            ("mira/tools/.github/workflows/a.yml@v1", true),
            ("./../x/.github/workflows/a.yml", true),
            ("actions/checkout@v5", false),
        ] {
            assert_eq!(is_workflow_elsewhere(uses), is, "{uses}");
        }
    }
}
