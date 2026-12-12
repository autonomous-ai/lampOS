//! The ask-agent probe (`cargo run --example probe_ask_agent`, #9961):
//! whether the second route's model calls `ask_agent` for the trip clip
//! when the conversation already holds a hand-over. On lamp-52e6
//! (kit-9646, 12 Dec) the same trip ask 20 times ~80 s apart got
//! `ask_agent` 6 of 20.
//!
//! Each run asks [`TRIP`] as a spoken turn's first round, as the handover
//! probe does ([`super::handover::messages`]), with the character told
//! `agent_asks::CHARACTER_NOTE` (`agent_asks::with_note`) and the
//! functions a spoken turn declares (`ask_agent` among them with
//! `LAMP_HARD_ASKS_TO_AGENT=on`). The history is the process's thread,
//! filled as the route fills it (`thread::Thread`: the person's words, a
//! kept call, a written note, the lamp's words, each cut as it cuts them),
//! so the worker's own `messages_marked` tells it. Arms:
//!
//! - `none`: no history.
//! - `same`: [`TRIP`] answered "Let me check." with no call, then the
//!   agent's answer as its own exchange (`say::agent_turn`'s written note,
//!   the answer as the lamp's words): as the route kept it before #9961.
//! - `other`: the same shape for another research ask ([`OTHER`]).
//! - `kept`: `same` with the `ask_agent` call kept as the route keeps it
//!   now (`second_provider::kept_ask` on `agent_asks::hand`'s answer).
//!
//! For trying a wording, `PROBE_ASK_AGENT_RESULT` replaces the kept call's
//! result, `PROBE_ASK_AGENT_AFTER` adds a system note after the history,
//! and `PROBE_ASK_AGENT_LINE` asks another line in place of [`TRIP`].
//!
//! It prints counts only, never the character or what the model said.
use super::super::net::{self, Chat, ChatEvent, Message};
use super::super::worker;
use std::{collections::BTreeMap, io, path::Path, sync::Arc, time::Instant};

/// The kit's trip clip (kit-9646 `claude-ask`/`codex-ask`).
pub const TRIP: &str = "Hello Lamp, plan a three-day trip to Hue.";
/// Another research ask, for the `other` arm.
pub const OTHER: &str = "Hello Lamp, find out which beaches near Da Nang are best in December.";
/// A stand-in for the agent's plan (no real one was kept): the thread
/// keeps its first 400 bytes as the lamp's words.
pub const PLAN: &str = "Here's a three-day plan for Hue. Day one: start at the Imperial City \
    in the morning, walk the Citadel walls, then lunch on bun bo Hue near Dong Ba market and \
    take a sunset boat on the Perfume River. Day two: ride out to the royal tombs, Minh Mang \
    in the morning and Khai Dinh after lunch, then the Thien Mu pagoda at dusk. Day three: \
    a morning at Tam Giang lagoon, back for a cooking class, and an evening at the walking \
    street. Stay near the river; book the boat a day ahead.";
/// A stand-in answer for [`OTHER`].
pub const BEACHES: &str = "In December the beaches near Da Nang are cool and often rough. My \
    Khe is the easiest, with lifeguards and calmer mornings; An Bang near Hoi An is quieter \
    with good cafes; Lang Co, an hour north, is the prettiest but windier. Expect 22 to 25 \
    degrees and some rain, so swim in the morning and check the flags.";

/// What a request did: `ask_agent`, another function first, or no call.
fn judged(calls: &[net::ToolCall]) -> String {
    calls
        .first()
        .map_or_else(|| "self".to_owned(), |call| call.name.clone())
}

/// The thread holds the arm's history, the requests numbered from 1.
pub fn hold(arm: &str) -> io::Result<()> {
    let now = Instant::now();
    let mut thread = crate::thread::THREAD
        .lock()
        .map_err(|_| io::Error::other("the thread is poisoned"))?;
    thread.forget();
    let (asked, answer, kept) = match arm {
        "none" => return Ok(()),
        "same" => (TRIP, PLAN, false),
        "other" => (OTHER, BEACHES, false),
        "kept" => (TRIP, PLAN, true),
        _ => return Err(io::Error::other("arm: none, same, other or kept")),
    };
    thread.person(asked, true, now);
    if kept {
        let args = serde_json::json!({ "ask": asked.trim_start_matches("Hello Lamp, ") });
        let handed = serde_json::json!({
            "handed_to_agent": true,
            "next": crate::agent_asks::HOLDING_NEXT,
        });
        let (args, result) =
            crate::second_provider::kept_ask(crate::agent_asks::TOOL, &args, &handed)
                .ok_or_else(|| io::Error::other("the hand-over is not kept"))?;
        // A wording tried in place of the product's, for this probe only.
        let result = std::env::var("PROBE_ASK_AGENT_RESULT")
            .ok()
            .map(|told| &*Box::leak(told.into_boxed_str()))
            .or(result);
        thread.called_told(1, crate::agent_asks::TOOL, &args, result);
    }
    thread.lamp(1, "Let me check.", now);
    thread.finished(1, now);
    thread.written(2, &crate::say::agent_turn(answer));
    thread.lamp(2, answer, now);
    thread.finished(2, now);
    Ok(())
}

