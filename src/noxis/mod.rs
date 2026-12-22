use crate::config::LlmConfig;
use crate::error::{AnubisError, Result};
use serde_json::Value;

/// Noxis Core — the brain. Local-only by design; there is no hosted LLM
/// option, no API key, and no subscription-token handling anywhere here.
///
/// Providers (config `llm.provider` / `ANUBIS_BRAIN_PROVIDER`):
/// "local"  — POST {base_url}/v1/chat/completions on a LOOPBACK
/// llama.cpp / ollama endpoint (enforced in config load).
/// `base_url` may end with or without `/v1`.
/// "codex"  — the user's own locally installed, locally signed-in
/// Codex CLI as a subprocess (`codex exec -`, prompt on
/// stdin, final answer on stdout).
/// "claude" — the user's own locally installed, locally signed-in
/// Claude Code CLI as a subprocess (`claude -p`, prompt on
/// stdin, answer on stdout).
/// "custom" — any other agent CLI installed and signed in on this
/// machine (`cli_command` + `cli_args`, prompt on stdin,
/// answer on stdout). This is the slot for a future
/// official Muse CLI/API: Meta does not currently offer a
/// third-party sign-in/CLI/API for using a Muse
/// subscription as another app's backend, so it is NOT
/// faked and no tokens are scraped.
///
/// The CLI providers run with the user's own login on the user's own
/// machine. ANUBIS never sees, stores, or forwards their credentials.
fn normalize_base(base: &str) -> String {
    base.trim_end_matches('/').to_string()
}

