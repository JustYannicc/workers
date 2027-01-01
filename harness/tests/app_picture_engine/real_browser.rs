//! The browser worker (III_BROWSER_BIN) with a sandboxed Chromium. The app
//! colours a bed only once it has heard both halves of its call.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use serde_json::json;

use super::Stack;

struct Browser {
    worker: Child,
    home: tempfile::TempDir,
    stack: Stack,
}

impl Drop for Browser {
    fn drop(&mut self) {
        // Give the worker time to close its Chromium, including on a failed assertion.
        if let Ok(None) = self.worker.try_wait() {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.worker.id().to_string())
                .status();
            let deadline = Instant::now() + Duration::from_secs(10);
            while matches!(self.worker.try_wait(), Ok(None)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.worker.kill();
        let _ = self.worker.wait();
    }
}

impl Browser {
    async fn start() -> Option<Self> {
        let Some(binary) = std::env::var_os("III_BROWSER_BIN") else {
            assert!(
                std::env::var("CI").as_deref() != Ok("true"),
                "CI=true and no III_BROWSER_BIN"
            );
            eprintln!("skipped: no III_BROWSER_BIN");
            return None;
        };
        let stack = Stack::start().await?;
        let home = tempfile::tempdir().unwrap();
        let worker = Command::new(std::fs::canonicalize(binary).expect("III_BROWSER_BIN"))
            .current_dir(home.path())
            .env_clear()
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("III_URL", &stack._engine.url)
            .env("III_ENGINE_WS_URL", &stack._engine.url)
            .env("III_TELEMETRY_ENABLED", "false")
            .spawn()
            .expect("start browser");
        let mut browser = Self {
            worker,
            home,
            stack,
        };
        browser.stack.wait_for(&["browser::render-html"]).await;
        Some(browser)
    }

    /// The worker keeps the Chromium that drew a page warm for the next one.
    fn has_profile(&self) -> bool {
        self.home.path().read_dir().unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("browser-render-")
        })
    }

    async fn check_picture(&self, colour: [u8; 3]) {
        let answer = self.stack.picture().await;
        let picture = &answer["picture"];
        assert_eq!(picture["attachment_id"], "p1", "{answer}");
        assert!(self.has_profile());
        assert_eq!(picture["unasked"], false);
        assert_eq!(picture["width"], 760);
        assert_eq!(picture["height"], 200);
        let saved = {
            let attachments = self.stack.attachments.lock().unwrap();
            assert_eq!(attachments.len(), 1);
            attachments[0].clone()
        };
        assert_eq!(saved["mime"], "image/webp");
        assert_eq!(saved["session_id"], "s");

        // Decode the saved bytes in a fresh page. A point well inside the bed
        // and one outside it distinguish the app from a blank or solid page.
        let inspect = r#"async (data) => {
          const raw = atob(data)
          const bytes = Uint8Array.from(raw, c => c.charCodeAt(0))
          const image = await createImageBitmap(new Blob([bytes], { type: 'image/webp' }))
          const canvas = document.createElement('canvas')
          canvas.width = image.width
          canvas.height = image.height
          const ctx = canvas.getContext('2d')
          ctx.drawImage(image, 0, 0)
          const rgb = x => [...ctx.getImageData(x, 160, 1, 1).data].slice(0, 3)
          return [raw.slice(8, 12), image.width, image.height, rgb(240), rgb(800)]
        }"#;
        let measure = format!("({inspect})({})", saved["data"]);
        let request = json!({ "html": "<!doctype html><body>", "width": 200, "height": 200,
            "sandboxed": true, "measure": measure });
        let read = self.stack.call("browser::render-html", request).await;
        let measured = &read["measured"];
        assert_eq!(measured[0], "WEBP");
        assert_eq!(measured[1], 1520);
        assert_eq!(measured[2], 400);
        // WebP is lossy.
        for (sample, expected) in [(&measured[3], colour), (&measured[4], [255; 3])] {
            for (index, channel) in expected.into_iter().enumerate() {
                let actual = sample[index].as_u64().unwrap();
                assert!(actual.abs_diff(u64::from(channel)) <= 8, "{measured}");
            }
        }
    }
}

// Prevents: keeping a picture of the page before it heard the call.
#[tokio::test]
async fn the_saved_picture_shows_what_the_app_painted() {
    let Some(browser) = Browser::start().await else {
        return;
    };
    browser.check_picture([24, 180, 120]).await;
}

// Prevents: drawing another server's page on the strength of the first one's name.
#[tokio::test]
async fn the_new_garden_is_drawn_only_after_a_yes() {
    let Some(mut browser) = Browser::start().await else {
        return;
    };
    let old = browser.stack.identity().await;
    browser.stack.choose("show", &old).await;
    browser.stack.configure("South").await;
    let new = browser.stack.identity().await;
    assert_ne!(old, new);
    let answer = browser.stack.picture().await;
    assert_eq!(answer["reason"], "server_changed", "{answer}");
    assert_eq!(answer["changed"], json!({ "identity": new, "read": true }));
    assert!(answer["picture"].is_null());
    assert!(browser.stack.attachments.lock().unwrap().is_empty());
    assert!(!browser.has_profile());
    browser.stack.choose("show", &new).await;
    browser.check_picture([216, 72, 152]).await;
}
