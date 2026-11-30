use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Settings read from `familiar.toml` in Familiar's home folder. Every field
/// is optional in the file; a missing file means all defaults.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// What you say to get the assistant's attention.
    pub wake_phrase: String,
    /// Folder holding the speech models, relative to the home folder.
    pub models_dir: PathBuf,
    /// Kokoro voice number.
    pub voice: i32,
    /// How long the assistant stays awake with nobody talking, in seconds.
    pub listen_seconds: f32,
    /// How much silence ends an utterance, in seconds.
    pub end_of_speech_seconds: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            wake_phrase: "Hey Familiar".into(),
            models_dir: "models".into(),
            voice: 0,
            listen_seconds: 8.0,
            end_of_speech_seconds: 0.6,
        }
    }
}

impl Config {
    pub const FILE_NAME: &str = "familiar.toml";

    /// Load `familiar.toml` from `home`, or defaults if there is none.
    pub fn load(home: &Path) -> Result<Self, ConfigError> {
        let path = home.join(Self::FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(ConfigError { path, reason: err.to_string() }),
        };
        let config: Self =
            toml::from_str(&text).map_err(|err| ConfigError { path: path.clone(), reason: err.to_string() })?;
        if config.wake_phrase.split_whitespace().next().is_none() {
            return Err(ConfigError { path, reason: "wake_phrase must not be empty".into() });
        }
        Ok(config)
    }
}

#[derive(Debug)]
pub struct ConfigError {
    pub path: PathBuf,
    pub reason: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.reason)
    }
}

impl std::error::Error for ConfigError {}

/// Find Familiar's home folder: the one holding `models/`, `familiar.toml`
/// and `.env`. `FAMILIAR_HOME` wins; otherwise search upward from the current
/// folder and then from the running program for a folder containing `models`.
pub fn find_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("FAMILIAR_HOME") {
        return Some(PathBuf::from(home));
    }
    let starts = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    starts.into_iter().flatten().find_map(|start| {
        start.ancestors().find(|dir| dir.join("models").is_dir()).map(Path::to_path_buf)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(toml::from_str::<Config>("").unwrap(), Config::default());
    }

    #[test]
    fn fields_override_individually() {
        let config: Config = toml::from_str("wake_phrase = \"Nova\"\nlisten_seconds = 5").unwrap();
        assert_eq!(config.wake_phrase, "Nova");
        assert_eq!(config.listen_seconds, 5.0);
        assert_eq!(config.voice, Config::default().voice);
    }

    #[test]
    fn unknown_settings_are_rejected() {
        assert!(toml::from_str::<Config>("wake_phrse = \"Nova\"").is_err());
    }
}
