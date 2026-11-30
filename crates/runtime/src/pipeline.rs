use std::time::{Duration, Instant};

use anyhow::Result;
use familiar_core::{Config, Conversation, Event, State, strip_wake_phrase};
use familiar_speech::{Models, SAMPLE_RATE, Segmenter, Transcriber, WakeSpotter};

/// The wake-phrase spotter can report after the utterance containing the
/// phrase has already ended. An utterance that ended this recently is still
/// checked for the phrase.
const WAKE_GRACE: Duration = Duration::from_millis(1500);

/// Audio in, events out: the hands-free logic with no microphone or thread
/// attached, so it can be driven by a test as easily as by live audio.
///
/// Speech is transcribed only while the assistant is awake. Everything said
/// while it sleeps is discarded, apart from the one most recent utterance
/// held for [`WAKE_GRACE`].
pub struct Pipeline {
    wake_phrase: String,
    input_rate: i32,
    wake: WakeSpotter,
    segmenter: Segmenter,
    transcriber: Transcriber,
    conversation: Conversation,
    reported_state: Option<State>,
    /// The last utterance that ended while asleep, and when.
    recent: Option<(Vec<f32>, Instant)>,
}

impl Pipeline {
    /// `input_rate` is the sample rate of the audio that will be fed in.
    pub fn new(models: &Models, config: &Config, input_rate: i32) -> Result<Self> {
        let mut conversation = Conversation::new(Duration::from_secs_f32(config.listen_seconds));
        conversation.ready();
        Ok(Self {
            wake_phrase: config.wake_phrase.clone(),
            input_rate,
            wake: WakeSpotter::new(models, &[&config.wake_phrase])?,
            segmenter: Segmenter::new(models, input_rate, config.end_of_speech_seconds)?,
            transcriber: Transcriber::new(models)?,
            conversation,
            reported_state: None,
            recent: None,
        })
    }

    pub fn state(&self) -> State {
        self.conversation.state()
    }

    /// Process the next chunk of mono audio, appending what happened to `events`.
    pub fn feed(&mut self, chunk: &[f32], now: Instant, events: &mut Vec<Event>) {
        if let Some(phrase) = self.wake.accept(self.input_rate, chunk) {
            events.push(Event::Wake { phrase: phrase.to_string() });
            self.conversation.wake(now);
            if let Some((samples, ended)) = self.recent.take() {
                if now.duration_since(ended) < WAKE_GRACE {
                    self.hear(&samples, true, now, events);
                }
            }
        }
        if self.segmenter.speaking() {
            self.conversation.speech_in_progress(now);
        }
        for samples in self.segmenter.accept(chunk) {
            if self.conversation.state() == State::Listening {
                self.hear(&samples, false, now, events);
            } else {
                self.recent = Some((samples, now));
            }
        }
        self.tick(now, events);
    }

    /// Apply timeouts and report a state change. Call this even when no
    /// audio arrives.
    pub fn tick(&mut self, now: Instant, events: &mut Vec<Event>) {
        self.conversation.tick(now);
        if self.reported_state != Some(self.conversation.state()) {
            self.reported_state = Some(self.conversation.state());
            events.push(Event::State { state: self.conversation.state() });
        }
    }

    /// Go back to sleep and forget any speech in progress, e.g. when muted.
    pub fn sleep(&mut self) {
        self.conversation.sleep();
        self.segmenter.reset();
        self.recent = None;
    }

    fn hear(&mut self, samples: &[f32], must_contain_wake: bool, now: Instant, events: &mut Vec<Event>) {
        let text = self.transcriber.transcribe(samples);
        if must_contain_wake && strip_wake_phrase(&text, &self.wake_phrase).len() == text.len() {
            return;
        }
        if let Some(command) = self.conversation.utterance(&text, &self.wake_phrase, now) {
            events.push(Event::Heard { text: command, seconds: samples.len() as f32 / SAMPLE_RATE as f32 });
            // There is no brain yet, so the "reply" ends at once.
            self.conversation.reply_finished(now);
        }
    }
}
