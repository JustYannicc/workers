//! `copy-sign-ins`: a person starts it in a terminal on the computer their
//! browser is on.

use std::process::ExitCode;

use iii_browser_sign_ins::front::{self, Ended, RealTerminal, Target};
use iii_browser_sign_ins::{
    Arrived, Cookie, Destination, Host, NOTICES, PutError, SystemKeys, remove_leftovers,
};

const USAGE: &str = "\
Usage: copy-sign-ins [--notices]

Copies your sign-ins for the sites you pick from a browser on this computer to
iii's browser. It asks for everything it needs.

  --notices  print the third-party notices
";

/// How the cookies get to iii isn't decided, so there is no destination yet:
/// this one can't be made.
enum NoDestination {}

impl Destination for NoDestination {
    async fn put(&self, _: &str, _: Vec<Cookie>) -> Result<Vec<Arrived>, PutError> {
        match *self {}
    }
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [] => {}
        [only] if only == "--notices" => {
            print!("{NOTICES}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    // Before anything is looked at.
    let Some(mut terminal) = RealTerminal::open() else {
        eprintln!("Start copy-sign-ins yourself, in a terminal. It doesn't run for a program.");
        return ExitCode::from(2);
    };
    let Some(host) = Host::of_this_person() else {
        eprintln!("There is no home folder to look for browsers in.");
        return ExitCode::FAILURE;
    };
    remove_leftovers(&host.temp);

    let destination: Option<(&Target, &NoDestination)> = None;
    let ended = tokio::runtime::Builder::new_current_thread()
        .build()
        .and_then(|runtime| {
            runtime.block_on(front::run(&mut terminal, &host, &SystemKeys, destination))
        });
    match ended {
        Ok(Ended::Copied | Ended::Stopped) => ExitCode::SUCCESS,
        Ok(Ended::Failed | Ended::NoDestination) => ExitCode::FAILURE,
        Err(_) => {
            eprintln!("The terminal was closed.");
            ExitCode::FAILURE
        }
    }
}
