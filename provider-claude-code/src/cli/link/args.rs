//! What `claude` is started with, so that it speaks over its input and output.

use std::path::PathBuf;

/// The Claude Code session of a conversation, by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    /// A new one under this id, which no session has yet.
    New(String),
    /// One that exists, whichever way it was started before: a background
    /// session goes on here, and back, under the same id. Claude Code refuses
    /// while a background session still holds it.
    Resume(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub session: Session,
    /// Always named. Without one Claude Code asks for everything here, while
    /// its background sessions start in `auto`: the same conversation would
    /// change how often it asks.
    pub permission_mode: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The conversation's own settings, beside the person's, which all count.
    pub settings: Option<PathBuf>,
    /// What Claude is told about iii, after its own instructions.
    pub note: Option<String>,
}

/// The arguments, each value joined to its name: one that starts with `-` is
/// never read as an option of its own.
pub fn args(options: &Options) -> Vec<String> {
    let mut args: Vec<String> = [
        "--output-format=stream-json",
        "--input-format=stream-json",
        "--verbose",
        "--include-partial-messages",
        // Permission questions come over the same lines.
        "--permission-prompt-tool=stdio",
    ]
    .map(String::from)
    .into();
    args.push(match &options.session {
        Session::New(id) => format!("--session-id={id}"),
        Session::Resume(id) => format!("--resume={id}"),
    });
    args.push(format!("--permission-mode={}", options.permission_mode));
    let settings = options.settings.as_ref();
    let settings = settings.map(|path| path.to_string_lossy().into_owned());
    for (name, value) in [
        ("model", &options.model),
        ("effort", &options.effort),
        ("settings", &settings),
        ("append-system-prompt", &options.note),
    ] {
        if let Some(value) = value {
            args.push(format!("--{name}={value}"));
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(session: Session) -> Options {
        Options {
            session,
            permission_mode: "auto".into(),
            model: None,
            effort: None,
            settings: None,
            note: None,
        }
    }

    #[test]
    fn a_session_is_new_or_resumed_and_the_mode_is_always_named() {
        let new = args(&options(Session::New("1".into())));
        assert!(new.contains(&"--session-id=1".to_string()), "{new:?}");
        let old = args(&options(Session::Resume("1".into())));
        assert!(old.contains(&"--resume=1".to_string()), "{old:?}");
        for args in [new, old] {
            assert!(args.contains(&"--permission-mode=auto".to_string()));
            assert!(!args.iter().any(|a| a.starts_with("--model")), "{args:?}");
            assert!(!args.iter().any(|a| a.contains("skip-permissions")));
        }
    }

    // Prevents: a model or a note that starts with `-` switching something on.
    #[test]
    fn a_value_never_becomes_an_option() {
        let args = args(&Options {
            model: Some("--dangerously-skip-permissions".into()),
            note: Some("-p".into()),
            ..options(Session::New("1".into()))
        });
        assert!(args.contains(&"--model=--dangerously-skip-permissions".to_string()));
        assert!(args.contains(&"--append-system-prompt=-p".to_string()));
        assert!(!args.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(!args.contains(&"-p".to_string()));
    }
}
