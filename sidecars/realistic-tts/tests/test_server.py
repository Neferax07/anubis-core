"""Stdlib-only tests for the realistic-TTS sidecar.

Run from sidecars/realistic-tts/:
    python3 -m unittest discover -s tests -v
No model, no network beyond loopback, no third-party packages.
"""

import json
import sys
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import server as sidecar  # noqa: E402


def request(port, method, path, payload=None):
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}{path}",
        data=data,
        method=method,
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            return resp.status, resp.headers.get_content_type(), resp.read()
    except urllib.error.HTTPError as err:
        return err.code, err.headers.get_content_type(), err.read()


class ServerCase(unittest.TestCase):
    backend = "fake"

    @classmethod
    def setUpClass(cls):
        config = sidecar.Config(backend=cls.backend)
        cls.httpd = sidecar.make_server("127.0.0.1", 0, config)
        cls.port = cls.httpd.server_address[1]
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()

    def speech(self, **overrides):
        payload = {
            "text": "Hello from the sidecar test.",
            "voice": "ar_EG-rough-deep-male",
            "language": "ar",
            "model": "chatterbox",
            "format": "wav",
        }
        payload.update(overrides)
        return request(self.port, "POST", "/v1/audio/speech", payload)


class TestFakeBackend(ServerCase):
    def test_healthz(self):
        status, ctype, body = request(self.port, "GET", "/healthz")
        self.assertEqual(status, 200)
        data = json.loads(body)
        self.assertEqual(data["status"], "ok")
        self.assertEqual(data["backend"], "fake")
        self.assertIn("ar_EG-rough-deep-male", data["voices"])

    def test_voices_lists_all_presets(self):
        status, _, body = request(self.port, "GET", "/v1/voices")
        self.assertEqual(status, 200)
        ids = [v["id"] for v in json.loads(body)["voices"]]
        self.assertEqual(
            sorted(ids),
            [
                "ar_EG-rough-deep-male",
                "ar_EG-warm-female",
                "ar_EG-warm-male",
                "en_US-rough-deep-male",
            ],
        )

    def test_speech_returns_valid_wav(self):
        status, ctype, body = self.speech()
        self.assertEqual(status, 200)
        self.assertEqual(ctype, "audio/wav")
        self.assertGreater(len(body), 44)
        self.assertEqual(body[0:4], b"RIFF")
        self.assertEqual(body[8:12], b"WAVE")

    def test_unknown_voice_is_400(self):
        status, _, body = self.speech(voice="nope")
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "unknown_voice")

    def test_bad_format_is_400(self):
        status, _, body = self.speech(format="mp3")
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "unsupported_format")

    def test_bad_language_is_400(self):
        status, _, body = self.speech(language="xx")
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "unsupported_language")

    def test_empty_text_is_400(self):
        status, _, body = self.speech(text="   ")
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "empty_text")

    def test_overlong_text_is_400(self):
        status, _, body = self.speech(text="a" * 1001)
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "text_too_long")

    def test_unknown_route_is_404(self):
        status, _, _ = request(self.port, "GET", "/nope")
        self.assertEqual(status, 404)


class TestMissingReference(ServerCase):
    # Real backend, but no reference files exist in a fresh checkout and
    # the reference check runs before any heavy import, so this needs no
    # model dependencies.
    backend = "chatterbox"

    def test_missing_reference_is_clear_400(self):
        status, _, body = self.speech()
        self.assertEqual(status, 400)
        error = json.loads(body)["error"]
        self.assertEqual(error["code"], "missing_reference")
        self.assertIn("ar_EG-rough-deep-male", error["message"])

    def test_model_mismatch_is_400(self):
        status, _, body = self.speech(model="xtts-v2")
        self.assertEqual(status, 400)
        self.assertEqual(json.loads(body)["error"]["code"], "model_mismatch")


class TestBindGuard(unittest.TestCase):
    def test_loopback_allowed(self):
        sidecar.validate_bind("127.0.0.1", allow_non_loopback=False)
        sidecar.validate_bind("localhost", allow_non_loopback=False)
        sidecar.validate_bind("::1", allow_non_loopback=False)

    def test_non_loopback_refused_by_default(self):
        with self.assertRaises(ValueError):
            sidecar.validate_bind("0.0.0.0", allow_non_loopback=False)
        with self.assertRaises(ValueError):
            sidecar.validate_bind("192.168.1.10", allow_non_loopback=False)

    def test_non_loopback_allowed_only_with_explicit_flag(self):
        sidecar.validate_bind("0.0.0.0", allow_non_loopback=True)


if __name__ == "__main__":
    unittest.main()
