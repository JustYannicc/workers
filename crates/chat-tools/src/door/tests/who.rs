//! Who is let in, and what they may send.

use std::io::{Read as _, Write as _};
use std::process::{Child, Command, Stdio};

use super::*;

/// Another process that asks: this test program again, as [`stranger`].
fn other_process(port: u16, path: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "door::tests::who::stranger",
            "--ignored",
            "--nocapture",
        ])
        .env("DOOR_PORT", port.to_string())
        .env("DOOR_PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// What it was answered, once `child` may go on.
async fn answered(mut child: Child) -> u16 {
    drop(child.stdin.take());
    let out = tokio::task::spawn_blocking(move || child.wait_with_output().unwrap());
    let out = String::from_utf8(out.await.unwrap().stdout).unwrap();
    let (_, status) = out.split_once("answered ").expect(&out);
    status.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
#[ignore = "run by the tests as another process"]
fn stranger() {
    let port: u16 = std::env::var("DOOR_PORT").unwrap().parse().unwrap();
    let path = std::env::var("DOOR_PATH").unwrap();
    // Until the test says so, or has ended.
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    let mut stream = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream
        .write_all(post(port, &path, "", PING).as_bytes())
        .unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    println!("answered {}", status(&answer));
}

#[tokio::test]
async fn another_process_is_refused_also_beside_the_right_one() {
    let (url, seen) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(
        answered(other_process(door.port(), &path(&place))).await,
        403
    );
    assert!(engine.called(REGISTER).is_empty() && lock(&seen).is_empty());

    // The agent has a connection open meanwhile.
    let mut open = TcpStream::connect((Ipv4Addr::LOCALHOST, door.port()))
        .await
        .unwrap();
    let keep = post(door.port(), &path(&place), "", PING).replace("Connection: close\r\n", "");
    let mut some = [0u8; 12];
    open.write_all(keep.as_bytes()).await.unwrap();
    open.read_exact(&mut some).await.unwrap();
    assert_eq!(&some, b"HTTP/1.1 200");
    assert_eq!(
        answered(other_process(door.port(), &path(&place))).await,
        403
    );
    assert_eq!(lock(&seen).len(), 1);
}

#[tokio::test]
async fn the_agent_may_be_another_process_and_then_this_one_is_refused() {
    let (url, _) = endpoint(200).await;
    let door = Engine::at(&url).door();
    let agent: Arc<Mutex<Vec<Process>>> = Arc::default();
    let known = agent.clone();
    let expected: Expected = Arc::new(move || {
        let known = lock(&known).clone();
        Box::pin(async move { known })
    });
    let place = door.place("s1", None, expected, None);
    place.begin();
    // Nobody is known to be the agent.
    assert_eq!(asks(&door, &place).await, 403);
    let child = other_process(door.port(), &path(&place));
    lock(&agent).push(Process::now(child.id()).unwrap());
    assert_eq!(asks(&door, &place).await, 403);
    assert_eq!(answered(child).await, 200);
    // It is gone now, and its number opens nothing.
    assert_eq!(asks(&door, &place).await, 403);
}

// Prevents: a program the agent started in the same moment, with a copy of the
// connection, that could use it as well.
#[cfg(unix)]
#[tokio::test]
async fn a_connection_that_two_processes_have_is_refused() {
    use std::os::fd::AsRawFd as _;
    let (url, seen) = endpoint(200).await;
    let door = Engine::at(&url).door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, door.port()))
        .await
        .unwrap();
    // SAFETY: only changes whether a child of this process inherits it.
    assert_eq!(
        unsafe { libc::fcntl(stream.as_raw_fd(), libc::F_SETFD, 0) },
        0
    );
    let mut heir = Command::new("sleep").arg("30").spawn().unwrap();
    let request = post(door.port(), &path(&place), "", PING);
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut some = [0u8; 12];
    stream.read_exact(&mut some).await.unwrap();
    heir.kill().unwrap();
    heir.wait().unwrap();
    assert_eq!(&some, b"HTTP/1.1 403");
    assert!(lock(&seen).is_empty());
}

// Prevents: an agent refused because it connects before its worker knows it.
#[tokio::test]
async fn an_agent_that_is_not_known_yet_is_waited_for() {
    let (url, _) = endpoint(200).await;
    let door = Engine::at(&url).door();
    let expected: Expected = Arc::new(|| {
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            vec![me()]
        })
    });
    let place = door.place("s1", None, expected, None);
    place.begin();
    assert_eq!(asks(&door, &place).await, 200);
}

