use super::*;
use std::cell::Cell;

fn request() -> FetchPayload {
    serde_json::from_value(json!({"url":"https://1.1.1.1/icon", "public_only":true})).unwrap()
}

fn response(status: u16, headers: &[(&str, &str)]) -> Outcome {
    Outcome::Response(RawResponse {
        status,
        status_text: "OK".into(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        bytes: b"icon".to_vec(),
        truncated: false,
    })
}

#[tokio::test]
async fn checks_every_redirect_before_sending_and_redacts_the_denied_hop() {
    let sent = Cell::new(0);
    let out = fetch_with(request(), &WebConfig::default(), async |hop, _| {
        assert!(hop.public_only);
        let location = match sent.get() {
            0 => {
                assert_eq!(hop.address, "1.1.1.1:443".parse().unwrap());
                "https://8.8.8.8/next"
            }
            1 => {
                assert_eq!(hop.address, "8.8.8.8:443".parse().unwrap());
                "http://127.0.0.1/private"
            }
            _ => panic!("sent a request to a non-public address"),
        };
        sent.set(sent.get() + 1);
        response(302, &[("location", location)])
    })
    .await;
    assert_eq!(sent.get(), 2);
    assert_eq!(
        out,
        json!({"ok":false,"error":"not_public","hop":2,"message":"Public destination required at hop 2"})
    );
}

#[tokio::test]
async fn acknowledges_only_completed_requests_including_manual_redirects() {
    let cfg = WebConfig::default();
    let mut input = request();
    input.follow_redirects = Some(false);
    let out = fetch_with(input, &cfg, async |_, _| {
        response(302, &[("location", "http://localhost/")])
    })
    .await;
    assert_eq!(out["status"], 302);
    assert_eq!(out["public_only"], true);

    let out = fetch_with(request(), &cfg, async |_, _| Outcome::Timeout).await;
    assert_eq!(out["error"], "timeout");
    assert!(out.get("public_only").is_none());

    let out = fetch_with(request(), &cfg, async |_, _| response(200, &[])).await;
    assert_eq!(out["ok"], true);
    assert_eq!(out["public_only"], true);
    assert_eq!(out["body"], "icon");
}

#[tokio::test]
async fn retries_use_the_same_pinned_destination_and_acknowledge_image_responses() {
    let mut input = request();
    input.format = Some(PageFormat::Text);
    let sent = Cell::new(0);
    let out = fetch_with(input, &WebConfig::default(), async |hop, _| {
        assert!(hop.public_only);
        assert_eq!(hop.address, "1.1.1.1:443".parse().unwrap());
        sent.set(sent.get() + 1);
        match sent.get() {
            1 => response(403, &[("cf-mitigated", "challenge")]),
            2 => response(200, &[("content-type", "image/png")]),
            _ => panic!("unexpected extra send"),
        }
    })
    .await;
    assert_eq!(sent.get(), 2);
    assert_eq!(out["details"]["ok"], true);
    assert_eq!(out["public_only"], true);
}

#[tokio::test]
async fn pinned_resolver_returns_only_the_checked_socket() {
    use reqwest::dns::Resolve;
    let address = "1.1.1.1:443".parse().unwrap();
    let answers = Pinned(address)
        .resolve("example.invalid".parse().unwrap())
        .await
        .unwrap();
    assert_eq!(answers.collect::<Vec<_>>(), vec![address]);
}

const PROXY_PROBE: &str = "WEB_TEST_PROXY_PROBE";

/// Runs itself again with a dead proxy in the environment, since a process
/// reads its proxy settings once. There, only a request that ignores both the
/// proxy and DNS can reach the local server.
#[tokio::test]
async fn a_public_only_hop_goes_straight_to_the_checked_address() {
    if std::env::var_os(PROXY_PROBE).is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "fetch::public_only_tests::a_public_only_hop_goes_straight_to_the_checked_address",
            ])
            .env(PROXY_PROBE, "1");
        for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            child.env(name, "http://127.0.0.1:1");
        }
        for name in ["NO_PROXY", "no_proxy", "REQUEST_METHOD"] {
            child.env_remove(name);
        }
        let run = child.output().unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return;
    }
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(wiremock::ResponseTemplate::new(204))
        .mount(&server)
        .await;
    let address = *server.address();
    let target = parse_target(&format!("http://site.invalid:{}/", address.port())).unwrap();
    let mut hop = Hop {
        target: &target,
        address,
        public_only: true,
        method: "GET",
        body: None,
        timeout: Duration::from_secs(5),
        cap: ReadCap {
            max: 1024,
            html: 1024,
            image: 1024,
        },
    };
    let direct = perform_request(&hop, &BTreeMap::new()).await;
    assert!(matches!(direct, Outcome::Response(r) if r.status == 204));

    // The same hop without the flag takes the proxy, so the proxy was in force.
    hop.public_only = false;
    let proxied = perform_request(&hop, &BTreeMap::new()).await;
    assert!(matches!(proxied, Outcome::Transport(_)));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}
