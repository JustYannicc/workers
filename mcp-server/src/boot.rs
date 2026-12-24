//! What is left when `/mcp` may not be served: the chats iii starts. Their
//! endpoint grants nothing by itself, so what keeps `/mcp` down does not
//! concern it. The guards alone say when `/mcp` may be served.

use std::sync::Arc;

use iii_sdk::IIIClient;
use serde_json::Value;

use crate::chats;
use crate::config::{Chats, McpConfig};
use crate::http_guard;
use crate::rbac_guard::ProbeResult;

/// The connection is known to be direct, and nobody asked to serve `/mcp` over
/// it. A probe that failed says nothing, and a mistyped flag is to be fixed.
pub fn chats_run_without_rbac(
    chats: Chats,
    restricted: bool,
    probe: &ProbeResult,
    dangerous: &Result<bool, String>,
) -> bool {
    chats == Chats::Also
        && !restricted
        && matches!((probe, dangerous), (ProbeResult::NotProxied, Ok(false)))
}

/// The http worker is known to be reachable from other machines.
pub fn chats_run_beside_public_http(
    chats: Chats,
    status: &Result<Value, String>,
    public: &Result<bool, String>,
) -> bool {
    chats == Chats::Also && !http_guard::status_unknown(status) && *public == Ok(false)
}

/// Serve the chats and register nothing of `/mcp`, until Ctrl+C. `refusal` is
/// why `/mcp` is not served, unless it was not asked for.
pub async fn serve_chats_alone(
    iii: &Arc<IIIClient>,
    cfg: &McpConfig,
    refusal: Option<&str>,
) -> anyhow::Result<()> {
    if let Some(refusal) = refusal {
        tracing::error!(
            "{refusal}\n  Until then {} is not served. The chats iii starts still get their tools.",
            cfg.api_path
        );
    }
    chats::start(iii, cfg.chat_port).await?;
    tokio::signal::ctrl_c().await?;
    iii.shutdown_async().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http_guard::Bind;
    use crate::rbac_guard::{self, Decision};
    use serde_json::json;

    const ALL: [Chats; 3] = [Chats::Also, Chats::Only, Chats::Never];

    fn refused(probe: &ProbeResult, dangerous: Result<bool, String>) -> bool {
        matches!(
            rbac_guard::decide(probe, dangerous, "ws://127.0.0.1:49134"),
            Decision::Refuse(_)
        )
    }

    #[test]
    fn without_rbac_proxy_the_chats_run_alone() {
        let probe = ProbeResult::NotProxied;
        assert!(refused(&probe, Ok(false)));
        assert!(chats_run_without_rbac(
            Chats::Also,
            false,
            &probe,
            &Ok(false)
        ));
    }

    #[test]
    fn it_still_exits_in_restricted_mode_and_without_chats() {
        let probe = ProbeResult::NotProxied;
        assert!(!chats_run_without_rbac(
            Chats::Also,
            true,
            &probe,
            &Ok(false)
        ));
        assert!(!chats_run_without_rbac(
            Chats::Never,
            false,
            &probe,
            &Ok(false)
        ));
    }

    #[test]
    fn it_still_exits_when_it_cannot_tell() {
        let failed = ProbeResult::Unreachable("timed out".into());
        for chats in ALL {
            for flag in [Ok(false), Ok(true)] {
                assert!(refused(&failed, flag.clone()));
                assert!(!chats_run_without_rbac(chats, false, &failed, &flag));
            }
            let typo = Err("not a recognised value".to_string());
            assert!(refused(&ProbeResult::NotProxied, typo.clone()));
            assert!(!chats_run_without_rbac(
                chats,
                false,
                &ProbeResult::NotProxied,
                &typo
            ));
        }
    }

    #[test]
    fn beside_a_public_http_worker_the_chats_run_alone() {
        let refused = |status: &Result<Value, String>, public: &Result<bool, String>| {
            matches!(
                http_guard::decide(status.clone(), public.clone(), "/mcp", &[]),
                Bind::Refuse(_)
            )
        };
        let public = Ok(json!({ "host": "0.0.0.0" }));
        assert!(refused(&public, &Ok(false)));
        assert!(chats_run_beside_public_http(
            Chats::Also,
            &public,
            &Ok(false)
        ));
        assert!(!chats_run_beside_public_http(
            Chats::Never,
            &public,
            &Ok(false)
        ));
        let typo = Err("not a recognised value".to_string());
        assert!(refused(&public, &typo));
        assert!(!chats_run_beside_public_http(Chats::Also, &public, &typo));
        for unknown in [Err("timed out".to_string()), Ok(json!({}))] {
            assert!(refused(&unknown, &Ok(false)));
            assert!(!chats_run_beside_public_http(
                Chats::Also,
                &unknown,
                &Ok(false)
            ));
        }
    }
}
