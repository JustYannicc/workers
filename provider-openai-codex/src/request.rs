//! OpenAI Responses request assembly: body (input items, tools, reasoning) +
//! headers (Bearer + ChatGPT account id + Codex originator).
use crate::config::{CodexBackendConfig, CodexConfig};
use crate::wire::messages::to_wire_messages;
use crate::wire::tools::functions_to_wire;
use llm_router::provider_scaffold::cache::derive_affinity_id;
use llm_router::types::messages::AgentMessage;
use llm_router::types::model::{AgentFunction, Model};
use llm_router::types::router::PromptCacheIntent;
use serde_json::{Value, json};

/// Shared Codex compatibility identity for model discovery and Responses requests.
///
/// Sent as the backend `version` header and discovery `client_version` query
/// parameter, and displayed in the configuration UI. It does not establish
/// account entitlement, but the backend gates models on it. Measured
/// 2026-12-11: 0.177.0 neither listed `gpt-6.3-astra` nor accepted a request
/// for it (400 `model_not_found`), and 0.177.1 did both. A model the Codex app
/// lists and this provider does not means this pin is stale: raise it to the
/// current Codex CLI release.
pub(crate) const CODEX_COMPAT_VERSION: &str = "0.177.3";

const SUMMARY_UNSUPPORTED_MODEL: &str = "gpt-5.3-codex-spark";

pub struct BodyArgs {
    pub model: String, // upstream model id
    pub max_tokens: u64,
    pub system_prompt: String,
    pub messages: Vec<AgentMessage>,
    pub tools: Vec<AgentFunction>,
    /// Resolved catalog capability, including the model-name fallback.
    pub supports_thinking: bool,
    /// Pre-resolved reasoning effort; None omits the param.
    pub reasoning_effort: Option<String>,
    /// Cache-routing key for the Responses backend; None omits the field.
    pub prompt_cache_key: Option<String>,
    /// `service_tier` (`"priority"` = fast mode); None omits the field and the
    /// account's default tier applies, as before.
    pub service_tier: Option<String>,
}

/// Persistent is a task instruction, never an effort on the wire. A caller
/// outside the harness can send just the transcript. An explicit null means
/// the opening message was missing its time, even if later notices have one.
pub(crate) fn build_for_turn(
    args: &BodyArgs,
    options: Option<&Value>,
    row: Option<&Model>,
    now: i64,
) -> Value {
    let mut body = build_body(args);
    if args.reasoning_effort.as_deref() != Some("persistent") {
        return body;
    }
    let start = match options.and_then(|o| o.get("turn_started_at_ms")) {
        Some(t) => t.as_i64(),
        None => args.messages.iter().rev().find_map(|m| match m {
            AgentMessage::User(user) => Some(user.timestamp),
            _ => None,
        }),
    };
    let deadline = start
        .filter(|t| *t > 0)
        .and_then(|t| t.checked_add(86_400_000))
        .filter(|t| *t > now)
        .and_then(chrono::DateTime::from_timestamp_millis);
    if let Some(deadline) = deadline {
        let text = format!(
            "Use your time well. Keep improving and checking the work while it helps. Stop when further work would add nothing. The task deadline is {deadline}. If a time tool is available, use it to check the current time."
        );
        let input = body["input"].as_array_mut().expect("Responses input");
        // Last, so that the prompt cache holds: a deadline at the front would be
        // another text with each message of the person's, and all behind it new.
        input.push(json!({"type":"message","role":"developer","content":[{"type":"input_text","text":text}]}));
        body["reasoning"] = json!({"effort":"disabled","context":"all_turns"});
    } else {
        let levels = row
            .and_then(|m| m.reasoning_efforts.as_deref())
            .unwrap_or_default();
        let available = levels
            .iter()
            .map(|e| e.effort.as_str())
            .filter(|e| !matches!(*e, "persistent" | "ultra"));
        let best = available.max_by_key(|e| {
            ["none", "minimal", "low", "medium", "high", "xhigh", "max"]
                .iter()
                .position(|known| known == e)
        });
        if let Some(best) = best {
            body["reasoning"]["effort"] = json!(best);
        }
    }
    body
}

