use crate::error::Result;
use crate::tts::engine::TtsEngine;
use std::path::PathBuf;

/// Routes synthesis requests across a chain of TTS engines
/// (realistic sidecar -> Kokoro -> Piper, as configured in main).
/// Engines that claim the voice are tried in order; if one fails (for
/// example the realistic sidecar is not running) the next engine gets its
/// chance, and realistic presets finally fall back to their fast Piper
/// voice so the teacher still speaks.
pub struct TtsRouter {
    engines: Vec<Box<dyn TtsEngine>>,
}

impl TtsRouter {
    pub fn new(engines: Vec<Box<dyn TtsEngine>>) -> Self {
        Self { engines }
    }

    async fn try_engines(&self, text: &str, voice_id: &str) -> Result<PathBuf> {
        let mut last_err = None;
        let mut claimed = false;
        for engine in &self.engines {
            if engine.available_voices().iter().any(|v| v.id == voice_id) {
                claimed = true;
                match engine.synthesize_wav(text, voice_id).await {
                    Ok(path) => return Ok(path),
                    Err(e) => last_err = Some(e),
                }
            }
        }
        if claimed {
            return Err(last_err.expect("claimed engine must have produced an error"));
        }
        // No engine reported the voice as available. If we have engines at
        // all, let the first one attempt it (it may still resolve an
        // alias); a router with no engines cannot synthesize anything.
        self.engines
            .first()
            .ok_or_else(|| crate::error::AnubisError::Tts("no TTS engine configured".into()))?
            .synthesize_wav(text, voice_id)
            .await
    }

    pub async fn synthesize_wav(&self, text: &str, voice_id: &str) -> Result<PathBuf> {
        match self.try_engines(text, voice_id).await {
            Ok(path) => Ok(path),
            Err(e) => match crate::tts::voices::fallback_voice_id(voice_id) {
                Some(fallback) if fallback != voice_id => {
                    tracing::warn!(
                        "voice {voice_id} failed ({e}); falling back to Piper voice {fallback}"
                    );
                    self.try_engines(text, fallback).await
                }
                _ => Err(e),
            },
        }
    }
}
