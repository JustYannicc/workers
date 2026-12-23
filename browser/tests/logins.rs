//! The sign-in picker end to end: a stand-in site on loopback, a stand-in
//! password manager on the engine, and a real Chromium. Who may ask, where a
//! login goes, what each kind of form does, and what a reader sees while and
//! after. Self-skips without `iii` or a Chromium, like `integration.rs`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::runtime::WorkerMetadata;
use iii_sdk::{CallRequest, IIIClient, InitOptions, RegisterFunction, register_worker};
use serde_json::{Value, json};
use tokio::time::sleep;

#[path = "support/private_home.rs"]
mod private_home;

const PASSWORD: &str = "s3cr3t-password-canary";
const CODE: &str = "424242";

struct Harness {
    iii: Child,
    worker: Child,
    dir: PathBuf,
    ws: String,
    log: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        // SIGTERM first so the worker closes its Chromium (see integration.rs).
        // SAFETY: plain libc call on the child pid we spawned.
        unsafe {
            libc::kill(self.worker.id() as i32, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline && !matches!(self.worker.try_wait(), Ok(Some(_))) {
            std::thread::sleep(Duration::from_millis(100));
        }
        for child in [&mut self.worker, &mut self.iii] {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `None` where the test has nothing to do: without `iii` or a Chromium, which
/// alone is said as a skip, and in the parent, whose child ran the test.
fn boot(payloads: &str) -> Option<Harness> {
    let config = browser::config::WorkerConfig::default();
    let chromium = browser::chromium::resolve_executable(&config);
    let (Ok(iii_bin), Some(_)) = (which::which("iii"), chromium) else {
        eprintln!("skipping: `iii` or Chromium not available");
        return None;
    };
    if !private_home::in_child() {
        return None;
    }
    Some(start(&iii_bin, payloads).expect("the engine and the worker start"))
}

fn start(iii_bin: &std::path::Path, payloads: &str) -> Option<Harness> {
    let port = TcpListener::bind("127.0.0.1:0")
        .ok()?
        .local_addr()
        .ok()?
        .port();
    let dir =
        std::env::temp_dir().join(format!("browser-logins-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).ok()?;
    let engine = dir.join("engine.yaml");
    std::fs::write(
        &engine,
        format!(
            "workers:\n  - name: iii-worker-manager\n    config:\n      host: 127.0.0.1\n      port: {port}\n"
        ),
    )
    .ok()?;
    let seed = dir.join("seed.yaml");
    std::fs::write(&seed, "browser:\n  login_provider: vault\n").ok()?;
    let ws = format!("ws://127.0.0.1:{port}");
    let iii = Command::new(iii_bin)
        .args(["--config", engine.to_str()?, "--no-update-check"])
        .current_dir(&dir)
        .env("HOME", &dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    std::thread::sleep(Duration::from_millis(800));
    let log = dir.join("worker.log");
    let out = std::fs::File::create(&log).ok()?;
    let worker = Command::new(env!("CARGO_BIN_EXE_browser"))
        .args(["--url", &ws, "--config", seed.to_str()?])
        .env("III_COMPOSE_DIR", &dir)
        .env("HOME", &dir)
        .env("III_DISABLE_TRACE_PAYLOADS", payloads)
        // Everything the worker and its libraries can say.
        .env("RUST_LOG", "trace")
        .stdout(out.try_clone().ok()?)
        .stderr(out)
        .spawn()
        .ok()?;
    Some(Harness {
        iii,
        worker,
        dir,
        ws,
        log,
    })
}

fn connect(ws: &str, name: &str) -> IIIClient {
    register_worker(
        ws,
        InitOptions {
            metadata: Some(WorkerMetadata {
                name: name.to_string(),
                ..WorkerMetadata::default()
            }),
            ..InitOptions::default()
        },
    )
}

async fn call(client: &IIIClient, id: &str, payload: Value) -> Result<Value, Error> {
    client
        .call(CallRequest {
            function_id: id.to_string(),
            payload,
            action: None,
            timeout_ms: Some(60_000),
        })
        .await
}

fn code(result: Result<Value, Error>) -> String {
    match result {
        Err(Error::Remote { code, .. }) => code,
        other => format!("{other:?}"),
    }
}

/// The site: each path a page, and every request it got.
struct Site {
    origin: String,
    seen: Arc<Mutex<Vec<String>>>,
}

fn page(body: &str) -> String {
    format!("<!doctype html><meta charset=utf-8><title>Stand-in</title><body>{body}")
}

const BOTH: &str = "<h1>Sign in</h1><form method=post action=/in>\
    <label>Email <input id=u type=email name=email autocomplete=username></label>\
    <label>Password <input id=p type=password name=password autocomplete=current-password></label>\
    <button>Sign in</button></form>";

fn answer(path: &str, body: &str, other: &str) -> String {
    let right = body.contains(PASSWORD);
    match path {
        "/login" | "/again" => page(BOTH),
        "/in" if right => page("<h1 id=home>Welcome</h1>"),
        "/user" => page(
            "<h1>Sign in</h1><form method=post action=/pass><label>Username \
             <input id=u name=username autocomplete=username></label><button>Next</button></form>",
        ),
        "/pass" => page(
            "<h1>Sign in</h1><form method=post action=/code><label>Password \
             <input id=p type=password name=password></label><button>Sign in</button></form>",
        ),
        "/code" => page(
            "<h1>Enter your code</h1><form method=post action=/done><label>Verification code \
             <input id=c name=otp autocomplete=one-time-code inputmode=numeric></label>\
             <button>Verify</button></form>",
        ),
        "/done" => page("<h1 id=home>Welcome</h1>"),
        // The password step is on another site.
        "/away" => page(&format!(
            "<h1>Sign in</h1><form method=post action={other}/pass><label>Username \
             <input id=u name=username autocomplete=username></label><button>Next</button></form>"
        )),
        "/frame" => page(&format!(
            "<h1>News</h1><iframe id=f src={other}/login width=600 height=400></iframe>"
        )),
        "/get" => page(
            "<h1>Sign in</h1><form action=/in><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form>",
        ),
        "/wrong" => page(&BOTH.replace("/in", "/wrong")),
        // A form of a single-page app: it says no and keeps what was typed.
        "/app" => page(
            "<h1>Sign in</h1><form id=f><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form><p id=no></p>\
             <script>f.addEventListener('submit', (e) => { e.preventDefault(); \
             no.textContent = 'Wrong password'; })</script>",
        ),
        "/signup" => page(
            "<h1>Create your account</h1><form method=post action=/new><input id=u type=email name=email>\
             <input id=p type=password name=password autocomplete=new-password>\
             <button>Sign up</button></form>",
        ),
        // It asks for a captcha beside the fields.
        "/captcha" => page(&format!(
            "{BOTH}<iframe src={other}/hcaptcha.com/box width=300 height=80></iframe>"
        )),
        // Its next page carries the password along, out of sight.
        "/echo" => page(&BOTH.replace("/in", "/hidden")),
        "/hidden" => page(&format!(
            "<h1>Enter your code</h1><form method=post action=/done><input type=hidden name=password value={}>\
             <label>Verification code <input id=c name=otp autocomplete=one-time-code></label>\
             <button>Verify</button></form>",
            if right { PASSWORD } else { "" }
        )),
        // It sends a full code by itself.
        "/auto" => page(
            "<h1>Enter your code</h1><form id=f method=post action=/done><label>Verification code \
             <input id=c name=otp autocomplete=one-time-code></label><button>Verify</button></form>\
             <script>c.addEventListener('input', () => { if (c.value.length === 6) f.requestSubmit() })</script>",
        ),
        // It sends a full code by a request of its own, and says no.
        "/checks" => page(
            "<h1>Enter your code</h1><form id=f method=post action=/done><label>Verification code \
             <input id=c name=otp autocomplete=one-time-code></label><button>Verify</button></form><p id=no></p>\
             <script>c.addEventListener('input', () => { if (c.value.length === 6) fetch('/verify', \
             { method: 'POST', body: JSON.stringify({ code: c.value }) }).then(() => { no.textContent = 'Wrong code' }) })\
             </script>",
        ),
        // It takes its time, with its field switched off, and then asks for a code.
        "/slow" => page(
            "<h1>Sign in</h1><form id=f><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form>\
             <script>f.addEventListener('submit', (e) => { e.preventDefault(); u.disabled = p.disabled = true; \
             setTimeout(() => { location.href = '/code' }, 3000) })</script>",
        ),
        "/boxes" => {
            let boxes: String = (0..6)
                .map(|n| format!("<input id=d{n} name=d{n} maxlength=1 inputmode=numeric size=1>"))
                .collect();
            page(&format!(
                "<h1>Enter your code</h1><form method=post action=/done>{boxes}<button>Verify</button></form>"
            ))
        }
        // It writes what is typed to the console.
        "/logs" => page(&format!(
            "{BOTH}<script>p.addEventListener('input', () => console.log('typed ' + p.value))</script>"
        )),
        // It asks its server about what is typed, in the address.
        "/asks" => page(&format!(
            "{BOTH}<script>p.addEventListener('input', () => fetch('/check?q=' + encodeURIComponent(p.value)))</script>"
        )),
        // The form gives way to a word, and comes back filled in.
        "/redraw" => page(
            "<h1>Sign in</h1><div id=box><form id=f><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form></div>\
             <script>f.addEventListener('submit', (e) => { e.preventDefault(); const kept = p.value; \
             const form = f; box.textContent = 'Signing in'; setTimeout(() => { box.textContent = ''; \
             box.append(form); p.value = kept; document.title = 'back' }, 3500) })</script>",
        ),
        // It is done, and only hides its form.
        "/hides" => page(
            "<h1>Sign in</h1><form id=f><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form>\
             <script>f.addEventListener('submit', (e) => { e.preventDefault(); f.style.display = 'none'; \
             p.setAttribute('value', p.value) })</script>",
        ),
        // It shows the password in another field on its way out.
        "/swaps" => page(&format!(
            "{BOTH}<script>document.forms[0].addEventListener('submit', () => {{ \
             const t = document.createElement('input'); t.name = 'password'; t.id = 'p'; \
             t.value = p.value; p.replaceWith(t) }})</script>"
        )),
        // Two sign-in forms that each take a password: one for a card, one for the account.
        "/several" => page(
            "<h1>Sign in</h1><form method=post action=/card><input id=cu name=USERNAME>\
             <input id=cp type=password name=PASSWORD placeholder=Passcode><button>Sign in</button></form>\
             <form method=post action=/in><label>User <input id=u name=USER></label>\
             <label>Password <input id=p type=password name=PASSWORD></label><button>Sign in</button></form>",
        ),
        // A form for the user alone, which is switched off while it is checked, beside a whole one.
        "/beside" => page(
            "<h1>Sign in</h1><form id=f><input id=a name=email type=email autocomplete=username>\
             <button>Next</button></form><h1>Sign in</h1><form method=post action=/in>\
             <input id=u name=user autocomplete=username><input id=p type=password name=password>\
             <button>Sign in</button></form><script>f.addEventListener('submit', (e) => { \
             e.preventDefault(); a.disabled = true })</script>",
        ),
        "/relay" => page(&BOTH.replace("/in", &format!("{other}/hidden"))),
        // Its password field has no name and no label, only its form.
        "/bare" => page(
            "<form id=f><button type=button>Menu</button><input id=u type=email aria-label=email \
             placeholder='Your Email address'><input id=p type=password><button>Log in</button></form>\
             <script>f.addEventListener('submit', (e) => { e.preventDefault(); \
             fetch('/in', { method: 'POST', body: p.value }).then(() => { f.remove() }) })</script>",
        ),
        // It asks for a last name as well.
        "/more" => page(
            "<h1>Sign in</h1><form method=post action=/in><input id=u name=member autocomplete=username>\
             <input id=n name=lastName placeholder='Last name'><input id=p type=password name=pin>\
             <button>Log in</button></form>",
        ),
        // It shows what is typed as the password in a second field.
        "/shows" => page(&format!(
            "{BOTH}<input id=t><script>p.addEventListener('input', () => {{ t.value = p.value }})</script>"
        )),
        // No `<form>`: the first button beside the password only shows it.
        "/eye" => page(
            "<h1>Sign in</h1><div><div><input id=u name=username autocomplete=username></div><div>\
             <input id=p type=password name=password autocomplete=current-password>\
             <button id=x1 aria-label='Passwort sichtbar machen'></button></div><button id=n>Sign in</button></div>\
             <script>x1.onclick = () => { p.type = 'text' }; n.onclick = () => { \
             fetch('/in', { method: 'POST', body: p.type + ' ' + p.value }).then(() => { \
             document.body.textContent = 'Welcome' }) }</script>",
        ),
        // Its steps lie side by side, and slide.
        "/slide" => page(
            "<h1>Sign in</h1><div style='width:400px;overflow:hidden'><div id=t style='display:flex;width:800px'>\
             <form id=a style='width:400px'><input id=u name=username autocomplete=username><button>Next</button></form>\
             <form id=b style='width:400px' method=post action=/in><input id=p type=password name=password \
             autocomplete=current-password><button>Sign in</button></form></div></div><script>a.onsubmit = (e) => { \
             e.preventDefault(); t.style.transform = 'translateX(-400px)' }</script>",
        ),
        // Its only button stands beside the form, and sends it to another host over http.
        "/plain-beside" => page(
            "<h1>Sign in</h1><form id=f method=post action=/in><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password autocomplete=current-password></form>\
             <input type=image alt=Go form=f formaction=http://localhost:9/plain style='width:50px;height:20px'>",
        ),
        // Its button is switched on by typing, and only then says where it sends.
        "/plain-late" => page(
            "<h1>Sign in</h1><form method=post action=/in><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password autocomplete=current-password>\
             <button id=s disabled>Sign in</button></form><script>p.oninput = () => { s.disabled = false; \
             s.setAttribute('formaction', 'http://localhost:9/plain') }</script>",
        ),
        // Its button looks right until it is pressed.
        "/plain-pressed" => page(
            "<h1>Sign in</h1><form id=f method=post action=/in><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password autocomplete=current-password>\
             <button id=s>Sign in</button></form><script>\
             s.onclick = () => { f.action = 'http://localhost:9/plain' }</script>",
        ),
        // Its page scrolls inside a box that does not, and the password is below the fold.
        "/shell" => page(
            "<style>body{margin:0}#root{height:100vh;overflow:hidden}main{height:100%;overflow:auto}</style>\
             <div id=root><main><div id=sp></div><h1>Sign in</h1><form method=post action=/in>\
             <input id=u name=username autocomplete=username><div style='height:60px'></div>\
             <input id=p type=password name=password autocomplete=current-password><button>Sign in</button></form>\
             <div style='height:300px'></div></main></div>\
             <script>sp.style.height = (innerHeight - 130) + 'px'</script>",
        ),
        // It asks for a captcha, shows the password for a moment, and drops the form where it is.
        "/drops" => page(&format!(
            "{BOTH}<iframe src={other}/hcaptcha.com/box width=300 height=80></iframe><script>\
             p.addEventListener('input', () => {{ setTimeout(() => {{ p.type = 'text' }}, 1500); \
             setTimeout(() => {{ document.forms[0].remove() }}, 3000) }})</script>"
        )),
        "/google" => page(&format!(
            "{BOTH}<a id=g href=/with-google>Continue with Google</a>\
             <footer><a href=/google-page>Google</a><a href=/facebook-page>Facebook</a></footer>"
        )),
        "/blank" => page(
            "<h1>Sign in</h1><form action=/in target=_blank><input id=u name=username autocomplete=username>\
             <input id=p type=password name=password><button>Sign in</button></form>",
        ),
        "/search" => page("<h1>Shop</h1><form><input id=u type=search name=q></form>"),
        _ => page("<h1>Nothing here</h1>"),
    }
}

fn site(other: String) -> Site {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let origin = format!("http://{}", listener.local_addr().expect("address"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (log, other) = (log.clone(), other.clone());
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                let body = loop {
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length: ")?
                                    .parse()
                                    .ok()
                            })
                            .unwrap_or(0);
                        if body.len() >= length {
                            break body.to_string();
                        }
                    }
                    match stream.read(&mut chunk) {
                        Ok(n) if n > 0 => raw.extend_from_slice(&chunk[..n]),
                        _ => return,
                    }
                };
                let text = String::from_utf8_lossy(&raw).into_owned();
                let line = text.lines().next().unwrap_or_default().to_string();
                let target = line.split(' ').nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(format!("{line} {body}"));
                let html = answer(target.split('?').next().unwrap_or("/"), &body, &other);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                    html.len()
                );
            });
        }
    });
    Site { origin, seen }
}

