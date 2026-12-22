<p align="center">
  <img src="assets/banner.svg" alt="ANUBIS Core" width="100%" />
</p>

<h1 align="center">ANUBIS Core</h1>

<p align="center">
  <strong>A local-first Rust voice engine.</strong><br/>
  Realistic multilingual speech, local transcription, and a brain that runs
  on your machine — exposed over Telegram and a streaming WebSocket.
</p>

<p align="center">
  <a href="#why-anubis">Why ANUBIS</a> •
  <a href="#features">Features</a> •
  <a href="#architecture">Architecture</a> •
  <a href="#quick-start">Quick start</a> •
  <a href="#brain-providers">Brain providers</a> •
  <a href="#voices">Voices</a> •
  <a href="#configuration">Configuration</a> •
  <a href="#roadmap">Roadmap</a> •
  <a href="#license">License</a>
</p>

---

ANUBIS Core is a single Rust binary that turns a machine you own into a
voice service: it listens (Whisper), thinks (a local model or your own
locally signed-in agent CLI), and speaks back (realistic local TTS with
fast fallbacks). There is **no hosted LLM option and no API key anywhere
in the design** — in local mode, nothing leaves the machine.

The reference application built on the engine is a multilingual
voice assistant (with an optional teacher mode), and the engine itself
is transport- and persona-agnostic: the
same core serves a Telegram bot and a real-time WebSocket protocol for
web, desktop, and game clients.

## Why ANUBIS

| Principle | What it means in practice |
|---|---|
| **Local-first** | Brain, speech synthesis, and transcription run on your hardware. Non-loopback brain URLs are rejected at startup. |
| **Your logins stay yours** | Optionally drive your own locally installed, locally signed-in Codex or Claude Code CLI as the brain. ANUBIS never sees, stores, or forwards credentials. |
| **Realistic voices, honest fallbacks** | A realistic local TTS sidecar (Chatterbox by default, XTTS-v2 optional) leads, Kokoro follows, and Piper guarantees the engine always speaks — even on CPU-only hardware. |
| **One core, two doors** | Telegram and streaming WebSocket share identical backend logic: same brain, same voice router, same memory. |
| **Bare metal, no platform** | One Rust binary, SQLite on disk, `ffmpeg` for audio conversion. No cloud account, no vendor lock-in. |

## Features

- **Voice in** — optional local `whisper.cpp` sidecar transcribes voice
  notes and WebSocket audio frames on-device.
