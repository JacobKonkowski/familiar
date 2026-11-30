use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Models are still loading.
    Loading,
    /// Waiting for the wake phrase. Nothing said is transcribed.
    Asleep,
    /// Awake and waiting for the user to say something.
    Listening,
    /// Working on a reply.
    Thinking,
    /// Reading a reply aloud.
    Speaking,
}

/// Decides when the assistant is paying attention.
///
/// It is told what happened and when, and does no I/O itself:
///
/// ```text
/// Asleep --wake--> Listening --utterance--> Thinking --reply--> Speaking
///    ^                 |                                           |
///    +----timeout------+<------------- reply finished -------------+
/// ```
///
/// After a reply the assistant keeps listening for a while, so a follow-up
/// question needs no wake phrase.
#[derive(Debug)]
pub struct Conversation {
    state: State,
    listen_window: Duration,
    deadline: Option<Instant>,
}

impl Conversation {
    /// `listen_window` is how long the assistant stays awake with nobody talking.
    pub fn new(listen_window: Duration) -> Self {
        Self { state: State::Loading, listen_window, deadline: None }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Models are loaded; start waiting for the wake phrase.
    pub fn ready(&mut self) {
        if self.state == State::Loading {
            self.state = State::Asleep;
        }
    }

    /// The wake phrase was heard. During a reply this is the user interrupting.
    pub fn wake(&mut self, now: Instant) {
        if self.state != State::Loading {
            self.listen(now);
        }
    }

    /// The user is talking right now, so don't time out mid-sentence.
    pub fn speech_in_progress(&mut self, now: Instant) {
        if self.state == State::Listening {
            self.deadline = Some(now + self.listen_window);
        }
    }

    /// A finished utterance was transcribed. Returns the command to act on,
    /// or `None` if the assistant wasn't listening or nothing was asked.
    pub fn utterance(&mut self, text: &str, wake_phrase: &str, now: Instant) -> Option<String> {
        if self.state != State::Listening {
            return None;
        }
        let command = strip_wake_phrase(text, wake_phrase);
        if command.is_empty() {
            // Only the wake phrase so far; the question is still to come.
            self.listen(now);
            return None;
        }
        self.state = State::Thinking;
        self.deadline = None;
        Some(command)
    }

    /// The reply has started playing.
    pub fn speaking(&mut self) {
        if self.state == State::Thinking {
            self.state = State::Speaking;
        }
    }

    /// The reply is over (or there was none). Listen for a follow-up.
    pub fn reply_finished(&mut self, now: Instant) {
        if matches!(self.state, State::Thinking | State::Speaking) {
            self.listen(now);
        }
    }

    /// Stop paying attention immediately, e.g. when muted.
    pub fn sleep(&mut self) {
        if self.state != State::Loading {
            self.state = State::Asleep;
            self.deadline = None;
        }
    }

    /// Call regularly. Falls asleep once the listen window has passed.
    pub fn tick(&mut self, now: Instant) {
        if self.state == State::Listening && self.deadline.is_some_and(|d| now >= d) {
            self.sleep();
        }
    }

    fn listen(&mut self, now: Instant) {
        self.state = State::Listening;
        self.deadline = Some(now + self.listen_window);
    }
}

/// Remove the wake phrase and everything before it from a transcript.
///
/// Matching ignores case and punctuation, because a transcriber writes
/// "Hey, familiar. What's the weather?" for "Hey Familiar what's the weather".
/// If the phrase isn't found the transcript is returned whole. A result
/// shorter than the input therefore means the phrase was present.
pub fn strip_wake_phrase(text: &str, wake_phrase: &str) -> String {
    let normalize = |word: &str| -> String {
        word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let wake: Vec<String> = wake_phrase.split_whitespace().map(normalize).collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    let normalized: Vec<String> = words.iter().map(|w| normalize(w)).collect();

    let Some(last_wake_word) = wake.last() else { return text.trim().to_string() };

    let exact = normalized.windows(wake.len()).rposition(|window| window == wake).map(|at| at + wake.len());
    // The start of an utterance is the part most often misheard ("Pay
    // familiar" for "Hey Familiar") or clipped. So also accept the phrase's
    // final word on its own, but only right where the phrase would end.
    let opening = || normalized.iter().take(wake.len()).rposition(|word| word == last_wake_word).map(|at| at + 1);

    words[exact.or_else(opening).unwrap_or(0)..].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAKE: &str = "Hey Familiar";
    const WINDOW: Duration = Duration::from_secs(8);

    fn awake() -> (Conversation, Instant) {
        let mut c = Conversation::new(WINDOW);
        let now = Instant::now();
        c.ready();
        c.wake(now);
        (c, now)
    }

    #[test]
    fn strips_wake_phrase_despite_case_and_punctuation() {
        assert_eq!(strip_wake_phrase("Hey, familiar. What's the weather?", WAKE), "What's the weather?");
        assert_eq!(strip_wake_phrase("hey familiar what time is it", WAKE), "what time is it");
    }

    #[test]
    fn strips_everything_before_the_wake_phrase() {
        assert_eq!(strip_wake_phrase("so anyway. Hey Familiar, tell me a joke.", WAKE), "tell me a joke.");
    }

    #[test]
    fn strips_a_misheard_or_clipped_opening() {
        assert_eq!(strip_wake_phrase("Pay familiar what time is it.", WAKE), "what time is it.");
        assert_eq!(strip_wake_phrase("Familiar, what time is it?", WAKE), "what time is it?");
    }

    #[test]
    fn wake_phrase_alone_leaves_nothing() {
        assert_eq!(strip_wake_phrase("Hey Familiar.", WAKE), "");
    }

    #[test]
    fn transcript_without_the_wake_phrase_is_kept_whole() {
        assert_eq!(strip_wake_phrase("What about tomorrow?", WAKE), "What about tomorrow?");
        // "familiar" alone is not the wake phrase.
        assert_eq!(strip_wake_phrase("That looks familiar.", WAKE), "That looks familiar.");
    }

    #[test]
    fn ignores_speech_while_asleep() {
        let mut c = Conversation::new(WINDOW);
        c.ready();
        assert_eq!(c.utterance("What's the weather?", WAKE, Instant::now()), None);
        assert_eq!(c.state(), State::Asleep);
    }

    #[test]
    fn wake_and_question_in_one_breath() {
        let (mut c, now) = awake();
        assert_eq!(c.utterance("Hey Familiar, what's the weather?", WAKE, now).as_deref(), Some("what's the weather?"));
        assert_eq!(c.state(), State::Thinking);
    }

    #[test]
    fn wake_phrase_then_pause_then_question() {
        let (mut c, now) = awake();
        assert_eq!(c.utterance("Hey Familiar.", WAKE, now), None);
        assert_eq!(c.state(), State::Listening);
        assert_eq!(c.utterance("What's the weather?", WAKE, now).as_deref(), Some("What's the weather?"));
    }

    #[test]
    fn follow_up_needs_no_wake_phrase() {
        let (mut c, now) = awake();
        c.utterance("How far is the moon?", WAKE, now);
        c.speaking();
        assert_eq!(c.state(), State::Speaking);
        c.reply_finished(now);
        assert_eq!(c.state(), State::Listening);
        assert_eq!(c.utterance("And the sun?", WAKE, now).as_deref(), Some("And the sun?"));
    }

    #[test]
    fn falls_asleep_after_the_listen_window() {
        let (mut c, now) = awake();
        c.tick(now + WINDOW - Duration::from_millis(1));
        assert_eq!(c.state(), State::Listening);
        c.tick(now + WINDOW);
        assert_eq!(c.state(), State::Asleep);
    }

    #[test]
    fn talking_keeps_it_awake() {
        let (mut c, now) = awake();
        let later = now + WINDOW - Duration::from_secs(1);
        c.speech_in_progress(later);
        c.tick(now + WINDOW);
        assert_eq!(c.state(), State::Listening);
        c.tick(later + WINDOW);
        assert_eq!(c.state(), State::Asleep);
    }

    #[test]
    fn wake_phrase_interrupts_a_reply() {
        let (mut c, now) = awake();
        c.utterance("Tell me a long story.", WAKE, now);
        c.speaking();
        c.wake(now);
        assert_eq!(c.state(), State::Listening);
    }

    #[test]
    fn nothing_happens_before_models_load() {
        let mut c = Conversation::new(WINDOW);
        c.wake(Instant::now());
        assert_eq!(c.state(), State::Loading);
    }

    #[test]
    fn events_serialize_with_a_type_tag() {
        let json = serde_json::to_string(&crate::Event::State { state: State::Listening }).unwrap();
        assert_eq!(json, r#"{"type":"state","state":"listening"}"#);
    }
}
