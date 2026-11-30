//! Drives the pipeline with synthesized speech, standing in for a person at
//! the microphone. Needs the speech models; skipped with a note if they are
//! not downloaded.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use familiar_core::{Config, Event, State};
use familiar_runtime::Pipeline;
use familiar_speech::{Models, Voice};

const RATE: i32 = 24000; // Kokoro's output rate, fed in as if it were the microphone's
const CHUNK: usize = 480; // 20 ms

struct Room {
    voice: Voice,
    pipeline: Pipeline,
    now: Instant,
    events: Vec<Event>,
}

impl Room {
    fn new() -> Option<Self> {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models"));
        if !dir.join(Models::VAD).exists() {
            eprintln!("skipped: no models in {} (run scripts/fetch-models.ps1)", dir.display());
            return None;
        }
        let models = Models::new(dir);
        Some(Self {
            voice: Voice::new(&models).unwrap(),
            pipeline: Pipeline::new(&models, &Config::default(), RATE).unwrap(),
            now: Instant::now(),
            events: Vec::new(),
        })
    }

    fn say(&mut self, text: &str) {
        let speech = self.voice.speak(text, 0).expect("synthesis");
        assert_eq!(speech.sample_rate, RATE);
        self.play(&speech.samples);
    }

    fn silence(&mut self, seconds: f32) {
        self.play(&vec![0.0; (seconds * RATE as f32) as usize]);
    }

    fn play(&mut self, samples: &[f32]) {
        for chunk in samples.chunks(CHUNK) {
            self.now += Duration::from_secs_f32(chunk.len() as f32 / RATE as f32);
            self.pipeline.feed(chunk, self.now, &mut self.events);
        }
    }

    fn heard(&self) -> Vec<String> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::Heard { text, .. } => Some(text.to_lowercase()),
                _ => None,
            })
            .collect()
    }

    fn wakes(&self) -> usize {
        self.events.iter().filter(|e| matches!(e, Event::Wake { .. })).count()
    }
}

#[test]
fn question_in_the_same_breath_as_the_wake_phrase() {
    let Some(mut room) = Room::new() else { return };
    room.silence(1.0);
    room.say("Hey Familiar, what time is it?");
    room.silence(1.5);

    assert_eq!(room.wakes(), 1, "{:?}", room.events);
    let heard = room.heard();
    assert_eq!(heard.len(), 1, "{:?}", room.events);
    assert!(heard[0].contains("what time is it"), "{heard:?}");
    assert!(!heard[0].contains("familiar"), "wake phrase should be stripped: {heard:?}");
}

#[test]
fn wake_phrase_then_a_pause_then_the_question() {
    let Some(mut room) = Room::new() else { return };
    room.silence(1.0);
    room.say("Hey Familiar.");
    room.silence(2.0);
    assert_eq!(room.wakes(), 1, "{:?}", room.events);
    assert!(room.heard().is_empty(), "{:?}", room.events);
    assert_eq!(room.pipeline.state(), State::Listening);

    room.say("How far away is the moon?");
    room.silence(1.5);
    let heard = room.heard();
    assert_eq!(heard.len(), 1, "{:?}", room.events);
    assert!(heard[0].contains("moon"), "{heard:?}");
}

#[test]
fn follow_up_needs_no_wake_phrase_until_the_window_closes() {
    let Some(mut room) = Room::new() else { return };
    room.silence(1.0);
    room.say("Hey Familiar, tell me a joke.");
    room.silence(1.5);
    room.say("Tell me another one.");
    room.silence(1.5);
    assert_eq!(room.heard().len(), 2, "{:?}", room.events);

    // After the listen window (8 s by default) it is asleep again.
    room.silence(9.0);
    assert_eq!(room.pipeline.state(), State::Asleep);
    room.say("Tell me a third one.");
    room.silence(1.5);
    assert_eq!(room.heard().len(), 2, "should ignore speech while asleep: {:?}", room.events);
}

#[test]
fn speech_without_the_wake_phrase_is_ignored() {
    let Some(mut room) = Room::new() else { return };
    room.silence(1.0);
    room.say("I think the weather will be nice this weekend.");
    room.silence(1.5);
    room.say("Can you remind me to call the dentist tomorrow?");
    room.silence(1.5);

    assert_eq!(room.wakes(), 0, "{:?}", room.events);
    assert!(room.heard().is_empty(), "{:?}", room.events);
    assert_eq!(room.pipeline.state(), State::Asleep);
}

#[test]
fn muting_puts_it_back_to_sleep() {
    let Some(mut room) = Room::new() else { return };
    room.silence(1.0);
    room.say("Hey Familiar.");
    room.silence(1.0);
    assert_eq!(room.pipeline.state(), State::Listening);
    room.pipeline.sleep();
    assert_eq!(room.pipeline.state(), State::Asleep);
}
