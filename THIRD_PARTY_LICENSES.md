# Third-party licenses

ANUBIS Core itself is licensed under the [MIT License](./LICENSE)
(Copyright (c) 2026 Neferax / ANUBIS Core contributors).

The engine can talk to optional local models and tools that you install
yourself. **None of their weights, voices, or recordings are bundled with
or redistributed by this repository**, and each remains under its own
license. Check the upstream terms before shipping anything commercially.

| Component | Role | License (upstream) |
|---|---|---|
| Chatterbox | Default realistic-TTS sidecar model | MIT |
| XTTS-v2 (Coqui) | Optional realistic-TTS sidecar model | Coqui Public Model License (CPML) — **non-commercial** |
| Kokoro | Optional neural TTS sidecar | Apache-2.0 |
| Piper | Fast local TTS fallback (engine) | MIT (engine); **voice models vary per voice** — check each voice's own license before use |
| Whisper / whisper.cpp | Local transcription sidecar | MIT |
| llama.cpp / Ollama | Optional local brain endpoint | MIT |
| Codex CLI / Claude Code CLI | Optional brain providers (your own local login) | Their vendors' terms; ANUBIS stores no credentials |

Rust crate dependencies are listed in `Cargo.toml` / `Cargo.lock` with
their own licenses (mostly MIT / Apache-2.0). Run `cargo license` or read
each crate's manifest for the authoritative text.

Voice cloning: reference recordings you supply remain yours. Only clone
voices you own or have explicit permission to use — see
[SECURITY.md](./SECURITY.md#voice-cloning-consent).
