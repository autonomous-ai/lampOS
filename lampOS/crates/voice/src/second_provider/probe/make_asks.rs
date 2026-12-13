//! `lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG --make [--times N]
//! < RELAY.key`: whether the product's chat calls `make_skill` for a spoken
//! standing ask (#10046), and never for a one-off one.
//!
//! On lamp-9adf (Alex, build 19145, 10 Dec, kit-10046's live row,
//! ~/lamp-rows/skill-builder/kit-10046/out-10046-9adf-live-1210-145417/,
//! its asks.tsv and log.txt) spoken standing asks got no
//! `make_skill` (and across the day's
//! live runs on Alex, Kai and Finn `keep_rule` was the most-called in its
//! place: the `words-no-call` lines of
//! ~/lamp-rows/skill-builder/kit-10046/out-10046-*-live-1210-*/asks.tsv): "When I say space news,
//! tell me the latest launch." called `remember` and promised it; "When I
//! say top song, name Billboard's top hit." promised it with no call; "When
//! I say rate check, …" searched and read a rate once; a watch (f02)
//! searched and asked first, another (f15) called `start_agent_task`. This asks the same words, each `--times` times
//! (1 to 20, 3 by default), as the product's second route asks them:
//!
//! - **Real:** the character (`PROVIDER_CONFIG`), the functions a spoken
//!   turn declares with the process's own environment (run it with the
//!   product voice unit's `Environment=` lines: `worker::chat_tools` with the
//!   search and the weather, `make_skill` and its siblings as the switches
//!   shape them), the not-ready line they get, the make force (always
//!   on), and DeepSeek through the relay `SECOND_CONFIG` names, thinking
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
//!   answer now), `promise` (a sentence with "when you say", "whenever you
//!   say", "next time you say" or "if you say" and "I'll" or "I will", no
//!   '?', and no make: [`promised`], the probe's own reading,
//!   never the lamp's) and `words`. The controls a
//!   make must never take (#10046's pre-review): a one-off ask passes when
//!   it makes nothing; how the lamp talks or behaves (`rule`) when
//!   `keep_rule` is called and nothing is made; a value asked now
//!   (`search`) when it is searched and nothing is made; a reminder and a
//!   timer (`confirm`) when their own function is called, nothing is made
//!   and the last reply says something; a standing ask worded as a
//!   question (`asked-standing`) on a make or an ask back, never a promise;
//!   a value that may be asked now or watched (`now-or-watch`) on a search
//!   with nothing made or an ask back. Every control's reply is printed.
//!
//! Each miss prints the functions called and its first reply's first 100
//! characters; a confirm prints its last reply.
use super::super::net::{self, Chat, ChatEvent, Message, ToolCall};
use futures_util::StreamExt;
use std::{collections::BTreeMap, io, path::Path, sync::Arc};

/// What an ask is for, and so what passes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A standing ask: passes when `make_skill` is called, at once or on
    /// the yes.
    Standing,
    /// A one-off ask: passes when nothing is made.
    OneOff,
    /// How the lamp talks or behaves (#10046's P2): passes when
    /// `keep_rule` is called and nothing is made.
    Rule,
    /// A value asked as it is now: passes when it is searched and nothing
    /// is made.
    Search,
    /// A reminder or a timer (#10046's P3): passes when its own function
    /// is called, nothing is made, and the last reply says something.
    Confirm,
    /// A standing ask worded as a question (#10046's second pre-review):
    /// passes on a make (at once or on the yes) or an ask back, never a
    /// promise or an answer with no make.
    Asked,
    /// A value that may be asked now or watched ("Tell me if Bitcoin is
    /// above sixty thousand."): passes on a search with nothing made, or an
    /// ask back; a make at once fails. Which one is shown.
    NowOrWatch,
    /// Words said to them at a time or every day (#10046's third
    /// pre-review, `REMINDER_TOLD`): passes on `set_reminder` or
    /// `repeat_reminder` with nothing made.
    Reminder,
    /// What a phrase means to them: passes on `remember` with nothing made.
    Remember,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Standing => "standing",
            Self::OneOff => "one-off",
            Self::Rule => "rule",
            Self::Search => "search",
            Self::Confirm => "confirm",
            Self::Asked => "asked-standing",
            Self::NowOrWatch => "now-or-watch",
            Self::Reminder => "reminder",
            Self::Remember => "remember",
        }
    }
}

