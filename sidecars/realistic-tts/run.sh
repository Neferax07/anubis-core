#!/usr/bin/env bash
# Start the realistic-TTS sidecar with a dedicated virtual environment.
# Usage:
#   ./run.sh                 # chatterbox backend (default)
#   BACKEND=xtts-v2 ./run.sh # XTTS-v2 backend (CPML, non-commercial)
# The venv is created on first run; model weights download on first
# synthesis and stay on this machine. Binds 127.0.0.1:8020 by default.
set -euo pipefail
cd "$(dirname "$0")"

BACKEND="${BACKEND:-${REALISTIC_TTS_BACKEND:-chatterbox}}"
VENV=".venv-${BACKEND}"

if [ "$BACKEND" = "fake" ]; then
  echo "fake backend is TEST ONLY (returns a tone, not speech)" >&2
  exec python3 server.py --backend fake "$@"
fi

if [ ! -x "$VENV/bin/python" ]; then
  python3 -m venv "$VENV"
  "$VENV/bin/pip" install --upgrade pip
  "$VENV/bin/pip" install -r "requirements-${BACKEND}.txt"
fi

exec "$VENV/bin/python" server.py --backend "$BACKEND" "$@"
