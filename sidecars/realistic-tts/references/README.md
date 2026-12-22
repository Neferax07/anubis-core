# Reference recordings (you supply these)

This folder ships empty on purpose. ANUBIS Core bundles **no voice
recordings**: each preset is cloned from a short reference WAV that you
provide and have the rights to use — your own voice, a hired voice
actor, or a permissively licensed sample. Cloning a real person's voice
without their consent may violate law and platform policy. Don't.

## What to record

- **5–15 seconds** of clean speech per preset (longer is not better).
- One speaker, no music, no background noise, no reverb if you can avoid it.
- Speak in the preset's language and character: for
  `ar_EG-rough-deep-male`, a rough, deep Egyptian male voice speaking
  Egyptian Arabic; the reference *is* the voice, so record the character
  you want out.
- WAV, mono, 16-bit PCM, 22050 Hz or higher. Convert with ffmpeg if
  needed: `ffmpeg -i in.m4a -ac 1 -ar 24000 out.wav`

## File names (defaults)

| Preset | Default file |
|---|---|
| `ar_EG-rough-deep-male` | `references/ar_EG-rough-deep-male.wav` |
| `ar_EG-warm-male` | `references/ar_EG-warm-male.wav` |
| `ar_EG-warm-female` | `references/ar_EG-warm-female.wav` |
| `en_US-rough-deep-male` | `references/en_US-rough-deep-male.wav` |

You only need references for the presets you actually use; the rest
return a clear `missing_reference` error and ANUBIS falls back to Piper.
Custom paths: set the matching `REALISTIC_TTS_REF_*` environment
variable or use `config.json` (see `../config.example.json`).

Everything in this folder except this README and `.gitkeep` is
gitignored, so your recordings are never committed by accident.
