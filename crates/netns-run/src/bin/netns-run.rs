//! `netns-run`: the library's command line ([`netns_run::cli`]), and the launcher its own tests
//! start.

fn main() -> std::process::ExitCode {
    if let Some(code) = netns_run::inner_main() {
        return code;
    }
    netns_run::cli::main("netns-run", std::env::args_os().skip(1))
}
