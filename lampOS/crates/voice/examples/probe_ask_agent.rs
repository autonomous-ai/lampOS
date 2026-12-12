//! `probe_ask_agent PROVIDER_CONFIG SECOND_CONFIG RUNS ARM...`: whether
//! the second route's model calls `ask_agent` for the trip clip after each
//! arm's history (`lamp_voice::second_provider::probe::ask_agent`, #9961).
//! Run only when named, with `LAMP_HARD_ASKS_TO_AGENT=on` and a tasks
//! part (`LAMP_TASKS_DIR`). It prints counts only.
use std::{io, path::PathBuf};

fn main() -> io::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [provider, second, runs, arms @ ..] = arguments.as_slice() else {
        return Err(io::Error::other(
            "usage: probe_ask_agent PROVIDER_CONFIG SECOND_CONFIG RUNS ARM...",
        ));
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(lamp_voice::second_provider::probe::ask_agent::run(
            &PathBuf::from(provider),
            &PathBuf::from(second),
            runs.parse().map_err(io::Error::other)?,
            arms,
        ))
}
