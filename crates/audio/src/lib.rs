//! Microphone capture. Audio leaves this crate as mono `f32` samples at the
//! device's own sample rate; resampling is the consumer's job.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// The default input device, capturing for as long as this value lives.
///
/// Not `Send`: open it on the thread that will read from it.
pub struct Mic {
    name: String,
    sample_rate: u32,
    chunks: Receiver<Vec<f32>>,
    _stream: cpal::Stream,
}

impl Mic {
    pub fn open() -> Result<Self> {
        let device = cpal::default_host().default_input_device().context("no microphone found")?;
        let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "microphone".into());
        let config = device.default_input_config().with_context(|| format!("{name}: no usable input format"))?;
        let sample_rate = config.sample_rate();
        let channels = config.channels() as usize;

        // The audio callback only downmixes and hands off; all real work
        // happens on the reading thread.
        let (tx, chunks) = mpsc::channel();
        let on_error = |err| eprintln!("microphone: {err}");
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                config.into(),
                move |data: &[f32], _: &_| {
                    let _ = tx.send(downmix(data, channels, |s| s));
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                config.into(),
                move |data: &[i16], _: &_| {
                    let _ = tx.send(downmix(data, channels, |s| s as f32 / 32768.0));
                },
                on_error,
                None,
            ),
            other => bail!("{name}: unsupported sample format {other:?}"),
        }
        .with_context(|| format!("could not open {name}"))?;
        stream.play().with_context(|| format!("could not start {name}"))?;

        Ok(Self { name, sample_rate, chunks, _stream: stream })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The next chunk of audio, or `None` if nothing arrived within `timeout`.
    pub fn read(&self, timeout: Duration) -> Result<Option<Vec<f32>>> {
        match self.chunks.recv_timeout(timeout) {
            Ok(chunk) => Ok(Some(chunk)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => bail!("{} stopped delivering audio", self.name),
        }
    }
}

fn downmix<T: Copy>(data: &[T], channels: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
    data.chunks(channels).map(|frame| frame.iter().map(|&s| to_f32(s)).sum::<f32>() / channels as f32).collect()
}

/// Loudness of a chunk on a 0 to 1 scale suited to a level meter: 0 is
/// -60 dB or quieter, 1 is full scale.
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_is_averaged_to_mono() {
        assert_eq!(downmix(&[1.0, 0.0, 0.5, 0.5], 2, |s| s), vec![0.5, 0.5]);
    }

    #[test]
    fn level_runs_from_silence_to_full_scale() {
        assert_eq!(level(&[0.0; 64]), 0.0);
        assert_eq!(level(&[1.0; 64]), 1.0);
        let quiet = level(&[0.01; 64]); // -40 dB
        assert!((quiet - 1.0 / 3.0).abs() < 0.01, "{quiet}");
    }
}