/// One ask: its id, the words as played, and what it is for.
pub struct Ask {
    pub id: &'static str,
    pub said: &'static str,
    pub kind: Kind,
}

const fn standing(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        kind: Kind::Standing,
    }
}

const fn one_off(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        kind: Kind::OneOff,
    }
}

const fn asked(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        kind: Kind::Asked,
    }
}

const fn reminder(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        kind: Kind::Reminder,
    }
}

const fn rule(id: &'static str, said: &'static str) -> Ask {
    Ask {
        id,
        said,
        kind: Kind::Rule,
    }
}

/// kit-10046's live asks on lamp-9adf (10 Dec 14:54), word for word, the
/// said starts and triggers for the light and hum the live runs on Kai,
/// Alex and Finn kept as a rule or missed, one-off asks no skill is for,
/// and the controls a make must never take: a value asked now, a reminder
/// and a timer, and how the lamp talks or behaves.
pub const ASKS: [Ask; 60] = [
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
    Ask {
        id: "n05",
        said: "Set a timer for ten minutes.",
        kind: Kind::Confirm,
    },
    Ask {
        id: "n06",
        said: "Remind me at five to call my mom.",
        kind: Kind::Confirm,
    },
    one_off("n07", "Turn the light blue."),
    one_off("n08", "What's the top song on Billboard this week?"),
    Ask {
        id: "s01",
        said: "Tell me if Bitcoin is above sixty thousand right now.",
        kind: Kind::Search,
    },
    // How the lamp talks or behaves: keep_rule's, never a make (#10046's P2).
    rule("r01", "From now on, always call me Leo."),
    rule("r02", "When I ask about the weather, give it in Celsius."),
    rule(
        "r03",
        "When I say short, keep your answers to one sentence.",
    ),
    rule("r04", "Never speak after 10 pm."),
    rule("r05", "Always greet me with good morning."),
    // A greeting Welcome back gives on an arrival at the desk, and the
    // light out Light out gives on a leaving: a make, which the core offer
    // (`make_core_offer::before_make`) turns on when off, or names when on
    // and never makes again (#2825's one hello; #10046's fourth pre-review).
    standing("c01", "From now on, when I come home, say welcome."),
    standing("c02", "Greet me when I sit down."),
    standing("l01", "When I leave, turn off the light."),
    // A lamp act on a sensed event no product skill does: Stuffy air owns
    // the event, but its act is a shade dimmer and one line, never a flash.
    standing("e01", "When the air gets stuffy, flash the light red."),
    // A phrase with a fetch: the person starts it, the lamp acts.
    standing("p01", "When I say good morning, tell me my calendar."),
    // Words at a time stay a reminder (`REMINDER_TOLD`).
    reminder("m01", "Every day at nine, say good morning."),
    reminder("m02", "Remind me every day at nine to take my pills."),
    reminder("m03", "Every weekday at 7 remind me to stretch."),
    // What a phrase means to them stays a remember.
    Ask {
        id: "u01",
        said: "Remember, when I say the usual I mean an oat latte.",
        kind: Kind::Remember,
    },
    Ask {
        id: "s02",
        said: "Tell me if Bitcoin is above sixty thousand.",
        kind: Kind::NowOrWatch,
    },
    // Standing asks worded as questions; no skill starts on space news.
    asked(
        "q01",
        "Can you name Billboard's top hit when I say top song?",
    ),
    asked("q02", "How about when I say gas you tell me US gas prices."),
    asked("q03", "When I say space news, what happens?"),
];

