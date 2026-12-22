#!/usr/bin/env python3
"""Reference realistic-TTS sidecar for ANUBIS Core.

Implements the contract used by ``src/tts/realistic.rs``:

    POST /v1/audio/speech
    {"text": "...", "voice": "ar_EG-rough-deep-male", "language": "ar",
     "model": "chatterbox", "format": "wav"}  ->  WAV bytes

    GET  /healthz      -> JSON status (never loads the model)
    GET  /v1/voices    -> JSON preset list and reference-file status

Backends (heavy dependencies are imported lazily, on first synthesis):

- ``chatterbox`` (default): Chatterbox Multilingual, MIT-licensed.
- ``xtts-v2``: Coqui XTTS-v2. Weights are CPML-licensed (non-commercial).
- ``fake``: TEST ONLY. Generates a short tone with the standard library so
  the HTTP contract can be verified without a model. Never use it as a
  production voice; it does not speak.

No model weights and no reference recordings are bundled. The operator
supplies both, under their own licenses and rights. The server binds to
loopback only unless REALISTIC_TTS_ALLOW_NON_LOOPBACK=1 is set explicitly
(unsafe: there is no authentication; anyone who can reach the port can
synthesize speech in the configured voices).
"""

from __future__ import annotations

import argparse
import io
import ipaddress
import json
import math
import os
import struct
import sys
import tempfile
import threading
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent

# Preset id -> (language sent by the Rust client, env var for its reference
# WAV, default reference filename under references/).
PRESETS: dict[str, dict[str, str]] = {
    "ar_EG-rough-deep-male": {
        "language": "ar",
        "env": "REALISTIC_TTS_REF_AR_EG_ROUGH_DEEP_MALE",
        "default_file": "ar_EG-rough-deep-male.wav",
        "description": "Rough, deep Egyptian male",
    },
    "ar_EG-warm-male": {
        "language": "ar",
        "env": "REALISTIC_TTS_REF_AR_EG_WARM_MALE",
        "default_file": "ar_EG-warm-male.wav",
        "description": "Warm Egyptian male",
    },
    "ar_EG-warm-female": {
        "language": "ar",
        "env": "REALISTIC_TTS_REF_AR_EG_WARM_FEMALE",
        "default_file": "ar_EG-warm-female.wav",
        "description": "Warm Egyptian female",
    },
    "en_US-rough-deep-male": {
        "language": "en",
        "env": "REALISTIC_TTS_REF_EN_US_ROUGH_DEEP_MALE",
        "default_file": "en_US-rough-deep-male.wav",
        "description": "Rough, deep American male",
    },
}

BACKENDS = ("chatterbox", "xtts-v2", "fake")
# Model names accepted in the request "model" field, per backend. The Rust
# client sends ANUBIS_REALISTIC_TTS_MODEL; keep it in sync with the backend.
MODEL_ALIASES: dict[str, set[str]] = {
    "chatterbox": {"chatterbox", "chatterbox-multilingual"},
    "xtts-v2": {"xtts-v2", "xtts_v2", "xtts"},
    "fake": {"fake", "chatterbox", "xtts-v2"},
}
# Languages both real backends cover for ANUBIS presets. Anything else is a
# clean 400 instead of a model-side crash.
SUPPORTED_LANGUAGES = {"ar", "en", "it", "fr", "es", "de", "pt", "ru", "hi", "tr"}

MAX_BODY_BYTES = 64 * 1024
DEFAULT_MAX_TEXT_CHARS = 1000


class ApiError(Exception):
    def __init__(self, status: int, code: str, message: str) -> None:
        super().__init__(message)
        self.status = status
        self.code = code
        self.message = message


def is_loopback_host(host: str) -> bool:
    if host in ("localhost", ""):
        return host == "localhost"
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def validate_bind(host: str, allow_non_loopback: bool) -> None:
    """Refuse non-loopback binds unless explicitly opted in (unsafe)."""
    if not is_loopback_host(host) and not allow_non_loopback:
        raise ValueError(
            f"refusing to bind non-loopback host {host!r}: this sidecar has "
            "no authentication. Bind 127.0.0.1, or set "
            "REALISTIC_TTS_ALLOW_NON_LOOPBACK=1 if you really mean it."
        )


