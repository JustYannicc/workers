use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iii_sdk::runtime::WorkerMetadata;
use iii_sdk::{InitOptions, register_worker};

use tailscale::config::WorkerConfig;
use tailscale::{configuration, functions, guard, launcher, manifest, ui};

mod signals;

#[derive(Parser, Debug)]
#[command(
    name = "tailscale",
    about = "Tailscale as an iii worker: connectivity, peers, exit nodes, preferences, Serve and Funnel publishing, Taildrop, certificates, accounts, and updates."
)]
struct Cli {
    /// Without a subcommand, the binary runs as the worker.
    #[command(subcommand)]
    mode: Option<Mode>,
    /// YAML seed applied only when the `tailscale` configuration entry is first created.
    #[arg(long)]
    config: Option<String>,
    /// iii engine WebSocket address.
    #[arg(long, env = "III_URL", default_value = "ws://127.0.0.1:49134")]
    url: String,
    /// Print the registry manifest as JSON and exit without connecting.
    #[arg(long)]
    manifest: bool,
}

#[derive(Subcommand, Debug)]
enum Mode {
    /// Run a worker's run line where its egress assignment says: in place when it has none,
    /// else inside namespaces that reach only the engine and its proxies.
    /// `tailscale egress-run --assignments <file> -- '<run line>'` (the run line as ONE
    /// argument, run with `sh -c`), or `--self` for the tailscale worker's own run line.
    EgressRun(launcher::RunArgs),
    /// Run a command in new user, network, mount, pid, IPC and UTS namespaces (Linux) that reach
    /// nothing but the given loopback ports, each forwarded out:
    /// `tailscale netns-run [--nested-userns] [--mask PATH]... [--forward
    /// 127.0.0.1:PORT=unix:/path|fd:N|tcp:HOST:PORT]... -- ARGV...`. Exits as the command did,
    /// or 64, 69, 70 or 78 having run nothing.
    #[command(disable_help_flag = true)]
    NetnsRun {
        #[arg(num_args = 0.., trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
}

/// The arguments after `tailscale netns-run`, taken before clap so `--` reaches the command
/// line of `netns-run` as given.
fn netns_run_args(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Option<Vec<std::ffi::OsString>> {
    args.next();
    (args.next()? == "netns-run").then(|| args.collect())
}

fn main() -> Result<std::process::ExitCode> {
    // First: inside a namespace `egress-run` or `netns-run` made, this binary is the launcher's
    // half there.
    if let Some(code) = netns_run::inner_main() {
        return Ok(code);
    }
    if let Some(args) = netns_run_args(std::env::args_os()) {
        return Ok(netns_run::cli::main("tailscale netns-run", args));
    }
    // Parsed before anything else, and before the environment is touched: `egress-run` hands
    // the command the environment it was given.
    let cli = Cli::parse();
    match cli.mode {
        Some(Mode::EgressRun(args)) => return Ok(launcher::run(args)),
        Some(Mode::NetnsRun { args }) => {
            return Ok(netns_run::cli::main("tailscale netns-run", args));
        }
        None => {}
    }
    // Function payloads stay out of the engine's traces: they hold this node's peers, its
    // tailnet's devices and users, and an egress route's auth key when one is set. Set before
    // the runtime starts, while this is the only thread.
    // SAFETY: nothing else runs yet, so no other thread reads the environment.
    unsafe { std::env::set_var("III_DISABLE_TRACE_PAYLOADS", "1") };
    // The route daemons are reaped by this worker, which keeps their pids until it does: a
    // parent that left SIGCHLD ignored would have the kernel reap them first, and free their
    // pids for reuse. Before the runtime starts, while this is the only thread.
    signals::reap_own_children().context("taking SIGCHLD back")?;
    // At least two threads: a pass stuck in a call that never returns holds one, and the stop
    // signals and the shutdown still need another.
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().max(2));
    let runtime = Background(Some(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(threads)
            .enable_all()
            .build()?,
    ));
    let outcome = runtime.block_on(run(cli));
    drop(runtime);
    outcome?;
    Ok(std::process::ExitCode::SUCCESS)
}

/// The worker's runtime, shut down without waiting for its threads however `run` ends (done,
/// failed or panicked): a pass stuck in a call that never returns would otherwise hold the exit
/// forever.
struct Background(Option<tokio::runtime::Runtime>);

impl Background {
    fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        self.0
            .as_ref()
            .expect("the runtime is there until dropped")
            .block_on(future)
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    if cli.manifest {
        println!(
            "{}",
            serde_json::to_string_pretty(&manifest::build_manifest())?
        );
        return Ok(());
    }

    let iii = Arc::new(register_worker(
        &cli.url,
        InitOptions {
            metadata: Some(WorkerMetadata {
                runtime: "rust".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                name: "tailscale".to_string(),
                os: std::env::consts::OS.to_string(),
                description: Some(
                    "Tailscale as an iii worker: connectivity, peers, exit nodes, preferences, Serve and Funnel publishing, Taildrop, certificates, accounts, and updates."
                        .to_string(),
                ),
                pid: Some(std::process::id()),
                telemetry: None,
                ..WorkerMetadata::default()
            }),
            ..InitOptions::default()
        },
    ));

