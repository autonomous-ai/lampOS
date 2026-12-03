//! #9204. Synthesize each freshly generated eval answer on both HTTP models.
//! This probe never starts the voice service, the audio bus, or a speaker.
use super::super::net::{Chat, ChatEvent, Message, Tts, Turn};
use crate::second_config::{self, TtsProvider};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const QUESTIONS: &str = include_str!("speech_pairs.tsv");
const MODELS: [&str; 2] = ["eleven_v4_turbo", "eleven_flash_v2_5"];
const LISTEN: [&str; 4] = ["A1", "A13", "A17", "C1.3"];

async fn answer(chat: &Chat, history: &[Message]) -> io::Result<String> {
    let mut stream = chat.send(history).await.map_err(io::Error::other)?;
    let mut text = String::new();
    while let Some(event) = stream.next().await.map_err(io::Error::other)? {
        match event {
            ChatEvent::Text(delta) => text.push_str(&delta),
            ChatEvent::Done if !stream.stopped_at_length() && !text.trim().is_empty() => {
                return Ok(text.trim().to_owned());
            }
            _ => return Err(io::Error::other("expected a complete spoken text answer")),
        }
        if text.len() > 4096 {
            return Err(io::Error::other("eval answer too long"));
        }
    }
    Err(io::Error::other("unfinished eval answer"))
}

async fn synthesize(tts: &Tts, text: &str, request: u64, wav: Option<&Path>) -> io::Result<usize> {
    let turn = Turn {
        request,
        heard_at: Instant::now(),
    };
    let mut audio = tts.speak_for(text, turn).await.map_err(io::Error::other)?;
    let mut writer = wav
        .map(|path| {
            hound::WavWriter::create(
                path,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 24_000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .map_err(io::Error::other)
        })
        .transpose()?;
    let mut samples = 0;
    while let Some(packet) = audio.next().await.map_err(io::Error::other)? {
        samples += packet.len();
        if samples > 24_000 * 90 {
            return Err(io::Error::other("speech exceeded the fixture bound"));
        }
        if let Some(w) = writer.as_mut() {
            for sample in packet {
                w.write_sample(sample).map_err(io::Error::other)?;
            }
        }
    }
    if samples == 0 {
        return Err(io::Error::other("empty speech response"));
    }
    if let Some(w) = writer {
        w.finalize().map_err(io::Error::other)?;
    }
    Ok(samples)
}

pub async fn run(provider: &Path, second: &Path, output: &Path) -> io::Result<()> {
    fs::create_dir(output)?;
    let provider = crate::config::ProviderConfig::load(provider)?;
    let character = super::super::worker::spoken_character(
        &provider.instruction_without_person(false)?,
        false,
        false,
    );
    let mut config =
        second_config::load_from_path(second)?.with_environment(|k| std::env::var_os(k))?;
    if config.tts_provider != TtsProvider::ElevenLabs {
        return Err(io::Error::other("expected configured ElevenLabs voice"));
    }
    let routes = super::relay_routes(&config, super::routes_on()).await;
    let (_, chat, _, _) = super::deepseek_relay_arm(&config, &routes, Arc::new(Vec::new))?
        .ok_or_else(|| io::Error::other("product DeepSeek relay unavailable"))?;
    let speech = super::speech_relay(&config, &routes);
    println!(
        "speech pairs {} voice={}",
        speech.told(),
        super::super::net::voice_told(config.tts_provider, config.tts_voice.as_deref())
    );
    config.tts_base_url = speech.url().to_owned();
    let mut voices = Vec::new();
    for model in MODELS {
        config.tts_model = Some(model.to_owned());
        voices.push(Tts::new(&config).map_err(io::Error::other)?);
    }
    let mut answers = File::create(output.join("answers.jsonl"))?;
    let mut fixed = Vec::new();
    let mut history = Vec::new();
    for line in QUESTIONS.lines() {
        let (id, question) = line.split_once('\t').expect("pinned question");
        if id.starts_with('A') || id.ends_with(".seed") {
            history = vec![Message::system(&character)];
        }
        history.push(Message::user(question));
        let text = tokio::time::timeout(Duration::from_secs(45), answer(&chat, &history)).await??;
        history.push(Message::assistant(&text));
        writeln!(answers, "{}", serde_json::json!({"id": id, "answer": text}))?;
        fixed.push((id, text));
    }
    for voice in &voices {
        let _ = voice.warm().await;
    }
    let mut rows = File::create(output.join("pairs.tsv"))?;
    writeln!(rows, "request\tid\tmodel\torder\tchars\tsamples\tclip")?;
    for (i, (id, text)) in fixed.iter().enumerate() {
        for pos in 0..2 {
            let arm = (i + pos) % 2;
            let request = (2 * i + pos + 1) as u64;
            let clip = LISTEN
                .contains(id)
                .then(|| format!("{id}-{}.wav", MODELS[arm]));
            let path = clip.as_ref().map(|name| output.join(name));
            let samples = tokio::time::timeout(
                Duration::from_secs(90),
                synthesize(&voices[arm], text, request, path.as_deref()),
            )
            .await??;
            writeln!(
                rows,
                "{request}\t{id}\t{}\t{}\t{}\t{samples}\t{}",
                MODELS[arm],
                pos + 1,
                text.chars().count(),
                clip.as_deref().unwrap_or("-")
            )?;
        }
    }
    Ok(())
}
