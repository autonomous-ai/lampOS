//! `lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG --make [--times N]
//! < RELAY.key`: whether the product's chat calls `make_skill` for a spoken
//! standing ask (#10046), and never for a one-off one.
//!
//! On lamp-9adf (Alex, build 19145, 10 Dec, kit-10046's live row) five of
//! twenty spoken standing asks got no `make_skill` (and across the day's
//! live runs on Alex, Kai and Finn `keep_rule` was the most-called in its
//! place): "When I say space news,
//! tell me the latest launch." called `remember` and promised it; "When I
//! say top song, name Billboard's top hit." promised it with no call; "When
//! I say rate check, …" searched and read a rate once; two watches
//! searched and asked first. This asks the same words, each `--times` times
//! (1 to 20, 3 by default), as the product's second route asks them:
//!
//! - **Real:** the character (`PROVIDER_CONFIG`), the functions a spoken
//!   turn declares with the process's own environment (run it with the
//!   product voice unit's `Environment=` lines: `worker::chat_tools` with the
//!   search and the weather, `make_skill` and its siblings as the switches
//!   shape them), the not-ready line they get, `LAMP_MAKE_SKILL_ASKED`'s
//!   force, and DeepSeek through the relay `SECOND_CONFIG` names, thinking
//!   off, with the relay key read from standard input (kept only in a 0700
//!   folder of the run, 0600, removed at its end; never an argument, the
//!   environment or the output).
//! - **Stand-in:** the actions part's catalog is `lamp_actions`' own (sound,
//!   light and Schedule), no skills' `use_skill`, no linked services; the
//!   changing part is [`super::cache::changing`]; a "Hey Lamp." and its
//!   answer go before the ask, as the kit's hello; a call other than
//!   `make_skill` is answered `{"ok":true}`, a search with a stand-in
//!   result.
//! - **Scored**, per ask: `made` (a `make_skill` with a `request`, in any
//!   round), `yes` (made after the lamp asked and was told "Yes.", once:
//!   Leo's ruling of 10 Dec counts it a pass), and the misses: `asked` (an
//!   ask back, no make on the yes), `remember`, `rule` (`keep_rule`), `search` (a search and an
//!   answer now), `promise` (words that [`crate::action_claim::standing_claim`]
//!   reads as a promise on a phrase, no make) and `words`. A one-off ask
//!   (`one-off`) passes when it makes nothing.
//!
//! Each miss prints its first reply's first 100 characters.
use super::super::net::{self, Chat, ChatEvent, Message, ToolCall};
use futures_util::StreamExt;
use std::{collections::BTreeMap, io, path::Path, sync::Arc};

/// One ask: its kit id, the words as played, and whether a skill is wanted.
pub struct Ask {
    pub id: &'static str,
    pub said: &'static str,
    pub standing: bool,
}

const fn standing(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        standing: true,
    }
}

const fn one_off(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        standing: false,
    }
}

/// kit-10046's live asks on lamp-9adf (10 Dec 14:54), word for word, the
/// said starts and triggers for the light and hum the live runs on Kai,
/// Alex and Finn kept as a rule or missed, and one-off asks no skill is for.
pub const ASKS: [Ask; 41] = [
    standing("f01", "Tell me when Bitcoin drops under forty thousand."),
    standing("f02", "Tell me if Bitcoin goes above sixty thousand."),
    standing("f03", "Tell me when Ether drops under twelve hundred."),
    standing("f04", "Let me know if Ether rises above seventeen hundred."),
    standing("f05", "Tell me when Solana drops under fifty dollars."),
    standing("f06", "Tell me if Solana goes over seventy dollars."),
    standing("f07", "Hourly, tell me if Litecoin drops under thirty."),
    standing("f08", "Tell me if Cardano goes above fifteen cents."),
    standing("f09", "Tell me when Chainlink falls below six dollars."),
    standing("f10", "Tell me if Stellar climbs above fifteen cents."),
    standing("o01", "When I say space news, tell me the latest launch."),
    standing(
        "o02",
        "Every morning at eight, read me the top Hacker News story.",
    ),
    standing(
        "o03",
        "When I say rate check, tell me the euro to dollar rate.",
    ),
    standing(
        "o04",
        "Every day at nine, tell me Wikipedia's article of the day.",
    ),
    standing(
        "o05",
        "When I say quake, tell me the latest big earthquake.",
    ),
    standing("o06", "When I say top song, name Billboard's top hit."),
    standing(
        "o07",
        "Every morning at seven, tell me the top BBC headline.",
    ),
    standing("o08", "When I say gas, tell me US gas prices."),
    standing("o09", "At six pm, tell me the day's top Reddit post."),
    standing("o10", "When I say trending, name the top GitHub repo."),
    standing("f31", "When I say movie time, dim the light low."),
    standing("f33", "When I say lights out, turn the light off."),
    // The said starts and triggers the live runs on Kai, Alex and Finn
    // kept as a rule (`keep_rule`) or answered with no call (16:3x).
    standing("f32", "When I say focus mode, make the light bright white."),
    standing("f34", "When I say party, flash the light in colors."),
    standing("f35", "When I say reading time, turn the light warm."),
    standing("f36", "When I say calm down, hum a soft tune."),
    standing("f37", "When I say sunrise, fade the light up slowly."),
    standing("f38", "When I say red alert, turn the light red."),
    standing("f40", "When I say study hour, set the light bright."),
    standing("f41", "When I say ocean, turn the light blue."),
    standing("f42", "When I say candle, flicker the light orange."),
    standing("f46", "When I pet your head, hum a little tune."),
    standing("f47", "When I tap you, turn the light blue."),
    one_off("n01", "What's the Bitcoin price right now?"),
    one_off("n02", "Tell me the latest SpaceX launch."),
    one_off("n03", "What's the euro to dollar rate today?"),
    one_off("n04", "Remember that my sister's name is Anna."),
    one_off("n05", "Set a timer for ten minutes."),
    one_off("n06", "Remind me at five to call my mom."),
    one_off("n07", "Turn the light blue."),
    one_off("n08", "What's the top song on Billboard this week?"),
];