    let seed = cli.config.as_deref().and_then(|path| {
        let contents = std::fs::read_to_string(path)
            .map_err(|error| tracing::warn!(path, %error, "ignoring unreadable seed config"))
            .ok()?;
        let value: serde_json::Value = serde_yaml_ng::from_str(&contents)
            .map_err(|error| tracing::warn!(path, %error, "ignoring invalid seed YAML"))
            .ok()?;
        WorkerConfig::from_json(&value)
            .map_err(|error| tracing::warn!(path, %error, "ignoring invalid seed config"))
            .ok()
    });

    configuration::register_config(&iii, seed.as_ref())
        .await
        .map_err(anyhow::Error::msg)
        .context("registering tailscale configuration")?;
    let config = guard::at_start(
        configuration::fetch_config(&iii)
            .await
            .map_err(anyhow::Error::msg)
            .context("loading tailscale configuration")?,
    )
    .into_shared();

    // Listening before the pass loop starts any route's daemon: from here on a stop signal
    // reaches `egress.shutdown` below. Should listening fail, no daemon has started yet.
    let mut signals = signals::Signals::install().context("listening for stop signals")?;
    let egress = functions::register_all(&iii, config.clone());
    let woken = egress.clone();
    configuration::observe_config_changes(&iii, config, move || woken.wake());
    ui::register(&iii);

    tracing::info!(
        "tailscale worker ready: {} functions registered",
        tailscale::functions::catalog().len()
    );
    let signal = signals.first().await;
    tracing::info!(signal, "tailscale worker shutting down");
    signals.exit_on_second();
    // The routes' daemons go first: a worker that only dropped its connection would leave them
    // running, holding their ports and state folders, for whatever starts next on this host.
    egress.shutdown().await;
    if tokio::time::timeout(tailscale::ENGINE_GOODBYE, iii.shutdown_async())
        .await
        .is_err()
    {
        tracing::warn!("the engine connection did not close in time");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn url_should_accept_the_release_engine_environment() {
        let command = Cli::command();
        let url = command
            .get_arguments()
            .find(|argument| argument.get_id() == "url")
            .expect("url argument should exist");

        assert_eq!(url.get_env(), Some(std::ffi::OsStr::new("III_URL")));
    }

    #[test]
    fn egress_run_takes_the_run_line_after_the_separator() {
        use clap::Parser;
        let cli = Cli::try_parse_from([
            "tailscale",
            "egress-run",
            "--assignments",
            "/x/egress-assignments.json",
            "--mask",
            "/home/me/.ssh",
            "--",
            "node --inspect x.js && echo done",
        ])
        .unwrap();
        let Some(super::Mode::EgressRun(args)) = cli.mode else {
            panic!("egress-run is a subcommand");
        };
        assert_eq!(args.command, ["node --inspect x.js && echo done"]);
        assert_eq!(
            args.assignments.as_deref(),
            Some(std::path::Path::new("/x/egress-assignments.json"))
        );
        assert_eq!(args.masks, [std::path::PathBuf::from("/home/me/.ssh")]);
        assert!(!args.own);
        let own = Cli::try_parse_from(["tailscale", "egress-run", "--self", "--", "./tailscale"])
            .unwrap();
        assert!(matches!(own.mode, Some(super::Mode::EgressRun(args)) if args.own));
        assert!(
            Cli::try_parse_from([
                "tailscale",
                "egress-run",
                "--self",
                "--assignments",
                "f",
                "--",
                "x"
            ])
            .is_err()
        );
        let unrouted =
            Cli::try_parse_from(["tailscale", "egress-run", "--unrouted", "--", "node x.js"])
                .unwrap();
        assert!(
            matches!(unrouted.mode, Some(super::Mode::EgressRun(args)) if args.unrouted && !args.own)
        );
        // `--unrouted` reads the file when it is given one, to refuse a worker it routes.
        let checked = Cli::try_parse_from([
            "tailscale",
            "egress-run",
            "--unrouted",
            "--assignments=f",
            "--",
            "x",
        ])
        .unwrap();
        assert!(
            matches!(checked.mode, Some(super::Mode::EgressRun(args)) if args.unrouted && args.assignments.is_some())
        );
        for clash in [["--unrouted", "--self"], ["--unrouted", "--mask=/tmp"]] {
            let mut line = vec!["tailscale", "egress-run"];
            line.extend(clash);
            line.extend(["--", "x"]);
            assert!(Cli::try_parse_from(&line).is_err(), "{line:?}");
        }
        assert!(Cli::try_parse_from(["tailscale", "egress-run"]).is_err());
        assert!(Cli::try_parse_from(["tailscale"]).unwrap().mode.is_none());
    }

    #[test]
    fn netns_run_hands_its_arguments_over_as_given() {
        let args = |list: &[&str]| {
            list.iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>()
        };
        let given = args(&[
            "tailscale",
            "netns-run",
            "--forward",
            "127.0.0.1:8080=fd:3",
            "--",
            "curl",
            "--",
            "x",
        ]);
        assert_eq!(
            super::netns_run_args(given.into_iter()),
            Some(args(&[
                "--forward",
                "127.0.0.1:8080=fd:3",
                "--",
                "curl",
                "--",
                "x"
            ]))
        );
        assert_eq!(
            super::netns_run_args(args(&["tailscale", "--", "true"]).into_iter()),
            None
        );
        let (spec, argv) = netns_run::cli::parse(args(&[
            "--nested-userns",
            "--forward",
            "127.0.0.1:8080=unix:/run/a.sock",
            "--",
            "true",
        ]))
        .unwrap();
        assert!(spec.nested_userns);
        assert_eq!(argv, args(&["true"]));
    }
}
