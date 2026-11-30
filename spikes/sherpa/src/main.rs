//! Spike: can sherpa-onnx carry Familiar's whole speech stack on Windows?
//!
//!   cargo run -p spike-sherpa --release            file-based checks, no audio devices
//!   cargo run -p spike-sherpa --release -- mic     live microphone: wake phrase, then transcription
//!   cargo run -p spike-sherpa --release -- mic 15  same, stop after 15 seconds
//!   cargo run -p spike-sherpa --release -- voice   dictionary vs phonemizer on awkward text
//!   cargo run -p spike-sherpa --release -- explore NOVA   find a working wake-word split

mod explore;
mod mic;
mod models;
mod voice;
mod wake;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use sherpa_onnx::{GenerationConfig, LinearResampler, OfflineTts};

const WAKE_PHRASES: &[&str] = &["FAMILIAR", "HEY FAMILIAR", "JARVIS", "NOVA", "COMPUTER"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("bench") => bench(),
        Some("mic") => mic::run(args.get(1).and_then(|s| s.parse().ok())),
        Some("voice") => voice::compare(),
        Some("explore") => explore::run(args.get(1).map_or("FAMILIAR", String::as_str)),
        Some(other) => eprintln!("unknown mode `{other}`; use `bench` or `mic`"),
    }
}

/// Speech synthesized by Kokoro, used as test input for the other stages.
struct Clip {
    text: &'static str,
    samples: Vec<f32>,
    sample_rate: i32,
}