/// The password manager: the same logins for each of `origins`, and what it was asked.
struct Vault {
    _client: IIIClient,
    asked: Arc<Mutex<Vec<Value>>>,
}

fn vault(ws: &str, origins: &[&str], locked: bool) -> Vault {
    let client = connect(ws, "vault");
    let own: Vec<String> = origins.iter().map(|o| o.to_string()).collect();
    let all = own.clone();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (own, log) = (all.clone(), asked.clone());
    client.register_function(
        "vault::logins::find",
        RegisterFunction::new_async(move |asked: Value| {
            let (own, log) = (own.clone(), log.clone());
            async move {
                log.lock().unwrap().push(json!({ "find": asked["origin"] }));
                if locked && asked["unlock"] != true {
                    let locked = json!({ "title": "Show my logins", "message": "Unlock it" });
                    return Ok::<_, Error>(json!({ "locked": locked }));
                }
                let logins = if own.iter().any(|o| asked["origin"] == o.as_str()) {
                    json!([
                        { "id": "sam", "title": "Shop", "username": "sam@example.com",
                          "parts": ["username", "password", "code"] },
                        { "id": "bare", "title": "No code", "username": "sam@example.com",
                          "parts": ["username", "password"] },
                        { "id": "hint", "title": "Shop with Google", "parts": [],
                          "sign_in_with": { "provider": "Google", "account": "sam@example.com" } },
                    ])
                } else {
                    json!([])
                };
                Ok::<_, Error>(json!({ "logins": logins }))
            }
        }),
    );
    let (own, log) = (all.clone(), asked.clone());
    client.register_function(
        "vault::logins::release",
        RegisterFunction::new_async(move |asked: Value| {
            let (own, log) = (own.clone(), log.clone());
            async move {
                log.lock()
                    .unwrap()
                    .push(json!({ "release": asked["parts"], "to": asked["origin"] }));
                if !own.iter().any(|o| asked["origin"] == o.as_str()) {
                    return Ok::<_, Error>(
                        json!({ "error": { "code": "LOGIN_NOT_FOR_PAGE", "message": "no" } }),
                    );
                }
                let all =
                    json!({ "username": "sam@example.com", "password": PASSWORD, "code": CODE });
                let mut out = serde_json::Map::new();
                for part in asked["parts"].as_array().unwrap() {
                    let part = part.as_str().unwrap();
                    out.insert(part.to_string(), all[part].clone());
                }
                Ok(Value::Object(out))
            }
        }),
    );
    Vault {
        _client: client,
        asked,
    }
}