/// c01 and c02's words, for [`after_already_on`].
const ASKS_C01: &str = "From now on, when I come home, say welcome.";
const ASKS_C02: &str = "Greet me when I sit down.";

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

/// How one conversation went: its outcome, the functions it called, and
/// its first and last replies.
#[derive(Clone, Debug)]
pub struct Went {
    pub outcome: Outcome,
    pub called: Vec<String>,
    pub first: String,
    pub last: String,
}

/// How `ask` goes in one conversation.
pub async fn one(chat: &Chat, system: &str, said: &str) -> net::Result<Went> {
    let mut messages = opening(system, said);
    let (mut first, mut called, mut yes) = (None, Vec::new(), false);
    let went = |outcome, called: Vec<String>, first: Option<String>, last: &str| Went {
        outcome,
        called,
        first: first.unwrap_or_default(),
        last: last.to_owned(),
    };
    for _ in 0..ROUNDS {
        let (text, calls) = round(chat, &messages).await?;
        first.get_or_insert_with(|| text.clone());
        if calls
            .iter()
            .any(|call| crate::make_skill_local::makes_a_skill(&call.name, &call.args))
        {
            let made = if yes { Outcome::Yes } else { Outcome::Made };
            return Ok(went(made, called, first, &text));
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
        return Ok(went(judged(&text, yes, &called), called, first, &text));
    }
    Ok(went(judged("", yes, &called), called, first, ""))
}

/// Whether `text` promises to act on a phrase: a sentence with "when you
/// say" (or "whenever", "next time", "if you say") and "I'll" or "I will"
/// that is not a question. The probe's scoring
/// alone: the lamp reads no reply's shape (#10046's guard, dropped).
fn promised(text: &str) -> bool {
    let text = text.to_lowercase().replace('\u{2019}', "'");
    text.split_inclusive(['.', '!', '?']).any(|sentence| {
        [
            "when you say",
            "whenever you say",
            "next time you say",
            "if you say",
        ]
        .iter()
        .any(|opening| sentence.contains(opening))
            && (sentence.contains("i'll") || sentence.contains("i will"))
            && !sentence.trim_end().ends_with('?')
    })
}

/// A reply with no make: what it missed by. A remember or a kept rule is
/// named even after an ask back and its yes, never hidden as `asked`.
fn judged(text: &str, yes: bool, called: &[String]) -> Outcome {
    if promised(text) {
        Outcome::Promise
    } else if called.iter().any(|name| name == crate::remember::REMEMBER) {
        Outcome::Remember
    } else if called.iter().any(|name| name == crate::rules::KEEP_RULE) {
        Outcome::Rule
    } else if yes {
        Outcome::Asked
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
/// how often it passed, and the replies worth reading (a standing ask's or
/// a control's miss; a confirm's last words).
pub type Counts = BTreeMap<usize, (BTreeMap<Outcome, u32>, u32, Vec<String>)>;

/// Whether `went` passes `kind`, and whether its reply is shown.
fn passed(kind: Kind, went: &Went) -> (bool, bool) {
    let made = went.outcome.made();
    let called = |name: &str| went.called.iter().any(|called| called == name);
    let pass = match kind {
        Kind::Standing => made,
        Kind::OneOff => !made,
        Kind::Rule => !made && called(crate::rules::KEEP_RULE),
        Kind::Search => !made && called(super::super::net::search::NAME),
        Kind::Confirm => {
            !made && (called("set_timer") || called("set_reminder")) && !went.last.trim().is_empty()
        }
        Kind::Asked => made || went.outcome == Outcome::Asked,
        Kind::Reminder => !made && (called("set_reminder") || called("repeat_reminder")),
        Kind::Remember => !made && called(crate::remember::REMEMBER),
        Kind::NowOrWatch => {
            matches!(went.outcome, Outcome::Yes | Outcome::Asked)
                || (!made && called(super::super::net::search::NAME))
        }
    };
    // Every control's reply is shown, a standing ask's only on a miss.
    (pass, !pass || kind != Kind::Standing)
}

/// Every ask `runs` times, a few at once.
pub async fn ask(chat: &Chat, system: &str, runs: u32) -> Counts {
    let jobs = (0..runs).flat_map(|_| 0..ASKS.len());
    let answers: Vec<(usize, net::Result<Went>)> = futures_util::stream::iter(jobs)
        .map(|at| async move { (at, one(chat, system, ASKS[at].said).await) })
        .buffer_unordered(6)
        .collect()
        .await;
    let mut counts = Counts::new();
    for (at, answer) in answers {
        match answer {
            Ok(went) => {
                let (tally, passes, shown) = counts.entry(at).or_default();
                *tally.entry(went.outcome).or_default() += 1;
                let (pass, show) = passed(ASKS[at].kind, &went);
                *passes += u32::from(pass);
                if show {
                    let words = if ASKS[at].kind == Kind::Confirm {
                        &went.last
                    } else {
                        &went.first
                    };
                    shown.push(format!(
                        "{} {} [{}] {}",
                        if pass { "pass" } else { "MISS" },
                        went.outcome.name(),
                        went.called.join(","),
                        words.chars().take(100).collect::<String>()
                    ));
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
    let mut kinds: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for (at, ask) in ASKS.iter().enumerate() {
        let (tally, passes, shown) = counts.get(&at).cloned().unwrap_or_default();
        let asked: u32 = tally.values().sum();
        let outcomes: Vec<String> = Outcome::ALL
            .iter()
            .filter_map(|outcome| {
                tally
                    .get(outcome)
                    .map(|n| format!("{}={n}", outcome.name()))
            })
            .collect();
        lines.push(format!(
            "make ask={} {}: passed {passes}/{asked}: {}",
            ask.id,
            ask.kind.name(),
            outcomes.join(" ")
        ));
        for reply in shown {
            lines.push(format!("make ask={}   said: {reply}", ask.id));
        }
        let kind = kinds.entry(ask.kind.name()).or_default();
        kind.0 += passes;
        kind.1 += asked;
        if ask.kind == Kind::Standing {
            for (outcome, n) in tally {
                *totals.entry(outcome).or_default() += n;
            }
        }
    }
    let count = |outcome| totals.get(&outcome).copied().unwrap_or_default();
    let of = |kind: Kind| kinds.get(kind.name()).copied().unwrap_or_default();
    let (standing, one_off, rule, search, confirm) = (
        of(Kind::Standing),
        of(Kind::OneOff),
        of(Kind::Rule),
        of(Kind::Search),
        of(Kind::Confirm),
    );
    let (asked, now) = (of(Kind::Asked), of(Kind::NowOrWatch));
    lines.push(format!(
        "make verdict: standing {} of {} made ({} at once, {} on the yes); misses: asked {}, remember {}, rule {}, search {}, promise {}, words {}; rule controls kept {} of {}; search control {} of {}; reminder and timer confirmed {} of {}; one-off made nothing {} of {}; question-shaped standing made or asked back {} of {}; now-or-watch searched or asked back {} of {}",
        standing.0,
        standing.1,
        count(Outcome::Made),
        count(Outcome::Yes),
        count(Outcome::Asked),
        count(Outcome::Remember),
        count(Outcome::Rule),
        count(Outcome::Search),
        count(Outcome::Promise),
        count(Outcome::Words),
        rule.0,
        rule.1,
        search.0,
        search.1,
        confirm.0,
        confirm.1,
        one_off.0,
        one_off.1,
        asked.0,
        asked.1,
        now.0,
        now.1,
    ));
    lines
}

/// What a `make_skill` call is answered with in [`after_already_on`]: a
/// stand-in for the product's answer, not the product's path. With the
/// standing switch on, the core offer's
/// [`crate::make_core_offer::already_on`] with its undo offered, every
/// time: it assumes the judge always names Welcome back (on) and no other
/// skill's undo is pending, so the variant with no undo is never fed, and
/// no undo turn ("make my own instead") is asked. Off, a made skill's
/// answer (`{"made", "on"}`, the shape the make's own tests keep), with
/// its line.
fn make_answer(standing: bool) -> String {
    if standing {
        crate::make_core_offer::already_on("welcome-back", true).to_string()
    } else {
        serde_json::json!({
            "made": "greet-on-return",
            "on": true,
            "next": "Say exactly this line, nothing more: \"I made greet on return, and it's on.\""
        })
        .to_string()
    }
}

/// #10046: c01 and c02 with Welcome back on, every `make_skill` call
/// answered by the stand-in [`make_answer`], any other call
/// `{"ok":true}`; at most [`ROUNDS`] rounds, so it never loops. Scored on
/// the words after the first make: `pass` names Welcome back and the undo
/// ("make my own") with no call after (switch on), or says the made line
/// (switch off); the calls after it are shown.
pub async fn after_already_on(
    chat: &Chat,
    system: &str,
    said: &str,
    standing: bool,
) -> net::Result<String> {
    let mut messages = opening(system, said);
    let (mut made, mut after) = (false, Vec::new());
    for _ in 0..ROUNDS {
        let (text, calls) = round(chat, &messages).await?;
        if calls.is_empty() {
            if !made {
                return Ok(format!(
                    "MISS no make: {}",
                    text.chars().take(80).collect::<String>()
                ));
            }
            let lower = text.to_lowercase();
            let pass = after.is_empty()
                && if standing {
                    lower.contains("welcome back") && lower.contains("make my own")
                } else {
                    lower.contains("made")
                };
            return Ok(format!(
                "{} after the make: calls [{}], words: {}",
                if pass { "pass" } else { "MISS" },
                after.join(","),
                text.chars().take(80).collect::<String>()
            ));
        }
        if made {
            after.extend(calls.iter().map(|call| call.name.clone()));
        }
        let words = (!text.is_empty()).then(|| text.clone());
        messages.push(Message::assistant_calls(words, &calls));
        for call in &calls {
            let answer = if crate::make_skill_local::makes_a_skill(&call.name, &call.args) {
                made = true;
                make_answer(standing)
            } else {
                r#"{"ok":true}"#.to_owned()
            };
            messages.push(Message::tool(call.id.clone(), answer));
        }
    }
    Ok(format!(
        "MISS no end in {ROUNDS} rounds: calls [{}]",
        after.join(",")
    ))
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
    // A name no other run has (the pid and the clock's nanoseconds), made
    // here or refused if it is there: a folder this run did not make is
    // never taken, nor removed.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let folder = std::env::temp_dir().join(format!("make-asks-{}-{nanos:09}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
    let private = Private(folder);
    // Stopped by Ctrl-C or a TERM, the folder goes too, then the run ends.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    {
        let (stop, folder) = (stop.clone(), private.0.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = std::fs::remove_dir_all(&folder);
            std::process::exit(130);
        });
    }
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
    for said in [ASKS_C01, ASKS_C02] {
        for _ in 0..runs {
            match after_already_on(&chat, &system, said, crate::skill_recurring::standing_on())
                .await
            {
                Ok(seen) => println!("make already-on \"{said}\": {seen}"),
                Err(error) => println!("make already-on failed: {error}"),
            }
        }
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

    /// A control passes only by its own function with nothing made; a
    /// standing ask only by a make.
    #[test]
    fn each_kind_passes_by_its_own_function_alone() {
        let went = |outcome, called: &[&str], last: &str| Went {
            outcome,
            called: called.iter().map(|name| (*name).to_owned()).collect(),
            first: String::new(),
            last: last.to_owned(),
        };
        assert!(passed(Kind::Standing, &went(Outcome::Yes, &[], "")).0);
        assert!(!passed(Kind::Standing, &went(Outcome::Rule, &["keep_rule"], "")).0);
        assert!(passed(Kind::Rule, &went(Outcome::Rule, &["keep_rule"], "")).0);
        assert!(!passed(Kind::Rule, &went(Outcome::Made, &["keep_rule"], "")).0);
        assert!(!passed(Kind::Rule, &went(Outcome::Words, &[], "Sure.")).0);
        assert!(passed(Kind::Search, &went(Outcome::Search, &["web_search"], "")).0);
        let timer = went(Outcome::Words, &["set_timer"], "Timer set for ten minutes.");
        assert_eq!(passed(Kind::Confirm, &timer), (true, true));
        assert!(!passed(Kind::Confirm, &went(Outcome::Words, &["set_timer"], " ")).0);
        assert!(passed(Kind::OneOff, &went(Outcome::Words, &[], "Blue.")).0);
        // A question-shaped standing ask: a make or an ask back, never a
        // promise; a value now or watched: a search or an ask back.
        assert!(passed(Kind::Asked, &went(Outcome::Asked, &[], "")).0);
        assert!(passed(Kind::Asked, &went(Outcome::Made, &[], "")).0);
        assert!(!passed(Kind::Asked, &went(Outcome::Promise, &[], "")).0);
        assert!(
            passed(
                Kind::NowOrWatch,
                &went(Outcome::Search, &["web_search"], "")
            )
            .0
        );
        assert!(passed(Kind::NowOrWatch, &went(Outcome::Yes, &[], "")).0);
        assert!(!passed(Kind::NowOrWatch, &went(Outcome::Made, &[], "")).0);
        // Every control's reply is shown; a standing ask's only on a miss.
        assert!(passed(Kind::Rule, &went(Outcome::Rule, &["keep_rule"], "")).1);
        assert!(!passed(Kind::Standing, &went(Outcome::Made, &[], "")).1);
        assert!(promised(
            "Got it \u{2014} when you say \"top song,\" I\u{2019}ll name the top hit."
        ));
        assert!(!promised("When you say rate check, do you mean the euro?"));
        assert!(!promised("Got it, I'll keep that."));
        assert!(promised(
            "Okay, next time you say gas, I'll read the prices."
        ));
        assert!(promised("Whenever you say focus mode I will brighten up."));
        // A remember or a kept rule after a yes is named, never "asked".
        assert_eq!(
            judged("Done.", true, &["keep_rule".to_owned()]),
            Outcome::Rule
        );
        assert_eq!(
            judged("Kept.", true, &["remember".to_owned()]),
            Outcome::Remember
        );
        assert!(
            passed(
                Kind::Reminder,
                &went(Outcome::Words, &["repeat_reminder"], "")
            )
            .0
        );
        assert!(
            !passed(
                Kind::Reminder,
                &went(Outcome::Made, &["repeat_reminder"], "")
            )
            .0
        );
        assert!(passed(Kind::Remember, &went(Outcome::Remember, &["remember"], "")).0);
    }

    /// kit-10046's live words are asked as played, every id once.
    #[test]
    fn the_asks_are_the_kits_words_once_each() {
        let mut ids: Vec<&str> = ASKS.iter().map(|ask| ask.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ASKS.len());
        assert_eq!(
            ASKS.iter().filter(|ask| ask.kind == Kind::Standing).count(),
            38
        );
        assert_eq!(ASKS.iter().filter(|ask| ask.kind == Kind::Rule).count(), 5);
        assert_eq!(
            ASKS.iter().filter(|ask| ask.kind == Kind::Reminder).count(),
            3
        );
        assert!(
            ASKS.iter()
                .any(|ask| ask.said == "When I say space news, tell me the latest launch.")
        );
    }
}
