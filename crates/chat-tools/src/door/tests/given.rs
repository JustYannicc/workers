//! A socket the worker is started with.

use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::fd::{AsRawFd as _, IntoRawFd as _};
use std::process::Command;

use super::*;

fn inheritable(file: &impl std::os::fd::AsRawFd) -> i32 {
    let number = file.as_raw_fd();
    // SAFETY: only changes whether a child of this process inherits it.
    assert_eq!(unsafe { libc::fcntl(number, libc::F_SETFD, 0) }, 0);
    number
}

fn started_with(number: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "door::tests::given::worker",
            "--ignored",
            "--nocapture",
        ])
        .env(LISTEN_FD, number)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
#[ignore = "run by the tests as a process that is started with a socket"]
fn worker() {
    // SAFETY: the test's main thread only waits for this one.
    let listen = unsafe { Listen::from_environment() };
    assert!(std::env::var_os(LISTEN_FD).is_none());
    if let Listen::Given(listener) = &listen {
        // SAFETY: only reads a flag.
        let flags = unsafe { libc::fcntl(listener.as_raw_fd(), libc::F_GETFD) };
        assert_eq!(flags & libc::FD_CLOEXEC, libc::FD_CLOEXEC);
    }
    let file = std::env::temp_dir().join("never-written");
    match listen.remembered_in(file).listener() {
        Ok(listener) => println!("listens on {}", listener.local_addr().unwrap()),
        Err(why) => println!("refused: {why}"),
    }
}

#[test]
fn it_is_used_and_not_passed_on() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let said = started_with(&inheritable(&listener).to_string());
    assert!(said.contains(&format!("listens on {address}")), "{said}");
}

#[test]
fn anything_else_is_refused_and_not_replaced() {
    let everywhere = TcpListener::bind("0.0.0.0:0").unwrap();
    let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let connected = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let file = std::fs::File::open("/dev/null").unwrap();
    for (number, why) in [
        ("x".to_string(), "no number"),
        ("1".to_string(), "standard files"),
        ("4000".to_string(), "no file is open"),
        (inheritable(&file).to_string(), "no TCP socket"),
        (inheritable(&udp).to_string(), "no TCP socket"),
        (inheritable(&connected).to_string(), "does not listen"),
        (inheritable(&everywhere).to_string(), "not on 127.0.0.1"),
    ] {
        let said = started_with(&number);
        assert!(
            said.contains("refused") && said.contains(why),
            "{number}: {said}"
        );
    }
}

#[tokio::test]
async fn the_door_opens_on_it() {
    let (url, _) = endpoint(200).await;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let given = super::super::listen::given(listener.into_raw_fd()).unwrap();
    let door = Door::open(Listen::Given(given), Engine::at(&url).call()).unwrap();
    assert_eq!(door.port(), port);
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(asks(&door, &place).await, 200);
}