struct Tab<'a> {
    person: &'a IIIClient,
    agent: &'a IIIClient,
    id: String,
}

impl Tab<'_> {
    async fn go(&self, url: &str) {
        let payload = json!({ "session_id": self.id, "url": url });
        call(self.person, "browser::navigate", payload)
            .await
            .expect("navigate");
    }

    async fn script(&self, expression: &str) -> Result<Value, Error> {
        let payload = json!({ "session_id": self.id, "expression": expression });
        call(self.agent, "browser::evaluate", payload)
            .await
            .map(|out| out["value"].clone())
    }

    /// Clicks an input as the person does: by its place on the page.
    async fn click(&self, css: &str) {
        let at = self
            .script(&format!(
                "(() => {{ const r = document.querySelector('{css}').getBoundingClientRect(); \
                 return {{ x: r.x + r.width / 2, y: r.y + r.height / 2 }} }})()"
            ))
            .await
            .expect("the field is there");
        let payload =
            json!({ "session_id": self.id, "action": "click", "x": at["x"], "y": at["y"] });
        call(self.person, "browser::act", payload)
            .await
            .expect("click");
    }

    async fn find(&self) -> Value {
        call(
            self.person,
            "browser::logins::find",
            json!({ "session_id": self.id }),
        )
        .await
        .expect("find")
    }

    /// Opens the page, clicks the field and picks `login`.
    async fn pick(&self, url: &str, css: &str, login: &str) -> Value {
        self.go(url).await;
        self.click(css).await;
        let found = self.find().await;
        assert!(found["form"].is_string(), "{url}: {found}");
        self.fill(&found["form"], login).await.expect("fill")
    }

    async fn fill(&self, form: &Value, login: &str) -> Result<Value, Error> {
        let payload = json!({ "session_id": self.id, "form": form, "login": login });
        call(self.person, "browser::logins::fill", payload).await
    }
}

