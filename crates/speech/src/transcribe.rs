use std::path::Path;

use anyhow::{Context, Result};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};

use crate::{Models, SAMPLE_RATE};

/// Turns one finished utterance into text.
pub struct Transcriber {
    recognizer: OfflineRecognizer,
}

impl Transcriber {
    pub fn new(models: &Models) -> Result<Self> {
        let dir = Path::new(Models::TRANSCRIBE);
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.moonshine.encoder = Some(models.file(dir.join("encoder_model.ort"))?);
        config.model_config.moonshine.merged_decoder = Some(models.file(dir.join("decoder_model_merged.ort"))?);
        config.model_config.tokens = Some(models.file(dir.join("tokens.txt"))?);
        config.model_config.num_threads = 4;
        Ok(Self { recognizer: OfflineRecognizer::create(&config).context("could not create the transcriber")? })
    }

    /// `samples` must be at [`SAMPLE_RATE`].
    pub fn transcribe(&self, samples: &[f32]) -> String {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(SAMPLE_RATE, samples);
        self.recognizer.decode(&stream);
        stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default()
    }
}
