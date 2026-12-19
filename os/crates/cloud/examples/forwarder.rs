//! The Hermes/OpenClaw model forwarder alone (`pai_cloud::hermes_llm`), for a desk or a container with no lamp:
//! 127.0.0.1:7741, the company relay's DeepSeek with the relay key, the agent's own local token.
//!
//! `PAI_RELAY_KEY=... cargo run --release -p pai-cloud --example forwarder -- --state DIR [--second-json FILE] [--relay-base URL] [--port N]`
//!
//! - `--state DIR`: a folder this may write (made 0700 if missing); it keeps `hermes-token`, `search-token` and one
//!   `engine-token-<engine>` each (#10758) there (0600, made once). The agent (OpenClaw) sends the first as `Authorization: Bearer <token>`.
//! - `--second-json FILE`: the voice's `second.json`; only its `deepseek_base_url` / `llm_base_url` count, and only
//!   on the company relay's host. Without it, the company relay's DeepSeek.
//! - `--relay-base URL`: the relay's DeepSeek base (`https://`, no `?`, `#` or `@`), for a developer's own relay address (the virtual
//!   lamp's `relay.url`): the key goes there. Without it, the company relay's, as the lamp's own forwarder does.
//! - The relay key is read from the environment `PAI_RELAY_KEY`, never from the command line.
//!
//! It listens on the loopback only: in a container the agent must share its network namespace. It runs until
//! SIGTERM or Ctrl-C, after the chats in flight are drained. Nothing else of pai-cloud runs: no broker, no ping.
use std::os::unix::fs::DirBuilderExt as _;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: PAI_RELAY_KEY=... forwarder --state DIR [--second-json FILE] [--relay-base URL] [--port N]";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut state: Option<PathBuf> = None;
    let mut second: Option<PathBuf> = None;
    let mut relay_base: Option<String> = None;
    let mut port = pai_cloud::hermes_llm::PORT;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match (argument.as_str(), arguments.next()) {
            ("--state", Some(dir)) => state = Some(PathBuf::from(dir)),
            ("--second-json", Some(file)) => second = Some(PathBuf::from(file)),
            ("--relay-base", Some(url)) => relay_base = Some(url),
            ("--port", Some(number)) if number.parse::<u16>().is_ok_and(|n| n > 0) => {
                port = number.parse().unwrap_or(port);
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(state) = state else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let key = std::env::var("PAI_RELAY_KEY")
        .map(|key| key.trim().to_owned())
        .unwrap_or_default();
    if key.is_empty() {
        eprintln!(
            "forwarder: PAI_RELAY_KEY is not set (the relay key is read from the environment only)"
        );
        return ExitCode::from(2);
    }
    if let Err(error) = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&state)
    {
        eprintln!("forwarder: {}: {error}", state.display());
        return ExitCode::from(2);
    }
    let second_json = match second.as_deref().map(std::fs::read_to_string) {
        Some(Ok(text)) => Some(text),
        Some(Err(error)) => {
            eprintln!("forwarder: --second-json: {error}");
            return ExitCode::from(2);
        }
        None => None,
    };
    if let Some(base) = &relay_base
        && !(base.starts_with("https://")
            && base.len() <= 2048
            && !base.contains(['?', '#', '@'])
            && base.len() > "https://".len())
    {
        eprintln!(
            "forwarder: --relay-base must be an https:// address with a host and no ? # or @ (the key is sent there)"
        );
        return ExitCode::from(2);
    }
    let stop = async {
        let terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate());
        match terminate {
            Ok(mut terminate) => tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            },
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    };
    let mut said = |line: &str| eprintln!("forwarder: {line}");
    pai_cloud::hermes_llm::serve_at(
        relay_base.as_deref(),
        port,
        Some(&state),
        second_json.as_deref(),
        &key,
        None,
        stop,
        &mut said,
    )
    .await;
    ExitCode::SUCCESS
}