fn bench() {
    let out_dir = models::root().join("../target/spike-out");
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    // ---- 1. Text to speech -------------------------------------------------
    println!("== Kokoro text-to-speech");
    let t = Instant::now();
    let tts = models::kokoro();
    println!(
        "loaded in {:.2}s, {} voices, {} Hz",
        t.elapsed().as_secs_f32(),
        tts.num_speakers(),
        tts.sample_rate()
    );

    let lines: &[&'static str] = &[
        "Familiar, what is the weather like in Chicago today?",
        "Hey Familiar, set a timer for ten minutes.",
        "Jarvis, how far away is the moon?",
        "Nova, tell me a joke.",
        "Computer, what time is it?",
        // No wake phrase, with near misses: these must not trigger.
        "My family is familiar with that part of the city.",
        "I think the weather will be nice this weekend.",
        // Words a pronunciation lexicon may not contain.
        "Ask Claude about iRacing setups for the Nurburgring.",
    ];
    let clips: Vec<Clip> = lines
        .iter()
        .enumerate()
        .map(|(i, &text)| {
            let t = Instant::now();
            let clip = speak(&tts, text, 0);
            let secs = clip.samples.len() as f32 / clip.sample_rate as f32;
            let took = t.elapsed().as_secs_f32();
            println!("  {took:.2}s to make {secs:.2}s of audio (x{:.1} realtime)  {text}", secs / took);
            sherpa_onnx::write(
                out_dir.join(format!("tts-{i}.wav")).to_str().unwrap(),
                &clip.samples,
                clip.sample_rate,
            );
            clip
        })
        .collect();

    // How long until the first audio of a multi-sentence reply is ready to play?
    let first = Arc::new(Mutex::new(None));
    let first_in_cb = first.clone();
    let t = Instant::now();
    tts.generate_with_config(
        "Sure. The moon is about two hundred and thirty nine thousand miles away. \
         That is roughly thirty Earths lined up side by side.",
        &GenerationConfig::default(),
        Some(move |_: &[f32], _: f32| {
            first_in_cb.lock().unwrap().get_or_insert(t.elapsed());
            true
        }),
    );
    println!(
        "  three-sentence reply: first audio after {:.2}s, all of it after {:.2}s",
        first.lock().unwrap().map_or(f32::NAN, |d| d.as_secs_f32()),
        t.elapsed().as_secs_f32()
    );

    // ---- 2. Transcription --------------------------------------------------
    println!("\n== Moonshine transcription (of the synthesized clips)");
    let t = Instant::now();
    let asr = models::moonshine();
    println!("loaded in {:.2}s", t.elapsed().as_secs_f32());
    for clip in &clips {
        let t = Instant::now();
        let stream = asr.create_stream();
        stream.accept_waveform(clip.sample_rate, &clip.samples);
        asr.decode(&stream);
        let heard = stream.get_result().map(|r| r.text).unwrap_or_default();
        println!("  {:.2}s  said:  {}\n         heard: {}", t.elapsed().as_secs_f32(), clip.text, heard.trim());
    }

    // ---- 3. Voice activity detection ---------------------------------------
    println!("\n== Silero voice activity detection");
    let vad = models::vad();
    let to_16k = LinearResampler::create(clips[0].sample_rate, 16000).expect("resampler");
    // Two utterances with 1.5s pauses around them.
    let pause = vec![0.0f32; 24000];
    let mut audio = pause.clone();
    let mut expected = Vec::new();
    for clip in &clips[..2] {
        let speech = to_16k.resample(&clip.samples, true);
        to_16k.reset();
        expected.push((audio.len(), audio.len() + speech.len()));
        audio.extend(speech);
        audio.extend(&pause);
    }
    let mut found = 0;
    for (i, window) in audio.chunks_exact(512).enumerate() {
        vad.accept_waveform(window);
        while let Some(segment) = vad.front() {
            let now = (i + 1) * 512;
            let (start, end) = (segment.start() as usize, segment.start() as usize + segment.n() as usize);
            println!(
                "  segment {:.2}s..{:.2}s (speech was {:.2}s..{:.2}s), reported {:.2}s after speech ended",
                start as f32 / 16000.0,
                end as f32 / 16000.0,
                expected.get(found).map_or(f32::NAN, |e| e.0 as f32 / 16000.0),
                expected.get(found).map_or(f32::NAN, |e| e.1 as f32 / 16000.0),
                expected.get(found).map_or(f32::NAN, |e| (now as f32 - e.1 as f32) / 16000.0),
            );
            found += 1;
            drop(segment);
            vad.pop();
        }
    }
    println!("  found {found} of {} utterances", expected.len());

    // ---- 4. Wake phrase ----------------------------------------------------
    println!("\n== Wake phrase spotting");
    let tokens = wake::Tokens::load();
    for phrase in WAKE_PHRASES {
        println!("  {phrase:14} -> {}", tokens.encode(phrase));
    }
    let keywords = wake::keywords_for(&tokens, WAKE_PHRASES);
    let t = Instant::now();
    let spotter = models::spotter(&keywords);
    println!("loaded in {:.2}s", t.elapsed().as_secs_f32());
    for clip in &clips {
        let t = Instant::now();
        let stream = spotter.create_stream();
        stream.accept_waveform(clip.sample_rate, &clip.samples);
        stream.accept_waveform(clip.sample_rate, &vec![0.0; clip.sample_rate as usize / 2]);
        stream.input_finished();
        let mut hits = Vec::new();
        while spotter.is_ready(&stream) {
            spotter.decode(&stream);
            if let Some(result) = spotter.get_result(&stream) {
                if !result.keyword.is_empty() {
                    hits.push(format!("{} at {:.2}s", result.keyword, result.start_time));
                    spotter.reset(&stream);
                }
            }
        }
        let hits = if hits.is_empty() { "-".to_string() } else { hits.join(", ") };
        println!("  {:.2}s  [{hits}]  {}", t.elapsed().as_secs_f32(), clip.text);
    }
}

fn speak(tts: &OfflineTts, text: &'static str, voice: i32) -> Clip {
    let speech = voice::speak(tts, text, voice).expect("synthesis failed");
    Clip { text, samples: speech.samples, sample_rate: speech.sample_rate }
}
