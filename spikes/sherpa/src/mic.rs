//! Live check: say the wake phrase, then a sentence, and see both detected.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use sherpa_onnx::LinearResampler;

use crate::{WAKE_PHRASES, models, wake};

pub fn run(limit_secs: Option<u64>) {
    let device = cpal::default_host().default_input_device().expect("no microphone found");
    let config = device.default_input_config().expect("no input config");
    let rate = config.sample_rate() as i32;
    let channels = config.channels() as usize;
    println!(
        "microphone: {} ({} Hz, {} ch, {:?})",
        device.description().map(|d| d.name().to_string()).unwrap_or_default(),
        rate,
        channels,
        config.sample_format()
    );

    // Load models before opening the microphone, so no audio piles up meanwhile.
    let tokens = wake::Tokens::load();
    let spotter = models::spotter(&wake::keywords_for(&tokens, WAKE_PHRASES));
    let wake_stream = spotter.create_stream();
    let vad = models::vad();
    let asr = models::moonshine();
    let to_16k = LinearResampler::create(rate, 16000).expect("resampler");

    // The audio callback only downmixes to mono and hands samples to this thread.
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let on_error = |err| eprintln!("audio error: {err}");
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            config.into(),
            move |data: &[f32], _: &_| {
                let _ = tx.send(data.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect());
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            config.into(),
            move |data: &[i16], _: &_| {
                let _ = tx.send(
                    data.chunks(channels)
                        .map(|f| f.iter().map(|&s| s as f32 / 32768.0).sum::<f32>() / channels as f32)
                        .collect(),
                );
            },
            on_error,
            None,
        ),
        other => panic!("unsupported microphone sample format: {other:?}"),
    }
    .expect("open microphone");
    stream.play().expect("start microphone");
    let mut pending: Vec<f32> = Vec::new();

    println!("listening. Wake phrases: {}. Ctrl+C to stop.", WAKE_PHRASES.join(", "));
    let started = Instant::now();
    while limit_secs.is_none_or(|s| started.elapsed() < Duration::from_secs(s)) {
        let Ok(samples) = rx.recv_timeout(Duration::from_millis(200)) else { continue };

        // Wake phrase: fed continuously at the device's own rate.
        wake_stream.accept_waveform(rate, &samples);
        while spotter.is_ready(&wake_stream) {
            spotter.decode(&wake_stream);
            if let Some(result) = spotter.get_result(&wake_stream) {
                if !result.keyword.is_empty() {
                    println!("[{:6.1}s] WAKE  {}", started.elapsed().as_secs_f32(), result.keyword);
                    spotter.reset(&wake_stream);
                }
            }
        }

        // Voice activity + transcription: every finished utterance is transcribed.
        pending.extend(to_16k.resample(&samples, false));
        let whole = pending.len() / 512 * 512;
        for window in pending[..whole].chunks_exact(512) {
            vad.accept_waveform(window);
        }
        pending.drain(..whole);
        while let Some(segment) = vad.front() {
            let t = Instant::now();
            let utterance = asr.create_stream();
            utterance.accept_waveform(16000, segment.samples());
            asr.decode(&utterance);
            let text = utterance.get_result().map(|r| r.text).unwrap_or_default();
            println!(
                "[{:6.1}s] HEARD {:.1}s of speech, transcribed in {:.2}s: {}",
                started.elapsed().as_secs_f32(),
                segment.n() as f32 / 16000.0,
                t.elapsed().as_secs_f32(),
                text.trim()
            );
            drop(segment);
            vad.pop();
        }
    }
    println!("stopped after {:.0}s", started.elapsed().as_secs_f32());
}
