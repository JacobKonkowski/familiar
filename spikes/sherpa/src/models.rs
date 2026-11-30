//! Loads each sherpa-onnx model from the workspace's `models/` folder.

use std::path::PathBuf;

use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts,
    OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsModelConfig, SileroVadModelConfig,
    VadModelConfig, VoiceActivityDetector,
};

pub const KWS_DIR: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01";
const MOONSHINE_DIR: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";

pub fn root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models"))
}

fn path(relative: &str) -> Option<String> {
    let full = root().join(relative);
    assert!(full.exists(), "missing model file: {}", full.display());
    Some(full.to_string_lossy().into_owned())
}

pub fn kokoro() -> OfflineTts {
    let config = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: path("kokoro-en-v0_19/model.onnx"),
                voices: path("kokoro-en-v0_19/voices.bin"),
                tokens: path("kokoro-en-v0_19/tokens.txt"),
                lexicon: path("lexicon-en-us.txt"),
                ..Default::default()
            },
            num_threads: 4,
            ..Default::default()
        },
        // One sentence per synthesis pass, so the progress callback fires per sentence.
        max_num_sentences: 1,
        ..Default::default()
    };
    OfflineTts::create(&config).expect("create Kokoro")
}

pub fn moonshine() -> OfflineRecognizer {
    let mut config = OfflineRecognizerConfig::default();
    config.model_config.moonshine.encoder = path(&format!("{MOONSHINE_DIR}/encoder_model.ort"));
    config.model_config.moonshine.merged_decoder =
        path(&format!("{MOONSHINE_DIR}/decoder_model_merged.ort"));
    config.model_config.tokens = path(&format!("{MOONSHINE_DIR}/tokens.txt"));
    config.model_config.num_threads = 4;
    OfflineRecognizer::create(&config).expect("create Moonshine")
}

pub fn vad() -> VoiceActivityDetector {
    let config = VadModelConfig {
        silero_vad: SileroVadModelConfig {
            model: path("silero_vad.onnx"),
            threshold: 0.5,
            // How much silence ends an utterance. This is the hands-free "you stopped talking" delay.
            min_silence_duration: 0.5,
            min_speech_duration: 0.25,
            window_size: 512,
            max_speech_duration: 30.0,
        },
        sample_rate: 16000,
        num_threads: 1,
        ..Default::default()
    };
    VoiceActivityDetector::create(&config, 60.0).expect("create VAD")
}

pub fn spotter(keywords: &str) -> KeywordSpotter {
    let mut config = KeywordSpotterConfig::default();
    let model = |part: &str| path(&format!("{KWS_DIR}/{part}-epoch-12-avg-2-chunk-16-left-64.onnx"));
    config.model_config.transducer.encoder = model("encoder");
    config.model_config.transducer.decoder = model("decoder");
    config.model_config.transducer.joiner = model("joiner");
    config.model_config.tokens = path(&format!("{KWS_DIR}/tokens.txt"));
    config.model_config.num_threads = 1;
    config.keywords_buf = Some(keywords.to_string());
    KeywordSpotter::create(&config).expect("create keyword spotter")
}
