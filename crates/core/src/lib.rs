//! The parts of Familiar that involve no audio, models or network: what state
//! the conversation is in, what events the rest of the system reports, and
//! how the assistant is configured.

mod config;
mod conversation;
mod event;

pub use config::{Config, ConfigError, find_home};
pub use conversation::{Conversation, State, strip_wake_phrase};
pub use event::Event;