class Config:
    def __init__(
        self,
        backend: str = "chatterbox",
        device: str = "auto",
        references: dict[str, Path] | None = None,
        max_text_chars: int = DEFAULT_MAX_TEXT_CHARS,
    ) -> None:
        if backend not in BACKENDS:
            raise ValueError(f"unknown backend {backend!r}; choose one of {BACKENDS}")
        self.backend = backend
        self.device = device
        self.max_text_chars = max_text_chars
        self.references: dict[str, Path] = {}
        for preset, meta in PRESETS.items():
            if references and preset in references:
                self.references[preset] = Path(references[preset])
            else:
                self.references[preset] = HERE / "references" / meta["default_file"]

    @classmethod
    def from_env_and_file(cls, config_path: str | None = None) -> "Config":
        """Build config from an optional JSON file, overridden by env vars.

        JSON shape: {"backend": "chatterbox", "device": "auto",
                     "voices": {"ar_EG-rough-deep-male": "references/x.wav"}}
        Relative voice paths resolve against the config file's directory
        (or this sidecar directory when no file is given).
        """
        data: dict = {}
        base = HERE
        path = config_path or os.environ.get("REALISTIC_TTS_CONFIG")
        if path:
            cfg_file = Path(path)
            data = json.loads(cfg_file.read_text(encoding="utf-8"))
            base = cfg_file.resolve().parent
        voices = data.get("voices", {}) if isinstance(data, dict) else {}
        references: dict[str, Path] = {}
        for preset, meta in PRESETS.items():
            raw = os.environ.get(meta["env"]) or voices.get(preset)
            if raw:
                p = Path(raw)
                references[preset] = p if p.is_absolute() else base / p
        return cls(
            backend=os.environ.get("REALISTIC_TTS_BACKEND", data.get("backend", "chatterbox")),
            device=os.environ.get("REALISTIC_TTS_DEVICE", data.get("device", "auto")),
            references=references,
            max_text_chars=int(
                os.environ.get(
                    "REALISTIC_TTS_MAX_TEXT_CHARS",
                    data.get("max_text_chars", DEFAULT_MAX_TEXT_CHARS),
                )
            ),
        )


def _resolve_device(requested: str) -> str:
    if requested != "auto":
        return requested
    try:
        import torch

        return "cuda" if torch.cuda.is_available() else "cpu"
    except Exception:
        return "cpu"


