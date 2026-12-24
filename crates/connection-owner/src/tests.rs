use std::cell::RefCell;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};

use super::*;

/// What the system would say, one entry for each time it is asked; the last
/// stays.
struct Told {
    holders: RefCell<Vec<Result<Vec<u32>, Why>>>,
    started: RefCell<Vec<Vec<(u32, &'static str)>>>,
}

fn next<T: Clone>(list: &RefCell<Vec<T>>) -> T {
    let mut list = list.borrow_mut();
    match list.len() {
        1 => list[0].clone(),
        _ => list.remove(0),
    }
}

impl Source for Told {
    fn holders(&self, _: &Connection, _: Option<u32>) -> Result<Vec<u32>, Why> {
        next(&self.holders)
    }
    fn started(&self, pid: u32) -> Option<Started> {
        let all = next(&self.started);
        let found = all.into_iter().find(|(number, _)| *number == pid)?;
        Some(Started(found.1.into()))
    }
}

fn told(holders: Vec<Result<Vec<u32>, Why>>, started: &[(u32, &'static str)]) -> Told {
    Told {
        holders: RefCell::new(holders),
        started: RefCell::new(vec![started.to_vec()]),
    }
}

fn process(pid: u32, started: &str) -> Process {
    Process {
        pid,
        started: Started(started.into()),
    }
}

fn somewhere() -> Connection {
    Connection {
        theirs: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 50_000),
        ours: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 9_000),
        our_socket: 77,
    }
}

fn asked(source: &Told, processes: &[Process]) -> Answer {
    answer(source, &somewhere(), processes, Duration::from_millis(60))
}

#[test]
fn only_the_one_that_has_it_alone_is_a_yes() {
    let agent = process(5, "a");
    let alone = told(vec![Ok(vec![5])], &[(5, "a")]);
    assert_eq!(asked(&alone, &[agent.clone()]), Answer::Yes(agent.clone()));
    let child = process(6, "b");
    let by_child = told(vec![Ok(vec![6])], &[(5, "a"), (6, "b")]);
    assert_eq!(
        asked(&by_child, &[agent.clone(), child.clone()]),
        Answer::Yes(child.clone())
    );
    // The same child, when only the agent itself is meant.
    assert_eq!(asked(&by_child, &[agent]), Answer::No(vec![child]));
    assert!(matches!(asked(&alone, &[]), Answer::No(_)));
}

#[test]
fn a_second_owner_is_a_no_that_names_both() {
    let both = told(vec![Ok(vec![5, 9])], &[(5, "a"), (9, "x")]);
    assert_eq!(
        asked(&both, &[process(5, "a")]),
        Answer::No(vec![process(5, "a"), process(9, "x")])
    );
}

// Prevents: a refusal each time the agent starts a program: the child has a
// copy of the connection until it runs that program.
#[test]
fn a_copy_that_goes_in_a_moment_is_waited_for() {
    let source = told(
        vec![Ok(vec![5, 9]), Ok(vec![5, 9]), Ok(vec![5])],
        &[(5, "a"), (9, "x")],
    );
    assert_eq!(
        asked(&source, &[process(5, "a")]),
        Answer::Yes(process(5, "a"))
    );
}

// Prevents: a later process let in because it has the number of an earlier one.
#[test]
fn a_number_that_is_used_again_is_another_process() {
    let again = told(vec![Ok(vec![5])], &[(5, "later")]);
    assert_eq!(
        asked(&again, &[process(5, "a")]),
        Answer::No(vec![process(5, "later")])
    );
    // It changes hands between two looks, each time.
    let source = Told {
        holders: RefCell::new(vec![Ok(vec![5])]),
        started: RefCell::new((0..999).map(|n| vec![(5, ["a", "b"][n % 2])]).collect()),
    };
    assert!(matches!(
        asked(&source, &[process(9, "x")]),
        Answer::Unknown(_)
    ));
}

#[test]
fn what_cant_be_told_is_no_yes() {
    let agent = [process(5, "a")];
    for source in [
        told(vec![Err(Why("no table".into()))], &[(5, "a")]),
        told(vec![Ok(vec![])], &[(5, "a")]),
        // Its start can't be read.
        told(vec![Ok(vec![5])], &[]),
        // Another owner at each look.
        told(
            (0..999).map(|n| Ok(vec![[5, 9][n % 2]])).collect(),
            &[(5, "a"), (9, "x")],
        ),
    ] {
        assert!(matches!(asked(&source, &agent), Answer::Unknown(_)));
    }
}

#[test]
fn only_connections_over_ipv4_loopback_are_asked_about() {
    let at = |text: &str| text.parse::<SocketAddr>().unwrap();
    assert!(Connection::between(at("127.0.0.1:1"), at("127.0.0.1:2"), 3).is_ok());
    for (theirs, ours) in [
        ("[::1]:1", "[::1]:2"),
        ("192.0.2.1:1", "127.0.0.1:2"),
        ("127.0.0.1:1", "192.0.2.1:2"),
    ] {
        assert!(Connection::between(at(theirs), at(ours), 3).is_err());
    }
}

/// From here on the real system is asked.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod real {
    use std::os::fd::AsRawFd as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, MutexGuard};

    use super::*;

    /// One at a time: a child of one test would inherit what another one passes
    /// on.
    static ONE: Mutex<()> = Mutex::new(());

    fn alone() -> MutexGuard<'static, ()> {
        ONE.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn me() -> Process {
        Process::now(std::process::id()).unwrap()
    }

    /// A connection of this process to itself: their end and what was accepted.
    fn connected() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let theirs = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (theirs, listener.accept().unwrap().0)
    }

    struct Started(Child);

    impl Drop for Started {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn sleeper() -> Started {
        let mut sleep = Command::new("sleep");
        Started(sleep.arg("30").stdin(Stdio::null()).spawn().unwrap())
    }

    #[test]
    fn the_right_one_and_another_one() {
        let _one = alone();
        let (_theirs, ours) = connected();
        let connection = Connection::accepted(&ours).unwrap();
        assert_eq!(owners(&connection), Ok(vec![me()]));
        assert_eq!(is_owned_by(&connection, &me()), Answer::Yes(me()));
        let other = sleeper();
        let other = Process::now(other.0.id()).unwrap();
        assert_eq!(is_owned_by(&connection, &other), Answer::No(vec![me()]));
        let earlier = Process {
            pid: me().pid,
            started: super::super::Started("1.0".into()),
        };
        assert_eq!(is_owned_by(&connection, &earlier), Answer::No(vec![me()]));
    }

    #[test]
    fn an_inherited_connection_has_two_owners() {
        let _one = alone();
        let (theirs, ours) = connected();
        let connection = Connection::accepted(&ours).unwrap();
        // SAFETY: only changes whether a child of this process inherits it.
        assert_eq!(unsafe { fcntl(theirs.as_raw_fd(), F_SETFD, 0) }, 0);
        let child = sleeper();
        let answer = is_owned_by(&connection, &me());
        let Answer::No(owners) = answer else {
            panic!("{answer:?}");
        };
        let pids: Vec<u32> = owners.iter().map(|owner| owner.pid).collect();
        assert_eq!(owners.len(), 2, "{owners:?}");
        assert!(pids.contains(&me().pid) && pids.contains(&child.0.id()));
        drop(child);
        assert_eq!(is_owned_by(&connection, &me()), Answer::Yes(me()));
    }

    const F_SETFD: std::ffi::c_int = 2;
    unsafe extern "C" {
        fn fcntl(fd: std::ffi::c_int, command: std::ffi::c_int, ...) -> std::ffi::c_int;
    }

    #[test]
    fn a_closed_connection_cant_be_told() {
        let _one = alone();
        let (theirs, ours) = connected();
        let connection = Connection::accepted(&ours).unwrap();
        drop(theirs);
        assert!(matches!(
            is_owned_by(&connection, &me()),
            Answer::Unknown(_)
        ));
    }

    #[test]
    fn a_family_is_a_process_and_what_it_started() {
        let _one = alone();
        let shell = "sleep 30 & echo $!; wait";
        let mut shell = Command::new("sh")
            .args(["-c", shell])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut said = std::io::BufReader::new(shell.stdout.take().unwrap());
        std::io::BufRead::read_line(&mut said, &mut line).unwrap();
        let shell = Started(shell);
        let grandchild = Process::now(line.trim().parse().unwrap()).unwrap();
        let child = Process::now(shell.0.id()).unwrap();
        let family = me().family();
        assert_eq!(family.first(), Some(&me()));
        assert!(family.contains(&child) && family.contains(&grandchild));
        assert_eq!(child.family(), [child.clone(), grandchild.clone()]);
        drop(shell);
        assert!(!child.is_running() && child.family().is_empty());
        // SAFETY: ends the program this test started.
        unsafe { kill(grandchild.pid as std::ffi::c_int, 9) };
    }

    unsafe extern "C" {
        fn kill(pid: std::ffi::c_int, signal: std::ffi::c_int) -> std::ffi::c_int;
    }

    #[test]
    fn a_process_runs_its_own_program() {
        assert!(me().runs(&std::env::current_exe().unwrap()));
        assert!(!me().runs(Path::new("/bin/sh")));
        assert!(!me().runs(Path::new("/nowhere")));
    }

    // Another program writes down a start in its own words: `ps` in UTC on
    // macOS, the field of `/proc` on Linux.
    #[test]
    fn a_start_is_recognised_as_others_write_it() {
        let pid = me().pid.to_string();
        let said = if cfg!(target_os = "macos") {
            let mut ps = Command::new("ps");
            let out = ps.args(["-o", "lstart=", "-p", &pid]).env("TZ", "UTC");
            String::from_utf8(out.env("LC_ALL", "C").output().unwrap().stdout).unwrap()
        } else {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            let fields = stat.rsplit_once(')').unwrap().1;
            fields.split_whitespace().nth(19).unwrap().to_string()
        };
        assert!(me().started.is_said_as(&said), "{said}");
        assert!(!me().started.is_said_as("Thu Jan 1 00:00:00 1970"));
        assert!(!me().started.is_said_as(""));
    }
}