/// Responses body: `input` items, `stream`, `store:false` (stateless — the
/// full transcript, encrypted reasoning items included, is sent each turn),
/// `include: ["reasoning.encrypted_content"]` (so the stream returns that
/// payload), optional tools and reasoning. No `max_output_tokens` and no
/// `temperature` (reasoning models reject non-default values).
pub fn build_body(args: &BodyArgs) -> Value {
    // NOTE: the Codex backend rejects `max_output_tokens` ("Unsupported
    // parameter") — verified live. The subscription backend caps output itself.
    let _ = args.max_tokens;
    let mut body = json!({
        "model": args.model,
        "input": to_wire_messages(&args.messages, &args.system_prompt, &args.model),
        "stream": true,
        "store": false,
        "include": ["reasoning.encrypted_content"],
    });
    let wire_tools = functions_to_wire(&args.tools);
    if !wire_tools.is_empty() {
        body["tools"] = Value::Array(wire_tools);
    }
    let mut reasoning = serde_json::Map::new();
    if args.supports_thinking && args.model != SUMMARY_UNSUPPORTED_MODEL {
        reasoning.insert("summary".into(), json!("auto"));
    }
    if let Some(effort) = &args.reasoning_effort
        && effort != "persistent"
    {
        reasoning.insert("effort".into(), json!(effort));
    }
    if !reasoning.is_empty() {
        body["reasoning"] = Value::Object(reasoning);
    }
    if let Some(key) = &args.prompt_cache_key {
        body["prompt_cache_key"] = json!(key);
    }
    if let Some(tier) = &args.service_tier {
        body["service_tier"] = json!(tier);
    }
    body
}

/// Resolve header affinity and body cache keys independently. The durable
/// session id wins the headers; direct router callers fall back to per-request
/// affinity. The JSON body key is a caller's `prompt_cache_key` override, else
/// the shared profile surface from `cache_intent`, else the affinity id —
/// never the other way round: a shared key must not become a session header.
pub fn resolve_cache_routing(
    provider_options: Option<&Value>,
    cache_intent: Option<&PromptCacheIntent>,
    session_id: Option<&str>,
    resolution_key: Option<&str>,
) -> (Vec<(&'static str, String)>, Option<String>) {
    let affinity_id = session_id
        .filter(|id| !id.trim().is_empty())
        .or_else(|| resolution_key.filter(|id| !id.trim().is_empty()))
        .and_then(derive_affinity_id);
    let prompt_cache_key = provider_options
        .and_then(|options| options.get("prompt_cache_key"))
        .and_then(Value::as_str)
        .filter(|key| !key.trim().is_empty())
        .map(str::to_string)
        .or_else(|| cache_intent.and_then(|intent| derive_affinity_id(&intent.surface_digest)))
        .or_else(|| affinity_id.clone());
    let headers = affinity_id
        .as_deref()
        .map(session_affinity_headers)
        .unwrap_or_default();
    (headers, prompt_cache_key)
}

/// Conversation-affinity headers, mirroring upstream Codex CLI's
/// `ResponsesClient::stream_request` (`session-id`, `thread-id`, and
/// `x-client-request-id`, all carrying the conversation UUID; our
/// single-threaded conversations use one value for all three). The ChatGPT
/// codex backend's cache affinity follows these headers;
/// the body `prompt_cache_key` alone showed luck-rate hits in live sessions.
/// Callers pass only derived UUIDs, never arbitrary body cache-key overrides.
pub fn session_affinity_headers(key: &str) -> Vec<(&'static str, String)> {
    vec![
        ("session-id", key.to_string()),
        ("thread-id", key.to_string()),
        ("x-client-request-id", key.to_string()),
    ]
}

/// Headers shared by every authenticated ChatGPT/Codex backend request.
pub fn build_backend_headers(cfg: &CodexBackendConfig) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {}", cfg.access_token)),
        ("chatgpt-account-id", cfg.account_id.clone()),
        ("version", CODEX_COMPAT_VERSION.to_string()),
        ("originator", "codex_cli_rs".to_string()),
    ]
}

/// Headers for streaming Responses calls. `openai-beta` and SSE negotiation
/// are endpoint-specific; auth, account, version, and originator are shared
/// with model discovery.
pub fn build_headers(cfg: &CodexConfig) -> Vec<(&'static str, String)> {
    let backend = CodexBackendConfig {
        access_token: cfg.access_token.clone(),
        account_id: cfg.account_id.clone(),
        api_url: cfg.api_url.clone(),
    };
    let mut headers = build_backend_headers(&backend);
    headers.extend([
        ("openai-beta", "responses=experimental".to_string()),
        ("accept", "text/event-stream".to_string()),
        ("content-type", "application/json".to_string()),
    ]);
    headers
}

#[cfg(test)]
mod tests {
    use super::*;
    use llm_router::types::content::ContentBlock;
    use llm_router::types::events::StopReason;
    use llm_router::types::messages::{
        AssistantMessage, AssistantRoleTag, UserMessage, UserRoleTag,
    };