- **Brain providers** — loopback llama.cpp / Ollama endpoint, your Codex
  CLI, your Claude Code CLI, or any custom agent CLI (prompt on stdin,
  answer on stdout). See [Brain providers](#brain-providers).
- **Voice out** — three-tier TTS router: realistic sidecar → Kokoro →
  Piper, with automatic per-engine fallthrough. Voice catalog spans
  10 languages (EN, AR, IT, FR, ES, DE, RU, HI, TR, PT), and changing
  language auto-switches to that language's best default voice.
- **Realistic Arabic presets** — including `ar_EG-rough-deep-male`
  (rough, deep Egyptian male), `ar_EG-warm-male`, `ar_EG-warm-female`,
  and `en_US-rough-deep-male`. See [Voices](#voices).
- **Streaming WebSocket** — opcode-framed protocol delivering live text
  deltas and audio frames as they are generated, with a browser demo and
  an ES-module client in `assets/`.
- **Operator dashboard** — embedded dark/gold web UI served by the engine
  itself at `/dashboard`, with live engine status and a voice/text test
  panel wired to the real WebSocket protocol. See [Dashboard](#dashboard).
- **Telegram surface** — commands, inline keyboards, per-user memory,
  optional teacher mode, credits and Telegram Stars upgrade flow.
- **Localized UI** — user-facing strings in 10 languages.
- **Zero-setup Piper voices** — `scripts/download_voices.sh` fetches the
  catalog models.

## Architecture

```mermaid
flowchart LR
    TG[Telegram] -->|long-poll / webhook| CORE
    WS[Web / desktop / game clients] -->|streaming WebSocket| CORE

    subgraph CORE[anubis-core — single Rust binary]
        BOT[teloxide bot]
        WSS[axum WS server]
        BRAIN[Brain provider layer]
        ROUTER[TTS router]
        MEM[Memory + SQLite]
        BOT --> BRAIN
        WSS --> BRAIN
        BRAIN --> ROUTER
        BOT --> MEM
        WSS --> MEM
    end

    BRAIN -->|loopback HTTP| LLM[llama.cpp / Ollama :8080]
    BRAIN -->|subprocess, stdin/stdout| CLI[Codex / Claude Code / custom CLI]
    ROUTER -->|loopback HTTP| REAL[Realistic TTS sidecar :8020]
    ROUTER -->|loopback HTTP| KOK[Kokoro :8880]
    ROUTER -->|local binary| PIP[Piper]
    CORE -->|loopback HTTP| WHI[whisper.cpp :8890]
```

Both transports share the same core. The WebSocket transport is a second
door into identical backend logic, not a separate service.

### WebSocket protocol

```
ws://127.0.0.1:7600/ws        (ANUBIS_WS_BIND / ANUBIS_WS_TOKEN)

Every frame: [opcode:u8][len:u32 BE][payload]
Client → 0x01 Hello · 0x02 Text · 0x03 Voice · 0x04 Config · 0x05 Ping · 0x06 History
Server → 0x81 Hello · 0x82 TextDelta · 0x83 VoiceChunk · 0x84 Status
         0x85 Error · 0x86 Meta · 0x87 Pong · 0x88 History · 0x89 TextEnd
```

Text replies stream live as `TextDelta` frames (token-by-token with the
local provider; CLI brains deliver one delta), then the synthesized reply
arrives as Opus `VoiceChunk` frames. Voice frames are transcribed with
Whisper on the fly. Try it in the browser: open `assets/ws-demo.html`
(it uses the ES-module client `assets/anubis-ws-client.mjs`).

## Quick start

### Prerequisites

- [Rust](https://rustup.rs) (stable)
- [`ffmpeg`](https://ffmpeg.org) on `PATH` (WAV ↔ OGG conversion)
- A Telegram bot token from [@BotFather](https://t.me/BotFather)
- One brain: a loopback llama.cpp / Ollama endpoint, **or** a locally
  installed and signed-in Codex / Claude Code CLI

### Build and run

```bash
git clone https://github.com/Neferax07/anubis-core.git
cd anubis-core
cp .env.example .env        # then set ANUBIS_TELEGRAM_TOKEN
./scripts/download_voices.sh
cargo build --release
./target/release/anubis
```

Or one-shot, with downloads and sidecars handled for you:

```bash
./run_local.sh --all
```

The bot and the WebSocket server start together; the WS endpoint binds
to `ANUBIS_WS_BIND` (default `127.0.0.1:7600`).

### Telegram commands

| Command | Description |
|---|---|
| `/start` `/help` | Start the engine, show help |
| `/ask <text>` | Ask the brain (or just send a plain message) |
| `/speak <text>` | Hear text spoken aloud in your voice |
| `/voices` | Browse and pick a voice |
| `/lang` | Change language — auto-switches your voice |
| `/teacher on\|off\|status` | Toggle optional teacher mode |
| `/reset` | Clear conversation memory |
| `/credits` | Check credits and daily quota |
| `/upgrade` | Buy more credits with Telegram Stars |

## Brain providers

Pick one with `ANUBIS_BRAIN_PROVIDER`. There is deliberately **no hosted
LLM provider and no API-key field** in the configuration.

| Provider | What runs | Login |
|---|---|---|
| `local` | Loopback llama.cpp / Ollama endpoint (`ANUBIS_LLM_URL`); non-loopback URLs are rejected at startup | none |
| `codex` | Your installed Codex CLI (`codex exec -`, prompt on stdin) | your Codex sign-in on this machine |
| `claude` | Your installed Claude Code CLI (`claude -p`, prompt on stdin) | your Claude Code sign-in on this machine |
| `custom` | Any agent CLI you configure (`ANUBIS_BRAIN_COMMAND` + `cli_args`; prompt on stdin, answer on stdout) | that CLI's own sign-in |

ANUBIS never sees, stores, or forwards those credentials — it starts the
CLI you already signed into, on your machine, the same way you would from
a terminal. CLI brains answer in one shot (delivered as a single stream
delta over WebSocket); the `local` provider streams token by token.

> **Where is Muse?** Meta does not currently offer a third-party
> sign-in, CLI, or API for using a Muse subscription as another
> application's backend, so there is no Muse preset and no token
> scraping. The `custom` provider is the ready-made slot: if/when Meta
> ships an official Muse CLI/API, point `ANUBIS_BRAIN_COMMAND` at it and
> it plugs in with zero code changes.

## Voices

Speech synthesis routes through three tiers, in order, with automatic
fallthrough on error:

1. **Realistic sidecar** (optional) — a local HTTP service you run,
   wrapping a Chatterbox-class model by default (XTTS-v2 optional,
   non-commercial). This is the tier that
   delivers human-grade Arabic.
2. **Kokoro** (optional) — neural TTS sidecar, strong in English and
   several European languages; no Arabic.
3. **Piper** — fast CPU fallback with downloadable catalog voices across
   10 languages, so the engine always speaks.

### Realistic presets

| Preset | Character |
|---|---|
| `ar_EG-rough-deep-male` | Rough, deep Egyptian male |
| `ar_EG-warm-male` | Warm Egyptian male |
| `ar_EG-warm-female` | Warm Egyptian female |
| `en_US-rough-deep-male` | Rough, deep American male |

A reference sidecar ships in this repo at
[`sidecars/realistic-tts/`](sidecars/realistic-tts/README.md)
(Chatterbox by default, XTTS-v2 optional, loopback-only). Add a
reference recording you own, start it, and point ANUBIS at it — keeping
the model name in sync with the backend you chose:

```bash
cd sidecars/realistic-tts
# add references/ar_EG-rough-deep-male.wav (5-15 s, clean, your rights)
./run.sh                                     # chatterbox on 127.0.0.1:8020
export ANUBIS_REALISTIC_TTS_URL="http://127.0.0.1:8020"
export ANUBIS_REALISTIC_TTS_MODEL="chatterbox"   # or "xtts-v2"
```

Sidecar contract:

```
POST /v1/audio/speech
{ "text": "...", "voice": "ar_EG-rough-deep-male", "language": "ar",
  "model": "chatterbox", "format": "wav" }  ->  WAV bytes
```

The bundled sidecar maps each preset id to
`references/<preset>.wav` (configurable per preset; see its README for
recording guidance). Any other small local HTTP wrapper implementing
the same contract works too; keep it bound to loopback. If the sidecar
is down or a reference is missing, realistic presets automatically fall
back to their Piper voice.

### Voice licensing — read before you ship

ANUBIS Core ships **no model weights and no voice recordings**. You
install models yourself, under their own licenses, and supply reference
recordings **you have the rights to** — your own voice, a hired voice
actor, or a permissively licensed sample. In particular:

- **XTTS-v2** weights are licensed under CPML — **non-commercial** use.
- **Chatterbox** is MIT-licensed.
- **Kokoro** is Apache-2.0; **Piper** voices carry their own per-voice
  licenses — check the catalog entry before commercial use.

Cloning a real person's voice without their consent may violate law and
platform policy regardless of model license. Don't.

## Dashboard

The engine serves its own operator dashboard — no separate frontend, no
build step, no external assets. With the engine running, open:

```
http://127.0.0.1:7600/dashboard
```

What you get:

- **Engine status** — brain provider, TTS tiers (realistic / Kokoro /
  Piper fallback), Whisper on/off, Telegram mode, voice catalog size.
- **Live test panel** — connect to the real `/ws` opcode protocol, pick a
  language and voice (including `ar_EG-rough-deep-male`), send text, watch
  the reply stream in, and hear the synthesized voice play back.
- **Machine endpoints** — `GET /health` (liveness), `GET /status`
  (status JSON, **no secrets**), `GET /metrics` (Prometheus-style).

The dashboard is a local operator surface with no built-in login: keep the
server on loopback (the default `127.0.0.1:7600`), set `ANUBIS_WS_TOKEN`
if you must reach it from elsewhere, and put it behind an authenticated
TLS reverse proxy before any wider exposure. See
[SECURITY.md](./SECURITY.md). Microphone input in the dashboard is
experimental: browsers record WebM/Opus while the Whisper sidecar expects
WAV.


## Configuration

Non-secret knobs live in `config.toml`; secrets and endpoints are
environment variables (see `.env.example`).

| Env var | Purpose |
|---|---|
| `ANUBIS_TELEGRAM_TOKEN` | **Required.** Bot token from @BotFather. |
| `ANUBIS_BRAIN_PROVIDER` | `local` \| `codex` \| `claude` \| `custom` (default `local`) |
| `ANUBIS_BRAIN_COMMAND` | Agent CLI program for `custom` (or override for codex/claude) |
| `ANUBIS_LLM_URL` | Loopback llama.cpp / Ollama endpoint for `local` (empty disables the brain; non-loopback rejected) |
| `ANUBIS_REALISTIC_TTS_URL` | Realistic-voice sidecar (optional; empty = disabled) |
| `ANUBIS_REALISTIC_TTS_MODEL` | Model name sent to the realistic sidecar (default `chatterbox`; `xtts-v2` only with the optional XTTS-v2 backend) |
| `ANUBIS_KOKORO_URL` | Kokoro TTS sidecar (optional) |
| `ANUBIS_WHISPER_URL` | whisper.cpp sidecar for voice input (optional) |
| `ANUBIS_TELEGRAM_MODE` | `poll` (default) or `webhook` |
| `ANUBIS_WS_BIND` | WebSocket bind address (default `127.0.0.1:7600`) |
| `ANUBIS_WS_TOKEN` | Optional shared bearer token for the WebSocket |

Optional voice input sidecar:

```bash
MODEL=base ./scripts/whisper.sh   # builds whisper.cpp, serves on :8890
```

## Honest limitations

- **Realistic voices still need your model and reference recording.**
  The reference sidecar server is in this repo
  (`sidecars/realistic-tts/`), but model weights and voice recordings
  are never bundled: you install the backend (Chatterbox or XTTS-v2,
  under their own licenses) and supply a reference WAV you have rights
  to. Real-model voice quality is therefore not verified by this repo's
  tests, which exercise the HTTP contract against a fake test backend.
  Without the sidecar running, Kokoro/Piper serve everything.
- **CLI brains don't stream token-by-token** and inherit the latency and
  rate limits of the CLI you point at. They also require that CLI to be
  installed and signed in on the same machine.
- **Telegram is an external service.** "Nothing leaves the machine"
  describes the brain and voice pipeline in local mode; messages still
  transit Telegram's servers, as with any Telegram bot.
- **No Muse preset exists**, for the reason documented above. Nothing
  is faked and no tokens are scraped.
- **Quality follows your hardware and models.** A small local model and
  Piper on CPU will not match a large model with a realistic sidecar.

## Roadmap

- [x] Reference realistic-TTS sidecar wrapper (Chatterbox default, XTTS-v2 optional)
      with one-command local setup (`sidecars/realistic-tts/`)
- [ ] Streaming partial audio over WebSocket during synthesis
- [ ] More realistic presets and per-language reference packs
- [ ] Official Muse provider slot activation if/when Meta ships a
      third-party CLI/API
- [ ] Packaged releases (prebuilt binaries + systemd unit)

## Status

| Item | Status |
|---|---|
| `cargo fmt --check` | ✅ |
| Test suite (30 tests) | ✅ |
| Realistic-TTS sidecar tests (14, stdlib) | ✅ |
| CI (fmt / clippy / test) | ✅ |

## License

[MIT](./LICENSE) — Copyright (c) 2026 Neferax / ANUBIS Core contributors.
Model weights and voice recordings you install remain under their own
licenses (Chatterbox MIT, XTTS-v2 CPML non-commercial, Kokoro Apache-2.0,
Piper voices vary per voice); see
[THIRD_PARTY_LICENSES.md](./THIRD_PARTY_LICENSES.md) and
[Voice licensing](#voice-licensing--read-before-you-ship).
Security policy: [SECURITY.md](./SECURITY.md).

---

<p align="center"><strong>ANUBIS Core</strong> · local-first voice engine · built with Rust</p>