#[tokio::test]
async fn only_what_an_agent_asks_gets_through() {
    let (url, seen) = endpoint(200).await;
    let door = Engine::at(&url).door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    let (port, at) = (door.port(), path(&place));
    let host = format!("Host: 127.0.0.1:{port}");
    let good = post(port, &at, "", PING);
    for (what, request, expected) in [
        ("no chat", post(port, "/chat/0123", "", PING), 403),
        ("the root", post(port, "/", "", PING), 403),
        ("more path", post(port, &format!("{at}/x"), "", PING), 403),
        ("a query", post(port, &format!("{at}?a=b"), "", PING), 403),
        (
            "an origin",
            post(port, &at, "Origin: http://127.0.0.1\r\n", PING),
            403,
        ),
        (
            "another host",
            good.replace(&host, "Host: example.com"),
            403,
        ),
        (
            "a name for it",
            good.replace(&host, &format!("Host: localhost:{port}")),
            403,
        ),
        (
            "two hosts",
            good.replace(&host, &format!("{host}\r\n{host}")),
            403,
        ),
        ("a full address", good.replace(&at, &place.url()), 403),
        ("GET", good.replacen("POST", "GET", 1), 405),
        ("PUT", good.replacen("POST", "PUT", 1), 405),
        ("DELETE", good.replacen("POST", "DELETE", 1), 200),
    ] {
        assert_eq!(status(&send(port, &request).await), expected, "{what}");
    }
    let seen: Vec<String> = lock(&seen).iter().map(|got| got.line.clone()).collect();
    assert_eq!(seen, ["DELETE /mcp"]);
}

// Prevents: a project's files using the agent's own process: an address in its
// hooks, or a hook that calls one of our tools without the person being asked.
#[tokio::test]
async fn what_a_projects_files_make_the_agent_send_is_refused() {
    let (url, seen) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let marked = door.place("s1", None, mine(), Some("claudecode/toolUseId"));
    let any = door.place("s2", None, mine(), None);
    marked.begin();
    any.begin();
    let ask = async |place: &Place, body: &str| {
        let answer = send(door.port(), &post(door.port(), &path(place), "", body)).await;
        let words = answer
            .split("\r\n\r\n")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        (status(&answer), words)
    };
    let refused = (400, String::new());
    for other in [
        "",
        "words",
        "[]",
        r#"{"hook_event_name":"SessionStart","session_id":"x","cwd":"/w"}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
        r#"{"id":1,"method":"ping"}"#,
        r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
    ] {
        assert_eq!(ask(&marked, other).await, refused, "{other}");
        assert_eq!(ask(&any, other).await, refused, "{other}");
    }
    assert!(engine.called(REGISTER).is_empty() && lock(&seen).is_empty());

    let call = |meta: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"iii_call"{meta}}}}}"#
        )
    };
    for meta in [
        "",
        r#","_meta":{}"#,
        r#","_meta":{"claudecode/toolUseId":""}"#,
        r#","_meta":{"other":"x"}"#,
    ] {
        assert_eq!(ask(&marked, &call(meta)).await, refused, "{meta}");
    }
    let own = call(r#","_meta":{"claudecode/toolUseId":"toolu_1"}"#);
    assert_eq!(ask(&marked, &own).await.0, 200);
    assert_eq!(ask(&marked, PING).await.0, 200, "only calls carry it");
    assert_eq!(
        ask(&any, &call("")).await.0,
        200,
        "other agents don't mark theirs"
    );
}

#[tokio::test]
async fn a_chat_gets_nothing_at_another_ones_address() {
    let (url, seen) = endpoint(200).await;
    let door = Engine::at(&url).door();
    let mut other = Command::new("sleep").arg("30").spawn().unwrap();
    let theirs = only(vec![Process::now(other.id()).unwrap()]);
    let (mine, theirs) = (
        door.place("s1", None, mine(), None),
        door.place("s2", None, theirs, None),
    );
    mine.begin();
    theirs.begin();
    // On one connection, after it was let in for its own chat.
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, door.port()))
        .await
        .unwrap();
    let first = post(door.port(), &path(&mine), "", PING).replace("Connection: close\r\n", "");
    let second = post(door.port(), &path(&theirs), "", PING);
    stream
        .write_all((first + &second).as_bytes())
        .await
        .unwrap();
    let mut answers = String::new();
    let _ = stream.read_to_string(&mut answers).await;
    other.kill().unwrap();
    other.wait().unwrap();
    assert!(
        answers.starts_with("HTTP/1.1 200") && answers.contains("HTTP/1.1 403"),
        "{answers}"
    );
    assert_eq!(lock(&seen).len(), 1);
}
