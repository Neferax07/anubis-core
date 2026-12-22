# Realistic-TTS sidecar

Reference local server for ANUBIS Core's realistic voice tier. It
implements exactly the contract the Rust client (`src/tts/realistic.rs`)
speaks, wrapping a realistic multilingual model that is strong in
Arabic. Everything runs on your machine: no hosted service, no API key.

```
POST /v1/audio/speech
{"text": "...", "voice": "ar_EG-rough-deep-male", "language": "ar",
 "model": "chatterbox", "format": "wav"}        ->  WAV bytes

GET  /healthz     -> {"status": "ok", "backend": ..., "model_loaded": ...}
GET  /v1/voices   -> presets with reference-file status
```

Errors are JSON (`{"error": {"code": ..., "message": ...}}`) with clean
4xx codes for unknown voice, missing reference, unsupported
language/format, empty or overlong text, and model/backend mismatch;
503 when the backend package or model is unavailable.

## Backends

| Backend | License | Notes |
|---|---|---|
| `chatterbox` (default) | MIT | Chatterbox Multilingual; recommended |
| `xtts-v2` | CPML — **non-commercial** | Coqui XTTS-v2 weights |
| `fake` | — | **Test only.** Returns a tone, not speech. For contract tests. |

Model weights are **not bundled**; they download from upstream on first
synthesis and stay on your machine under their own licenses. Reference
recordings are also yours to supply — see
[`references/README.md`](references/README.md). Real-model voice quality
depends on your hardware, model, and reference recording; it is not
verified by this repo's tests (which run against the fake backend).

## Run it

```bash
cd sidecars/realistic-tts
# 1. Add a reference recording you own (5-15 s, clean, matching language):
#    references/ar_EG-rough-deep-male.wav
# 2. Start the sidecar (creates .venv-chatterbox on first run):
./run.sh
#    XTTS-v2 instead:  BACKEND=xtts-v2 ./run.sh
```

Or manually:

```bash
python3 -m venv .venv-chatterbox
.venv-chatterbox/bin/pip install -r requirements-chatterbox.txt
.venv-chatterbox/bin/python server.py --backend chatterbox   # 127.0.0.1:8020
```

Then point ANUBIS Core at it (keep the model name in sync with the
backend):

```bash
export ANUBIS_REALISTIC_TTS_URL="http://127.0.0.1:8020"
export ANUBIS_REALISTIC_TTS_MODEL="chatterbox"   # or "xtts-v2"
```

Smoke test:

```bash
curl -s http://127.0.0.1:8020/healthz
curl -s http://127.0.0.1:8020/v1/voices
curl -s -X POST http://127.0.0.1:8020/v1/audio/speech \
  -H 'Content-Type: application/json' \
  -d '{"text":"Hello, this is a test.","voice":"en_US-rough-deep-male","language":"en","model":"chatterbox","format":"wav"}' \
  -o test.wav
```

If the sidecar is down or a reference is missing, ANUBIS automatically
falls back to the preset's Piper voice.

## Configuration

Environment variables (see [`.env.example`](.env.example)) or a JSON
file (`cp config.example.json config.json`, pass `--config config.json`
or set `REALISTIC_TTS_CONFIG`). Environment variables win.

| Variable | Default | Purpose |
|---|---|---|
| `REALISTIC_TTS_BACKEND` | `chatterbox` | `chatterbox` \| `xtts-v2` \| `fake` (test only) |
| `REALISTIC_TTS_HOST` / `REALISTIC_TTS_PORT` | `127.0.0.1` / `8020` | Bind address |
| `REALISTIC_TTS_DEVICE` | `auto` | `auto` \| `cpu` \| `cuda` |
| `REALISTIC_TTS_REF_<PRESET>` | `references/<preset>.wav` | Reference WAV per preset |
| `REALISTIC_TTS_MAX_TEXT_CHARS` | `1000` | Per-request text limit |

## Security

The sidecar binds **loopback only** and refuses non-loopback binds
unless `REALISTIC_TTS_ALLOW_NON_LOOPBACK=1` is set explicitly. There is
no authentication: anyone who can reach the port can synthesize speech
in your configured voices. Keep it on loopback.

Synthesis is serialized behind a lock (one model instance), request
bodies and text length are capped, and no shell is ever invoked.

## Tests

Standard library only — no model, no downloads:

```bash
cd sidecars/realistic-tts
python3 -m unittest discover -s tests -v
python3 server.py --help
```
