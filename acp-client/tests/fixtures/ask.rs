//! Who asks at the address of the MCP server the fake agent was given: the
//! agent itself, or a program it started, and when.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};

/// The argument that makes the fake agent one of those programs: it asks at the
/// URL it reads from its standard input, prints the status and ends.
pub const ARGUMENT: &str = "--ask";

pub fn program() {
    let mut url = String::new();
    std::io::stdin().read_to_string(&mut url).expect("a URL");
    // None: the agent ended without a server.
    if !url.trim().is_empty() {
        println!("{}", ask(url.trim()));
    }
}

/// The status `url` answers a `POST` with; 0 when it gives none.
fn ask(url: &str) -> u16 {
    let at = url.strip_prefix("http://").expect("an http URL");
    let (host, path) = at.split_once('/').expect("a path");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let request = format!(
        "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut answer = String::new();
    if let Ok(mut stream) = TcpStream::connect(host) {
        let _ = stream.write_all(request.as_bytes());
        let _ = stream.read_to_string(&mut answer);
    }
    let status = answer.split(' ').nth(1);
    status.and_then(|code| code.parse().ok()).unwrap_or(0)
}

/// This program as another process, directly or through a shell that waits for it.
pub fn start(through_a_shell: bool) -> Child {
    let own = std::env::current_exe().expect("this program's file");
    let mut command = match through_a_shell {
        false => Command::new(own),
        true => {
            let mut shell = Command::new("/bin/sh");
            // The second command keeps the shell from becoming the first.
            shell.args(["-c", "\"$0\" \"$1\"; exit $?"]).arg(own);
            shell
        }
    };
    command.arg(ARGUMENT);
    let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    command.spawn().expect("this program starts")
}

/// What the program is answered at `url`.
fn answered(mut program: Child, url: &str) -> Value {
    let mut stdin = program.stdin.take().expect("piped");
    stdin.write_all(url.as_bytes()).expect("it reads the URL");
    drop(stdin);
    let out = program.wait_with_output().expect("it ends");
    json!(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u16>()
            .unwrap_or(0)
    )
}

/// Each asks once, one after the other: the agent, `early` (a program it had
/// before it was asked anything, as `npx` starts the real agent), and two it
/// starts only now, as for a server of the project's settings.
pub fn all(url: &str, early: Option<Child>) -> Value {
    json!({
        "itself": ask(url),
        "early": early.map(|program| answered(program, url)),
        "child": answered(start(false), url),
        "grandchild": answered(start(true), url),
        "itself again": ask(url),
    })
}