class Synthesizer:
    """One model instance, serialized: realistic TTS models are not safe
    for concurrent generation, and a second copy would double VRAM use."""

    def __init__(self, config: Config) -> None:
        self.config = config
        self._lock = threading.Lock()
        self._model = None

    @property
    def model_loaded(self) -> bool:
        return self._model is not None or self.config.backend == "fake"

    def synthesize(self, text: str, voice: str, language: str) -> bytes:
        reference = self.config.references[voice]
        if self.config.backend != "fake" and not reference.is_file():
            raise ApiError(
                400,
                "missing_reference",
                f"reference recording for voice {voice!r} not found at "
                f"{reference}. Add a WAV you own or have rights to "
                f"(see references/README.md) or set {PRESETS[voice]['env']}.",
            )
        with self._lock:
            if self.config.backend == "fake":
                return _fake_wav(text)
            if self.config.backend == "chatterbox":
                return self._chatterbox(text, language, reference)
            return self._xtts(text, language, reference)

    def _chatterbox(self, text: str, language: str, reference: Path) -> bytes:
        try:
            import torchaudio
            from chatterbox.mtl_tts import ChatterboxMultilingualTTS
        except Exception as exc:  # ImportError and friends
            raise ApiError(
                503,
                "backend_unavailable",
                "chatterbox backend is not installed. Run: "
                "pip install -r requirements-chatterbox.txt "
                f"(import error: {exc})",
            ) from exc
        try:
            if self._model is None:
                self._model = ChatterboxMultilingualTTS.from_pretrained(
                    device=_resolve_device(self.config.device)
                )
            wav = self._model.generate(
                text, language_id=language, audio_prompt_path=str(reference)
            )
            with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
                tmp_path = Path(tmp.name)
            try:
                torchaudio.save(str(tmp_path), wav, self._model.sr)
                return tmp_path.read_bytes()
            finally:
                tmp_path.unlink(missing_ok=True)
        except ApiError:
            raise
        except Exception as exc:
            raise ApiError(503, "synthesis_failed", f"chatterbox synthesis failed: {exc}") from exc

    def _xtts(self, text: str, language: str, reference: Path) -> bytes:
        try:
            from TTS.api import TTS
        except Exception as exc:
            raise ApiError(
                503,
                "backend_unavailable",
                "xtts-v2 backend is not installed. Run: "
                "pip install -r requirements-xtts.txt "
                f"(import error: {exc})",
            ) from exc
        try:
            if self._model is None:
                self._model = TTS(
                    "tts_models/multilingual/multi-dataset/xtts_v2"
                ).to(_resolve_device(self.config.device))
            with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
                tmp_path = Path(tmp.name)
            try:
                self._model.tts_to_file(
                    text=text,
                    file_path=str(tmp_path),
                    speaker_wav=[str(reference)],
                    language=language,
                )
                return tmp_path.read_bytes()
            finally:
                tmp_path.unlink(missing_ok=True)
        except ApiError:
            raise
        except Exception as exc:
            raise ApiError(503, "synthesis_failed", f"xtts-v2 synthesis failed: {exc}") from exc


def _fake_wav(text: str) -> bytes:
    """TEST ONLY: a short sine tone whose length scales with the text."""
    sample_rate = 24000
    seconds = min(2.0, 0.25 + 0.02 * len(text))
    frames = int(sample_rate * seconds)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(sample_rate)
        samples = b"".join(
            struct.pack("<h", int(6000 * math.sin(2 * math.pi * 160 * i / sample_rate)))
            for i in range(frames)
        )
        wav.writeframes(samples)
    return buf.getvalue()


def validate_request(payload: object, config: Config) -> tuple[str, str, str]:
    """Validate a speech request; returns (text, voice, language)."""
    if not isinstance(payload, dict):
        raise ApiError(400, "bad_request", "request body must be a JSON object")
    text = payload.get("text")
    if not isinstance(text, str) or not text.strip():
        raise ApiError(400, "empty_text", "field 'text' must be a non-empty string")
    text = text.strip()
    if len(text) > config.max_text_chars:
        raise ApiError(
            400,
            "text_too_long",
            f"text is {len(text)} characters; limit is {config.max_text_chars} "
            "(REALISTIC_TTS_MAX_TEXT_CHARS). Split long replies into sentences.",
        )
    voice = payload.get("voice")
    if voice not in PRESETS:
        raise ApiError(
            400,
            "unknown_voice",
            f"unknown voice {voice!r}; known presets: {sorted(PRESETS)}",
        )
    fmt = payload.get("format", "wav")
    if fmt != "wav":
        raise ApiError(400, "unsupported_format", f"format {fmt!r} is not supported; use 'wav'")
    language = payload.get("language") or PRESETS[voice]["language"]
    if language not in SUPPORTED_LANGUAGES:
        raise ApiError(
            400,
            "unsupported_language",
            f"language {language!r} is not supported; supported: {sorted(SUPPORTED_LANGUAGES)}",
        )
    model = payload.get("model")
    if model is not None and model not in MODEL_ALIASES[config.backend]:
        raise ApiError(
            400,
            "model_mismatch",
            f"request model {model!r} does not match this sidecar's backend "
            f"{config.backend!r}. Set ANUBIS_REALISTIC_TTS_MODEL={config.backend} "
            "or restart the sidecar with the matching backend.",
        )
    return text, voice, language


