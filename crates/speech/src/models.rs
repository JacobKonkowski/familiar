use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

/// The folder of downloaded model files (see `scripts/fetch-models.ps1`).
#[derive(Clone, Debug)]
pub struct Models {
    dir: PathBuf,
}

impl Models {
    pub const WAKE: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01";
    pub const TRANSCRIBE: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";
    pub const VOICE: &str = "kokoro-en-v0_19";
    pub const VAD: &str = "silero_vad.onnx";

    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The path to a model file, as the string sherpa-onnx wants.
    pub(crate) fn file(&self, relative: impl AsRef<Path>) -> Result<String> {
        let path = self.dir.join(relative);
        if !path.exists() {
            bail!("missing model file {} (run scripts/fetch-models.ps1)", path.display());
        }
        Ok(path.to_string_lossy().into_owned())
    }
}
