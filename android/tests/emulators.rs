//! The worker over a stand-in SDK: starting, driving and losing emulators.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use android::config::WorkerConfig;
use android::emulators::Emulators;
use android::input;
use iii_device_control::{Caller, Doing, Gesture, room};
use serde_json::json;

#[path = "support/sdk.rs"]
mod sdk;
use sdk::{Sdk, act, act_of, screencap, until};

fn state(emulators: &Emulators, udid: &str) -> String {
    emulators.device(udid).unwrap().state
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_starts_runs_and_shuts_down() {
    let sdk = Sdk::new();
    let e = &sdk.emulators;
    tokio::spawn(e.clone().watch_loop());
    assert_eq!(state(e, "Pixel_7"), "Shutdown");
    assert_eq!(e.list().unwrap().len(), 2);
    assert_eq!(sdk.read("adb-calls"), "", "listing starts no program");

    let starting = tokio::spawn({
        let e = e.clone();
        async move {
            let act = act(&e, "Pixel_7");
            e.boot("Pixel_7", true, false, &act).await
        }
    });
    until("the emulator", || state(e, "Pixel_7") == "Booting").await;
    // Android isn't up: nothing can be done there, and it says so.
    let early = e.shell("Pixel_7").await.err().unwrap();
    assert!(early.contains("still starting"), "{early}");
    assert!(!starting.is_finished());
    sdk.android_comes_up();
    let device = starting.await.unwrap().unwrap();
    assert_eq!(
        (device.state.as_str(), device.name.as_str()),
        ("Booted", "Pixel 7")
    );

    // It has no window, brings no old data back, and reports to our adb.
    let started = sdk.read("emulator-calls");
    assert!(
        started.starts_with(&format!("{} 0 -avd Pixel_7 -port 5", sdk.adb_port)),
        "{started}"
    );
    for option in ["-no-window", "-no-snapshot"] {
        assert!(started.contains(option), "{started}");
    }

    // One takes 4 GB: a second one is refused until this one is gone.
    let second = e
        .boot("Tablet", true, false, &act(e, "Tablet"))
        .await
        .unwrap_err();
    assert!(second.contains("max_booted 1"), "{second}");
    // Asking for one that runs starts nothing.
    e.boot("Pixel_7", true, false, &act(e, "Pixel_7"))
        .await
        .unwrap();
    assert_eq!(sdk.read("emulator-calls").lines().count(), 1);

    let device = e.shutdown("Pixel_7", &act(e, "Pixel_7")).await.unwrap();
    assert_eq!(device.state, "Shutdown");
    let gone = e.shell("Pixel_7").await.err().unwrap();
    assert!(gone.contains("shut down"), "{gone}");

    // No call could ever have reached a phone.
    let calls = sdk.read("adb-calls");
    let ours = format!("{} 0 0 0 ", sdk.adb_port);
    for call in calls.lines() {
        let ours = call.strip_prefix(&ours).unwrap_or_else(|| panic!("{call}"));
        let named = ours.starts_with("-s emulator-5");
        assert!(named || ours == "start-server", "{call}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_that_fails_says_why_and_leaves_nothing() {
    let sdk = Sdk::new();
    let e = &sdk.emulators;
    sdk.write(
        "fails",
        "INFO         | Android emulator version 36.3.10.0\nERROR        | Not enough space to create userdata partition.\n",
    );
    let error = e
        .boot("Pixel_7", true, false, &act(e, "Pixel_7"))
        .await
        .unwrap_err();
    assert!(error.contains("room on the disk"), "{error}");
    assert_eq!(state(e, "Pixel_7"), "Shutdown");
    until("the note of it to go", || {
        sdk.read("data/running.json") == "{}"
    })
    .await;
    // The next one is not held back by it.
    std::fs::remove_file(sdk.dir.path().join("fails")).unwrap();
    sdk.android_comes_up();
    tokio::spawn(e.clone().watch_loop());
    e.boot("Pixel_7", true, false, &act(e, "Pixel_7"))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_missing_is_named() {
    let sdk = Sdk::new();
    let e = &sdk.emulators;
    let image = sdk.dir.path().join("sdk/system-images");
    std::fs::remove_dir_all(image).unwrap();
    let error = e
        .boot("Pixel_7", true, false, &act(e, "Pixel_7"))
        .await
        .unwrap_err();
    assert!(error.contains("SDK Manager"), "{error}");
    assert_eq!(sdk.read("emulator-calls"), "");
    std::fs::remove_dir_all(sdk.dir.path().join("sdk")).unwrap();
    std::fs::remove_dir_all(sdk.dir.path().join("avd")).unwrap();
    let error = e.list().unwrap_err();
    assert!(error.contains("no Android tools found"), "{error}");
}

async fn booted() -> Sdk {
    let sdk = Sdk::new();
    sdk.android_comes_up();
    let e = &sdk.emulators;
    tokio::spawn(e.clone().watch_loop());
    e.boot("Pixel_7", true, false, &act(e, "Pixel_7"))
        .await
        .unwrap();
    sdk
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn touches_and_text_reach_the_shell_in_order() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    let shell = e.shell("Pixel_7").await.unwrap();
    let act = act(e, "Pixel_7");
    let tap = Gesture {
        kind: "tap",
        at: (540.0, 1200.0),
        ..Gesture::default()
    };
    shell.play(tap.steps(40).unwrap(), &act).await.unwrap();
    let text = input::text("Hi there\n").unwrap();
    let text = text.into_iter().map(|c| (c, 0)).collect();
    shell.play(text, &act).await.unwrap();
    let back = json!({ "op": "button", "button": "back", "phase": "down" });
    shell.call(back).await.unwrap();
    assert_eq!(
        sdk.typed(),
        [
            "input motionevent DOWN 540 1200",
            "input motionevent UP 540 1200",
            "input text 'Hi%sthere'",
            "input keyevent 66",
            "input keyevent 4",
        ]
    );
    // The same shell for all of it.
    let shells = sdk.read("adb-calls");
    assert_eq!(shells.matches("shell -T").count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_person_who_takes_control_stops_the_agent_and_lifts_its_finger() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    let swiping = tokio::spawn({
        let (e, act) = (e.clone(), act(e, "Pixel_7"));
        async move {
            let swipe = Gesture {
                kind: "swipe",
                at: (500.0, 2000.0),
                to: Some((500.0, 200.0)),
                duration_ms: Some(20_000),
                ..Gesture::default()
            };
            let shell = e.shell("Pixel_7").await.unwrap();
            shell.play(swipe.steps(40).unwrap(), &act).await
        }
    });
    until("the finger to move", || sdk.typed().len() > 3).await;
    let asked = e.control("Pixel_7", "window", 30, false).await.unwrap();
    assert!(asked.control.unwrap().yours);
    let stopped = swiping.await.unwrap().unwrap_err();
    assert!(stopped.contains("took control"), "{stopped}");
    until("the finger to be lifted", || {
        sdk.typed().last().is_some_and(|l| l.contains(" UP 500 "))
    })
    .await;
    // Where it was, not where the swipe would have ended.
    let last = sdk.typed().pop().unwrap();
    let y: i64 = last.rsplit(' ').next().unwrap().parse().unwrap();
    assert!(y > 1000, "{last}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pictures_are_saved_and_shown_live() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    sdk.write("screen", screencap(108, 240, 90));
    let shot = e
        .screenshot("Pixel_7", true, &act(e, "Pixel_7"))
        .await
        .unwrap();
    assert_eq!((shot.width, shot.height), (108, 240));
    assert_eq!(shot.preview.unwrap().1, 240);
    assert_eq!(e.media().list(Some("Pixel_7"))[0].name, shot.media.name);

    let first = e.watch("Pixel_7", false).await.unwrap();
    assert_eq!(first.screen, (108, 240));
    // The same screen is no new picture, another one is.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let screen = e.screen("Pixel_7").unwrap();
    assert_eq!(screen.latest().unwrap().seq, first.seq);
    sdk.write("screen", screencap(240, 108, 200));
    until("the turned screen", || {
        screen.latest().is_some_and(|f| f.screen == (240, 108))
    })
    .await;
    // An emulator that is gone ends the live view, with a word.
    e.shutdown("Pixel_7", &act(e, "Pixel_7")).await.unwrap();
    assert!(
        e.watch("Pixel_7", false)
            .await
            .unwrap_err()
            .contains("shut down")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_emulator_is_found_again_after_a_restart() {
    let sdk = booted().await;
    let again = sdk.restarted();
    again.adopt().await;
    tokio::spawn(again.clone().watch_loop());
    until("the emulator of before", || {
        state(&again, "Pixel_7") == "Booted"
    })
    .await;
    assert_eq!(sdk.read("emulator-calls").lines().count(), 1);

    // Another device answers at that port: it is not taken for ours.
    sdk.write("avd-name", "Something_else\r\n");
    let stranger = sdk.restarted();
    stranger.adopt().await;
    assert_eq!(state(&stranger, "Pixel_7"), "Shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_emulator_that_ends_by_itself_is_noticed() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    let pid: i32 = sdk.read("pid").trim().parse().unwrap();
    // SAFETY: plain kill(2) on the stand-in emulator.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    until("its end", || state(e, "Pixel_7") == "Shutdown").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_emulator_our_adb_server_forgot_is_made_known_again() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    sdk.write("screen", screencap(10, 20, 0));
    let forget = || std::fs::remove_file(sdk.dir.path().join("server-knows")).unwrap();
    // `killall adb`, say.
    forget();
    let act = act(e, "Pixel_7");
    e.screenshot("Pixel_7", false, &act).await.unwrap();
    forget();
    let shell = e.shell("Pixel_7").await.unwrap();
    shell
        .call(input::chord(&["enter".into()]).unwrap())
        .await
        .unwrap();
    assert_eq!(sdk.typed(), ["input keyevent 66"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_program_on_the_device_complains_of_is_told() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    sdk.write(
        "shell-fails",
        "Starting: Intent { act=android.intent.action.VIEW dat=x: }\nError: Activity not started, unable to resolve Intent\n",
    );
    let error = e.run("Pixel_7", "am start x", &act(e, "Pixel_7")).await;
    assert!(error.unwrap_err().contains("unable to resolve"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_android_that_takes_no_touches_is_refused() {
    let sdk = Sdk::new();
    let e = &sdk.emulators;
    let image = "system-images/android-28/default/x86_64/";
    std::fs::create_dir_all(sdk.dir.path().join("sdk").join(image)).unwrap();
    sdk.write(
        "avd/Tablet.avd/config.ini",
        format!("image.sysdir.1={image}\n"),
    );
    let error = e
        .boot("Tablet", true, false, &act(e, "Tablet"))
        .await
        .unwrap_err();
    assert!(error.contains("older than 10"), "{error}");
    assert_eq!(sdk.read("emulator-calls"), "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_an_agent_started_and_nobody_uses_is_shut_down() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    e.give_up_unused(Duration::from_secs(3_600));
    assert_eq!(state(e, "Pixel_7"), "Booted");
    // A restart of the worker doesn't make it a person's.
    let again = sdk.restarted();
    again.adopt().await;
    tokio::spawn(again.clone().watch_loop());
    until("the emulator of before", || {
        state(&again, "Pixel_7") == "Booted"
    })
    .await;
    again.give_up_unused(Duration::ZERO);
    until("its end", || state(&again, "Pixel_7") == "Shutdown").await;
    let key = Emulators::key("Pixel_7");
    until("the note", || again.controls.given_up(&key).is_some()).await;
    let told = again.shell("Pixel_7").await.err().unwrap();
    assert!(told.contains("nobody used it"), "{told}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_a_person_started_is_never_shut_down_for_them() {
    let sdk = Sdk::new();
    sdk.android_comes_up();
    let e = &sdk.emulators;
    tokio::spawn(e.clone().watch_loop());
    let person = Caller {
        chat: None,
        holder: None,
    };
    let key = Emulators::key("Pixel_7");
    let act = e.controls.begin(&key, person, Doing::Using).unwrap();
    e.boot("Pixel_7", true, false, &act).await.unwrap();
    drop(act);
    assert!(e.controls.unused(Duration::ZERO).is_empty());
    assert_eq!(state(e, "Pixel_7"), "Booted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_chat_waits_and_learns_whose_device_it_is() {
    let sdk = booted().await;
    let e = &sdk.emulators;
    assert!(act(e, "Pixel_7").did());
    let error = act_of("2", e, "Pixel_7").err().unwrap();
    assert!(error.contains("the chat 'Chat 1'"), "{error}");
    assert!(act_of("2", e, "Tablet").is_ok());
    // Shut down, it is nobody's.
    e.shutdown("Pixel_7", &act(e, "Pixel_7")).await.unwrap();
    until("the act to end", || act_of("2", e, "Pixel_7").is_ok()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_without_room_is_refused_but_for_a_person_who_insists() {
    let sdk = Sdk::new();
    sdk.android_comes_up();
    let e = &sdk.emulators;
    tokio::spawn(e.clone().watch_loop());
    let config = WorkerConfig {
        // More than any machine has.
        min_free_disk_gb: 1_000_000,
        ..(*e.config.load_full()).clone()
    };
    e.config.store(Arc::new(config));
    for anyway in [false, true] {
        let agent = act(e, "Pixel_7");
        let error = e.boot("Pixel_7", true, anyway, &agent).await.unwrap_err();
        assert!(error.starts_with(room::NO_ROOM), "{error}");
    }
    assert_eq!(sdk.read("emulator-calls"), "");
    let person = Caller {
        chat: None,
        holder: None,
    };
    let key = Emulators::key("Pixel_7");
    let act = e.controls.begin(&key, person, Doing::Using).unwrap();
    e.boot("Pixel_7", true, true, &act).await.unwrap();
}

#[tokio::test]
async fn what_the_devices_take_is_told() {
    let sdk = Sdk::new();
    sdk.write("avd/Pixel_7.avd/userdata.img", vec![1; 200_000]);
    let storage = sdk.emulators.storage().await.unwrap();
    let phone = storage.devices.iter().find(|d| d.udid == "Pixel_7");
    assert!(phone.unwrap().bytes >= 200_000);
    assert!(!phone.unwrap().ours);
    assert!(storage.free_bytes.unwrap() > 0);
}
