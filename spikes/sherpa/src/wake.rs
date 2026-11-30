//! Turns a plain-text wake phrase into the token sequence the keyword spotter wants.
//!
//! The spotter's model emits BPE tokens ("▁FA M IL IA R"), and a keyword is a
//! sequence of them. The reference tool encodes phrases with the model's
//! SentencePiece file; this spike uses greedy longest-match over `tokens.txt`,
//! which needs no extra dependency but may pick a different split.

use std::collections::HashSet;

use crate::models;

/// Words where greedy matching picks a split the model never detects. Found
/// with `explore`: for FAMILIAR only this one of 18 possible splits works.
const KNOWN_SPLITS: &[(&str, &str)] = &[("FAMILIAR", "▁FA M IL I AR")];

pub struct Tokens(HashSet<String>);

impl Tokens {
    pub fn load() -> Self {
        let file = models::root().join(models::KWS_DIR).join("tokens.txt");
        let text = std::fs::read_to_string(&file).expect("read tokens.txt");
        Self(text.lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect())
    }

    /// Encode a phrase such as "HEY FAMILIAR" as space-separated tokens.
    pub fn encode(&self, phrase: &str) -> String {
        let mut out = Vec::new();
        for word in phrase.to_uppercase().split_whitespace() {
            if let Some((_, split)) = KNOWN_SPLITS.iter().find(|(w, _)| *w == word) {
                out.push(split.to_string());
                continue;
            }
            let chars: Vec<char> = format!("▁{word}").chars().collect();
            let mut at = 0;
            while at < chars.len() {
                let len = (1..=chars.len() - at)
                    .rev()
                    .find(|&len| self.0.contains(&chars[at..at + len].iter().collect::<String>()))
                    .unwrap_or(1);
                out.push(chars[at..at + len].iter().collect::<String>());
                at += len;
            }
        }
        out.join(" ")
    }

    /// Every way to spell a single word with at most `max_tokens` tokens.
    pub fn all_splits(&self, word: &str, max_tokens: usize) -> Vec<String> {
        let chars: Vec<char> = format!("▁{}", word.to_uppercase()).chars().collect();
        let mut done = Vec::new();
        let mut stack = vec![(0usize, Vec::<String>::new())];
        while let Some((at, so_far)) = stack.pop() {
            if at == chars.len() {
                done.push(so_far.join(" "));
                continue;
            }
            if so_far.len() == max_tokens {
                continue;
            }
            for len in 1..=chars.len() - at {
                let piece: String = chars[at..at + len].iter().collect();
                if self.0.contains(&piece) {
                    let mut next = so_far.clone();
                    next.push(piece);
                    stack.push((at + len, next));
                }
            }
        }
        done.sort_by_key(|s| s.split(' ').count());
        done
    }
}

/// One keyword per line: "<tokens> @<LABEL>". The label is what a detection reports.
pub fn keywords_for(tokens: &Tokens, phrases: &[&str]) -> String {
    phrases
        .iter()
        .map(|p| format!("{} @{}", tokens.encode(p), p.replace(' ', "_")))
        .collect::<Vec<_>>()
        .join("\n")
}