    fn args() -> BodyArgs {
        BodyArgs {
            model: "gpt-5.5".into(),
            max_tokens: 4096,
            system_prompt: "be brief".into(),
            messages: vec![AgentMessage::User(UserMessage {
                role: UserRoleTag::User,
                content: vec![ContentBlock::Text { text: "hi".into() }],
                timestamp: 1,
            })],
            tools: vec![],
            supports_thinking: true,
            reasoning_effort: None,
            prompt_cache_key: None,
            service_tier: None,
        }
    }

    #[test]
    fn persistent_has_one_deadline_per_opening_message() {
        let mut a = args();
        a.reasoning_effort = Some("persistent".into());
        let start = 1_767_225_600_000_i64;
        let user = |timestamp| {
            AgentMessage::User(UserMessage {
                role: UserRoleTag::User,
                content: vec![ContentBlock::Text { text: "go".into() }],
                timestamp,
            })
        };
        a.messages = vec![user(start)];
        let told = |body: &Value| body["input"].as_array().unwrap().last().unwrap().clone();
        let first = build_for_turn(&a, None, None, start);
        assert_eq!(
            first,
            json!({
                "model":"gpt-5.5","stream":true,"store":false,"include":["reasoning.encrypted_content"],
                "reasoning":{"effort":"disabled","context":"all_turns"},
                "input":[
                    {"role":"system","content":[{"type":"input_text","text":"be brief"}]},
                    {"role":"user","content":[{"type":"input_text","text":"go"}]},
                    {"type":"message","role":"developer","content":[{"type":"input_text","text":"Use your time well. Keep improving and checking the work while it helps. Stop when further work would add nothing. The task deadline is 2026-01-02 00:00:00 UTC. If a time tool is available, use it to check the current time."}]}
                ]
            })
        );
        a.messages.push(user(start + 1000));
        let anchor = json!({"turn_started_at_ms":start});
        let next = build_for_turn(&a, Some(&anchor), None, start + 5000);
        assert_eq!(told(&next), told(&first));
        let fresh = build_for_turn(&a, None, None, start + 5000);
        assert!(
            told(&fresh)["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("00:00:01 UTC")
        );
        for (levels, want) in [
            (vec!["max", "high", "persistent"], "max"),
            (vec!["low", "high", "persistent"], "high"),
        ] {
            let efforts = levels
                .iter()
                .map(|effort| json!({"effort":effort}))
                .collect::<Vec<_>>();
            let row: Model = serde_json::from_value(json!({"id":"m","provider":"openai-codex","context_window":100,"max_output_tokens":50,"reasoning_efforts":efforts})).unwrap();
            for (time, options) in [
                (start + 86_400_000, anchor.clone()),
                (start, json!({"turn_started_at_ms":null})),
            ] {
                let done = build_for_turn(&a, Some(&options), Some(&row), time);
                assert_eq!(done["reasoning"], json!({"effort":want,"summary":"auto"}));
                assert_eq!(told(&done)["role"], "user");
            }
        }
    }

    #[test]
    fn service_tier_rides_only_when_a_speed_was_picked() {
        assert!(build_body(&args()).get("service_tier").is_none());
        let mut a = args();
        a.service_tier = Some("priority".into());
        assert_eq!(build_body(&a)["service_tier"], "priority");
    }

    #[test]
    fn compatibility_version_is_approved_release() {
        assert_eq!(CODEX_COMPAT_VERSION, "0.177.3");
    }

    #[test]
    fn body_has_responses_shape() {
        let body = build_body(&args());
        assert_eq!(body["model"], "gpt-5.5");
        assert_eq!(body["stream"], true);
        assert_eq!(body["store"], false);
        assert!(
            body.get("max_output_tokens").is_none(),
            "backend rejects max_output_tokens"
        );
        assert!(
            body.get("messages").is_none(),
            "Responses uses input, not messages"
        );
        assert_eq!(body["input"][0]["role"], "system");
        assert_eq!(body["input"][1]["role"], "user");
        assert!(body.get("tools").is_none());
        assert_eq!(body["reasoning"]["summary"], "auto");
        assert!(body["reasoning"].get("effort").is_none());
        assert!(body.get("temperature").is_none());
        assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    }

    #[test]
    fn reasoning_and_tools_serialize_when_present() {
        let mut a = args();
        a.reasoning_effort = Some("high".into());
        a.tools = vec![AgentFunction {
            name: "agent::call".into(),
            description: "d".into(),
            parameters: json!({ "type": "object" }),
            label: None,
            execution_mode: None,
        }];
        let body = build_body(&a);
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!(body["tools"][0]["name"], "agent__call");
    }

    #[test]
    fn spark_omits_the_unsupported_reasoning_summary() {
        let mut a = args();
        a.model = "gpt-5.3-codex-spark".into();
        a.reasoning_effort = Some("high".into());
        let body = build_body(&a);
        assert!(body["reasoning"].get("summary").is_none());
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    }

    #[test]
    fn body_replays_reasoning_only_for_its_own_model() {
        let item = json!({
            "type": "reasoning",
            "id": "rs_1",
            "summary": [],
            "encrypted_content": "BLOB",
        });
        let reply = AgentMessage::Assistant(AssistantMessage {
            role: AssistantRoleTag::Assistant,
            content: vec![
                ContentBlock::Thinking {
                    text: String::new(),
                    signature: crate::wire::messages::pack_reasoning(&item, "codex/gpt-5.5"),
                },
                ContentBlock::FunctionCall {
                    id: "c1".into(),
                    function_id: "shell::exec".into(),
                    arguments: json!({}),
                },
            ],
            stop_reason: StopReason::FunctionCall,
            native_stop_reason: None,
            error_message: None,
            error_kind: None,
            error_details: None,
            warnings: None,
            usage: None,
            model: "codex/gpt-5.5".into(),
            provider: "openai-codex".into(),
            timestamp: 2,
        });
        let reasoning_items = |model: &str| {
            let mut a = args();
            a.model = model.into();
            a.messages.push(reply.clone());
            build_body(&a)["input"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["type"] == "reasoning")
                .count()
        };
        assert_eq!(reasoning_items("gpt-5.5"), 1);
        assert_eq!(reasoning_items("gpt-5.4"), 0);
    }

    #[test]
    fn non_prefix_reasoning_model_includes_summary() {
        let mut a = args();
        a.model = "catalog-reasoner".into();
        a.reasoning_effort = Some("high".into());
        let body = build_body(&a);
        assert_eq!(body["reasoning"]["summary"], "auto");
    }

    #[test]
    fn catalog_capability_false_omits_summary_for_prefix_model() {
        let mut a = args();
        a.supports_thinking = false;
        a.reasoning_effort = Some("high".into());
        let body = build_body(&a);
        assert!(body["reasoning"].get("summary").is_none());
        assert_eq!(body["reasoning"]["effort"], "high");
    }

    #[test]
    fn headers_carry_codex_auth_set() {
        let cfg = CodexConfig {
            access_token: "at".into(),
            account_id: "acc-1".into(),
            model: "gpt-5.5".into(),
            max_tokens: 4096,
            api_url: crate::config::DEFAULT_API_URL.into(),
        };
        let h = build_headers(&cfg);
        assert!(h.contains(&("authorization", "Bearer at".to_string())));
        assert!(h.contains(&("chatgpt-account-id", "acc-1".to_string())));
        assert!(h.contains(&("version", CODEX_COMPAT_VERSION.to_string())));
        assert!(h.contains(&("originator", "codex_cli_rs".to_string())));
        assert!(h.contains(&("openai-beta", "responses=experimental".to_string())));
        assert!(h.contains(&("content-type", "application/json".to_string())));
        assert!(h.contains(&("accept", "text/event-stream".to_string())));
    }

    #[test]
    fn backend_headers_omit_stream_only_fields() {
        let cfg = CodexBackendConfig {
            access_token: "at".into(),
            account_id: "acc-1".into(),
            api_url: crate::config::DEFAULT_API_URL.into(),
        };
        let h = build_backend_headers(&cfg);
        assert!(h.contains(&("authorization", "Bearer at".to_string())));
        assert!(h.contains(&("chatgpt-account-id", "acc-1".to_string())));
        assert!(h.contains(&("originator", "codex_cli_rs".to_string())));
        assert!(h.contains(&("version", CODEX_COMPAT_VERSION.to_string())));
        assert!(!h.iter().any(|(key, _)| *key == "openai-beta"));
        assert!(!h.iter().any(|(key, _)| *key == "accept"));
        assert!(!h.iter().any(|(key, _)| *key == "content-type"));
    }

    /// RFC 4122 v4 shape: 36 chars, hyphens at 8/13/18/23, version nibble
    /// `4`, variant nibble in `[89ab]` — what the backend's UUID parsers
    /// accept anywhere a session id is expected.
    fn assert_uuid_format(key: &str) {
        assert_eq!(key.len(), 36, "not UUID-length: {key}");
        for idx in [8, 13, 18, 23] {
            assert_eq!(key.as_bytes()[idx], b'-', "hyphen missing at {idx}: {key}");
        }
        assert!(
            key.chars()
                .enumerate()
                .all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit()),
            "non-hex char: {key}"
        );
        assert_eq!(key.as_bytes()[14], b'4', "version nibble: {key}");
        assert!(
            matches!(key.as_bytes()[19], b'8' | b'9' | b'a' | b'b'),
            "variant nibble: {key}"
        );
    }