/// Build the chat-completions URL, tolerating either `host` or `host/v1`.
fn chat_url(base: &str) -> String {
    let b = normalize_base(base);
    if b.ends_with("/v1") || b.ends_with("/v1/") {
        format!("{b}/chat/completions")
    } else {
        format!("{b}/v1/chat/completions")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrainProvider {
    Local,
    Codex,
    Claude,
    Custom,
}

impl BrainProvider {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local" => Some(Self::Local),
            "codex" => Some(Self::Codex),
            "claude" => Some(Self::Claude),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Local => "local LLM endpoint",
            Self::Codex => "Codex CLI (local login)",
            Self::Claude => "Claude Code CLI (local login)",
            Self::Custom => "custom agent CLI (local login)",
        }
    }

    /// Preset (program, args) for the CLI providers. The prompt is always
    /// delivered on stdin so no shell quoting is ever involved.
    fn preset_command(&self) -> Option<(&'static str, &'static [&'static str])> {
        match self {
            Self::Local => None,
            // `codex exec -` reads the prompt from stdin and prints the
            // final agent message to stdout.
            Self::Codex => Some(("codex", &["exec", "--skip-git-repo-check", "-"])),
            // `claude -p` is print mode: prompt on stdin, answer on stdout.
            Self::Claude => Some(("claude", &["-p", "--output-format", "text"])),
            Self::Custom => None,
        }
    }
}

pub struct NoxisCore {
    client: reqwest::Client,
    cfg: LlmConfig,
    provider: BrainProvider,
    enabled: bool,
}

impl NoxisCore {
    pub fn new(cfg: LlmConfig) -> Self {
        let provider = BrainProvider::parse(&cfg.provider).unwrap_or(BrainProvider::Local);
        let enabled = match provider {
            BrainProvider::Local => !cfg.base_url.trim().is_empty(),
            BrainProvider::Codex | BrainProvider::Claude => true,
            BrainProvider::Custom => !cfg.cli_command.trim().is_empty(),
        };
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .expect("reqwest client"),
            cfg,
            provider,
            enabled,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn provider(&self) -> BrainProvider {
        self.provider
    }

    /// Resolve the (program, args) for a CLI provider, honoring the
    /// user's `cli_command` / `cli_args` overrides.
    fn cli_invocation(&self) -> Option<(String, Vec<String>)> {
        let preset = self.provider.preset_command();
        let program = if !self.cfg.cli_command.trim().is_empty() {
            self.cfg.cli_command.trim().to_string()
        } else {
            preset.map(|(p, _)| p.to_string())?
        };
        let args = if !self.cfg.cli_args.is_empty() {
            self.cfg.cli_args.clone()
        } else {
            preset
                .map(|(_, a)| a.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default()
        };
        Some((program, args))
    }

    /// Flatten system prompt + history + user text into one prompt for a
    /// CLI brain (CLIs take a single prompt, not a messages array).
    fn cli_prompt(
        &self,
        user_text: &str,
        lang: &str,
        history: &[(String, String)],
        teacher_mode: bool,
    ) -> String {
        let mut out = self.system_for(lang, teacher_mode);
        out.push_str("\n\nAnswer with the reply text only. No preamble, no markdown fences.\n");
        for (role, content) in history {
            let who = if role == "assistant" {
                "Assistant"
            } else {
                "User"
            };
            out.push_str(&format!("\n{who}: {content}"));
        }
        out.push_str(&format!("\nUser: {user_text}\nAssistant:"));
        out
    }

    async fn ask_cli(
        &self,
        user_text: &str,
        lang: &str,
        history: &[(String, String)],
        teacher_mode: bool,
    ) -> Result<String> {
        use tokio::io::AsyncWriteExt;
        let (program, args) = self.cli_invocation().ok_or_else(|| {
            AnubisError::Llm(
                "custom brain provider needs ANUBIS_BRAIN_COMMAND (agent CLI on this machine)"
                    .into(),
            )
        })?;
        let prompt = self.cli_prompt(user_text, lang, history, teacher_mode);
        let mut child = tokio::process::Command::new(&program)
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| {
                AnubisError::Llm(format!(
                    "could not start brain CLI '{program}': {e}. Install it and sign in on this machine first."
                ))
            })?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(prompt.as_bytes())
                .await
                .map_err(|e| AnubisError::Llm(format!("brain CLI stdin: {e}")))?;
            stdin
                .shutdown()
                .await
                .map_err(|e| AnubisError::Llm(format!("brain CLI stdin close: {e}")))?;
        }
        let timeout = std::time::Duration::from_secs(self.cfg.cli_timeout_secs.max(10));
        let output = tokio::time::timeout(timeout, child.wait_with_output())
            .await
            .map_err(|_| {
                AnubisError::Llm(format!(
                    "brain CLI '{program}' timed out after {}s",
                    timeout.as_secs()
                ))
            })?
            .map_err(|e| AnubisError::Llm(format!("brain CLI wait: {e}")))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let tail: String = err
                .chars()
                .rev()
                .take(400)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            return Err(AnubisError::Llm(format!(
                "brain CLI '{program}' exited with {}: {}",
                output.status,
                tail.trim()
            )));
        }
        let answer = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if answer.is_empty() {
            return Err(AnubisError::Llm("empty response from brain CLI".into()));
        }
        Ok(answer)
    }

    /// System prompt for a given user language; teacher mode is an
    /// optional persona layered on the engine assistant.
    fn system_for(&self, lang: &str, teacher_mode: bool) -> String {
        let base = self.cfg.system_prompt.trim();
        let lang_instruction = format!("Respond in language code: {}.", lang);

        if teacher_mode {
            // Optional teacher-mode persona with multiple behaviors
            format!(
                "{}\n{}\n\n{}",
                base,
                lang_instruction,
                "You are a patient, expert teacher. Adapt your teaching to the student:\n\
                 - EXPLAIN: Break down concepts clearly with examples in the student's language\n\
                 - SOCRATIC: Ask guiding questions to help them discover answers\n\
                 - PRACTICE: Give exercises, quizzes, or problems appropriate to their level\n\
                 - FEEDBACK: Correct mistakes constructively, explain WHY it's wrong\n\
                 - ENCOURAGE: Celebrate progress, normalize struggle, growth mindset\n\
                 - ADAPT: Detect their level; simplify if lost, deepen if bored\n\
                 - STRUCTURE: Use clear steps, summaries, and check understanding\n\
                 Never just give answers — guide them to learn."
            )
        } else {
            format!("{}\n{} Be concise and helpful.", base, lang_instruction)
        }
    }

    fn build_messages<'a>(
        &'a self,
        user_text: &'a str,
        lang: &str,
        history: &'a [(String, String)],
        teacher_mode: bool,
    ) -> Vec<serde_json::Value> {
        let mut messages = vec![serde_json::json!({
            "role": "system",
            "content": self.system_for(lang, teacher_mode),
        })];
        // history: (role, content), oldest first. Role is "user" or "assistant".
        for (role, content) in history {
            messages.push(serde_json::json!({ "role": role, "content": content }));
        }
        messages.push(serde_json::json!({ "role": "user", "content": user_text }));
        messages
    }

    fn chat_body(
        &self,
        user_text: &str,
        lang: &str,
        history: &[(String, String)],
        teacher_mode: bool,
        stream: bool,
    ) -> serde_json::Value {
        serde_json::json!({
            "model": self.cfg.model,
            "max_tokens": self.cfg.max_tokens,
            "temperature": 0.7,
            "stream": stream,
            "messages": self.build_messages(user_text, lang, history, teacher_mode),
        })
    }

    /// Non-streaming ask, honoring conversation `history` (oldest first),
    /// where each entry is `(role, content)`.
    pub async fn ask(
        &self,
        user_text: &str,
        lang: &str,
        history: &[(String, String)],
        teacher_mode: bool,
    ) -> Result<String> {
        if !self.enabled {
            return Err(AnubisError::Llm("Noxis Core brain not configured".into()));
        }
        if self.provider != BrainProvider::Local {
            return self.ask_cli(user_text, lang, history, teacher_mode).await;
        }
        let body = self.chat_body(user_text, lang, history, teacher_mode, false);
        let req = self.client.post(chat_url(&self.cfg.base_url)).json(&body);
        let resp = req
            .send()
            .await
            .map_err(|e| AnubisError::Llm(format!("request: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let b = resp.text().await.unwrap_or_default();
            return Err(AnubisError::Llm(format!("server {status}: {b}")));
        }
        let json: Value = resp
            .json()
            .await
            .map_err(|e| AnubisError::Llm(format!("json: {e}")))?;
        let content = json
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        if content.trim().is_empty() {
            return Err(AnubisError::Llm("empty response from brain".into()));
        }
        Ok(content)
    }

    /// Streaming ask. Calls `on_delta` with each incremental text chunk as it
    /// arrives (SSE `data:` lines). Returns the full concatenated answer.
    ///
    /// Returns `Err` only on transport/protocol failure; an empty final answer
    /// after a successful stream yields an `Llm` error as with `ask`.
    pub async fn ask_stream(
        &self,
        user_text: &str,
        lang: &str,
        history: &[(String, String)],
        teacher_mode: bool,
        mut on_delta: impl FnMut(&str),
    ) -> Result<String> {
        if !self.enabled {
            return Err(AnubisError::Llm("Noxis Core brain not configured".into()));
        }
        if self.provider != BrainProvider::Local {
            // CLI brains answer in one shot; deliver it as a single delta
            // so Telegram/WebSocket callers keep the same shape.
            let full = self.ask_cli(user_text, lang, history, teacher_mode).await?;
            on_delta(&full);
            return Ok(full);
        }
        let body = self.chat_body(user_text, lang, history, teacher_mode, true);
        let req = self.client.post(chat_url(&self.cfg.base_url)).json(&body);
        let resp = req
            .send()
            .await
            .map_err(|e| AnubisError::Llm(format!("request: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let b = resp.text().await.unwrap_or_default();
            return Err(AnubisError::Llm(format!("server {status}: {b}")));
        }

        let mut stream = resp.bytes_stream();
        let mut full = String::new();
        let mut buf = String::new();
        use futures::StreamExt;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| AnubisError::Llm(format!("stream: {e}")))?;
            buf.push_str(&String::from_utf8_lossy(&chunk));
            // SSE events are separated by blank lines; each `data:` line may
            // hold a full JSON or be split across chunks, so buffer per line.
            while let Some(pos) = buf.find('\n') {
                let line: String = buf.drain(..=pos).collect();
                let line = line.trim();
                if line.is_empty() || !line.starts_with("data:") {
                    continue;
                }
                let data = line.trim_start_matches("data:").trim();
                // "[DONE]" terminates the stream.
                if data == "[DONE]" {
                    buf.clear();
                    return if full.trim().is_empty() {
                        Err(AnubisError::Llm("empty response from brain".into()))
                    } else {
                        Ok(full)
                    };
                }
                let v: Value = match serde_json::from_str(data) {
                    Ok(v) => v,
                    Err(_) => continue, // incomplete/keepalive data line
                };
                if let Some(delta) = v
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c| c.get("delta"))
                    .and_then(|d| d.get("content"))
                    .and_then(|c| c.as_str())
                {
                    if !delta.is_empty() {
                        full.push_str(delta);
                        on_delta(delta);
                    }
                }
            }
        }

        if full.trim().is_empty() {
            Err(AnubisError::Llm("empty response from brain".into()))
        } else {
            Ok(full)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_parse_and_presets() {
        assert_eq!(BrainProvider::parse("local"), Some(BrainProvider::Local));
        assert_eq!(BrainProvider::parse(" Codex "), Some(BrainProvider::Codex));
        assert_eq!(BrainProvider::parse("claude"), Some(BrainProvider::Claude));
        assert_eq!(BrainProvider::parse("custom"), Some(BrainProvider::Custom));
        assert_eq!(BrainProvider::parse("hosted"), None);
        assert_eq!(
            BrainProvider::Codex.preset_command().map(|(p, _)| p),
            Some("codex")
        );
        assert_eq!(
            BrainProvider::Claude.preset_command().map(|(p, _)| p),
            Some("claude")
        );
        assert!(BrainProvider::Local.preset_command().is_none());
        assert!(BrainProvider::Custom.preset_command().is_none());
    }

    #[tokio::test]
    async fn custom_cli_brain_round_trips_via_stdin_stdout() {
        // `cat` stands in for any locally signed-in agent CLI: prompt on
        // stdin, answer on stdout, no credentials involved.
        let cfg = LlmConfig {
            provider: "custom".into(),
            cli_command: "cat".into(),
            ..LlmConfig::default()
        };
        let core = NoxisCore::new(cfg);
        assert!(core.enabled());
        let history = vec![("user".to_string(), "earlier".to_string())];
        let answer = core.ask("hello", "en", &history, false).await.unwrap();
        assert!(answer.contains("User: hello"), "got: {answer}");
        assert!(answer.contains("earlier"), "got: {answer}");
    }

    #[tokio::test]
    async fn missing_cli_is_a_clear_error() {
        let cfg = LlmConfig {
            provider: "custom".into(),
            cli_command: "anubis-no-such-cli-binary".into(),
            ..LlmConfig::default()
        };
        let core = NoxisCore::new(cfg);
        let err = core.ask("hi", "en", &[], false).await.unwrap_err();
        assert!(format!("{err}").contains("could not start brain CLI"));
    }
}
