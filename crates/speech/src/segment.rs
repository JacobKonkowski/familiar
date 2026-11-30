use anyhow::{Context, Result};
use sherpa_onnx::{LinearResampler, SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::{Models, SAMPLE_RATE};

const WINDOW: usize = 512;

/// Cuts a continuous audio stream into utterances: stretches of speech
/// bounded by silence.
pub struct Segmenter {
    vad: VoiceActivityDetector,
    resampler: LinearResampler,
    pending: Vec<f32>,
}

impl Segmenter {
    /// `input_rate` is the rate of the audio that will be fed in.
    /// `end_silence` is how many seconds of quiet end an utterance.
    pub fn new(models: &Models, input_rate: i32, end_silence: f32) -> Result<Self> {
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(models.file(Models::VAD)?),
                threshold: 0.5,
                min_silence_duration: end_silence,
                min_speech_duration: 0.25,
                window_size: WINDOW as i32,
                max_speech_duration: 30.0,
            },
            sample_rate: SAMPLE_RATE,
            num_threads: 1,
            ..Default::default()
        };
        Ok(Self {
            vad: VoiceActivityDetector::create(&config, 60.0).context("could not create the voice activity detector")?,
            resampler: LinearResampler::create(input_rate, SAMPLE_RATE).context("could not create a resampler")?,
            pending: Vec::new(),
        })
    }

    /// Feed the next audio. Returns every utterance that just ended, as
    /// samples at [`SAMPLE_RATE`].
    pub fn accept(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        self.pending.extend(self.resampler.resample(samples, false));
        let whole = self.pending.len() / WINDOW * WINDOW;
        for window in self.pending[..whole].chunks_exact(WINDOW) {
            self.vad.accept_waveform(window);
        }
        self.pending.drain(..whole);

        let mut finished = Vec::new();
        while let Some(segment) = self.vad.front() {
            finished.push(segment.samples().to_vec());
            drop(segment);
            self.vad.pop();
        }
        finished
    }

    /// Whether someone is speaking right now.
    pub fn speaking(&self) -> bool {
        self.vad.detected()
    }

    /// Forget any speech in progress.
    pub fn reset(&mut self) {
        self.vad.reset();
        self.resampler.reset();
        self.pending.clear();
    }
}