    #[test]
    fn affinity_headers_carry_every_codex_routing_id() {
        let headers = session_affinity_headers("11112222-3333-4444-8555-666677778888");
        assert_eq!(
            headers,
            vec![
                (
                    "session-id",
                    "11112222-3333-4444-8555-666677778888".to_string()
                ),
                (
                    "thread-id",
                    "11112222-3333-4444-8555-666677778888".to_string()
                ),
                (
                    "x-client-request-id",
                    "11112222-3333-4444-8555-666677778888".to_string()
                ),
            ]
        );
    }

    #[test]
    fn affinity_id_is_stable_for_the_session() {
        let one = derive_affinity_id("s_conversation").unwrap();
        let two = derive_affinity_id("s_conversation").unwrap();
        assert_uuid_format(&one);
        assert_eq!(one, two);
        assert_ne!(one, derive_affinity_id("s_other").unwrap());
    }

    #[test]
    fn cache_routing_follows_the_session_across_turns() {
        let before = resolve_cache_routing(None, None, Some("s_conversation"), Some("turn_1"));
        let after = resolve_cache_routing(None, None, Some("s_conversation"), Some("turn_2"));
        assert_eq!(before, after);
        assert_eq!(
            before.0[0].1,
            before.1.unwrap(),
            "the default body key matches affinity"
        );
    }

