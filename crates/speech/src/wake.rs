use std::path::Path;

use anyhow::{Context, Result, anyhow};
use sentencepiece_rust::SentencePieceProcessor;
use sherpa_onnx::{KeywordSpotter, KeywordSpotterConfig, OnlineStream};

use crate::Models;

/// Listens to a continuous audio stream for one or more wake phrases.
///
/// Phrases are plain text; no training is involved. Short or common words
/// make poor wake phrases because they come up in ordinary speech.
pub struct WakeSpotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
    phrases: Vec<String>,
}

impl WakeSpotter {
    pub fn new(models: &Models, phrases: &[&str]) -> Result<Self> {
        let dir = Path::new(Models::WAKE);
        let part = |name: &str| models.file(dir.join(format!("{name}-epoch-12-avg-2-chunk-16-left-64.onnx")));

        let tokenizer = SentencePieceProcessor::open(models.file(dir.join("bpe.model"))?)
            .map_err(|err| anyhow!("could not load the wake-phrase tokenizer: {err}"))?;
        let keywords = phrases
            .iter()
            .enumerate()
            .map(|(i, phrase)| Ok(format!("{} @{i}", encode(&tokenizer, phrase)?)))
            .collect::<Result<Vec<_>>>()?
            .join("\n");

        let mut config = KeywordSpotterConfig::default();
        config.model_config.transducer.encoder = Some(part("encoder")?);
        config.model_config.transducer.decoder = Some(part("decoder")?);
        config.model_config.transducer.joiner = Some(part("joiner")?);
        config.model_config.tokens = Some(models.file(dir.join("tokens.txt"))?);
        config.model_config.num_threads = 1;
        config.keywords_buf = Some(keywords);

        let spotter = KeywordSpotter::create(&config).context("could not create the wake-phrase spotter")?;
        let stream = spotter.create_stream();
        Ok(Self { spotter, stream, phrases: phrases.iter().map(|p| p.to_string()).collect() })
    }

    /// Feed the next audio. Returns the phrase that was just spoken, if any.
    pub fn accept(&mut self, sample_rate: i32, samples: &[f32]) -> Option<&str> {
        self.stream.accept_waveform(sample_rate, samples);
        let mut heard = None;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            if let Some(result) = self.spotter.get_result(&self.stream) {
                if let Ok(index) = result.keyword.parse::<usize>() {
                    heard = Some(index);
                    self.spotter.reset(&self.stream);
                }
            }
        }
        heard.and_then(|i| self.phrases.get(i)).map(String::as_str)
    }
}

/// Spell a phrase in the spotter model's own tokens: "Hey Familiar" becomes
/// "▁HE Y ▁FA M IL I AR". The split has to be the one the model was trained
/// to emit; for "FAMILIAR" only 1 of the 18 possible spellings is ever detected.
fn encode(tokenizer: &SentencePieceProcessor, phrase: &str) -> Result<String> {
    let text: String = phrase.to_uppercase().chars().filter(|c| c.is_alphabetic() || c.is_whitespace()).collect();
    let pieces =
        tokenizer.encode_pieces(&text).map_err(|err| anyhow!("could not encode wake phrase {phrase:?}: {err}"))?;
    if pieces.is_empty() {
        return Err(anyhow!("wake phrase {phrase:?} has no letters"));
    }
    Ok(pieces.join(" "))
}
