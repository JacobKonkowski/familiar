# Familiar

A hands-free voice assistant for Windows. Say "Hey Familiar", ask a question,
and hear the answer. Speech recognition and synthesis run locally; Claude does
the thinking and can search the web.

**Status: skeleton.** Familiar wakes on its phrase, hears and transcribes what
you say, and shows it in a window that closes to the tray. It does not answer
yet: Claude, web search, spoken replies and memory are the next milestones.

## Design

```
mic -> wake phrase -> voice activity -> transcription -> Claude -> phonemes -> Kokoro -> headset
       \________________ working today ________________/   \____________ next ____________/
```

| Piece | Choice |
|---|---|
| Language | Rust workspace |
| Speech (wake phrase, voice activity, transcription, synthesis) | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) |
| Pronunciation | [piper-phonemize](https://crates.io/crates/piper-phonemize) (espeak-ng) |
| Brain | Claude Haiku 5.5, escalating to Sonnet 5.5 on "think harder" |
| Window | Tauri 2 + React; closing it hides to the tray |

Nothing you say is transcribed until the wake phrase is heard. After that
Familiar stays awake for a few seconds of silence, so a follow-up needs no
wake phrase.

## Setup

Needs Windows, Rust 1.85 or newer, and Node.js for the window.

Fetch the speech models (about 435 MB, from the official sherpa-onnx releases):

```powershell
.\scripts\fetch-models.ps1
```

Copy `.env.example` to `.env` and add your Anthropic API key. Nothing uses the
key yet; `.env` is ignored by git.

## Running

The first build downloads prebuilt native libraries and takes a few minutes.

In a terminal, printing what it hears:

```powershell
cargo run --release -p familiar-cli -- listen
```

As a window:

```powershell
cd app
npm install
npm run tauri dev
```

Closing the window hides it to the tray. The tray menu has Show, Mute
microphone and Exit.

Other CLI commands: `say "<text>" [file.wav]` synthesizes speech to a file, and
`key` checks that the API key can be found.

## Settings

Optional. Create `familiar.toml` next to `models/`:

```toml
wake_phrase = "Hey Familiar"   # plain text, no training needed
voice = 0                      # Kokoro voice number, 0 to 10
listen_seconds = 8.0           # how long it stays awake in silence
end_of_speech_seconds = 0.6    # how much silence ends what you're saying
```

## Layout

| Crate | Role |
|---|---|
| `crates/core` | Conversation state machine, events, settings. No I/O. |
| `crates/audio` | Microphone capture |
| `crates/speech` | The sherpa-onnx models: wake phrase, voice activity, transcription, voice |
| `crates/runtime` | Wires the above together and emits events |
| `crates/llm` | Claude connection; so far only finds the API key |
| `crates/cli` | The `familiar` terminal program |
| `app` | The Tauri window (`src-tauri`) and its React frontend (`src`) |
| `spikes/sherpa` | The original experiment that proved the speech stack |

## Tests

```powershell
cargo test
```

The hands-free tests in `crates/runtime` synthesize speech with Kokoro and
feed it through the pipeline in place of a microphone. They need the models
and are skipped if those are missing.

## Things learned along the way

- sherpa-onnx's dictionary-based pronunciation silently drops unknown words,
  numbers and symbols. Phonemizing first with piper-phonemize fixes that.
- A wake phrase works from plain text, but only when spelled in exactly the
  tokens the spotter model was trained to emit: of 18 possible spellings of
  "FAMILIAR", one is detected. The model's own SentencePiece tokenizer
  produces it.
- Transcription often mishears or clips the first word ("Pay familiar" for
  "Hey Familiar"), so the wake phrase is matched leniently at the start.

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE). Familiar links piper-phonemize, which
is GPL because it builds on espeak-ng.
