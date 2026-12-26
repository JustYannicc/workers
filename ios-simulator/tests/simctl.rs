//! Creating and booting for real, but for `xcrun`: a stand-in on the `PATH`
//! keeps its simulators as files, so this runs without Xcode.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use iii_sdk::{IIIClient, InitOptions, register_worker};
use ios_simulator::bridge::Bridges;
use ios_simulator::chat::Chats;
use ios_simulator::config::WorkerConfig;
use ios_simulator::control::{Caller, Doing};
use ios_simulator::events::{Events, ON_DEVICE_CHANGED_FN};
use ios_simulator::sim::Sim;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

mod support;
use support::engine;

/// Longer than anything here takes, also on a slow machine.
const PATIENCE: Duration = Duration::from_secs(60);

/// `set/<udid>` holds a simulator's state. `refuse` makes the next boot fail
/// with its text; `xcode-first` lets Xcode boot it a moment before; `keep` makes
/// deleting fail.
const XCRUN: &str = r#"#!/bin/sh
cd "$DEVELOPER_DIR" && shift || exit 1
case "$1" in
list)
  printf '{"devices":{"iOS-26-5":['; sep=
  for f in set/*; do
    [ -e "$f" ] || continue
    printf '%s{"udid":"%s","name":"iPhone","state":"%s","isAvailable":true}' "$sep" "${f#set/}" "$(cat "$f")"; sep=,
  done
  printf ']}}' ;;
create)
  n=$(cat made 2>/dev/null || echo 0); n=$((n + 1)); echo $n > made
  udid=$(printf 'AAAAAAAA-0000-4000-8000-%012d' $n); echo Shutdown > "set/$udid"; echo "$udid" ;;
boot)
  if [ -e refuse ]; then cat refuse >&2; rm refuse; exit 1; fi
  if [ -e xcode-first ]; then
    rm xcode-first; echo Booted > "set/$2"
    echo 'Unable to boot device in current state: Booted' >&2; exit 149
  fi
  echo Booted > "set/$2" ;;
shutdown) echo Shutdown > "set/$2" ;;
delete)
  if [ -e keep ]; then echo 'can not delete it' >&2; exit 1; fi
  rm "set/$2" ;;
esac
"#;

static FOLDER: LazyLock<PathBuf> = LazyLock::new(|| {
    let dir = std::env::temp_dir().join(format!("ios-simulator-simctl-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("xcrun"), XCRUN).unwrap();
    fs::set_permissions(dir.join("xcrun"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    // SAFETY: every test comes here before it does anything else, and only
    // std, which has a lock for it, reads the environment.
    unsafe { std::env::set_var("PATH", path) };
    dir
});

struct Mac {
    sim: Arc<Sim>,
    dir: PathBuf,
    iii: Arc<IIIClient>,
    captured: UnboundedReceiver<Value>,
    /// The engine hangs up without it.
    _wire: UnboundedSender<Value>,
}

impl Mac {
    /// A Mac with `xcodes` simulators of its own, and a cap of two.
    async fn new(xcodes: u32) -> Self {
        static MACS: AtomicU32 = AtomicU32::new(0);
        let dir = FOLDER.join(format!("mac-{}", MACS.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(dir.join("set")).unwrap();
        for n in 0..xcodes {
            let udid = format!("BBBBBBBB-0000-4000-8000-{n:012}");
            fs::write(dir.join("set").join(udid), "Shutdown").unwrap();
        }
        let (address, wire, captured) = engine().await;
        let iii = Arc::new(register_worker(&address, InitOptions::default()));
        let events = Events::register(&iii);
        wire.send(json!({
            "type": "observeradded", "function_id": ON_DEVICE_CHANGED_FN, "revision": 1,
            "observer": { "id": "previews", "args": {}, "filters": {}, "target": "viewer::devices" },
        }))
        .unwrap();
        let config = WorkerConfig {
            data_dir: dir.join("data").to_string_lossy().into_owned(),
            max_devices_per_tenant: 2,
            // Whatever room the machine has that runs this.
            min_free_disk_gb: 0,
            ..WorkerConfig::default()
        };
        let bridges = Bridges::new(events.clone());
        let chats = Chats::new(iii.clone());
        let sim = Sim::new(config.into_shared(), dir.clone(), bridges, events, chats);
        tokio::time::timeout(PATIENCE, async {
            while !iii.is_observed(ON_DEVICE_CHANGED_FN) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("somebody observes the simulators");
        Self {
            sim,
            dir,
            iii,
            captured,
            _wire: wire,
        }
    }

    async fn create(&self) -> Result<String, String> {
        let tenant = self.sim.tenant(None)?;
        let made = self.sim.create(&tenant, "Try", "iPhone-17", None).await?;
        Ok(made.udid)
    }

    async fn boot(&self, udid: &str, preview: bool) -> Result<String, String> {
        let tenant = self.sim.tenant(None)?;
        let person = Caller {
            chat: None,
            holder: None,
        };
        let key = tenant.key(udid);
        let act = self.sim.controls.begin(&key, person, Doing::Using)?;
        let device = self.sim.boot(&tenant, udid, preview, true, &act).await?;
        Ok(device.state)
    }

    fn simulators(&self) -> usize {
        fs::read_dir(self.dir.join("set")).unwrap().count()
    }

    /// Where the worker keeps the default tenant's files.
    fn data(&self) -> PathBuf {
        let dir = self.dir.join("data/tenants/default");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// What the worker tells the next time `udid` is in `state`.
    async fn told(&mut self, udid: &str, state: &str) -> Value {
        let event = async {
            loop {
                let mut frame = self.captured.recv().await.unwrap();
                let event = &frame["data"];
                if frame["function_id"] == ON_DEVICE_CHANGED_FN
                    && event["udid"] == udid
                    && event["state"] == state
                {
                    break frame["data"].take();
                }
            }
        };
        tokio::time::timeout(PATIENCE, event)
            .await
            .unwrap_or_else(|_| panic!("nobody told that {udid} is {state}"))
    }

    /// Something outside this worker, such as Xcode, changes a simulator. Comes
    /// back once the worker has seen it, with what it told.
    async fn outside(&mut self, udid: &str, state: &str) -> Value {
        fs::write(self.dir.join("set").join(udid), state).unwrap();
        self.told(udid, state).await
    }

    /// Watch the simulators. The first look only records what is there, so this
    /// changes one until the worker tells of it.
    async fn watch(&mut self) -> JoinHandle<()> {
        let watching = tokio::spawn(self.sim.clone().watch_loop());
        let udid = "CCCCCCCC-0000-4000-8000-000000000000";
        let changes = async {
            for state in ["Creating", "Shutdown"].iter().cycle() {
                fs::write(self.dir.join("set").join(udid), state).unwrap();
                let told = self.told(udid, state);
                if tokio::time::timeout(Duration::from_secs(3), told)
                    .await
                    .is_ok()
                {
                    break;
                }
            }
        };
        tokio::time::timeout(PATIENCE, changes)
            .await
            .expect("the worker watches");
        watching
    }

    async fn end(self) {
        self.iii.shutdown_async().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_simulators_the_worker_created_use_up_the_quota() {
    LazyLock::force(&FOLDER);
    let mac = Mac::new(12).await;
    let first = mac.create().await.unwrap();
    mac.create().await.unwrap();
    assert!(mac.create().await.unwrap_err().contains("already owns 2"));
    // A deleted one makes room again.
    fs::remove_file(mac.dir.join("set").join(first)).unwrap();
    mac.create().await.unwrap();
    assert_eq!(mac.simulators(), 12 + 2);
    mac.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_simulator_that_can_not_be_noted_is_not_kept_or_counts() {
    LazyLock::force(&FOLDER);
    let mac = Mac::new(1).await;
    // The list can't be read.
    let list = mac.data().join("created.txt");
    fs::create_dir(&list).unwrap();
    let refused = mac.create().await.unwrap_err();
    assert!(refused.contains("created.txt"), "{refused}");
    assert_eq!(mac.simulators(), 1);
    fs::remove_dir(&list).unwrap();
    // It can't be written.
    let partial = mac.data().join("created.tmp");
    fs::create_dir(&partial).unwrap();
    let refused = mac.create().await.unwrap_err();
    assert!(refused.contains("deleted again"), "{refused}");
    assert_eq!(mac.simulators(), 1);
    // Nor deleted again: then it counts, with the one after it.
    fs::write(mac.dir.join("keep"), "").unwrap();
    let refused = mac.create().await.unwrap_err();
    assert!(refused.contains("failed too"), "{refused}");
    assert_eq!(mac.simulators(), 2);
    fs::remove_dir(&partial).unwrap();
    mac.create().await.unwrap();
    assert!(mac.create().await.unwrap_err().contains("already owns 2"));
    mac.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_boot_that_was_not_the_pages_hides_no_later_one() {
    LazyLock::force(&FOLDER);
    let mut mac = Mac::new(0).await;
    let udid = mac.create().await.unwrap();
    let watching = mac.watch().await;

    // The page shows the simulator it boots.
    assert_eq!(mac.boot(&udid, false).await.unwrap(), "Booted");
    assert_eq!(mac.told(&udid, "Booted").await["preview"], false);

    // Its next boot fails; then somebody boots it in Xcode.
    mac.outside(&udid, "Shutdown").await;
    fs::write(mac.dir.join("refuse"), "no room for it").unwrap();
    assert_eq!(mac.boot(&udid, false).await.unwrap_err(), "no room for it");
    assert_eq!(mac.outside(&udid, "Booted").await["preview"], true);

    // Xcode boots it a moment before the page: whoever that one belongs to,
    // it leaves nothing for the one after.
    mac.outside(&udid, "Shutdown").await;
    fs::write(mac.dir.join("xcode-first"), "").unwrap();
    assert_eq!(mac.boot(&udid, false).await.unwrap(), "Booted");
    mac.told(&udid, "Booted").await;
    mac.outside(&udid, "Shutdown").await;
    assert_eq!(mac.outside(&udid, "Booted").await["preview"], true);

    watching.abort();
    mac.end().await;
}
