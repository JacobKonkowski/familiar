# Familiar

A hands-free voice assistant for Windows. Say "Hey Familiar", ask a question,
and hear the answer. Speech recognition and synthesis run locally; Claude does
the thinking and can search the web.

**Status: early.** The speech stack has been proven in a spike. The app itself
is not built yet.

## Design

```
mic -> wake phrase -> voice activity -> transcription -> Claude -> phonemes -> Kokoro -> headset
```

| Piece | Choice |
|---|---|
| Language | Rust workspace |
| Speech (wake phrase, voice activity, transcription, synthesis) | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) |
| Pronunciation | [piper-phonemize](https://crates.io/crates/piper-phonemize) (espeak-ng) |
| Brain | Claude Haiku 5.5, escalating to Sonnet 5.5 on "think harder" |
| Window | Tauri 2 + React; closing it hides to the tray |

## Setup

Needs Rust 1.85 or newer on Windows.

Fetch the speech models (about 435 MB, from the official sherpa-onnx releases):

```powershell
.\scripts\fetch-models.ps1
```

Copy `.env.example` to `.env` and add your Anthropic API key. Nothing uses the
key yet; `.env` is ignored by git.

## The speech spike

`spikes/sherpa` exercises every speech component. The first build downloads
prebuilt native libraries and takes a few minutes.

| Command | What it does |
|---|---|
| `cargo run -p spike-sherpa --release` | File-based checks: synthesis, transcription, voice activity, wake phrases |
| `cargo run -p spike-sherpa --release -- mic` | Live microphone: prints wake-phrase detections and transcriptions |
| `cargo run -p spike-sherpa --release -- voice` | Compares dictionary and phonemizer pronunciation on awkward text |
| `cargo run -p spike-sherpa --release -- explore NOVA` | Finds a token split that makes a wake word detectable |

What the spike found:

- Everything builds and runs on Windows from the official `sherpa-onnx` crate.
- sherpa-onnx's dictionary-based pronunciation silently drops unknown words,
  numbers and symbols. Phonemizing first with piper-phonemize fixes that.
- A wake phrase works from plain text with no training, but only with the
  right token split. Of 18 possible splits of "FAMILIAR", one is detected.

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE). Familiar links piper-phonemize, which
is GPL because it builds on espeak-ng.
