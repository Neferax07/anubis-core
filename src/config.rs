use anyhow::{bail, Result};
use serde::Deserialize;

/// Configuration is loaded from config.toml BUT every secret / endpoint is
/// overridable (and preferred) via environment variables. Secrets are never
/// required to live in a file.
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub telegram: TelegramConfig,
    pub llm: LlmConfig,
    pub tts: TtsConfig,
    pub whisper: WhisperConfig,
    pub database: DatabaseConfig,
    pub limits: LimitsConfig,
    pub audio: AudioConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WhisperConfig {
    pub enabled: bool,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TelegramConfig {
    pub token: String,
    /// "poll" (default) or "webhook". Webhook scales to multiple replicas
    /// behind a reverse proxy (set via ANUBIS_TELEGRAM_MODE=webhook).
    pub mode: String,
    /// Only used when mode = "webhook".
    pub webhook_url: String,
    pub webhook_listen: String,
}

impl Default for TelegramConfig {
    fn default() -> Self {
        Self {
            token: String::new(),
            mode: "poll".into(),
            webhook_url: String::new(),
            webhook_listen: "127.0.0.1:8443".into(),
        }
    }
}

/// Brain provider selection.
///
/// There is deliberately NO hosted/cloud LLM option and no API key or
/// subscription-token storage anywhere in this config. The brain is either:
/// "local"  — a loopback OpenAI-style endpoint on this machine
/// (llama.cpp / ollama). Non-loopback URLs are rejected.
/// "codex"  — the user's own locally installed, locally signed-in
/// Codex CLI, invoked as a subprocess.
/// "claude" — the user's own locally installed, locally signed-in
/// Claude Code CLI, invoked as a subprocess.
/// "custom" — any other agent CLI the user has installed and signed
/// into on this machine, via `cli_command` + `cli_args`.
/// The prompt is written to its stdin and the answer is read
/// from its stdout. This is also the ready-made slot for a
/// future official Muse CLI/API: Meta does not currently
/// offer a third-party sign-in, CLI, or API for using a Muse
/// subscription as another app's backend, so nothing is
/// faked here and no tokens are scraped. If/when Meta ships
/// one, point "custom" at it (or add a preset then).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    /// "local" (default) | "codex" | "claude" | "custom"
    pub provider: String,
    /// Loopback endpoint for provider = "local" only.
    pub base_url: String,
    pub model: String,
    pub max_tokens: u32,
    pub system_prompt: String,
    /// Program to run for provider = "custom" (also overrides the preset
    /// program name for "codex" / "claude" when non-empty).
    pub cli_command: String,
    /// Extra arguments for the CLI provider. When empty, the preset
    /// arguments for "codex" / "claude" are used; "custom" gets none.
    pub cli_args: Vec<String>,
    /// Hard timeout for one CLI brain call, in seconds.
    pub cli_timeout_secs: u64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: "local".into(),
            base_url: "http://127.0.0.1:8080".into(),
            model: "local".into(),
            max_tokens: 512,
            system_prompt:
                "You are Noxis Core, the secure local assistant inside ANUBIS. Be concise.".into(),
            cli_command: String::new(),
            cli_args: Vec::new(),
            cli_timeout_secs: 180,
        }
    }
}

