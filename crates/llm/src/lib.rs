//! Familiar's connection to Claude. The client itself comes with the voice
//! loop; this crate currently only knows how to find the API key.

use std::path::Path;

use anyhow::{Result, bail};

pub const KEY_VAR: &str = "ANTHROPIC_API_KEY";
const PLACEHOLDER: &str = "your-key-here";

/// The Anthropic API key: from the environment if set, otherwise from `.env`
/// in Familiar's home folder.
///
/// Every caller goes through here, so moving the key somewhere safer later
/// (such as Windows Credential Manager) is a change to this one function.
pub fn api_key(home: &Path) -> Result<String> {
    let from_env = std::env::var(KEY_VAR).ok();
    let from_file = std::fs::read_to_string(home.join(".env")).ok().and_then(|text| read_var(&text, KEY_VAR));
    match from_env.or(from_file).filter(|key| !key.is_empty() && key != PLACEHOLDER) {
        Some(key) => Ok(key),
        None => bail!(
            "no API key: copy .env.example to .env in {} and set {KEY_VAR}",
            home.display()
        ),
    }
}

/// Read one variable from `.env`-style text: `NAME=value` lines, with
/// optional `export`, quotes around the value, and `#` comment lines.
fn read_var(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (key, value) = line.split_once('=')?;
        if key.trim() != name {
            return None;
        }
        let value = value.trim();
        let unquoted = ['"', '\'']
            .iter()
            .find_map(|&q| value.strip_prefix(q).and_then(|v| v.strip_suffix(q)))
            .unwrap_or(value);
        Some(unquoted.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_quoted_and_exported_values() {
        assert_eq!(read_var("ANTHROPIC_API_KEY=abc123", KEY_VAR).as_deref(), Some("abc123"));
        assert_eq!(read_var("ANTHROPIC_API_KEY = \"abc 123\" ", KEY_VAR).as_deref(), Some("abc 123"));
        assert_eq!(read_var("export ANTHROPIC_API_KEY='abc'", KEY_VAR).as_deref(), Some("abc"));
    }

    #[test]
    fn skips_comments_and_other_variables() {
        let text = "# ANTHROPIC_API_KEY=commented\nOTHER=1\n\nANTHROPIC_API_KEY=real\n";
        assert_eq!(read_var(text, KEY_VAR).as_deref(), Some("real"));
        assert_eq!(read_var("OTHER_ANTHROPIC_API_KEY=x", KEY_VAR), None);
        assert_eq!(read_var("", KEY_VAR), None);
    }
}