def make_handler(synth: Synthesizer) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        server_version = "anubis-realistic-tts/1.0"

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002
            sys.stderr.write("%s - %s\n" % (self.address_string(), format % args))

        def _json(self, status: int, obj: dict) -> None:
            body = json.dumps(obj).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def _error(self, err: ApiError) -> None:
            self._json(err.status, {"error": {"code": err.code, "message": err.message}})

        def do_GET(self) -> None:
            if self.path == "/healthz":
                self._json(
                    200,
                    {
                        "status": "ok",
                        "backend": synth.config.backend,
                        "model_loaded": synth.model_loaded,
                        "voices": sorted(PRESETS),
                    },
                )
            elif self.path == "/v1/voices":
                self._json(
                    200,
                    {
                        "backend": synth.config.backend,
                        "voices": [
                            {
                                "id": preset,
                                "language": meta["language"],
                                "description": meta["description"],
                                "reference": str(synth.config.references[preset]),
                                "reference_exists": synth.config.references[preset].is_file(),
                            }
                            for preset, meta in PRESETS.items()
                        ],
                    },
                )
            else:
                self._error(ApiError(404, "not_found", f"no route for GET {self.path}"))

        def do_POST(self) -> None:
            if self.path != "/v1/audio/speech":
                self._error(ApiError(404, "not_found", f"no route for POST {self.path}"))
                return
            try:
                length = int(self.headers.get("Content-Length") or 0)
            except ValueError:
                length = 0
            if length <= 0:
                self._error(ApiError(400, "bad_request", "missing request body"))
                return
            if length > MAX_BODY_BYTES:
                self._error(
                    ApiError(413, "body_too_large", f"body exceeds {MAX_BODY_BYTES} bytes")
                )
                return
            try:
                payload = json.loads(self.rfile.read(length).decode("utf-8"))
                text, voice, language = validate_request(payload, synth.config)
                audio = synth.synthesize(text, voice, language)
            except ApiError as err:
                self._error(err)
                return
            except (ValueError, UnicodeDecodeError) as err:
                self._error(ApiError(400, "bad_json", f"invalid JSON body: {err}"))
                return
            self.send_response(200)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Content-Length", str(len(audio)))
            self.end_headers()
            self.wfile.write(audio)

    return Handler


def make_server(host: str, port: int, config: Config) -> ThreadingHTTPServer:
    return ThreadingHTTPServer((host, port), make_handler(Synthesizer(config)))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="ANUBIS Core reference realistic-TTS sidecar (loopback only by default)."
    )
    parser.add_argument("--host", default=os.environ.get("REALISTIC_TTS_HOST", "127.0.0.1"))
    parser.add_argument(
        "--port", type=int, default=int(os.environ.get("REALISTIC_TTS_PORT", "8020"))
    )
    parser.add_argument("--backend", choices=BACKENDS, default=None,
                        help="default: REALISTIC_TTS_BACKEND or chatterbox. "
                             "'fake' is test-only and does not speak.")
    parser.add_argument("--device", default=None, help="auto (default), cpu, or cuda")
    parser.add_argument("--config", default=None, help="path to a JSON config file")
    args = parser.parse_args(argv)

    allow_non_loopback = os.environ.get("REALISTIC_TTS_ALLOW_NON_LOOPBACK") == "1"
    try:
        validate_bind(args.host, allow_non_loopback)
        config = Config.from_env_and_file(args.config)
        if args.backend:
            config.backend = args.backend
        if args.device:
            config.device = args.device
    except (ValueError, OSError, json.JSONDecodeError) as err:
        print(f"error: {err}", file=sys.stderr)
        return 2
    if allow_non_loopback and not is_loopback_host(args.host):
        print(
            "WARNING: binding a non-loopback address with no authentication. "
            "Anyone who can reach this port can synthesize speech.",
            file=sys.stderr,
        )
    if config.backend == "fake":
        print("WARNING: fake backend is TEST ONLY; it returns a tone, not speech.",
              file=sys.stderr)
    server = make_server(args.host, args.port, config)
    print(f"realistic-tts sidecar: backend={config.backend} "
          f"listening on http://{args.host}:{args.port} (model loads on first request)")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
