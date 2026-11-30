//! Finds which token split and sensitivity make a wake phrase detectable.
//!
//!   cargo run -p spike-sherpa --release -- explore FAMILIAR

use sherpa_onnx::{GenerationConfig, KeywordSpotter};

use crate::{models, wake};

/// (boost, threshold) pairs, from the spotter's defaults to progressively more sensitive.
const SETTINGS: &[(f32, f32)] = &[(1.0, 0.25), (2.0, 0.15), (3.0, 0.1), (4.0, 0.05)];
const VOICES: &[i32] = &[0, 3, 5, 9];

pub fn run(phrase: &str) {
    let tokens = wake::Tokens::load();
    let splits = tokens.all_splits(phrase, 7);
    println!("{} candidate splits for {phrase}", splits.len());

    let name = {
        let lower = phrase.to_lowercase();
        lower[..1].to_uppercase() + &lower[1..]
    };
    let positives = [
        format!("{name}, what is the weather like in Chicago today?"),
        format!("{name}."),
        format!("Okay {name}, set a timer for ten minutes."),
    ];
    let negatives = [
        "I think the weather will be nice this weekend.".to_string(),
        "My family is similar to yours in a lot of ways.".to_string(),
        "Can you remind me to call the dentist tomorrow morning?".to_string(),
        "The military has a peculiar way of doing things.".to_string(),
    ];

    let tts = models::kokoro();
    let synth = |texts: &[String]| -> Vec<(Vec<f32>, i32)> {
        let mut clips = Vec::new();
        for text in texts {
            for &sid in VOICES {
                let config = GenerationConfig { sid, ..Default::default() };
                let audio = tts
                    .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
                    .expect("synthesis failed");
                clips.push((audio.samples().to_vec(), audio.sample_rate()));
            }
        }
        clips
    };
    let positive_clips = synth(&positives);
    let negative_clips = synth(&negatives);

    // The configured keyword is a placeholder; each test adds its own on top.
    let spotter = models::spotter("▁ME R RY ▁ CH R IST MA S @PLACEHOLDER");
    println!(
        "hits out of {} clips with the phrase / false alarms out of {} without it",
        positive_clips.len(),
        negative_clips.len()
    );
    for split in &splits {
        let mut row = format!("  {split:28}");
        for &(boost, threshold) in SETTINGS {
            let keyword = format!("{split} :{boost} #{threshold} @TEST");
            let hits = positive_clips.iter().filter(|c| fires(&spotter, &keyword, c)).count();
            let alarms = negative_clips.iter().filter(|c| fires(&spotter, &keyword, c)).count();
            row += &format!("  b{boost} t{threshold}: {hits:2}/{alarms}");
        }
        println!("{row}");
    }
}

fn fires(spotter: &KeywordSpotter, keyword: &str, (samples, rate): &(Vec<f32>, i32)) -> bool {
    let stream = spotter.create_stream_with_keywords(keyword);
    stream.accept_waveform(*rate, samples);
    stream.accept_waveform(*rate, &vec![0.0; *rate as usize / 2]);
    stream.input_finished();
    while spotter.is_ready(&stream) {
        spotter.decode(&stream);
        if spotter.get_result(&stream).is_some_and(|r| r.keyword == "TEST") {
            return true;
        }
    }
    false
}