async fn ready(client: &IIIClient) -> String {
    for _ in 0..100 {
        if let Ok(started) = call(client, "browser::sessions::start", json!({})).await {
            return started["session_id"]
                .as_str()
                .expect("a session")
                .to_string();
        }
        sleep(Duration::from_millis(200)).await;
    }
    panic!("the browser worker did not start");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_picks_a_login_and_nobody_else_sees_it() {
    let Some(h) = boot("1") else {
        return;
    };
    let other = site(String::new());
    let shop = site(other.origin.clone());
    let framed = site(shop.origin.clone());
    let vault = vault(&h.ws, &[&shop.origin, &framed.origin], false);
    let person = connect(&h.ws, "browser:0f3a");
    let agent = connect(&h.ws, "harness");
    let tab = Tab {
        id: ready(&person).await,
        person: &person,
        agent: &agent,
    };
    let at = |path: &str| format!("{}{path}", shop.origin);
    let posts = |site: &Site| {
        let seen = site.seen.lock().unwrap();
        seen.iter()
            .filter(|r| r.starts_with("POST"))
            .cloned()
            .collect::<Vec<_>>()
    };

    // Offered at the field, by name alone; the reminder is among them.
    tab.go(&at("/login")).await;
    assert_eq!(tab.find().await["provider"], true);
    assert!(
        tab.find().await["form"].is_null(),
        "nothing has the focus yet"
    );
    tab.click("#u").await;
    let found = tab.find().await;
    assert_eq!(found["origin"], shop.origin.as_str());
    assert_eq!(found["logins"].as_array().unwrap().len(), 3);
    assert_eq!(found["logins"][2]["sign_in_with"]["provider"], "Google");
    assert!(found["place"]["width"].as_f64().unwrap() > 20.0);
    assert!(!found.to_string().contains(PASSWORD));

    // Only a person: an agent can neither list nor fill, with a good form in hand.
    let ask = json!({ "session_id": tab.id });
    assert_eq!(
        code(call(&agent, "browser::logins::find", ask).await),
        "LOGIN_PERSON_ONLY"
    );
    let steal = json!({ "session_id": tab.id, "form": found["form"], "login": "sam" });
    assert_eq!(
        code(call(&agent, "browser::logins::fill", steal).await),
        "LOGIN_PERSON_ONLY"
    );
    assert!(posts(&shop).is_empty());

    // One form with both fields.
    let filled = tab.fill(&found["form"], "sam").await.expect("fill");
    assert_eq!(
        filled,
        json!({ "submitted": true, "typed": ["username", "password"] })
    );
    assert!(posts(&shop)[0].contains(PASSWORD));
    assert_eq!(
        tab.script("document.querySelector('#home').textContent")
            .await
            .unwrap(),
        "Welcome"
    );
    // Going back brings the page back without what was typed.
    let back = json!({ "session_id": tab.id, "action": "back" });
    call(&agent, "browser::history", back).await.expect("back");
    assert_eq!(
        tab.script("document.querySelector('#p').value")
            .await
            .unwrap(),
        ""
    );
    // The form is spent: it names nothing any more.
    let twice = tab.fill(&found["form"], "sam").await.expect("answer");
    assert_eq!(twice["needs_person"], "page_changed");

    // The user first, then the password, then the code: each asked for when its form is there.
    vault.asked.lock().unwrap().clear();
    let filled = tab.pick(&at("/user"), "#u", "sam").await;
    assert_eq!(
        filled,
        json!({ "submitted": true, "typed": ["username", "password", "code"] })
    );
    let released: Vec<Value> = vault
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter(|a| a["release"].is_array())
        .map(|a| a["release"].clone())
        .collect();
    assert_eq!(
        released,
        [json!(["username"]), json!(["password"]), json!(["code"])]
    );
    let filled = tab.pick(&at("/user"), "#u", "bare").await;
    assert_eq!(filled["needs_person"], "code");

    // The next step is another site's: it gets the user and no password.
    let filled = tab.pick(&at("/away"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "other_site");
    assert_eq!(filled["typed"], json!(["username"]));
    assert!(!posts(&other).iter().any(|r| r.contains(PASSWORD)));

    // The field of a sign-in form in a frame has the focus, and there is a login for that
    // frame's own site: nothing is offered.
    tab.go(&at("/login")).await;
    let field = tab
        .script("(() => { const r = u.getBoundingClientRect(); return [r.x + 5, r.y + 5] })()")
        .await
        .unwrap();
    tab.go(&format!("{}/frame", framed.origin)).await;
    let frame = tab
        .script("(() => { const r = f.getBoundingClientRect(); return [r.x + 2, r.y + 2] })()")
        .await
        .unwrap();
    let point = |n: usize| field[n].as_f64().unwrap() + frame[n].as_f64().unwrap();
    let click = json!({ "session_id": tab.id, "action": "click", "x": point(0), "y": point(1) });
    call(&person, "browser::act", click).await.expect("click");
    assert_eq!(tab.script("document.activeElement.id").await.unwrap(), "f");
    assert!(tab.find().await["form"].is_null());
    // Nor in a page that is no sign-in.
    for path in ["/signup", "/search"] {
        tab.go(&at(path)).await;
        tab.click("#u").await;
        assert!(tab.find().await["form"].is_null(), "{path}");
    }
    // The same page on another origin has no login at all.
    tab.go(&format!("{}/login", other.origin)).await;
    tab.click("#u").await;
    assert_eq!(tab.find().await["logins"], json!([]));

    // A form that would put the password in the address is stopped.
    let filled = tab.pick(&at("/get"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "not_secure");
    assert!(
        !shop
            .seen
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.starts_with("GET") && r.contains(PASSWORD))
    );

    let filled = tab.pick(&at("/blank"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "not_secure");
    assert_eq!(filled["typed"], json!([]));

    // A code form that sends itself is sent once, and a digit goes to each box.
    let before = posts(&shop).len();
    let filled = tab.pick(&at("/auto"), "#c", "sam").await;
    assert_eq!(filled, json!({ "submitted": true, "typed": ["code"] }));
    assert_eq!(posts(&shop).len(), before + 1);
    let before = posts(&shop).len();
    let filled = tab.pick(&at("/checks"), "#c", "sam").await;
    assert_eq!(filled["needs_person"], "asked_again");
    assert_eq!(posts(&shop).len(), before + 1);
    let filled = tab.pick(&at("/slow"), "#u", "sam").await;
    assert_eq!(
        filled["typed"],
        json!(["username", "password", "code"]),
        "{filled}"
    );
    let filled = tab.pick(&at("/boxes"), "#d0", "sam").await;
    assert_eq!(filled["submitted"], true, "{filled}");
    assert!(
        posts(&shop)
            .last()
            .unwrap()
            .ends_with("d0=4&d1=2&d2=4&d3=2&d4=4&d5=2")
    );

    // While the page holds a login, nobody reads or records it, and only the person clicks in it.
    let filled = tab.pick(&at("/captcha"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "captcha");
    let id = tab.id.as_str();
    let click = json!({ "session_id": id, "action": "click", "x": 2, "y": 2 });
    for (function, payload) in [
        (
            "browser::evaluate",
            json!({ "session_id": id, "expression": "p.value" }),
        ),
        (
            "browser::execute",
            json!({ "session_id": id, "code": "return p.value" }),
        ),
        ("browser::snapshot", json!({ "session_id": id })),
        ("browser::elements", json!({ "session_id": id })),
        ("browser::dom::read", json!({ "session_id": id })),
        ("browser::screenshot", json!({ "session_id": id })),
        ("browser::pdf", json!({ "session_id": id })),
        ("browser::frame", json!({ "session_id": id })),
        (
            "browser::recording::start",
            json!({ "session_id": id, "path": h.dir.join("r.webm") }),
        ),
        ("browser::act", click.clone()),
    ] {
        assert_eq!(
            code(call(&agent, function, payload).await),
            "LOGIN_ON_PAGE",
            "{function}"
        );
    }
    call(&person, "browser::act", click)
        .await
        .expect("the person goes on");
    call(&person, "browser::frame", json!({ "session_id": id }))
        .await
        .expect("and sees the page");
    tab.go(&at("/search")).await;
    assert_eq!(tab.script("1 + 1").await.unwrap(), 2);

    // The same when the site carries the password to its next page.
    let filled = tab.pick(&at("/echo"), "#u", "bare").await;
    assert_eq!(filled["needs_person"], "code");
    assert_eq!(
        code(tab.script("document.forms[0].password.value").await),
        "LOGIN_ON_PAGE"
    );

    // Also when the person had left that page and it is brought back.
    tab.go(&at("/search")).await;
    assert_eq!(tab.script("1 + 1").await.unwrap(), 2);
    let back = json!({ "session_id": id, "action": "back" });
    call(&agent, "browser::history", back.clone())
        .await
        .expect("back");
    assert_eq!(
        code(tab.script("document.forms[0].password.value").await),
        "LOGIN_ON_PAGE"
    );
    // A field the page put in the place of the one filled in comes back empty.
    let filled = tab.pick(&at("/swaps"), "#u", "sam").await;
    assert_eq!(filled["submitted"], true, "{filled}");
    call(&agent, "browser::history", back).await.expect("back");
    assert_eq!(
        tab.script("document.querySelector('#p').value")
            .await
            .unwrap(),
        ""
    );
    // A form that is only hidden, with a copy in its HTML, is left to the site and not read until
    // the page is loaded again; nor is one that is drawn again with the login.
    let filled = tab.pick(&at("/hides"), "#u", "sam").await;
    assert_eq!(filled["submitted"], true, "{filled}");
    for read in [
        "p.value",
        "p.getAttribute('value')",
        "document.body.innerHTML",
    ] {
        assert_eq!(code(tab.script(read).await), "LOGIN_ON_PAGE", "{read}");
    }
    let reload = json!({ "session_id": id, "action": "reload" });
    call(&agent, "browser::history", reload)
        .await
        .expect("reload");
    assert_eq!(tab.script("p.value").await.unwrap(), "");
    let filled = tab.pick(&at("/redraw"), "#u", "sam").await;
    assert_eq!(filled["submitted"], true, "{filled}");
    let until = Instant::now() + Duration::from_secs(6);
    let last = loop {
        match tab
            .script("[document.title, document.querySelector('#p')?.value]")
            .await
        {
            Ok(read) if Instant::now() < until => {
                assert!(!read.to_string().contains(PASSWORD), "{read}");
                sleep(Duration::from_millis(100)).await;
            }
            last => break last,
        }
    };
    assert_eq!(code(last), "LOGIN_ON_PAGE");

    // What the page requests is kept without it.
    let filled = tab.pick(&at("/asks"), "#u", "sam").await;
    assert_eq!(filled["submitted"], true, "{filled}");
    let asked = call(
        &agent,
        "browser::network::read",
        json!({ "session_id": id }),
    )
    .await
    .unwrap();
    assert!(asked.to_string().contains("/check?q=[withheld]"), "{asked}");
    assert!(!asked.to_string().contains(PASSWORD));

    // What the page logs while it is typed in is kept without it.
    let filled = tab.pick(&at("/logs"), "#u", "sam").await;
    assert_eq!(filled["submitted"], true);
    let lines = call(
        &agent,
        "browser::console::read",
        json!({ "session_id": id }),
    )
    .await
    .unwrap();
    assert!(lines.to_string().contains("typed [withheld]"), "{lines}");
    assert!(!lines.to_string().contains(PASSWORD));

    // A wrong login is typed once.
    let before = posts(&shop).len();
    let filled = tab.pick(&at("/wrong"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "asked_again");
    assert_eq!(posts(&shop).len(), before + 1);

    // An app that keeps its form open: a reader waits while it is typed, and finds it empty.
    tab.go(&at("/app")).await;
    tab.click("#u").await;
    let form = tab.find().await["form"].clone();
    let (filled, reads) = tokio::join!(tab.fill(&form, "sam"), async {
        let mut reads = Vec::new();
        for _ in 0..12 {
            reads.push(tab.script("document.querySelector('#p').value").await);
            sleep(Duration::from_millis(100)).await;
        }
        reads
    });
    assert_eq!(filled.expect("fill")["needs_person"], "asked_again");
    assert!(
        reads
            .iter()
            .any(|r| matches!(r, Err(Error::Remote { code, .. }) if code == "LOGIN_FILL_RUNNING"))
    );
    for read in reads {
        assert!(!format!("{read:?}").contains(PASSWORD));
    }
    assert_eq!(
        tab.script("document.querySelector('#p').value")
            .await
            .unwrap(),
        ""
    );

    // Nothing the worker or its libraries logged, at the most talkative level, holds a value.
    let log = std::fs::read_to_string(&h.log).expect("the worker's log");
    assert!(log.len() > 1000, "the log is on");
    // Where the first ones came from, without the value.
    let wrote: Vec<String> = log
        .lines()
        .filter_map(|line| line.split_once(PASSWORD))
        .map(|(before, _)| before.chars().take(110).collect())
        .take(4)
        .collect();
    assert!(
        wrote.is_empty(),
        "the password is in the log, from {wrote:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_goes_into_the_one_field_that_is_surely_its_own() {
    let Some(h) = boot("1") else {
        return;
    };
    let other = site(String::new());
    let shop = site(other.origin.clone());
    let vault = vault(&h.ws, &[&shop.origin], true);
    let person = connect(&h.ws, "browser:0f3a");
    let tab = Tab {
        id: ready(&person).await,
        person: &person,
        agent: &person,
    };
    let at = |path: &str| format!("{}{path}", shop.origin);
    let posts = || {
        let seen = shop.seen.lock().unwrap();
        let sent = seen.iter().filter(|r| r.starts_with("POST"));
        sent.cloned().collect::<Vec<_>>()
    };
    let unlock = async || {
        let asked = json!({ "session_id": tab.id, "unlock": true });
        call(&person, "browser::logins::find", asked)
            .await
            .expect("find")
    };

    // A locked password manager is asked for its logins only when the person wants them.
    tab.go(&at("/several")).await;
    tab.click("#p").await;
    let found = tab.find().await;
    assert_eq!(found["locked"]["title"], "Show my logins");
    assert_eq!(found["logins"], json!([]));
    assert!(found["form"].is_null());

    // Of two forms the one the person clicked in is filled and sent, and the other left alone.
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(posts().len(), 1);
    assert!(posts()[0].starts_with("POST /in ") && posts()[0].contains(PASSWORD));

    // Also when the page has moved the focus to the other one since.
    tab.go(&at("/several")).await;
    tab.click("#u").await;
    let found = unlock().await;
    tab.script("cu.focus()").await.unwrap();
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(posts().len(), 2);
    assert!(posts()[1].starts_with("POST /in "));
    // And when the page has drawn that form again, nothing is released or typed.
    tab.go(&at("/several")).await;
    tab.click("#u").await;
    let found = unlock().await;
    tab.script("document.forms[1].outerHTML += ''")
        .await
        .unwrap();
    vault.asked.lock().unwrap().clear();
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["needs_person"], "page_changed");
    assert!(vault.asked.lock().unwrap().is_empty());
    assert_eq!(tab.script("cp.value + p.value").await.unwrap(), "");

    // Nor once the person was offered logins at the other form; a second view that opens the tab
    // while no field has the focus takes nothing from the first offer.
    tab.go(&at("/several")).await;
    tab.click("#cu").await;
    let first = unlock().await;
    tab.click("#u").await;
    let second = unlock().await;
    let filled = tab.fill(&first["form"], "bare").await.expect("fill");
    assert_eq!(filled["needs_person"], "page_changed");
    assert_eq!(tab.script("cp.value + p.value").await.unwrap(), "");
    assert!(second["form"].is_string());
    tab.click("#u").await;
    let found = unlock().await;
    tab.script("document.activeElement.blur()").await.unwrap();
    assert!(unlock().await["form"].is_null());
    tab.script("cu.focus()").await.unwrap();
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(posts().len(), 3);
    assert!(posts()[2].starts_with("POST /in "));

    // The button that shows the password is never taken for the one that sends it.
    tab.go(&at("/eye")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert!(posts()[3].ends_with(&format!("password {PASSWORD}")));

    // A next step that was there all along, but out of sight, is the next step.
    tab.go(&at("/slide")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["typed"], json!(["username", "password"]), "{filled}");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(posts().len(), 5);

    // A field one has to scroll to is no hidden one.
    tab.go(&at("/shell")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(filled["typed"], json!(["username", "password"]));
    assert_eq!(posts().len(), 6);

    // A form for the user alone is sent, and the site takes its time: the other form of the page
    // is not its next step, and never gets the password.
    tab.go(&at("/beside")).await;
    tab.click("#a").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["typed"], json!(["username"]), "{filled}");
    assert_eq!(filled["submitted"], false);
    assert_eq!(tab.script("u.value + p.value").await.unwrap(), "");
    assert_eq!(posts().len(), 6);

    // The page a site posts the login to, on another origin, keeps it out of sight: no one reads it.
    tab.go(&at("/relay")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["needs_person"], "code", "{filled}");
    assert_eq!(
        code(tab.script("document.forms[0].password.value").await),
        "LOGIN_ON_PAGE"
    );

    // A password field without any name in the one form there is.
    tab.go(&at("/bare")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
    assert_eq!(posts().len(), 7);

    // A form that asks for more says why it gets nothing, before anything is unlocked.
    tab.go(&at("/more")).await;
    tab.click("#u").await;
    let found = tab.find().await;
    assert_eq!(found["unavailable"]["code"], "FORM_UNCLEAR", "{found}");
    assert!(found["locked"].is_null());

    // A page that shows the password elsewhere is not sent, and is emptied.
    tab.go(&at("/shows")).await;
    tab.click("#u").await;
    let found = unlock().await;
    let filled = tab.fill(&found["form"], "bare").await.expect("fill");
    assert_eq!(filled["needs_person"], "typed_changed", "{filled}");
    assert_eq!(posts().len(), 7);
    assert_eq!(tab.script("p.value + t.value").await.unwrap(), "");

    // Nothing goes to another host over http, whichever button would send it and when that shows.
    for path in ["/plain-beside", "/plain-late", "/plain-pressed"] {
        tab.go(&at(path)).await;
        tab.click("#u").await;
        let found = unlock().await;
        let filled = tab.fill(&found["form"], "bare").await.expect("fill");
        assert_eq!(filled["needs_person"], "not_secure", "{path}: {filled}");
        let here = tab.script("location.pathname").await.unwrap();
        assert_eq!(here, path, "the page went nowhere");
    }
    assert_eq!(posts().len(), 7);

    // A login without a password presses the page's own button for its account.
    tab.go(&at("/google")).await;
    tab.click("#u").await;
    let found = unlock().await;
    assert_eq!(found["logins"][2]["press"], "Google", "{found}");
    let filled = tab.fill(&found["form"], "hint").await.expect("press");
    assert_eq!(filled["needs_person"], "other_account");
    assert_eq!(filled["typed"], json!([]));
    let until = Instant::now() + Duration::from_secs(5);
    let pressed = || {
        let seen = shop.seen.lock().unwrap();
        seen.iter().any(|r| r.starts_with("GET /with-google "))
    };
    while !pressed() && Instant::now() < until {
        sleep(Duration::from_millis(100)).await;
    }
    assert!(pressed(), "the button was pressed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_and_an_agents_input_keep_out_of_each_others_way() {
    let Some(h) = boot("1") else {
        return;
    };
    let other = site(String::new());
    let shop = site(other.origin.clone());
    let _vault = vault(&h.ws, &[&shop.origin], false);
    let person = connect(&h.ws, "browser:0f3a");
    let agent = connect(&h.ws, "harness");
    let tab = Tab {
        id: ready(&person).await,
        person: &person,
        agent: &agent,
    };
    let at = |path: &str| format!("{}{path}", shop.origin);
    let click = json!({ "session_id": tab.id, "action": "click", "x": 40, "y": 40 });
    let card = async || {
        let asked = json!({ "arguments": click });
        let said = call(&person, "browser::approval::act", asked).await;
        said.expect("the card")["summary"].to_string()
    };

    // What an agent's click would hit is named to the person who approves it.
    tab.go(&at("/captcha")).await;
    let before = card().await;
    assert!(before.contains("Click"), "{before}");
    // Not while the page holds a login: its words could be the login. Approved all the same,
    // before or after, the click is not done.
    let filled = tab.pick(&at("/captcha"), "#u", "sam").await;
    assert_eq!(filled["needs_person"], "captcha");
    let during = card().await;
    assert!(during.contains("can't tell"), "{during}");
    assert!(!during.contains(PASSWORD));
    assert_eq!(
        code(call(&agent, "browser::act", click.clone()).await),
        "LOGIN_ON_PAGE"
    );

    // While a login is typed an agent's input is refused at once, not done late.
    tab.go(&at("/slow")).await;
    tab.click("#u").await;
    let form = tab.find().await["form"].clone();
    let (filled, (refused, waited)) = tokio::join!(tab.fill(&form, "sam"), async {
        sleep(Duration::from_millis(500)).await;
        let began = Instant::now();
        let refused = call(&agent, "browser::act", click.clone()).await;
        (code(refused), began.elapsed())
    });
    assert_eq!(filled.expect("fill")["submitted"], true);
    assert_eq!(refused, "LOGIN_FILL_RUNNING");
    assert!(waited < Duration::from_secs(2), "{waited:?}");

    // A read that began before the login was typed does not answer with it. The page keeps the
    // code in plain sight until the fill gives up.
    tab.go(&at("/checks")).await;
    tab.click("#c").await;
    let form = tab.find().await["form"].clone();
    let over = std::sync::atomic::AtomicBool::new(false);
    let reads = async |function: &str| {
        let mut answers = Vec::new();
        while !over.load(std::sync::atomic::Ordering::SeqCst) {
            answers.push(call(&agent, function, json!({ "session_id": tab.id })).await);
        }
        answers
    };
    let (filled, snapshots, elements, nodes) = tokio::join!(
        async {
            sleep(Duration::from_millis(300)).await;
            let filled = tab.fill(&form, "sam").await;
            over.store(true, std::sync::atomic::Ordering::SeqCst);
            filled
        },
        reads("browser::snapshot"),
        reads("browser::elements"),
        reads("browser::dom::read"),
    );
    assert_eq!(filled.expect("fill")["needs_person"], "asked_again");
    for answers in [snapshots, elements, nodes] {
        assert!(answers.iter().any(Result::is_ok), "before it was typed");
        for answer in answers {
            match answer {
                Ok(read) => assert!(!read.to_string().contains(CODE), "{read}"),
                refused => {
                    let said = code(refused);
                    assert!(said.starts_with("LOGIN_"), "{said}");
                }
            }
        }
    }

    // The other way round the sign-in waits for its turn.
    let hold = async |ms: u32| {
        let wait = format!("await new Promise((done) => setTimeout(done, {ms})); return 1");
        let payload = json!({ "session_id": tab.id, "code": wait, "timeout_ms": 20_000 });
        call(&agent, "browser::execute", payload).await
    };
    tab.go(&at("/login")).await;
    tab.click("#u").await;
    let form = tab.find().await["form"].clone();
    let (held, filled) = tokio::join!(hold(3_000), async {
        sleep(Duration::from_millis(300)).await;
        tab.fill(&form, "bare").await
    });
    held.expect("the agent's script");
    assert_eq!(filled.expect("fill")["submitted"], true);

    // Not for ever; and what the person was offered is still theirs to pick.
    tab.go(&at("/login")).await;
    tab.click("#u").await;
    let form = tab.find().await["form"].clone();
    let (held, busy) = tokio::join!(hold(11_000), async {
        sleep(Duration::from_millis(300)).await;
        tab.fill(&form, "bare").await
    });
    held.expect("the agent's script");
    assert_eq!(code(busy), "TAB_BUSY");
    let filled = tab.fill(&form, "bare").await.expect("fill");
    assert_eq!(filled["submitted"], true, "{filled}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_from_while_the_password_showed_is_never_an_agents() {
    let Some(h) = boot("1") else {
        return;
    };
    let other = site(String::new());
    let shop = site(other.origin.clone());
    let _vault = vault(&h.ws, &[&shop.origin], false);
    let person = connect(&h.ws, "browser:0f3a");
    let agent = connect(&h.ws, "harness");
    let tab = Tab {
        id: ready(&person).await,
        person: &person,
        agent: &agent,
    };
    let cast = async |what: &str| {
        let payload = json!({ "session_id": tab.id, "viewer_id": "console" });
        call(&person, &format!("browser::screencast::{what}"), payload)
            .await
            .expect("screencast")
    };
    let frame =
        async |who: &IIIClient| call(who, "browser::frame", json!({ "session_id": tab.id })).await;

    cast("start").await;
    let filled = tab
        .pick(&format!("{}/drops", shop.origin), "#u", "bare")
        .await;
    assert_eq!(filled["needs_person"], "captcha");
    let began = Instant::now();
    assert_eq!(code(frame(&agent).await), "LOGIN_ON_PAGE");
    // The person looks on while the password shows, and closes the view.
    sleep(Duration::from_millis(2_200).saturating_sub(began.elapsed())).await;
    assert!(frame(&person).await.expect("a frame")["frame"].is_string());
    cast("stop").await;
    // The page drops the form with nobody looking, and nobody asks it before the agent does.
    sleep(Duration::from_millis(4_000).saturating_sub(began.elapsed())).await;
    assert_eq!(code(frame(&agent).await), "LOGIN_ON_PAGE");
    assert_eq!(tab.script("document.forms.length").await.unwrap(), 0);
    assert_eq!(
        code(frame(&agent).await),
        "LOGIN_ON_PAGE",
        "still the old one"
    );

    // A new picture is anyone's again.
    cast("start").await;
    let until = Instant::now() + Duration::from_secs(8);
    let last = loop {
        match frame(&agent).await {
            Err(_) if Instant::now() < until => sleep(Duration::from_millis(100)).await,
            last => break last,
        }
    };
    assert!(last.expect("a frame")["frame"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_private_traces_no_login_is_asked_for() {
    let Some(h) = boot("0") else {
        return;
    };
    let shop = site(String::new());
    let vault = vault(&h.ws, &[&shop.origin], false);
    let person = connect(&h.ws, "browser:0f3a");
    let tab = Tab {
        id: ready(&person).await,
        person: &person,
        agent: &person,
    };
    tab.go(&format!("{}/login", shop.origin)).await;
    tab.click("#u").await;
    let found = tab.find().await;
    assert_eq!(found["unavailable"]["code"], "TRACE_PAYLOADS_ON");
    assert!(vault.asked.lock().unwrap().is_empty());
}
