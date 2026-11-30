use std::path::Path;

use anyhow::{Context, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsModelConfig,
};

use crate::Models;

/// Synthesized audio, mono.
pub struct Speech {
    pub samples: Vec<f32>,
    pub sample_rate: i32,
}

impl Speech {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate as f32
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let saved = sherpa_onnx::write(&path.to_string_lossy(), &self.samples, self.sample_rate);
        anyhow::ensure!(saved, "could not write {}", path.display());
        Ok(())
    }
}

/// Reads text aloud with Kokoro.
///
/// Text is converted to phonemes by piper-phonemize (espeak-ng) first.
/// sherpa-onnx's own dictionary lookup silently drops every word, number and
/// symbol it doesn't know, which is unusable for reading out search results.
pub struct Voice {
    tts: OfflineTts,
}

impl Voice {
    pub fn new(models: &Models) -> Result<Self> {
        let dir = Path::new(Models::VOICE);
        let config = OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                kokoro: OfflineTtsKokoroModelConfig {
                    model: Some(models.file(dir.join("model.onnx"))?),
                    voices: Some(models.file(dir.join("voices.bin"))?),
                    tokens: Some(models.file(dir.join("tokens.txt"))?),
                    ..Default::default()
                },
                num_threads: 4,
                ..Default::default()
            },
            ..Default::default()
        };
        Ok(Self { tts: OfflineTts::create(&config).context("could not create the voice")? })
    }

    /// How many voices the model offers; valid voice numbers are below this.
    pub fn voices(&self) -> i32 {
        self.tts.num_speakers()
    }

    /// Synthesize `text`. Returns `None` if there is nothing pronounceable in it.
    pub fn speak(&self, text: &str, voice: i32) -> Option<Speech> {
        let phonemes = piper_phonemize::phonemize(text, "en-us")?;
        let sentences: Vec<Vec<i32>> = (0..phonemes.num_sentences())
            .filter_map(|i| phonemes.get_phonemes(i))
            .filter(|sentence| !sentence.is_empty())
            .collect();
        if sentences.is_empty() {
            return None;
        }
        let config = GenerationConfig { sid: voice, phoneme_codepoints: Some(sentences), ..Default::default() };
        // The text argument is ignored when phonemes are supplied.
        let audio = self.tts.generate_with_config("", &config, None::<fn(&[f32], f32) -> bool>)?;
        Some(Speech { samples: audio.samples().to_vec(), sample_rate: audio.sample_rate() })
    }
}
