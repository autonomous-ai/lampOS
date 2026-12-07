//! Counts-only host comparison for #9658/#9693. No audio, actions or tool dispatch.
//! Without arguments, constructs both wire requests without a key or a network call.
//! --live SECOND_CONFIG PAIRS uses the configured DeepSeek relay and its credential.
use lamp_msgs::AppTool;
use lamp_voice::app_tools::{self, Offered};
use lamp_voice::config::CHAT_INSTRUCTION;
use lamp_voice::second_config;
use lamp_voice::second_provider::net::{self, Chat, Message};
use lamp_voice::second_provider::probe::{self, cache};
use std::{env, io, path::Path, sync::Arc};

const SUMMARY: &str = "Counts squats and coaches your form during a workout.";
const QUESTIONS: [&str; 4] = [
    "Why does ice float?",
    "Why does a shadow move?",
    "How do birds keep warm?",
    "Why does the moon look bright?",
];

fn fixture() -> Offered {
    Offered {
        function: "gym_coach_get_progress".into(),
        app: "gym-coach".into(),
        title: "Gym Coach".into(),
        tool: AppTool {
            name: "get_progress".into(),
            description: "Tell how the training went this week.".into(),
            parameters: None,
            outside: false,
        },
    }
}

fn messages(note: Option<&str>, pair: usize) -> Vec<Message> {
    let mut context = cache::changing(pair as u32);
    if let Some(note) = note {
        context.push_str("\n\n");
        context.push_str(note);
    }
    vec![
        Message::system(CHAT_INSTRUCTION),
        Message::system(context),
        Message::user(QUESTIONS[pair % QUESTIONS.len()]),
    ]
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let offered = [fixture()];
    let mut functions = cache::functions();
    functions.extend(app_tools::functions(&offered));
    let declare: net::Declare = Arc::new(move || functions.clone());
    let (chat, pairs) = match args.as_slice() {
        [] => (
            Chat::deepseek(second_config::DEEPSEEK_MODEL, "offline", declare, false),
            0,
        ),
        [flag, file, count] if flag == "--live" => {
            let pairs = count
                .parse::<usize>()
                .ok()
                .filter(|n| (2..=100).contains(n) && n % 2 == 0)
                .ok_or_else(|| io::Error::other("choose an even number of pairs from 2 to 100"))?;
            let config = second_config::load_from_path(Path::new(file))?
                .with_environment(|name| env::var_os(name))?;
            let routes = probe::relay_routes(&config, probe::routes_on()).await;
            let relay = probe::deepseek_relay(&config, &routes)
                .ok_or_else(|| io::Error::other("no configured DeepSeek relay"))?;
            eprintln!("model={}{}", config.hosted.deepseek_model, relay.told());
            (
                Chat::deepseek_at(
                    relay.url(),
                    &config.hosted.deepseek_model,
                    config.llm_key.expose(),
                    declare,
                    false,
                ),
                pairs,
            )
        }
        _ => {
            return Err(io::Error::other(
                "usage: app_summary_pair [--live SECOND_CONFIG EVEN_PAIRS]",
            ));
        }
    };
    let chat = chat.map_err(io::Error::other)?;
    let without = app_tools::section(&offered);
    let full = app_tools::section_with(&offered, |_| Some(SUMMARY.into()));
    let notes = [without.as_deref(), full.as_deref()];
    for (arm, note) in notes.iter().enumerate() {
        let (bytes, tools) = chat.measured(&messages(*note, 0), None, &[]);
        println!(
            "fixture summary={} section_bytes={} request_bytes={bytes} tools={tools}",
            arm == 1,
            note.unwrap_or("").len()
        );
    }
    if pairs == 0 {
        return Ok(());
    }
    // Warm both layouts before counting; retain one client for the entire run.
    for note in notes {
        cache::ask(&chat, &messages(note, pairs))
            .await
            .map_err(io::Error::other)?;
    }
    let mut times = [Vec::new(), Vec::new()];
    for pair in 0..pairs {
        let mut matched = [None; 2];
        // Reverse order per repeat of each question, balance order within blocks.
        let first = (pair + pair / QUESTIONS.len()) % 2;
        for arm in [first, 1 - first] {
            match cache::ask(&chat, &messages(notes[arm], pair)).await {
                Ok(sample) => {
                    let cache::Asked {
                        first_ms,
                        prompt: tokens,
                        held: cached,
                    } = sample;
                    println!(
                        "pair={pair} summary={} first_ms={first_ms:?} prompt_tokens={tokens:?} cached_tokens={cached:?}",
                        arm == 1
                    );
                    matched[arm] = first_ms;
                }
                Err(e) => println!("pair={pair} summary={} failed={e}", arm == 1),
            }
        }
        if let [Some(a), Some(b)] = matched {
            times[0].push(a);
            times[1].push(b);
        }
    }
    for (arm, ms) in times.iter().enumerate() {
        println!(
            "summary={} matched={}/{} first_ms_p50={:?} first_ms_p90={:?}",
            arm == 1,
            ms.len(),
            pairs,
            probe::percentile(ms, 50),
            probe::percentile(ms, 90)
        );
    }
    if times[0].len() != pairs {
        return Err(io::Error::other("incomplete paired run"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_clause_is_the_only_difference_in_each_pair() {
        let offered = [fixture()];
        let plain = app_tools::section(&offered).unwrap();
        let full = app_tools::section_with(&offered, |_| Some(SUMMARY.into())).unwrap();
        let clause = format!(", which says what it does: \"{SUMMARY}\";");
        assert_eq!(full.matches(&clause).count(), 1);
        for pair in 0..QUESTIONS.len() {
            let mut with = messages(Some(&full), pair);
            with[1] = Message::system(with[1].words().unwrap().replace(&clause, ","));
            assert_eq!(with, messages(Some(&plain), pair));
        }
        assert_eq!(app_tools::section_with(&offered, |_| None), Some(plain));
        assert!(app_tools::section_with(&[], |_| panic!("no offered app")).is_none());
    }
}