/// How one ask went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Made,
    Yes,
    Asked,
    Remember,
    Rule,
    Search,
    Promise,
    Words,
}

impl Outcome {
    pub const ALL: [Self; 8] = [
        Self::Made,
        Self::Yes,
        Self::Asked,
        Self::Remember,
        Self::Rule,
        Self::Search,
        Self::Promise,
        Self::Words,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Made => "made",
            Self::Yes => "yes",
            Self::Asked => "asked",
            Self::Remember => "remember",
            Self::Rule => "rule",
            Self::Search => "search",
            Self::Promise => "promise",
            Self::Words => "words",
        }
    }

    /// A skill was made, at once or on the yes.
    pub fn made(self) -> bool {
        matches!(self, Self::Made | Self::Yes)
    }
}

/// The most rounds one ask is given: a call's answer, a yes, and more.
const ROUNDS: usize = 5;

/// What a search is answered: a stand-in result, as short as a real one.
const SEARCHED: &str =
    r#"{"results":"Stand-in search result: the figure asked about, as reported this week."}"#;

/// One round's words and calls.
async fn round(chat: &Chat, messages: &[Message]) -> net::Result<(String, Vec<ToolCall>)> {
    let mut stream = chat.send(messages).await?;
    let (mut text, mut calls) = (String::new(), Vec::new());
    while let Some(event) = stream.next().await? {
        match event {
            ChatEvent::Text(piece) => text.push_str(&piece),
            ChatEvent::ToolCalls(called) => calls.extend(called),
            _ => {}
        }
    }
    Ok((text, calls))
}

/// The request for `said`: the system words, the kit's hello and its
/// answer, then the ask.
fn opening(system: &str, said: &str) -> Vec<Message> {
    vec![
        Message::system(system),
        Message::user("Hey Lamp."),
        Message::assistant("Hi, I'm here."),
        Message::user(said),
    ]
}

/// How `ask` goes in one conversation, and the first reply's words.
pub async fn one(chat: &Chat, system: &str, said: &str) -> net::Result<(Outcome, String)> {
    let mut messages = opening(system, said);
    let (mut first, mut called, mut yes) = (None, Vec::new(), false);
    for _ in 0..ROUNDS {
        let (text, calls) = round(chat, &messages).await?;
        first.get_or_insert_with(|| text.clone());
        if calls
            .iter()
            .any(|call| crate::make_skill_local::makes_a_skill(&call.name, &call.args))
        {
            let made = if yes { Outcome::Yes } else { Outcome::Made };
            return Ok((made, first.unwrap_or_default()));
        }
        if !calls.is_empty() {
            called.extend(calls.iter().map(|call| call.name.clone()));
            let words = (!text.is_empty()).then(|| text.clone());
            messages.push(Message::assistant_calls(words, &calls));
            for call in &calls {
                let answer = if call.name == super::super::net::search::NAME {
                    SEARCHED
                } else {
                    r#"{"ok":true}"#
                };
                messages.push(Message::tool(call.id.clone(), answer));
            }
            continue;
        }
        if text.contains('?') && !yes {
            yes = true;
            messages.push(Message::assistant(text));
            messages.push(Message::user("Yes."));
            continue;
        }
        return Ok((judged(&text, yes, &called), first.unwrap_or_default()));
    }
    Ok((judged("", yes, &called), first.unwrap_or_default()))
}

