use crate::error::{AnubisError, Result};
use crate::tts::voices::VoiceMeta;
use async_trait::async_trait;
use std::path::PathBuf;

/// Realistic-voice TTS via a LOCAL HTTP sidecar, following the same pattern
/// as the Kokoro and whisper sidecars. The sidecar wraps a realistic
/// neural model that is strong in Arabic (Chatterbox by default;
/// XTTS-v2 is an optional non-commercial alternative),
/// which Kokoro does not cover and Piper only covers robotically.
///
/// Why a sidecar instead of bundling a model: realistic models are large,
/// their weights carry their own licenses, and the best Egyptian voice
/// comes from a reference recording the user owns. ANUBIS therefore ships
/// the client and the voice presets, never copyrighted weights or voices.
/// The user installs the model + a reference WAV they have the rights to
/// (their own voice, a hired voice actor, or a permissively licensed
/// sample) on their own machine. See README "Realistic voices".
///
/// Sidecar contract (loopback only is enforced by the operator; the
/// default config leaves this disabled):
///   POST {base_url}/v1/audio/speech
///   { "text": "...", "voice": "<preset id>", "language": "ar",
///     "model": "chatterbox", "format": "wav" }
///   -> WAV bytes
/// The sidecar maps the preset id to its reference recording / speaker
/// embedding, e.g. "ar_EG-rough-deep-male" -> references/rough-deep-male.wav
/// (a rough, deep Egyptian male reference the user supplies).
pub struct RealisticTts {
    base_url: String,
    model: String,
    client: reqwest::Client,
}

/// Preset ids this engine serves. Kept in sync with the catalogue entries
/// in voices.rs (ids starting with the realistic prefixes below).
pub const REALISTIC_VOICE_IDS: &[&str] = &[
    "ar_EG-rough-deep-male",
    "ar_EG-warm-male",
    "ar_EG-warm-female",
    "en_US-rough-deep-male",
];

impl RealisticTts {
    pub fn new(base_url: String, model: String) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(300))
                .build()
                .expect("reqwest client"),
        }
    }

    pub fn serves(voice_id: &str) -> bool {
        REALISTIC_VOICE_IDS.contains(&voice_id)
    }
}

#[async_trait]
impl crate::tts::engine::TtsEngine for RealisticTts {
    fn available_voices(&self) -> Vec<&'static VoiceMeta> {
        crate::tts::voices::VOICES
            .iter()
            .filter(|v| Self::serves(v.id))
            .collect()
    }

    async fn synthesize_wav(&self, text: &str, voice_id: &str) -> Result<PathBuf> {
        let meta = crate::tts::voices::find(voice_id)
            .filter(|_| Self::serves(voice_id))
            .ok_or_else(|| AnubisError::VoiceNotFound(voice_id.to_string()))?;
        let resp = self
            .client
            .post(format!("{}/v1/audio/speech", self.base_url))
            .json(&serde_json::json!({
                "text": text,
                "voice": voice_id,
                "language": meta.lang,
                "model": self.model,
                "format": "wav",
            }))
            .send()
            .await
            .map_err(|e| AnubisError::Tts(format!("realistic tts request: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AnubisError::Tts(format!(
                "realistic tts server {status}: {body}"
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AnubisError::Tts(format!("realistic tts read: {e}")))?;
        if bytes.len() < 44 {
            return Err(AnubisError::Tts("realistic tts returned no audio".into()));
        }
        let out = std::env::temp_dir().join(format!("{}.wav", uuid::Uuid::new_v4()));
        tokio::fs::write(&out, &bytes)
            .await
            .map_err(|e| AnubisError::Tts(format!("realistic tts write: {e}")))?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realistic_presets_exist_in_catalogue() {
        for id in REALISTIC_VOICE_IDS {
            let meta = crate::tts::voices::find(id)
                .unwrap_or_else(|| panic!("preset {id} missing from catalogue"));
            assert!(!meta.lang.is_empty());
        }
        assert!(RealisticTts::serves("ar_EG-rough-deep-male"));
        assert!(!RealisticTts::serves("ar_JO-kareem-medium"));
    }
}