    #[test]
    fn prompt_cache_override_never_becomes_a_session_header() {
        let provider_options = json!({ "prompt_cache_key": "shared\ncache" });
        let (headers, prompt_cache_key) = resolve_cache_routing(
            Some(&provider_options),
            None,
            Some("s_conversation"),
            Some("turn_1"),
        );
        assert_eq!(prompt_cache_key.as_deref(), Some("shared\ncache"));
        assert_eq!(headers.len(), 3);
        assert!(headers.iter().all(|(_, value)| !value.contains('\n')));
    }

    #[test]
    fn cache_intent_sets_body_key_but_not_headers() {
        let intent = PromptCacheIntent {
            surface_digest: "sha256:abc".into(),
        };
        let (headers, prompt_cache_key) =
            resolve_cache_routing(None, Some(&intent), Some("s_conversation"), Some("turn_1"));
        assert_eq!(prompt_cache_key, derive_affinity_id("sha256:abc"));
        let session = derive_affinity_id("s_conversation").unwrap();
        assert!(headers.iter().all(|(_, value)| *value == session));
        assert_ne!(prompt_cache_key.as_deref(), Some(session.as_str()));
    }

    #[test]
    fn body_carries_prompt_cache_key() {
        let mut a = args();
        a.prompt_cache_key = derive_affinity_id("s_conversation");
        let body = build_body(&a);
        let key = body["prompt_cache_key"].as_str().unwrap();
        assert_uuid_format(key);
    }

    #[test]
    fn missing_routing_identity_omits_the_default_key() {
        assert_eq!(
            resolve_cache_routing(None, None, None, None),
            (vec![], None)
        );
        let mut a = args();
        a.prompt_cache_key = None;
        let body = build_body(&a);
        assert!(body.get("prompt_cache_key").is_none());
    }

    #[test]
    fn invalid_override_falls_back_to_affinity_key() {
        let provider_options = json!({ "prompt_cache_key": 12345 });
        let (headers, prompt_cache_key) =
            resolve_cache_routing(Some(&provider_options), None, Some("s_conversation"), None);
        assert_eq!(prompt_cache_key.as_deref(), Some(headers[0].1.as_str()));
    }

    #[test]
    fn blank_override_falls_back_to_affinity_key() {
        for blank in ["", "   "] {
            let provider_options = json!({ "prompt_cache_key": blank });
            let (headers, prompt_cache_key) =
                resolve_cache_routing(Some(&provider_options), None, Some("s_conversation"), None);
            assert_eq!(
                prompt_cache_key.as_deref(),
                Some(headers[0].1.as_str()),
                "blank override {blank:?}"
            );
        }
    }
}