#[cfg(target_os = "linux")]
mod table {
    use super::*;

    const HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";

    fn row(local: &str, remote: &str, state: &str, socket: u64) -> String {
        let ip = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
        format!(
            "   0: {ip}:{local} {ip}:{remote} {state} 00000000:00000000 00:00000000 00000000  1000        0 {socket} 1 0000000000000000 20 4 30 10 -1\n"
        )
    }

    // 50000 is C350, 9000 is 2328.
    #[test]
    fn their_end_counts_only_beside_our_own() {
        let theirs = row("C350", "2328", "01", 88);
        let read =
            |rows: &[String]| linux::socket(&(HEAD.to_string() + &rows.concat()), &somewhere());
        assert_eq!(
            read(&[row("2328", "C350", "01", 77), theirs.clone()]),
            Ok(88)
        );
        // The same addresses in another network, where our socket is not.
        assert!(read(&[row("2328", "C350", "01", 70), theirs.clone()]).is_err());
        assert!(read(&[theirs]).is_err());
        let closing = row("C350", "2328", "08", 88);
        assert!(read(&[row("2328", "C350", "01", 77), closing]).is_err());
        assert!(read(&[row("2328", "C350", "01", 77)]).is_err());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_start_reads_as_a_date() {
    for (second, text) in [
        ("0.000000", "Thu Jan 1 00:00:00 1970"),
        ("951782400.5", "Tue Feb 29 00:00:00 2000"),
        ("1798148272.1", "Thu Dec 24 21:37:52 2026"),
    ] {
        assert_eq!(macos::said(&Started(second.into())).as_deref(), Some(text));
    }
}
