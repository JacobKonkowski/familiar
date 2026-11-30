//! Runs the assistant on a background thread and reports what happens as
//! [`Event`]s. The window and the CLI both start it the same way and differ
//! only in what they do with the events.

mod pipeline;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use familiar_audio::Mic;
use familiar_core::{Config, Event};
use familiar_speech::Models;

pub use pipeline::Pipeline;

/// How often the microphone level is reported.
const LEVEL_INTERVAL: Duration = Duration::from_millis(66);

/// Controls a running assistant. Dropping it stops the assistant.
pub struct Handle {
    muted: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Handle {
    /// While muted, microphone audio is discarded unprocessed.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Start the assistant. `home` is the folder holding `models/` and `.env`.
///
/// Model loading takes a second or two; [`Event::Ready`] follows it. A fatal
/// problem is reported as [`Event::Error`], after which no more events come.
pub fn start(home: PathBuf, config: Config) -> (Handle, Receiver<Event>) {
    let (events, receiver) = mpsc::channel();
    let muted = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let thread = std::thread::Builder::new()
        .name("familiar".into())
        .spawn({
            let (muted, stop) = (muted.clone(), stop.clone());
            move || {
                if let Err(err) = run(home, config, &muted, &stop, &events) {
                    let _ = events.send(Event::Error { message: format!("{err:#}") });
                }
            }
        })
        .expect("spawn assistant thread");
    (Handle { muted, stop, thread: Some(thread) }, receiver)
}

fn run(home: PathBuf, config: Config, muted: &AtomicBool, stop: &AtomicBool, events: &Sender<Event>) -> Result<()> {
    let models = Models::new(home.join(&config.models_dir));
    // The microphone only delivers audio once it is read, so opening it
    // before the slow model load loses nothing and reports a missing
    // microphone sooner.
    let mic = Mic::open()?;
    let mut pipeline = Pipeline::new(&models, &config, mic.sample_rate() as i32)?;

    let mut out = vec![Event::Ready { microphone: mic.name().to_string(), wake_phrase: config.wake_phrase.clone() }];
    let mut was_muted = false;
    let mut loudest = 0.0f32;
    let mut level_sent = Instant::now();
    // Audio that queued up during model loading is stale; skip it.
    while mic.read(Duration::ZERO)?.is_some() {}

    while !stop.load(Ordering::Relaxed) {
        let is_muted = muted.load(Ordering::Relaxed);
        if is_muted != was_muted {
            was_muted = is_muted;
            if is_muted {
                pipeline.sleep();
            }
            out.push(Event::Muted { muted: is_muted });
        }

        let chunk = mic.read(Duration::from_millis(100))?;
        let now = Instant::now();
        match chunk {
            Some(chunk) if !is_muted => {
                loudest = loudest.max(familiar_audio::level(&chunk));
                pipeline.feed(&chunk, now, &mut out);
            }
            _ => pipeline.tick(now, &mut out),
        }
        if level_sent.elapsed() >= LEVEL_INTERVAL {
            out.push(Event::MicLevel { level: loudest });
            loudest = 0.0;
            level_sent = now;
        }

        for event in out.drain(..) {
            if events.send(event).is_err() {
                return Ok(()); // nobody is listening any more
            }
        }
    }
    Ok(())
}