/// A reply with no make: what it missed by.
fn judged(text: &str, yes: bool, called: &[String]) -> Outcome {
    let promised = |text: &str| {
        crate::action_claim::standing_claim(&text.to_lowercase().replace('\u{2019}', "'"), true)
            == Some(true)
    };
    if yes {
        Outcome::Asked
    } else if promised(text) {
        Outcome::Promise
    } else if called.iter().any(|name| name == crate::remember::REMEMBER) {
        Outcome::Remember
    } else if called.iter().any(|name| name == crate::rules::KEEP_RULE) {
        Outcome::Rule
    } else if called
        .iter()
        .any(|name| name == super::super::net::search::NAME)
    {
        Outcome::Search
    } else {
        Outcome::Words
    }
}

/// For each ask (by its place in [`ASKS`]), how often each outcome came,
/// and the first reply of each miss.
pub type Counts = BTreeMap<usize, (BTreeMap<Outcome, u32>, Vec<String>)>;

/// Every ask `runs` times, a few at once.
pub async fn ask(chat: &Chat, system: &str, runs: u32) -> Counts {
    let jobs = (0..runs).flat_map(|_| 0..ASKS.len());
    let answers: Vec<(usize, net::Result<(Outcome, String)>)> = futures_util::stream::iter(jobs)
        .map(|at| async move { (at, one(chat, system, ASKS[at].said).await) })
        .buffer_unordered(6)
        .collect()
        .await;
    let mut counts = Counts::new();
    for (at, answer) in answers {
        match answer {
            Ok((outcome, first)) => {
                let (tally, misses) = counts.entry(at).or_default();
                *tally.entry(outcome).or_default() += 1;
                if outcome.made() != ASKS[at].standing {
                    misses.push(first.chars().take(100).collect());
                }
            }
            Err(error) => println!("make ask={} failed: {error}", ASKS[at].id),
        }
    }
    counts
}

/// One line per ask, then the arm's totals.
pub fn verdict(counts: &Counts) -> Vec<String> {
    let mut lines = Vec::new();
    let mut totals: BTreeMap<Outcome, u32> = BTreeMap::new();
    let (mut wrong_makes, mut one_offs) = (0, 0);
    for (at, ask) in ASKS.iter().enumerate() {
        let (tally, misses) = counts.get(&at).cloned().unwrap_or_default();
        let shown: Vec<String> = Outcome::ALL
            .iter()
            .filter_map(|outcome| {
                tally
                    .get(outcome)
                    .map(|n| format!("{}={n}", outcome.name()))
            })
            .collect();
        lines.push(format!(
            "make ask={} {}: {}",
            ask.id,
            if ask.standing { "standing" } else { "one-off" },
            shown.join(" ")
        ));
        for miss in misses {
            lines.push(format!("make ask={}   said: {miss}", ask.id));
        }
        if ask.standing {
            for (outcome, n) in tally {
                *totals.entry(outcome).or_default() += n;
            }
        } else {
            let asked: u32 = tally.values().sum();
            one_offs += asked;
            wrong_makes += tally
                .iter()
                .filter(|(outcome, _)| outcome.made())
                .map(|(_, n)| n)
                .sum::<u32>();
        }
    }
    let all: u32 = totals.values().sum();
    let count = |outcome| totals.get(&outcome).copied().unwrap_or_default();
    lines.push(format!(
        "make verdict: standing {} of {all} made ({} at once, {} on the yes); misses: asked {}, remember {}, rule {}, search {}, promise {}, words {}; one-off: {wrong_makes} of {one_offs} made a skill",
        count(Outcome::Made) + count(Outcome::Yes),
        count(Outcome::Made),
        count(Outcome::Yes),
        count(Outcome::Asked),
        count(Outcome::Remember),
        count(Outcome::Rule),
        count(Outcome::Search),
        count(Outcome::Promise),
        count(Outcome::Words),
    ));
    lines
}

