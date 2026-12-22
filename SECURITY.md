# Security Policy — ANUBIS Core

ANUBIS Core is a **local-first Rust voice engine**: realistic multilingual
TTS, Whisper transcription, a Telegram surface, a streaming WebSocket
transport, and an embedded operator dashboard. This document describes the
current threat model and the controls actually implemented in the code. It
replaces the old "Voice Teacher" policy, which no longer matches the engine.

## Design principle: nothing leaves the machine by default

- **No hosted LLM.** There is no cloud brain option, no API-key field, and
  no subscription-token storage anywhere in the configuration.
- **No telemetry.** The engine sends no analytics, crash reports, or usage
  data anywhere.
- Audio, transcripts, conversation memory, and the SQLite database stay on
  the machine running the engine, except for the explicit external surfaces
  listed below (Telegram itself, and any agent CLI you choose to run).

## Brain providers and their trust boundary

| Provider | What runs | Trust boundary |
|---|---|---|
| `local` (default) | A loopback OpenAI-style endpoint (llama.cpp / Ollama) | **Loopback enforced:** non-loopback `ANUBIS_LLM_URL` values are rejected at startup, so prompts cannot silently go to a hosted endpoint. |
| `codex` | Your own locally installed, locally signed-in Codex CLI, as a subprocess (prompt on stdin, answer on stdout, hard timeout) | The CLI runs with **your** account and your machine's permissions. ANUBIS never sees or stores its credentials, but anything the CLI itself sends to its vendor is governed by that vendor's terms. |
| `claude` | Same, with Claude Code CLI | Same as above. |
| `custom` | Any agent CLI you configure via `ANUBIS_BRAIN_COMMAND` | Same as above. This is also the ready slot for a future official Muse CLI/API; Meta does not currently offer third-party sign-in for a Muse subscription, so nothing is faked and no tokens are scraped. |

Unknown providers and a `custom` provider without a command are refused at
startup. CLI prompts are passed on stdin — never through a shell — so there
is no shell-quoting/injection surface in how the prompt is delivered.

## Secrets

- The **Telegram bot token** is read from `ANUBIS_TELEGRAM_TOKEN` (preferred)
  or `config.toml`; the engine refuses to start with an empty token and no
  token is hardcoded. Never commit `.env` or a filled `config.toml`. Rotate
  the token with @BotFather immediately if it is ever pasted into chat,
  logs, or source.
- The **WebSocket auth token** (`ANUBIS_WS_TOKEN`, optional) is compared in
  the `Hello` handshake. It is never logged, never returned by `/status`,
  and the dashboard keeps it only in the browser tab (never stored).
- `/status`, `/health`, and `/metrics` contain **no secrets**: no tokens, no
  keys, no file paths, no CLI command lines. This is covered by a unit test.

## Network exposure: WebSocket, dashboard, metrics

The axum server (WebSocket `/ws`, dashboard `/` and `/dashboard`,
`/health`, `/status`, `/metrics`) binds **`127.0.0.1:7600` by default**.

- Keep it on loopback for local use. The dashboard and status endpoints
  have **no built-in login** — anyone who can reach the port can view
  engine status and, if no WS token is set, talk to the brain and TTS.
- Before exposing it beyond the machine: set `ANUBIS_WS_TOKEN`, and put the
  server behind an authenticated TLS reverse proxy (or a private network
  such as Tailscale/WireGuard). Do not bind `0.0.0.0` on an untrusted
  network.
- Telegram webhook mode (`ANUBIS_TELEGRAM_MODE=webhook`) listens on
  `127.0.0.1:8443` by default and likewise expects a reverse proxy in
  front; long-polling mode needs no inbound port at all.
- Frames are size-capped (4 MiB payload) so malformed clients cannot force
  unbounded allocations. User text length is bounded (`max_text_chars`).

## Sidecars (Whisper, Kokoro, realistic TTS)

- Sidecars are **local HTTP services you run**; the engine only talks to
  the URLs you configure. Point them at loopback.
- The reference realistic-TTS sidecar (`sidecars/realistic-tts/`) binds
  loopback only and **refuses non-loopback binds** unless you explicitly
  set `REALISTIC_TTS_ALLOW_NON_LOOPBACK=1` — it has no authentication, so
  do not expose it.
- Model weights and reference recordings are **never bundled** with this
  repository and are gitignored; you install them yourself.

## Voice cloning consent

Realistic presets (e.g. `ar_EG-rough-deep-male`) synthesize from a reference
recording **you supply**. Only clone voices you own or have explicit
permission to use. Do not use ANUBIS Core to impersonate real people, and
check the model license before any commercial use (see
[THIRD_PARTY_LICENSES.md](./THIRD_PARTY_LICENSES.md): Chatterbox is MIT,
XTTS-v2 is CPML non-commercial, Kokoro is Apache-2.0, Piper voice licenses
vary per voice).

## Account and data controls

- Conversation memory is stored per user in local SQLite, is never shared
  between users, and `/reset` clears a user's memory on demand.
- Free daily TTS quota (`free_daily`) and synthesis concurrency limits
  bound abuse of the local machine's CPU; Telegram Stars purchases, when
  enabled, are recorded idempotently by charge id.
- Outgoing brain prompts are constructed server-side; user message text
  cannot inject system instructions.

## Supply chain

- Rust dependencies are pinned in `Cargo.lock`; CI runs fmt/clippy/test.
- No model weights, voice recordings, or prebuilt binaries are shipped in
  this repository. Anything you download (Piper voices, Kokoro, Chatterbox,
  XTTS-v2, Whisper models) comes from its upstream project under its own
  license — verify checksums/signatures where upstream provides them.

## Reporting a vulnerability

Please report security issues **privately** to the maintainer
(Neferax07 on GitHub) — use GitHub's private vulnerability reporting on
this repository if available, or contact the maintainer directly. Do not
open a public issue for an unpatched vulnerability. Include: affected
version/commit, configuration (provider, bind addresses — **without**
tokens), reproduction steps, and impact. You should expect an
acknowledgement and a fix or mitigation plan before public disclosure.
