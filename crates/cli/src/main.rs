//! Familiar in a terminal: the same runtime as the window, printing events.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use familiar_core::{Config, Event, find_home};
use familiar_speech::{Models, Voice};

const USAGE: &str = "\
Usage: familiar <command>

  listen [seconds] [--levels]   Run hands-free and print what happens.
                                Stops after `seconds` if given; --levels also
                                prints the microphone level.
  say <text> [file.wav]         Synthesize text to a WAV file (default: say.wav).
  key                           Check that an Anthropic API key can be found.
";

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        print!("{USAGE}");
        return Ok(());
    };
    let home = find_home().context("can't find Familiar's home folder (the one containing `models`)")?;
    let config = Config::load(&home)?;

    match command.as_str() {
        "listen" => {
            let seconds = args[1..].iter().find_map(|a| a.parse::<u64>().ok());
            let levels = args[1..].iter().any(|a| a == "--levels");
            listen(home, config, seconds.map(Duration::from_secs), levels)
        }
        "say" => {
            let text = args.get(1).context("say what? Usage: familiar say <text> [file.wav]")?;
            let file = args.get(2).map_or_else(|| PathBuf::from("say.wav"), PathBuf::from);
            say(&home, &config, text, &file)
        }
        "key" => {
            familiar_llm::api_key(&home)?;
            println!("API key found.");
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        other => bail!("unknown command `{other}`\n\n{USAGE}"),
    }
}

fn listen(home: PathBuf, config: Config, limit: Option<Duration>, levels: bool) -> Result<()> {
    println!("loading models...");
    let started = Instant::now();
    let (_handle, events) = familiar_runtime::start(home, config);
    let stamp = || format!("[{:6.1}s]", started.elapsed().as_secs_f32());

    while limit.is_none_or(|limit| started.elapsed() < limit) {
        let Ok(event) = events.recv_timeout(Duration::from_millis(200)) else { continue };
        match event {
            Event::Ready { microphone, wake_phrase } => {
                println!("{} ready on {microphone}. Say \"{wake_phrase}\". Ctrl+C to stop.", stamp());
            }
            Event::State { state } => println!("{} state  {state:?}", stamp()),
            Event::Wake { phrase } => println!("{} wake   {phrase}", stamp()),
            Event::Heard { text, seconds } => println!("{} heard  {text}  ({seconds:.1}s of speech)", stamp()),
            Event::Muted { muted } => println!("{} muted  {muted}", stamp()),
            Event::MicLevel { level } if levels => {
                println!("{} level  {}", stamp(), "#".repeat((level * 40.0) as usize));
            }
            Event::MicLevel { .. } => {}
            Event::Error { message } => bail!(message),
        }
    }
    Ok(())
}

fn say(home: &Path, config: &Config, text: &str, file: &Path) -> Result<()> {
    let voice = Voice::new(&Models::new(home.join(&config.models_dir)))?;
    let started = Instant::now();
    let speech = voice.speak(text, config.voice).context("nothing pronounceable in that text")?;
    speech.save(file)?;
    println!(
        "{:.1}s of speech in {:.2}s, written to {}",
        speech.seconds(),
        started.elapsed().as_secs_f32(),
        file.display()
    );
    Ok(())
}
