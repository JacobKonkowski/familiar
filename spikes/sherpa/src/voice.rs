//! Speech synthesis with an external phonemizer, so no word is ever skipped.
//!
//! sherpa-onnx 2.x pronounces from a dictionary file and silently drops any
//! word that is not in it. Here the text is turned into phonemes first (by
//! piper-phonemize, which wraps espeak-ng and can pronounce anything) and
//! Kokoro is given the phonemes directly.
//!
//!   cargo run -p spike-sherpa --release -- voice     compare both paths

use std::time::Instant;

use sherpa_onnx::{GenerationConfig, OfflineTts};

use crate::models;

pub struct Speech {
    pub samples: Vec<f32>,
    pub sample_rate: i32,
}

impl Speech {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate as f32
    }
}

/// Phonemize `text`, then synthesize. Returns `None` for text with nothing to say.
pub fn speak(tts: &OfflineTts, text: &str, voice: i32) -> Option<Speech> {
    let phonemes = piper_phonemize::phonemize(text, "en-us")?;
    let sentences: Vec<Vec<i32>> = (0..phonemes.num_sentences())
        .filter_map(|i| phonemes.get_phonemes(i))
        .filter(|s| !s.is_empty())
        .collect();
    if sentences.is_empty() {
        return None;
    }
    let config = GenerationConfig {
        sid: voice,
        phoneme_codepoints: Some(sentences),
        ..Default::default()
    };
    // The text argument is ignored when phonemes are supplied.
    finish(tts.generate_with_config("", &config, None::<fn(&[f32], f32) -> bool>))
}

/// The dictionary path, kept only to show the difference.
pub fn speak_with_lexicon(tts: &OfflineTts, text: &str, voice: i32) -> Option<Speech> {
    let config = GenerationConfig { sid: voice, ..Default::default() };
    finish(tts.generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>))
}

fn finish(audio: Option<sherpa_onnx::GeneratedAudio>) -> Option<Speech> {
    let audio = audio?;
    Some(Speech { samples: audio.samples().to_vec(), sample_rate: audio.sample_rate() })
}

/// Synthesize awkward sentences both ways and transcribe the results.
pub fn compare() {
    let sentences = [
        "Ask Claude about iRacing setups for the Nurburgring.",
        "The Radeon RX 7900 XTX has 24 gigabytes of VRAM.",
        "It costs $3.50, down 12% since 2024.",
        "Kubernetes, PostgreSQL and Tauri are all open source.",
        "Dr. Nguyen met Siobhan at 4:30 p.m. on Jan. 5th.",
        "The quick brown fox jumps over the lazy dog.",
    ];
    println!("piper-phonemize {}", piper_phonemize::get_version());
    let tts = models::kokoro();
    let asr = models::moonshine();
    let out_dir = models::root().join("../target/spike-out");
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let hear = |speech: &Option<Speech>| -> String {
        let Some(speech) = speech else { return "(no audio)".into() };
        let stream = asr.create_stream();
        stream.accept_waveform(speech.sample_rate, &speech.samples);
        asr.decode(&stream);
        stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default()
    };

    for (i, text) in sentences.iter().enumerate() {
        println!("\ntext:       {text}");
        println!(
            "phonemes:   {}",
            piper_phonemize::phonemize_to_string(text, "en-us").unwrap_or_default().join(" | ")
        );

        let t = Instant::now();
        let old = speak_with_lexicon(&tts, text, 0);
        let old_took = t.elapsed().as_secs_f32();
        let t = Instant::now();
        let new = speak(&tts, text, 0);
        let new_took = t.elapsed().as_secs_f32();

        println!(
            "dictionary: {:.2}s audio in {old_took:.2}s, heard back: {}",
            old.as_ref().map_or(0.0, Speech::seconds),
            hear(&old)
        );
        println!(
            "phonemizer: {:.2}s audio in {new_took:.2}s, heard back: {}",
            new.as_ref().map_or(0.0, Speech::seconds),
            hear(&new)
        );
        for (label, speech) in [("dictionary", &old), ("phonemizer", &new)] {
            if let Some(s) = speech {
                let file = out_dir.join(format!("voice-{i}-{label}.wav"));
                sherpa_onnx::write(file.to_str().unwrap(), &s.samples, s.sample_rate);
            }
        }
    }
    println!("\nWAV files for listening: {}", out_dir.canonicalize().unwrap().display());
}
