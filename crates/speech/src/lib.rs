//! Everything that runs a speech model, all through sherpa-onnx on the CPU.
//!
//! | Type | Job | Model |
//! |---|---|---|
//! | [`WakeSpotter`] | hear the wake phrase | Zipformer keyword spotter |
//! | [`Segmenter`] | find where an utterance starts and ends | Silero VAD |
//! | [`Transcriber`] | turn an utterance into text | Moonshine |
//! | [`Voice`] | turn text into speech | Kokoro |

mod models;
mod segment;
mod transcribe;
mod voice;
mod wake;

pub use models::Models;
pub use segment::Segmenter;
pub use transcribe::Transcriber;
pub use voice::{Speech, Voice};
pub use wake::WakeSpotter;

/// The sample rate the recognition models work at.
pub const SAMPLE_RATE: i32 = 16000;
