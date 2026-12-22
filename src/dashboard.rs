//! Embedded web dashboard for the ANUBIS Core voice engine.
//!
//! Served by the same axum server as the WebSocket transport:
//!   GET /           -> dashboard (same as /dashboard)
//!   GET /dashboard  -> dashboard HTML (embedded, no external assets)
//!   GET /health     -> {"status":"ok"} liveness probe
//!   GET /status     -> engine status JSON (no secrets, ever)
//!
//! The dashboard is a local operator surface. It contains no credentials
//! and /status never exposes tokens, keys, or config file contents. Still,
//! keep the server bound to loopback (the default) or put it behind an
//! authenticated reverse proxy before exposing it — see SECURITY.md.

use serde_json::{json, Value};

/// The single-file dashboard UI, embedded at compile time.
pub const DASHBOARD_HTML: &str = include_str!("../assets/dashboard.html");

/// Inputs for the status payload, kept as plain data so the payload builder
/// is unit-testable without constructing the full AppState.
#[derive(Debug, Clone)]
pub struct StatusInputs {
    pub brain_provider: String,
    pub brain_enabled: bool,
    pub whisper_enabled: bool,
    pub realistic_tts_configured: bool,
    pub realistic_tts_model: String,
    pub kokoro_configured: bool,
    pub telegram_mode: String,
    pub ws_auth_required: bool,
    pub voice_count: usize,
    pub language_count: usize,
}

/// Build the /status JSON payload. Deliberately contains no secrets:
/// no Telegram token, no WS auth token, no file paths, no CLI command.
pub fn status_json(inputs: &StatusInputs) -> Value {
    json!({
        "engine": "anubis-core",
        "version": env!("CARGO_PKG_VERSION"),
        "status": "ok",
        "brain": {
            "provider": inputs.brain_provider,
            "enabled": inputs.brain_enabled,
            "hosted_llm": false,
        },
        "tts": {
            "tiers": ["realistic", "kokoro", "piper"],
            "realistic_configured": inputs.realistic_tts_configured,
            "realistic_model": inputs.realistic_tts_model,
            "kokoro_configured": inputs.kokoro_configured,
            "piper_fallback": true,
            "voice_count": inputs.voice_count,
        },
        "whisper": { "enabled": inputs.whisper_enabled },
        "telegram": { "mode": inputs.telegram_mode },
        "websocket": {
            "path": crate::ws::DEFAULT_PATH,
            "protocol_version": crate::ws::codec::PROTOCOL_VERSION,
            "auth_required": inputs.ws_auth_required,
        },
        "languages": inputs.language_count,
        "telemetry": false,
    })
}

pub fn health_json() -> Value {
    json!({ "status": "ok", "engine": "anubis-core" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> StatusInputs {
        StatusInputs {
            brain_provider: "Codex CLI (local login)".into(),
            brain_enabled: true,
            whisper_enabled: false,
            realistic_tts_configured: true,
            realistic_tts_model: "chatterbox".into(),
            kokoro_configured: true,
            telegram_mode: "poll".into(),
            ws_auth_required: true,
            voice_count: 42,
            language_count: 10,
        }
    }

    #[test]
    fn status_payload_shape_and_no_secrets() {
        let v = status_json(&sample());
        assert_eq!(v["engine"], "anubis-core");
        assert_eq!(v["brain"]["hosted_llm"], false);
        assert_eq!(v["tts"]["tiers"][0], "realistic");
        assert_eq!(v["websocket"]["path"], "/ws");
        assert_eq!(v["telemetry"], false);
        let text = v.to_string().to_ascii_lowercase();
        for forbidden in ["token", "api_key", "password", "secret"] {
            assert!(!text.contains(forbidden), "status leaks {forbidden}");
        }
    }

    #[test]
    fn dashboard_html_is_embedded_and_self_contained() {
        assert!(DASHBOARD_HTML.contains("ANUBIS CORE"));
        assert!(DASHBOARD_HTML.contains("/status"));
        assert!(DASHBOARD_HTML.contains("/ws"));
        // No external assets: the dashboard must work fully offline/local.
        assert!(!DASHBOARD_HTML.contains("https://cdn"));
        assert!(!DASHBOARD_HTML.contains("http://cdn"));
    }

    #[test]
    fn health_payload() {
        assert_eq!(health_json()["status"], "ok");
    }
}