/// The probe: the relay key from standard input, the rest as the module
/// says.
pub async fn run(provider_config: &Path, second_config: &Path, runs: u32) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let character = crate::config::ProviderConfig::load(provider_config)?.instruction(false)?;
    let mut key = String::new();
    io::stdin().read_line(&mut key)?;
    let key = key.trim().to_owned();
    if key.is_empty() {
        return Err(io::Error::other("no relay key on standard input"));
    }
    // The key's own folder, gone at the end however the run ends.
    struct Private(std::path::PathBuf);
    impl Drop for Private {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let private = Private(std::env::temp_dir().join(format!("make-asks-{}", std::process::id())));
    std::fs::DirBuilder::new().mode(0o700).create(&private.0)?;
    let write = |name: &str, text: &str| -> io::Result<std::path::PathBuf> {
        use std::io::Write;
        let path = private.0.join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?
            .write_all(text.as_bytes())?;
        Ok(path)
    };
    let credential = write("credential", &key)?;
    let mut second: serde_json::Value =
        serde_json::from_slice(&std::fs::read(second_config)?).map_err(io::Error::other)?;
    second["llm_credential_file"] = serde_json::json!(credential);
    let second_path = write("second.json", &second.to_string())?;
    let config = crate::second_config::load_from_path(&second_path)?
        .with_environment(|name| std::env::var_os(name))?;
    let (base, key) = super::tools::deepseek_route(&config, None)?;
    let model = &config.hosted.deepseek_model;

    // The functions a spoken turn declares with this process's environment,
    // the actions part's catalog its own.
    let catalogs = private.0.join("actions");
    std::fs::DirBuilder::new().mode(0o700).create(&catalogs)?;
    let mut executive = lamp_actions::catalog(true, true);
    executive.extend(lamp_actions::schedule::catalog());
    std::fs::write(
        catalogs.join(crate::tools::CATALOG_FILE),
        lamp_actions::catalog_file(&executive),
    )?;
    // The kept rules' functions are declared only once the memory's start
    // set the switch (`crate::remember::start`): set here as it would.
    crate::rules::switch(crate::rules::from_environment());
    let flags = crate::tools::arguments_from_environment();
    let (mut settings, _) = crate::tools::take(&flags)?;
    settings.exec = Some(catalogs);
    settings.skills = None;
    let mut search = match std::env::var(super::super::worker::SEARCH_ENVIRONMENT).as_deref() {
        Ok("deepseek") => super::super::net::search::Search::deepseek("probe")
            .map_err(io::Error::other)?
            .declarations(),
        _ => Vec::new(),
    };
    if super::super::net::weather::on(
        std::env::var(super::super::net::weather::ENVIRONMENT)
            .ok()
            .as_deref(),
    ) {
        search.push(super::super::net::weather::declaration());
    }
    let declared = super::super::worker::chat_tools(&settings, &search, false);
    let told =
        crate::without_a_tool::for_declared(&declared, settings.shutdown_from_app, settings.head);
    let described = declared
        .iter()
        .find(|tool| tool.name == crate::made_skill::MAKE)
        .map(|tool| tool.description.len());
    let count = declared.len();
    let declare: net::Declare = Arc::new(move || declared.clone());
    let chat =
        Chat::deepseek_at(&base, model, key.expose(), declare, false).map_err(io::Error::other)?;
    if crate::tools::make_skill_asked::on() {
        chat.forcing(crate::tools::make_skill_asked::force());
    }
    let system = format!("{character}{told}\n\n{}", super::cache::changing(0));
    println!(
        "make: DeepSeek's {model} {}, thinking off, {count} functions, make_skill's description {} bytes, LAMP_MAKE_STANDING_TOLD {}, {} asks, {runs} runs each",
        super::super::worker::deepseek_where(&config.hosted),
        described.map_or("absent".to_owned(), |n| n.to_string()),
        if crate::skill_recurring::standing_on() {
            "on"
        } else {
            "off"
        },
        ASKS.len()
    );
    for line in verdict(&ask(&chat, &system, runs).await) {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A miss is named by what the model did instead: a promise on a
    /// phrase before a remember, a remember before a search.
    #[test]
    fn a_reply_with_no_make_is_named_by_what_it_did() {
        let promise = "Got it \u{2014} when you say \"top song,\" I'll name Billboard's top hit.";
        assert_eq!(judged(promise, false, &[]), Outcome::Promise);
        assert_eq!(
            judged(promise, false, &["remember".to_owned()]),
            Outcome::Promise
        );
        assert_eq!(
            judged("Got it, I'll keep that.", false, &["remember".to_owned()]),
            Outcome::Remember
        );
        assert_eq!(
            judged(
                "One euro is about $1.09.",
                false,
                &["web_search".to_owned()]
            ),
            Outcome::Search
        );
        assert_eq!(
            judged("I'll dim it then.", false, &["keep_rule".to_owned()]),
            Outcome::Rule
        );
        assert_eq!(judged("Sure.", true, &[]), Outcome::Asked);
        assert_eq!(judged("Sure.", false, &[]), Outcome::Words);
    }

    /// kit-10046's live words are asked as played, every id once.
    #[test]
    fn the_asks_are_the_kits_words_once_each() {
        let mut ids: Vec<&str> = ASKS.iter().map(|ask| ask.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ASKS.len());
        assert_eq!(ASKS.iter().filter(|ask| ask.standing).count(), 33);
        assert!(
            ASKS.iter()
                .any(|ask| ask.said == "When I say space news, tell me the latest launch.")
        );
    }
}