/// True only for loopback URLs (127.0.0.0/8, ::1, localhost). This is the
/// guard that keeps the "local" brain local: hosted endpoints are refused
/// instead of silently sending user text off the machine.
pub fn is_loopback_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw.trim()) else {
        return false;
    };
    match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TtsConfig {
    pub piper_binary: String,
    pub voices_dir: String,
    pub kokoro_url: String,
    /// Realistic-voice local sidecar (Chatterbox by default; XTTS-v2 is an
    /// optional non-commercial alternative — Chatterbox-class model
    /// wrapped by a small local HTTP server; see src/tts/realistic.rs).
    /// Empty = disabled, Piper/Kokoro keep serving every voice.
    pub realistic_url: String,
    /// Model name sent to the realistic sidecar. Default "chatterbox"
    /// (matching the sidecar default backend); use "xtts-v2" only when the
    /// sidecar runs the optional XTTS-v2 backend.
    pub realistic_model: String,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            piper_binary: "piper".into(),
            voices_dir: "./voices".into(),
            kokoro_url: "http://127.0.0.1:8880".into(),
            realistic_url: String::new(),
            realistic_model: "chatterbox".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    pub path: String,
    pub pool_max: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LimitsConfig {
    pub max_text_chars: usize,
    pub max_concurrent_synth: usize,
    pub free_daily: i32,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            max_text_chars: 1000,
            max_concurrent_synth: 2,
            free_daily: 3,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AudioConfig {
    pub output_dir: String,
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = std::env::var("ANUBIS_CONFIG").unwrap_or_else(|_| "config.toml".to_string());
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        let mut cfg: Config = if raw.trim().is_empty() {
            Config::defaults()
        } else {
            toml::from_str(&raw)?
        };

        // ── Secrets / endpoints: env overrides file ──
        if let Ok(tok) = std::env::var("ANUBIS_TELEGRAM_TOKEN") {
            cfg.telegram.token = tok;
        }
        if let Ok(mode) = std::env::var("ANUBIS_TELEGRAM_MODE") {
            cfg.telegram.mode = mode;
        }
        if let Ok(u) = std::env::var("ANUBIS_WEBHOOK_URL") {
            cfg.telegram.webhook_url = u;
        }
        if let Ok(l) = std::env::var("ANUBIS_WEBHOOK_LISTEN") {
            cfg.telegram.webhook_listen = l;
        }
        if let Ok(u) = std::env::var("ANUBIS_LLM_URL") {
            cfg.llm.base_url = u;
        }
        if let Ok(p) = std::env::var("ANUBIS_BRAIN_PROVIDER") {
            cfg.llm.provider = p;
        }
        if let Ok(c) = std::env::var("ANUBIS_BRAIN_COMMAND") {
            cfg.llm.cli_command = c;
        }
        if let Ok(m) = std::env::var("ANUBIS_LLM_MODEL") {
            cfg.llm.model = m;
        }
        if let Ok(u) = std::env::var("ANUBIS_KOKORO_URL") {
            cfg.tts.kokoro_url = u;
        }
        if let Ok(u) = std::env::var("ANUBIS_REALISTIC_TTS_URL") {
            cfg.tts.realistic_url = u;
        }
        if let Ok(m) = std::env::var("ANUBIS_REALISTIC_TTS_MODEL") {
            cfg.tts.realistic_model = m;
        }
        if let Ok(u) = std::env::var("ANUBIS_WHISPER_URL") {
            let u = u.trim().to_string();
            cfg.whisper.url = u.clone();
            cfg.whisper.enabled = !u.is_empty();
        }

        // The brain is local-only by design: refuse hosted endpoints and
        // unknown providers at startup instead of failing per-request.
        match cfg.llm.provider.trim().to_ascii_lowercase().as_str() {
            "local" => {
                if !cfg.llm.base_url.trim().is_empty() && !is_loopback_url(&cfg.llm.base_url) {
                    bail!(
 "ANUBIS_LLM_URL must be a loopback address (127.0.0.1 / ::1 / localhost). Hosted LLM endpoints are not supported; use provider \"codex\", \"claude\" or \"custom\" to run your own locally signed-in agent CLI instead."
 );
                }
            }
            "codex" | "claude" => {}
            "custom" => {
                if cfg.llm.cli_command.trim().is_empty() {
                    bail!(
 "Brain provider \"custom\" needs ANUBIS_BRAIN_COMMAND (the agent CLI installed and signed in on this machine)."
 );
                }
            }
            other => {
                bail!(
 "Unknown brain provider \"{other}\". Use \"local\", \"codex\", \"claude\" or \"custom\"."
 );
            }
        }

        if cfg.telegram.token.trim().is_empty() {
            bail!(
 "Telegram token missing. Set ANUBIS_TELEGRAM_TOKEN (or config.toml telegram.token). \
 Refusing to start with a hardcoded/empty token."
 );
        }
        Ok(cfg)
    }

    fn defaults() -> Self {
        Self {
            telegram: TelegramConfig {
                token: String::new(),
                mode: "poll".into(),
                webhook_url: String::new(),
                webhook_listen: "127.0.0.1:8443".into(),
            },
            llm: LlmConfig::default(),
            tts: TtsConfig::default(),
            whisper: WhisperConfig {
                enabled: false,
                url: String::new(),
            },
            database: DatabaseConfig {
                path: "./anubis.db".into(),
                pool_max: 8,
            },
            limits: LimitsConfig {
                max_text_chars: 1000,
                max_concurrent_synth: 2,
                free_daily: 3,
            },
            audio: AudioConfig {
                output_dir: "./audio_output".into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_loopback_url;

    #[test]
    fn loopback_urls_accepted() {
        assert!(is_loopback_url("http://127.0.0.1:8080"));
        assert!(is_loopback_url("http://localhost:11434"));
        assert!(is_loopback_url("http://[::1]:8080/v1"));
    }

    #[test]
    fn hosted_urls_rejected() {
        assert!(!is_loopback_url("https://api.example.com"));
        assert!(!is_loopback_url("http://192.168.1.10:8080"));
        assert!(!is_loopback_url("not a url"));
        assert!(!is_loopback_url(""));
    }
}
