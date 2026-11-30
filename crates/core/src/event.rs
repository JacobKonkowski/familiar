use serde::Serialize;

use crate::State;

/// Everything the runtime reports. The window and the CLI are both just
/// listeners for these.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Models are loaded and the microphone is open.
    Ready { microphone: String, wake_phrase: String },
    State { state: State },
    /// Microphone loudness from 0 (silence) to 1 (clipping), several times a second.
    MicLevel { level: f32 },
    Wake { phrase: String },
    /// Something said to the assistant, with the wake phrase removed.
    Heard { text: String, seconds: f32 },
    Muted { muted: bool },
    Error { message: String },
}
