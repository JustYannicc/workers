use serde_json::json;
use web::config::WebConfig;
use web::fetch::execute_fetch;
use web::schemas::{request_schema, response_schema};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};

#[tokio::test]
async fn public_only_overrides_loopback_before_connecting() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let cfg = WebConfig::default();
    let input = json!({"url":server.uri(), "public_only":true, "follow_redirects":false});
    let out = execute_fetch(serde_json::from_value(input).unwrap(), &cfg).await;
    assert_eq!(
        out,
        json!({
            "ok":false, "error":"not_public", "hop":0,
            "message":"Public destination required at hop 0"
        })
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    for input in [
        json!({"url":server.uri()}),
        json!({"url":server.uri(), "public_only":false}),
    ] {
        let out = execute_fetch(serde_json::from_value(input).unwrap(), &cfg).await;
        assert_eq!(out["status"], 200);
        assert!(out.get("public_only").is_none());
    }
}

#[test]
fn capability_is_an_optional_boolean_and_the_reply_declares_the_ack_and_hop() {
    let request = request_schema();
    assert_eq!(request["properties"]["public_only"]["type"], "boolean");
    assert!(
        !request["required"]
            .as_array()
            .unwrap()
            .contains(&json!("public_only"))
    );
    let response = response_schema();
    for key in ["public_only", "hop"] {
        assert!(response["properties"].get(key).is_some());
    }
}

#[tokio::test]
async fn refuses_non_public_destinations_for_either_config_and_rejects_invalid_flags() {
    for allow_loopback in [false, true] {
        let config = WebConfig {
            allow_loopback,
            ..WebConfig::default()
        };
        for url in ["http://localhost/", "http://[::1]/", "https://192.0.2.1/"] {
            let input = json!({"url": url, "public_only":true});
            let out = execute_fetch(serde_json::from_value(input).unwrap(), &config).await;
            assert_eq!(out["error"], "not_public");
            assert_eq!(out["hop"], 0);
            assert!(out.get("public_only").is_none());
        }
    }
    for flag in [json!("true"), json!(1), json!(null)] {
        let input = json!({"url":"https://example.org/", "public_only":flag});
        assert!(serde_json::from_value::<web::schemas::FetchPayload>(input).is_err());
    }
}