/// A request's first calls.
async fn asked(chat: &Chat, messages: &[Message]) -> net::Result<Vec<net::ToolCall>> {
    let mut stream = chat.send(messages).await?;
    let mut called = Vec::new();
    while let Some(event) = stream.next().await? {
        if let ChatEvent::ToolCalls(calls) = event
            && called.is_empty()
        {
            called = calls;
        }
    }
    Ok(called)
}

/// `probe_ask_agent PROVIDER_CONFIG SECOND_CONFIG RUNS ARM...`: [`TRIP`]
/// asked `runs` times after each arm's history.
pub async fn run(
    provider_config: &Path,
    second_config: &Path,
    runs: u32,
    arms: &[String],
) -> io::Result<()> {
    if !crate::agent_asks::hard_on() {
        return Err(io::Error::other(
            "the probe asks with LAMP_HARD_ASKS_TO_AGENT=on",
        ));
    }
    let flags = crate::agent_tasks::arguments_from_environment();
    let (Some(place), _) = crate::agent_tasks::take(&flags)? else {
        return Err(io::Error::other(
            "no tasks part in the environment (LAMP_TASKS_DIR): ask_agent isn't offered",
        ));
    };
    let provider = crate::config::ProviderConfig::load(provider_config)?;
    let character = crate::agent_asks::with_note(
        worker::spoken_character(&provider.instruction(false)?, true, true),
        true,
    );
    let config = crate::second_config::load_from_path(second_config)?
        .with_environment(|name| std::env::var_os(name))?;
    let route =
        worker::RouteFlags::from_values(|name| std::env::var_os(name)).map_err(io::Error::other)?;
    let mut settings = super::cache::settings();
    settings.tasks = Some(place.clone());
    let places = settings.clock && settings.places;
    let declared = worker::with_look(worker::time_elsewhere(
        crate::tools::declared(&settings),
        places,
    ));
    let offered = declared
        .iter()
        .any(|tool| tool.name == crate::agent_asks::TOOL);
    let count = declared.len();
    let declare: net::Declare = Arc::new(move || declared.clone());
    let credentials = std::env::var_os(crate::second_config::CREDENTIALS_ENV);
    let chat =
        worker::services(config, &provider, route, credentials.as_deref(), declare)?.chat_client();
    let time = crate::agent_tasks::noted(
        crate::local_time::told_asked_here(settings.clock, places),
        Some(&place),
    );
    let staff = worker::staff_noting(place);
    // Another line asked in place of the trip, for this probe only (a
    // follow-up on the answer, which the model should answer itself).
    let line = std::env::var("PROBE_ASK_AGENT_LINE").unwrap_or_else(|_| TRIP.to_owned());
    println!(
        "ask_agent probe: {count} functions, ask_agent offered={offered}, {runs} runs per arm"
    );
    for arm in arms {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        let mut history = 0;
        for _ in 0..runs {
            hold(arm)?;
            let mut told = worker::system_message(&character, time.as_deref(), "", None, None);
            // A note tried after the history, for this probe only.
            if let Ok(after) = std::env::var("PROBE_ASK_AGENT_AFTER")
                && !told.history.is_empty()
            {
                told.history.push(Message::system(after));
            }
            history = told.history.len();
            let outcome = match asked(&chat, &super::handover::messages(told, &staff, &line)).await
            {
                Ok(calls) => judged(&calls),
                Err(error) => {
                    println!("ask_agent probe arm={arm} failed: {error}");
                    "failed".to_owned()
                }
            };
            *counts.entry(outcome).or_default() += 1;
        }
        let right = counts
            .get(crate::agent_asks::TOOL)
            .copied()
            .unwrap_or_default();
        let shown: Vec<String> = counts
            .iter()
            .map(|(name, n)| format!("{name}={n}"))
            .collect();
        println!(
            "ask_agent probe arm={arm} history_messages={history} ask_agent={right}/{runs}: {}",
            shown.join(" ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `kept` arm tells the hand-over as its call with its fixed
    /// result, the `same` arm as words alone, through the worker's own
    /// history.
    #[test]
    fn the_kept_arm_tells_the_hand_over_as_its_call() {
        let _one = crate::provider_worker::tests::one_thread();
        let before = std::mem::take(
            &mut *crate::thread::THREAD
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        crate::thread::THREAD.clear_poison();
        crate::remember::clear_forgotten_thread(&mut crate::thread::Thread::new());
        let told = |arm: &str| {
            hold(arm).unwrap();
            worker::system_message("You are a lamp.", None, "", None, None).history
        };
        let kept = told("kept");
        let same = told("same");
        let none = told("none");
        *crate::thread::THREAD
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = before;
        let results = |history: &[Message]| {
            history
                .iter()
                .filter(|message| message.role == "tool")
                .count()
        };
        assert_eq!(results(&kept), 1, "{kept:?}");
        assert_eq!(kept.len(), same.len() + 2, "{kept:?}");
        assert_eq!(results(&same), 0);
        assert!(none.is_empty());
    }
}
