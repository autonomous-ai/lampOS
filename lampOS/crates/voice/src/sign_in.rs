//! Signing the lamp's Harness in by voice (#1676, `LAMP_TASKS_SIGN_IN=on`,
//! [`crate::agent_tasks::SIGN_IN_FLAG`]). A lamp has no screen for Harness's
//! QR code; Harness 0.4.23 signs a device in by a code it says aloud
//! (openharness#1410). The tasks part runs Harness's own sign-in and passes
//! the answer on (`lamp-tasks serve --sign-in-by-code`, its trusted ops
//! `sign_in_start`, `sign_in_state`, `sign_in_take_code`, `sign_in_asked`
//! and `sign_in_answer`).
//! Where the sign-in is, whether its question was heard and whether an
//! answer may be taken are kept there only: the voice's news runs in its
//! coordinator and its tools in a worker, two processes. The voice:
//!
//! - **starts it** when the person asks ([`START`]), and says the code's
//!   digits and where to type them: Harness on their computer, or its site;
//! - **asks** "Sign in as …?" unasked once they have approved in Harness,
//!   the email read back slowly ("dot", "at"), as news
//!   ([`crate::task_news`], [`news`]); a code that came after the call
//!   answered is told the same way;
//! - **says the question was heard** ([`tell_asked`]) once its news turn was
//!   heard whole, with that turn's request;
//! - **passes on their answer** ([`ANSWER`]), only one spoken to the lamp,
//!   in a later request, as the tasks part allows;
//! - **says how it went**, again as news.
//!
//! No session exists before the person's yes, so a stranger who heard the
//! code gains nothing. Only a request the lamp heard may start a sign-in or
//! answer it, never one it wrote, a reminder or a text.
use lamp_gemini::{Tool, ToolCall};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

pub const START: &str = "sign_in_computer";
pub const ANSWER: &str = "sign_in_answer";
/// How long [`START`] waits for Harness's first code within its deadline:
/// a code that comes later is told as news.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// What the voice asks the tasks part by, connecting included.
const ASK_DEADLINE: Duration = Duration::from_millis(1_000);

/// How often the news reads a sign-in while one is open: the question
/// comes soon after the person approves in Harness (the reviewer's P3).
pub const READ_OPEN_EVERY: Duration = Duration::from_secs(2);

/// A sign-in's question taken to be told but not heard whole is offered
/// again this long after it was taken, while the tasks part still says
/// `asking` (the 21 Oct lamp-75c9 rerun's (3), #2602): on lamp-75c9 talk
/// in the room cut it short a second after it began, it was kept as told,
/// and the person's yes was refused as `not_told` from then on. Past a
/// question's own turn and its tail, so one being told isn't told twice.
pub const ASK_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// How many times in all a sign-in's question is taken to be told: once,
/// and twice again if it isn't heard whole. Harness gives the person a few
/// minutes to answer, and a room this busy is let be after that.
pub const ASKED_MOST: u32 = 3;

/// Each sign-in's question taken to be told, by id: when it was last taken
/// (`None` once offered again), how many times ([`ASK_AGAIN_AFTER`]), and
/// whether that telling was talked over (#5198), so it is due at once.
#[derive(Debug, Default)]
pub struct AskAgain {
    told: std::collections::BTreeMap<u64, (Option<Instant>, u32, bool)>,
}

impl AskAgain {
    /// The news `key` was taken to be told at `now`. Whether it is a
    /// sign-in's question, followed here rather than kept as told.
    pub fn told(&mut self, key: &str, now: Instant) -> bool {
        let Some(id) = asked_of(key) else {
            return false;
        };
        let (at, times, cut) = self.told.entry(id).or_insert((None, 0, false));
        *at = Some(now);
        *times += 1;
        *cut = false;
        true
    }

    /// The questions followed here that were heard whole since (`heard`,
    /// the sign-ins whose question was): let go, to be kept as told, so a
    /// restart doesn't say them again (the reviewer-lead's P3 1 on #2702).
    pub fn heard(&mut self, heard: &std::collections::BTreeSet<u64>) -> Vec<String> {
        let ids: Vec<u64> = self
            .told
            .keys()
            .filter(|id| heard.contains(id))
            .copied()
            .collect();
        ids.into_iter()
            .map(|id| {
                self.told.remove(&id);
                key(id, "asking")
            })
            .collect()
    }

    /// The questions to offer again at `now`: taken to be told `after` ago
    /// or more, or talked over ([`Self::cut`]), not heard whole (call
    /// [`Self::heard`] first), and taken fewer than [`ASKED_MOST`] times.
    /// Each is given once a telling. One told the last time is let go once
    /// its wait has passed (the reviewer-lead's P3 2 on #2702): it is in
    /// `offered` and never offered again.
    pub fn due(&mut self, after: Duration, now: Instant) -> Vec<String> {
        let waited =
            |at: &Option<Instant>| at.is_some_and(|at| now.saturating_duration_since(at) >= after);
        self.told
            .retain(|_, (at, times, _)| *times < ASKED_MOST || !waited(at));
        let mut due = Vec::new();
        for (id, (at, _, cut)) in &mut self.told {
            if waited(at) || (at.is_some() && *cut) {
                *at = None;
                *cut = false;
                due.push(key(*id, "asking"));
            }
        }
        due
    }

    /// The question `key`, taken to be told, was talked over or cut short
    /// as its turn ended (#5198): due at once, to be asked at the next
    /// pause, not [`ASK_AGAIN_AFTER`] later. Whether it was a telling
    /// followed here and not offered again yet: not news not followed
    /// here. The last of [`ASKED_MOST`] tellings cut is let go, never asked
    /// again.
    pub fn cut(&mut self, key: &str) -> bool {
        let Some(id) = asked_of(key) else {
            return false;
        };
        let Some((at, times, cut)) = self.told.get_mut(&id) else {
            return false;
        };
        if at.is_none() {
            return false;
        }
        if *times >= ASKED_MOST {
            self.told.remove(&id);
            return true;
        }
        *cut = true;
        true
    }

    /// How many questions are followed: for a test.
    #[cfg(test)]
    fn followed(&self) -> usize {
        self.told.len()
    }
}

/// The newest sign-in's code and email, never kept anywhere but here: what
/// [`scrub`] takes out of what the thread keeps. Kept until `until`, then
/// forgotten (the reviewer's P3 5 on #2137).
#[derive(Default)]
struct Said {
    code: Option<String>,
    email: Option<String>,
    until: Option<Instant>,
}
static SAID: Mutex<Said> = Mutex::new(Said {
    code: None,
    email: None,
    until: None,
});

/// How long the code and the account are kept after the newest news of
/// them, at most: a sign-in lasts a few minutes.
const KEPT_OPEN: Duration = Duration::from_secs(15 * 60);
/// How long they are kept once the sign-in ended: the person may still
/// say them back.
const KEPT_AFTER: Duration = Duration::from_secs(120);

fn keep_said(code: Option<&str>, email: Option<&str>) {
    if let Ok(mut said) = SAID.lock() {
        if let Some(code) = code {
            said.code = Some(code.to_owned());
        }
        if let Some(email) = email {
            said.email = Some(email.to_owned());
        }
        if said.code.is_some() || said.email.is_some() {
            said.until = Some(Instant::now() + KEPT_OPEN);
        }
    }
}

/// The sign-in ended: its code and account are kept [`KEPT_AFTER`] more.
fn said_ended() {
    if let Ok(mut said) = SAID.lock()
        && (said.code.is_some() || said.email.is_some())
    {
        said.until = Some(Instant::now() + KEPT_AFTER);
    }
}

/// `said`, forgotten once its time is past.
fn expire(said: &mut Said) {
    if said.until.is_some_and(|until| Instant::now() >= until) {
        *said = Said::default();
    }
}

/// `text` with the newest sign-in's code and email taken out, for what the
/// thread keeps: the second route's history, the thread's file and the
/// memory's journal (the first builder at 09:46 on #1676). The words were
/// read from the tool's result or the news as they were said; a later turn
/// is told only that a code was given, so it can't say it again. The code
/// is found however its digits were spaced ("1 2 3 4, 5 6 7 8",
/// "1234-5678"); the email as written or as said.
pub fn scrub(text: &str) -> String {
    let Ok(mut said) = SAID.lock() else {
        return text.to_owned();
    };
    expire(&mut said);
    let mut text = text.to_owned();
    if let Some(code) = said.code.as_deref() {
        text = without_code(&text, code);
    }
    if let Some(email) = said.email.as_deref() {
        for form in [email.to_owned(), spoken_email(email)] {
            text = replace_ignoring_case(&text, &form, "their account");
        }
    }
    text
}

/// `text` with each run of `code`'s digits, in order, with only spaces,
/// commas, dots or dashes between them, said as "a sign-in code".
fn without_code(text: &str, code: &str) -> String {
    let digits: Vec<char> = code.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < chars.len() {
        let mut next = at;
        let mut matched = 0;
        while matched < digits.len() && next < chars.len() {
            if chars[next] == digits[matched] {
                matched += 1;
                next += 1;
            } else if matched > 0 && matches!(chars[next], ' ' | ',' | '.' | '-') {
                next += 1;
            } else {
                break;
            }
        }
        if !digits.is_empty() && matched == digits.len() {
            kept.push_str("a sign-in code");
            at = next;
        } else {
            kept.push(chars[at]);
            at += 1;
        }
    }
    kept
}

fn replace_ignoring_case(text: &str, find: &str, with: &str) -> String {
    if find.is_empty() {
        return text.to_owned();
    }
    let lower = text.to_lowercase();
    let find = find.to_lowercase();
    // Lowercasing that changes lengths (rare letters) is left as it is.
    if lower.len() != text.len() {
        return text.to_owned();
    }
    let mut kept = String::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find(&find) {
        kept.push_str(&text[from..from + found]);
        kept.push_str(with);
        from += found + find.len();
    }
    kept.push_str(&text[from..]);
    kept
}

pub fn is_tool(name: &str) -> bool {
    name == START || name == ANSWER
}

/// The two functions, declared with the switch.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: START.into(),
            description: "Sign this lamp in to the person's Harness, so it can hand work to \
                          their own computer. Call it when the person asks to sign the lamp in, to \
                          connect the lamp to their computer or to Harness, or to set up \
                          hand-overs to their computer. It gives a code to say \
                          and where they type it. If they ask for the code again, call it again: \
                          while the sign-in is open it gives back the same code. Never say a \
                          sign-in code's digits from memory. Only when the person asked, in \
                          their own words, to sign in, pair or connect a computer (or Harness), \
                          or said yes to your own offer to sign it in. Never on your own because \
                          an agent or computer isn't available: say so and offer instead."
                .into(),
            parameters: None,
            silent: false,
        },
        Tool {
            name: ANSWER.into(),
            description: "The person's answer when you asked whether to sign the lamp in as an \
                          email address: yes only when they clearly said yes to that question, \
                          otherwise no."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "answer": {"type": "string", "enum": ["yes", "no"]}
                },
                "required": ["answer"]
            })),
            silent: false,
        },
    ]
}

/// The code's digits as said: one by one, in two groups ("1 2 3 4, 5 6 7
/// 8").
pub fn code_to_say(code: &str) -> String {
    let digits: Vec<String> = code.chars().map(String::from).collect();
    let half = digits.len().div_ceil(2);
    if digits.len() < 6 {
        return digits.join(" ");
    }
    format!("{}, {}", digits[..half].join(" "), digits[half..].join(" "))
}

/// The code's digits said more slowly (#5198, `LAMP_TASKS_SIGN_IN_APP=on`):
/// one by one, a comma after each for a short pause and a full stop
/// between the two groups for a longer one ("1, 2, 3, 4. 5, 6, 7, 8.").
pub fn code_to_say_slowly(code: &str) -> String {
    let digits: Vec<String> = code.chars().map(String::from).collect();
    if digits.len() < 6 {
        return format!("{}.", digits.join(", "));
    }
    let half = digits.len().div_ceil(2);
    format!(
        "{}. {}.",
        digits[..half].join(", "),
        digits[half..].join(", ")
    )
}

/// How the code is said, and the model told to say it: today's two
/// groups, or with the switch more slowly, offering to say it again.
fn code_said(code: &str, slow: bool) -> (String, &'static str) {
    if slow {
        (
            code_to_say_slowly(code),
            "Say the code one digit at a time, slowly, pausing after each digit and a little \
             longer between the two groups, exactly as given",
        )
    } else {
        (
            code_to_say(code),
            "Say the code digit by digit, slowly, in the two groups given",
        )
    }
}

/// An email as it is read back, slowly and clearly, as Harness asks:
/// "someone at example dot com"; a dash, an underscore and a plus said.
pub fn spoken_email(email: &str) -> String {
    let mut said = String::new();
    for c in email.chars() {
        let word = match c {
            '@' => " at ",
            '.' => " dot ",
            '-' => " dash ",
            '_' => " underscore ",
            '+' => " plus ",
            _ => {
                said.push(c);
                continue;
            }
        };
        said.push_str(word);
    }
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the code is typed, for the model to say.
const WHERE: &str = "they type it into Harness on their computer: in the Harness app under \
                     Machines, Approve a device, or at harness dot autonomous dot ai";

/// What the model is told of a sign-in in this state (the tasks part's
/// `sign_in_state`), as the answer to [`START`].
fn told(state: &Value, slow: bool) -> Value {
    match state["sign_in"].as_str() {
        Some("code") if slow => {
            let (said, how) = code_said(state["code"].as_str().unwrap_or_default(), true);
            json!({
                "code_to_say": said,
                "next": format!(
                    "{how}, then that {WHERE}. Then say you will ask them to confirm their email \
                     once they have approved it, and that you can say the code again if they \
                     ask. Never write the code down any other way."
                ),
            })
        }
        Some("code") => {
            let code = state["code"].as_str().unwrap_or_default();
            json!({
                "code_to_say": code_to_say(code),
                "next": format!(
                    "Say the code digit by digit, slowly, in the two groups given, then that \
                     {WHERE}. Then say you will ask them to confirm their email once they have \
                     approved it. Never write the code down any other way."
                ),
            })
        }
        Some("starting") => json!({
            "next": "Harness is getting a code. Say briefly that you will read it out in a moment."
        }),
        Some("asking") | Some("answered") => json!({
            "next": "A sign-in is already waiting for the person's answer. Say so in a few words."
        }),
        Some("done") => done_told(state),
        _ => json!({"error": "The sign-in could not be started just now."}),
    }
}

/// How a done sign-in is told.
fn done_told(state: &Value) -> Value {
    if state["result"] == "success" {
        return json!({"result": "The lamp is signed in to Harness. Say so in a few words."});
    }
    let why = match state["code"].as_str().unwrap_or_default() {
        "DENIED" => "it was not approved",
        "EXPIRED" => "the code ran out of time; they can ask again",
        "CANCELLED" => "it was cancelled",
        "harness_too_old" => "Harness on this lamp needs updating first",
        "no_harness" => "Harness is not installed on this lamp",
        "timeout" => "it took too long; they can ask again",
        "too_late" => "the question went unanswered for two minutes; they can ask again",
        _ => "Harness could not sign it in just now",
    };
    json!({"error": format!("The lamp was not signed in: {why}.")})
}

fn ask(socket: &Path, line: &Value, deadline: Duration) -> Option<Value> {
    if deadline.is_zero() {
        return None;
    }
    crate::tools::exchange_up_to(
        socket,
        line,
        deadline.min(ASK_DEADLINE),
        crate::tools::MAX_TASKS_ANSWER_BYTES,
    )
}

fn needs_tasks_update() -> Value {
    json!({"error": "I need to finish updating before I can sign in. Please ask me again in a few minutes."})
}

fn start_refused(answer: &Value) -> Value {
    if answer["error"] == "bad_request" {
        return needs_tasks_update();
    }
    let why = match answer["error"].as_str() {
        Some("sign_in_off" | "untrusted") => "Signing in by voice is not set up on this lamp.",
        Some("timeout" | "busy") => {
            "The lamp's hand-over part is busy just now. Say to ask again in a moment."
        }
        // A sign-in the owner started in the app (#5198): its code is shown
        // there, never said here.
        Some("started_in_app") => {
            "A sign-in was started in the app and is finished there. Say so in a few words, \
             without any code."
        }
        _ => "The sign-in could not be started just now. Say to ask again later.",
    };
    json!({"error": why})
}

/// The owner's remaining lifetime starts before the RPC, so transit cannot
/// extend it. An expired or malformed grant is consumed but never spoken.
fn code_until(state: &Value, started: Instant) -> Option<Instant> {
    let code = state["code"].as_str()?;
    if state["sign_in"] != "code"
        || !(4..=12).contains(&code.len())
        || !code.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let until = started.checked_add(Duration::from_secs(state["expires_in"].as_u64()?))?;
    (until > Instant::now()).then_some(until)
}

/// What the model is told of a [`START`] the person did not ask for
/// ([`may_start`], #8700): final, so it is not called again on its own.
pub const NOT_ASKED: &str = "Not started: the person did not ask to sign in or pair a computer, \
     nor say yes to your offer to. Answer what they asked; if a computer is needed, say it isn't \
     available, offer to sign it in, and call this only on their yes.";

/// The words that sign in, on both sides (#8700): the person's ask
/// ([`asks_to_sign_in`]) and the lamp's offer ([`offers_sign_in`]).
/// `Some(true)` for a sign-in word itself: "sign … in" or "signed … in"
/// (within three words: "sign the lamp in", "get the lamp signed in";
/// "into" or "onto" too: "sign into my computer"),
/// "signing", "signin", "login", "log … in/on"; `Some(false)` for a word
/// that signs in only with a computer named: "pair", "connect", "link",
/// "set … up", "setup", "hook … up"; `None` for any other.
fn sign_in_word(words: &[String], at: usize) -> Option<bool> {
    let within = |find: &[&str]| {
        words[at + 1..]
            .iter()
            .take(3)
            .any(|word| find.contains(&word.as_str()))
    };
    match words[at].as_str() {
        "signin" | "login" | "logon" | "signing" => Some(true),
        "sign" | "signed" if within(&["in", "into", "onto"]) => Some(true),
        "log" | "logged" if within(&["in", "on", "into", "onto"]) => Some(true),
        "pair" | "pairing" | "connect" | "connecting" | "link" | "linking" | "setup" => Some(false),
        "set" | "hook" if within(&["up"]) => Some(false),
        _ => None,
    }
}

/// Whether `word` says no to what follows it: "no", "not", "never",
/// "don't", "cancel", "stop", any "…n't" ("didn't", "wouldn't"), and the
/// Vietnamese "không", "đừng", "chưa".
fn refusal_word(word: &str) -> bool {
    matches!(
        word,
        "no" | "not" | "never" | "don't" | "dont" | "cancel" | "stop" | "không" | "đừng" | "chưa"
    ) || word.ends_with("n't")
        || word.ends_with("n’t")
}

/// The clauses of `text` as plain words, each with whether it ends in
/// "?": split at `,`, `.`, `?`, `!`, `;`, `:` and a dash.
fn clauses(text: &str) -> Vec<(Vec<String>, bool)> {
    text.split_inclusive([',', '.', '?', '!', ';', ':', '—', '–'])
        .map(|clause| {
            (
                crate::agent_tasks::plain_words(clause),
                clause.ends_with('?'),
            )
        })
        .collect()
}

/// Whether the refusal word at `at` in a clause's `words` only asks
/// (Twelve's P3 on #8808 at deab5769dc): "can't", "couldn't", "won't" or
/// "wouldn't", or "don't" after "why", followed by "you" or in a
/// question ("Can't you sign me in?", "Why don't you sign me in?").
/// "You shouldn't sign me in" and "Don't sign me in" still refuse.
fn asks_with_a_negative(words: &[String], at: usize, question: bool) -> bool {
    let word = words[at].replace('’', "'");
    let negative = match word.as_str() {
        "can't" | "couldn't" | "won't" | "wouldn't" => true,
        "don't" | "dont" => at > 0 && words[at - 1] == "why",
        _ => false,
    };
    negative && (question || words.get(at + 1).is_some_and(|next| next == "you"))
}

/// Words a clause of only refusal may hold besides its refusal
/// ([`bare_refusal`]): "Please don't.", "Maybe later", "Do it later".
const REFUSAL_FILLER: [&str; 10] = [
    "please", "maybe", "perhaps", "do", "it", "that", "thanks", "then", "just", "actually",
];

/// Whether a clause's `words` are a refusal or a "later" and nothing
/// else ([`REFUSAL_FILLER`] aside): "Don't.", "Later.", "Maybe later",
/// "Do it later".
fn bare_refusal(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| word == "later" || refusal_word(word))
        && words.iter().all(|word| {
            word == "later" || refusal_word(word) || REFUSAL_FILLER.contains(&word.as_str())
        })
}

/// Whether the whole reply says no or not now (Twelve's P2 on #8808): it
/// begins with "no", "nope", "nah", "không", "chưa" or "đừng"; says "not
/// now", "not yet" or "để sau" anywhere ("Yes, but not now."); has a
/// clause of only a refusal or a "later" ([`bare_refusal`]: "Why would
/// you sign me in? Don't.", "Maybe later"); or says "later" in a clause
/// with a sign-in word and no "now" ("Sign it in later."). A "later" in
/// a clause of its own words does not (Twelve's P3 on #8808 at
/// deab5769dc): "Sign me in now, I'll check it later".
fn refuses_whole(text: &str) -> bool {
    let words = crate::agent_tasks::plain_words(text);
    let pair = |first: &str, second: &str| {
        words
            .windows(2)
            .any(|two| two[0] == first && two[1] == second)
    };
    let later = |words: &[String]| {
        words.iter().any(|word| word == "later")
            && !words.iter().any(|word| word == "now")
            && (0..words.len()).any(|at| sign_in_word(words, at).is_some())
    };
    words.first().is_some_and(|word| {
        matches!(
            word.as_str(),
            "no" | "nope" | "nah" | "không" | "chưa" | "đừng"
        )
    }) || pair("not", "now")
        || pair("not", "yet")
        || pair("để", "sau")
        || clauses(text)
            .iter()
            .any(|(words, _)| bare_refusal(words) || later(words))
}

/// The sign-in words of `text` ([`sign_in_word`]) that no refusal governs:
/// a refusal word ([`refusal_word`]) at most two words before it in the
/// same clause ([`clauses`]), or one before "want" or "need" anywhere
/// before it there ("I don't want you to sign me in"). "Don't sign it
/// in" and "never log in" are governed; "It's not signed in, can you
/// sign it in?" and "Don't forget to sign me in" have one that is not,
/// and so do questions asked with a negative ([`asks_with_a_negative`]:
/// "Can't you sign me in?"). Each is `true` for a sign-in word itself,
/// `false` for a pairing word.
fn free_sign_in_words(text: &str) -> Vec<bool> {
    let mut free = Vec::new();
    for (words, question) in clauses(text) {
        let refuses =
            |at: usize| refusal_word(&words[at]) && !asks_with_a_negative(&words, at, question);
        for at in 0..words.len() {
            let Some(strong) = sign_in_word(&words, at) else {
                continue;
            };
            let near = (at.saturating_sub(2)..at).any(refuses);
            let wants_not = (1..at).any(|want| {
                matches!(words[want].as_str(), "want" | "wanna" | "need") && refuses(want - 1)
            });
            if !near && !wants_not {
                free.push(strong);
            }
        }
    }
    free
}

/// The things a sign-in is for: the person's computer or Harness.
const SIGN_IN_PLACES: [&str; 10] = [
    "computer",
    "computers",
    "laptop",
    "laptops",
    "mac",
    "macbook",
    "pc",
    "harness",
    "handover",
    "handovers",
];

/// Whether the person's heard `words` ask, in English, for a sign-in
/// (#8700): a sign-in word ([`sign_in_word`]) with no agent named
/// ([`crate::agent_tasks::names_an_agent`]: "I want to sign in", "help me
/// sign in"), or with a computer or Harness ([`SIGN_IN_PLACES`], "the
/// lamp", "hand over"); a word that signs in only with a computer ("pair",
/// "connect", "set up" …) with one. Only a word no refusal governs counts
/// ([`free_sign_in_words`]), and none when the whole reply says no or not
/// now ([`refuses_whole`]). "Ask Codex to sign in to GitHub" is none: an
/// agent's work.
pub(crate) fn asks_to_sign_in(words: &str) -> bool {
    if refuses_whole(words) {
        return false;
    }
    let agent = crate::agent_tasks::names_an_agent(words);
    let free = free_sign_in_words(words);
    let words = crate::agent_tasks::plain_words(words);
    let follows = |at: usize, next: &[&str]| {
        words[at + 1..]
            .iter()
            .take(3)
            .any(|word| next.contains(&word.as_str()))
    };
    let place = words.iter().enumerate().any(|(at, word)| {
        SIGN_IN_PLACES.contains(&word.as_str())
            || (word == "hand" && follows(at, &["over", "overs"]))
            // The lamp as the thing signed in, never its name called.
            || (word == "lamp"
                && at > 0
                && !matches!(words[at - 1].as_str(), "hey" | "hi" | "ok" | "okay"))
    });
    free.iter()
        .any(|&strong| if strong { place || !agent } else { place })
}

/// Whether the lamp's `line` offers a sign-in in its question, the words
/// after its last full stop, by the same words as the person's ask
/// ([`sign_in_word`]): "… Harness isn't signed in. Shall I sign it in?"
/// and "Want me to set that up?" do, "… isn't signed in. Want Hermes
/// instead?" does not.
fn offers_sign_in(line: &str) -> bool {
    let line = line.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '”' | '\'' | '’' | ')' | '?')
    });
    let question = line
        .rfind(['.', '!', '?'])
        .map_or(line, |at| &line[at + 1..]);
    let words = crate::agent_tasks::plain_words(question);
    (0..words.len()).any(|at| sign_in_word(&words, at).is_some())
}

/// Whether a [`START`] may run (#8700): while a sign-in's code is kept
/// (`open`), always, since a START then gives back the same code ("say
/// it again", "what was the number?"); else the person's heard `words`
/// ask for a sign-in ([`asks_to_sign_in`]), or are a plain yes to the
/// lamp's `last` line, which asked within
/// [`crate::agent_tasks::CONFIRM_WITHIN`], was not cut and offered a
/// sign-in ([`crate::agent_tasks::yes_to_a_question`], [`offers_sign_in`]).
/// Words not known are not refused: a false refusal of the person's own
/// ask is worse than none (as `whole_ask`, #6537).
fn may_start(words: Option<&str>, last: Option<(&str, Duration, bool)>, open: bool) -> bool {
    if open {
        return true;
    }
    let Some(words) = words else {
        return true;
    };
    asks_to_sign_in(words) || yes_to_the_offer(words, last)
}

/// Whether `words` say yes to the lamp's `last` line, which asked within
/// [`crate::agent_tasks::CONFIRM_WITHIN`], was not cut and offered a
/// sign-in ([`offers_sign_in`]): a plain yes
/// ([`crate::agent_tasks::yes_to_a_question`]), or any reply with a
/// sign-in word no refusal governs ([`free_sign_in_words`]: "Yeah, sign
/// it in.", "Sure, go ahead and connect it"), unless the whole reply
/// says no or not now ([`refuses_whole`]).
fn yes_to_the_offer(words: &str, last: Option<(&str, Duration, bool)>) -> bool {
    let Some((line, ago, cut)) = last else {
        return false;
    };
    if ago > crate::agent_tasks::CONFIRM_WITHIN
        || cut
        || !crate::agent_tasks::asks(line)
        || !offers_sign_in(line)
    {
        return false;
    }
    if crate::agent_tasks::yes_to_a_question(true, Some(words), last) {
        return true;
    }
    !refuses_whole(words) && !free_sign_in_words(words).is_empty()
}

/// The owner's language ([`crate::language::at_start`]); a test sets its
/// own, on its own thread.
fn owner_language() -> Option<crate::language::Language> {
    #[cfg(test)]
    {
        tests::LANGUAGE_HERE.get()
    }
    #[cfg(not(test))]
    {
        crate::language::at_start()
    }
}

/// [`may_start`] for `request`, with the person's words and the lamp's line
/// before them as this process's thread has them. English and Vietnamese
/// words only ([`allowed`]): with the owner's language another
/// ([`owner_language`]) it is not refused.
fn asked_now(request: u64) -> bool {
    let language = owner_language();
    if language.is_some_and(|language| language != crate::language::Language::Vietnamese) {
        return true;
    }
    let words = crate::agent_tasks::heard_words(request, true);
    let last = crate::thread::THREAD
        .lock()
        .ok()
        .and_then(|thread| thread.answered_last_but_cut(request, Instant::now()));
    let open = SAID.lock().is_ok_and(|mut said| {
        expire(&mut said);
        said.code.is_some()
    });
    allowed(
        language,
        words.as_deref(),
        last.as_ref()
            .map(|(line, ago, cut)| (line.as_str(), *ago, *cut)),
        open,
    )
}

/// [`may_start`] for an owner speaking `language`: English words for an
/// English owner, Vietnamese ones ([`vi_may_start`]) for a Vietnamese
/// owner; in any other language a START is not refused.
fn allowed(
    language: Option<crate::language::Language>,
    words: Option<&str>,
    last: Option<(&str, Duration, bool)>,
    open: bool,
) -> bool {
    match language {
        None => may_start(words, last, open),
        Some(crate::language::Language::Vietnamese) => vi_may_start(words, last, open),
        Some(_) => true,
    }
}

// The gate in Vietnamese (#8700), for an owner whose language is "vi".
// Kept apart from the English words above so each changes on its own.
// Speech to text may keep or drop the marks: each word here is written
// with them, and a heard word matches it written the same, or, when the
// heard word has no marks at all, by its bare form ([`vi_is`]: "dang
// nhap" is "đăng nhập"). A heard word with marks matches only itself, so
// "dùng" is never "đừng", nor "mà" "mã". Words in decomposed letters are
// composed first ([`vi_words`]).

/// Sign-in words in Vietnamese, as [`sign_in_word`]'s `Some(true)`.
const VI_SIGN_IN: [&str; 1] = ["đăng nhập"];

/// Words that sign in only with a computer named ([`VI_PLACES`]), as
/// [`sign_in_word`]'s `Some(false)`: "kết nối wifi", "cài đặt báo thức"
/// are none.
const VI_PAIRING: [&str; 4] = ["kết nối", "ghép", "liên kết", "cài đặt"];

/// The person's computer in Vietnamese ("máy", "máy tính"), beside
/// [`SIGN_IN_PLACES`] (laptop, Mac, Harness …).
const VI_PLACES: [&str; 1] = ["máy"];

/// Words that say no to a sign-in word at most two words after them, in
/// its clause, beside [`refusal_word`]'s.
const VI_REFUSALS: [&str; 5] = ["không", "đừng", "chưa", "thôi", "khỏi"];

/// A plain yes to the lamp's offer, alone or together: "ừ", "vâng",
/// "được", "ừ, làm đi", "dạ, đồng ý", "đăng nhập đi".
const VI_YES: [&str; 11] = [
    "ừ",
    "ừm",
    "có",
    "vâng",
    "dạ",
    "được",
    "ok",
    "okay",
    "làm đi",
    "đăng nhập đi",
    "đồng ý",
];

/// Words beside a plain yes that change nothing: "vâng ạ", "được, làm
/// giúp tôi nhé".
const VI_BESIDE: [&str; 13] = [
    "ạ", "nhé", "nha", "luôn", "giúp", "tôi", "mình", "em", "anh", "chị", "bạn", "rồi", "ơi",
];

/// The words of `text`, composed (NFC), lower case ([`crate::agent_tasks::plain_words`]).
pub(crate) fn vi_words(text: &str) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    crate::agent_tasks::plain_words(&text.nfc().collect::<String>())
}

/// `word` with its marks taken off: "đăng" is "dang", "được" "duoc".
pub(crate) fn bare(word: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    word.nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}

/// Whether the heard `word` is the word `said`: the same, or, with no
/// marks at all, its bare form ([`bare`]).
fn vi_is(word: &str, said: &str) -> bool {
    word == said || (word.is_ascii() && word == bare(said))
}

/// How many words of `words` from `at` the phrase `said` takes ("đăng
/// nhập" two), or none when they are not it.
fn vi_phrase_at(words: &[String], at: usize, said: &str) -> Option<usize> {
    let said: Vec<&str> = said.split(' ').collect();
    (words.len() - at >= said.len()
        && said
            .iter()
            .zip(&words[at..])
            .all(|(said, word)| vi_is(word, said)))
    .then_some(said.len())
}

/// The first of `phrases` at `at` and how many words it takes.
fn vi_any_at(words: &[String], at: usize, phrases: &[&str]) -> Option<usize> {
    phrases
        .iter()
        .find_map(|said| vi_phrase_at(words, at, said))
}

/// [`sign_in_word`] in Vietnamese: `Some(true)` for [`VI_SIGN_IN`],
/// `Some(false)` for [`VI_PAIRING`], and the English words as said inside
/// a Vietnamese sentence ("log in máy tính giúp tôi").
fn vi_sign_in_word(words: &[String], at: usize) -> Option<bool> {
    if vi_any_at(words, at, &VI_SIGN_IN).is_some() {
        Some(true)
    } else if vi_any_at(words, at, &VI_PAIRING).is_some() {
        Some(false)
    } else {
        sign_in_word(words, at)
    }
}

/// Whether `word` says no ([`VI_REFUSALS`], [`refusal_word`]).
fn vi_refusal_word(word: &str) -> bool {
    VI_REFUSALS.iter().any(|said| vi_is(word, said)) || refusal_word(word)
}

/// [`refuses_whole`] in Vietnamese: the reply begins with "không",
/// "chưa", "đừng", "thôi" or "khỏi", says "để sau" anywhere ("chưa, để
/// sau", "đăng nhập để sau"), or says no in English.
fn vi_refuses_whole(text: &str) -> bool {
    let words = vi_words(text);
    words.first().is_some_and(|word| vi_refusal_word(word))
        || (0..words.len()).any(|at| vi_phrase_at(&words, at, "để sau").is_some())
        || refuses_whole(text)
}

/// [`free_sign_in_words`] in Vietnamese: a refusal at most two words
/// before the sign-in word, in its clause, governs it ("đừng đăng nhập",
/// "không cần đăng nhập"); "Máy tính chưa đăng nhập, đăng nhập giúp tôi"
/// has one free.
fn vi_free_sign_in_words(text: &str) -> Vec<bool> {
    let mut free = Vec::new();
    for clause in text.split([',', '.', '?', '!', ';', ':', '—', '–']) {
        let words = vi_words(clause);
        for at in 0..words.len() {
            if let Some(strong) = vi_sign_in_word(&words, at)
                && !words[at.saturating_sub(2)..at]
                    .iter()
                    .any(|word| vi_refusal_word(word))
            {
                free.push(strong);
            }
        }
    }
    free
}

/// [`asks_to_sign_in`] in Vietnamese: a sign-in word no refusal governs
/// with no agent named ("đăng nhập giúp tôi") or with a computer
/// ([`VI_PLACES`], [`SIGN_IN_PLACES`]); a pairing word only with one
/// ("kết nối máy tính của tôi đi"). "Nhờ Codex đăng nhập GitHub" is an
/// agent's work.
fn vi_asks_to_sign_in(text: &str) -> bool {
    if vi_refuses_whole(text) {
        return false;
    }
    let agent = crate::agent_tasks::names_an_agent(text);
    let words = vi_words(text);
    let place = words.iter().any(|word| {
        SIGN_IN_PLACES.contains(&word.as_str()) || VI_PLACES.iter().any(|said| vi_is(word, said))
    });
    vi_free_sign_in_words(text)
        .iter()
        .any(|&strong| if strong { place || !agent } else { place })
}

/// Whether the lamp's `line` offers a sign-in in its question, as
/// [`offers_sign_in`], by the Vietnamese words too: "Máy tính chưa đăng
/// nhập. Tôi đăng nhập giúp nhé?" does, "… Bạn muốn dùng Hermes không?"
/// does not.
fn vi_offers_sign_in(line: &str) -> bool {
    let line = line.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '”' | '\'' | '’' | ')' | '?')
    });
    let question = line
        .rfind(['.', '!', '?'])
        .map_or(line, |at| &line[at + 1..]);
    let words = vi_words(question);
    (0..words.len()).any(|at| vi_sign_in_word(&words, at).is_some())
}

/// Whether `text` is a plain yes in Vietnamese and nothing else: [`VI_YES`]
/// with only [`VI_BESIDE`] around it, at most eight words (a word is a
/// syllable), no question. "Có không?" and "ừ, nhưng để sau" are not.
pub(crate) fn vi_plain_yes(text: &str) -> bool {
    if text.trim_end().ends_with('?') {
        return false;
    }
    let words = vi_words(text);
    if words.is_empty() || words.len() > 8 {
        return false;
    }
    let mut yes = false;
    let mut at = 0;
    while at < words.len() {
        if let Some(taken) = vi_any_at(&words, at, &VI_YES) {
            yes = true;
            at += taken;
        } else if let Some(taken) = vi_any_at(&words, at, &VI_BESIDE) {
            at += taken;
        } else {
            return false;
        }
    }
    yes
}

/// [`yes_to_the_offer`] in Vietnamese: to a fresh offer
/// ([`vi_offers_sign_in`]), a plain yes in either language
/// ([`vi_plain_yes`], [`crate::agent_tasks::yes_to_a_question`]), or any
/// reply with a sign-in word no refusal governs, unless the whole reply
/// says no or not now ([`vi_refuses_whole`]).
fn vi_yes_to_the_offer(words: &str, last: Option<(&str, Duration, bool)>) -> bool {
    let Some((line, ago, cut)) = last else {
        return false;
    };
    if ago > crate::agent_tasks::CONFIRM_WITHIN
        || cut
        || !crate::agent_tasks::asks(line)
        || !vi_offers_sign_in(line)
    {
        return false;
    }
    if vi_plain_yes(words) || crate::agent_tasks::yes_to_a_question(true, Some(words), last) {
        return true;
    }
    !vi_refuses_whole(words) && !vi_free_sign_in_words(words).is_empty()
}

/// [`may_start`] for a Vietnamese owner: while a code is kept, always (so
/// "nói lại mã đi", "đọc lại số" need no word of it), words not known
/// are not refused, else the person's ask ([`vi_asks_to_sign_in`]) or
/// yes to the offer ([`vi_yes_to_the_offer`]).
fn vi_may_start(words: Option<&str>, last: Option<(&str, Duration, bool)>, open: bool) -> bool {
    if open {
        return true;
    }
    let Some(words) = words else {
        return true;
    };
    vi_asks_to_sign_in(words) || vi_yes_to_the_offer(words, last)
}

/// One of the two functions, in the voice's `request`, within `deadline`.
/// Only a request the lamp heard may start or answer a sign-in, and only a
/// start the person asked for ([`asked_now`]).
pub fn run(
    directory: &Path,
    call: &ToolCall,
    request: u64,
    heard: bool,
    deadline: Duration,
    slow: bool,
) -> (Value, bool) {
    if !heard {
        return (
            json!({"error": "Only someone speaking to the lamp may sign it in."}),
            true,
        );
    }
    // A start only on the person's own ask or yes (#8700): never the
    // model's own idea when an agent or a computer isn't there.
    if call.name == START && !asked_now(request) {
        eprintln!(
            "lamp-voice: sign-in: request {request}: {START} refused: the person did not ask to sign in, nor say yes to the lamp's offer (#8700)"
        );
        return (json!({"error": NOT_ASKED}), true);
    }
    let started = Instant::now();
    let left = || deadline.saturating_sub(started.elapsed());
    let socket = directory.join("voice.sock");
    let refused = |answer: &Value| answer["ok"] != true;
    match call.name.as_str() {
        START => {
            let Some(capability) = ask(&socket, &json!({"op": "sign_in_state"}), left()) else {
                return (crate::tools::unavailable(), false);
            };
            if refused(&capability) {
                return (start_refused(&capability), true);
            }
            if capability["code_claims"] != 1 {
                return (needs_tasks_update(), true);
            }
            // A heard request is a new START, including an explicit repeat.
            // Its continuation is a claim for this id, never another START.
            let start_sent = Instant::now();
            let Some(mut state) = ask(&socket, &json!({"op": "sign_in_start"}), left()) else {
                return (crate::tools::unavailable(), false);
            };
            if refused(&state) {
                return (start_refused(&state), true);
            }
            if state["sign_in"] == "code" && code_until(&state, start_sent).is_none() {
                return (
                    json!({"error": "That sign-in code is no longer available. Say they can ask to sign in again."}),
                    true,
                );
            }
            let id = state["id"].as_u64();
            while state["sign_in"] == "starting" && left() > LOOK_EVERY + ASK_DEADLINE {
                let Some(id) = id else {
                    return (crate::tools::unavailable(), false);
                };
                std::thread::sleep(LOOK_EVERY);
                let claim_started = Instant::now();
                // A lost reply may hide a grant, which is never refunded, so
                // the news won't tell it: say so, and a new heard START asks
                // again (`a_lost_grant_reply_is_not_refunded_…`).
                let Some(read) = ask(
                    &socket,
                    &json!({"op": "sign_in_take_code", "id": id}),
                    left(),
                ) else {
                    return (crate::tools::unavailable(), false);
                };
                if refused(&read) {
                    // A busy or timed-out owner granted nothing, and the
                    // session stays open, so the news may still tell the
                    // code: say it is coming, never that the sign-in failed
                    // (the Reviewer-lead's P3 on #4070).
                    if matches!(read["error"].as_str(), Some("timeout" | "busy")) {
                        break;
                    }
                    return (start_refused(&read), true);
                }
                match read["claim"].as_str() {
                    Some("waiting") => {}
                    Some("granted")
                        if read["id"] == id && code_until(&read, claim_started).is_some() =>
                    {
                        state = read;
                    }
                    Some("already_given") => {
                        return (
                            json!({
                                "next": "The sign-in code is already being provided. Do not say it again."
                            }),
                            true,
                        );
                    }
                    Some("not_available" | "granted") => {
                        return (
                            json!({
                                "error": "That sign-in code is no longer available. Say they can ask to sign in again."
                            }),
                            true,
                        );
                    }
                    _ => return (needs_tasks_update(), true),
                }
            }
            if let Some(code) = state["code"].as_str() {
                keep_said(Some(code), None);
                // The lamp says it in this request's answer.
                mark(request);
            }
            (told(&state, slow), true)
        }
        ANSWER => {
            let yes = match call.args.get("answer").and_then(Value::as_str) {
                Some("yes") => true,
                Some("no") => false,
                _ => return (json!({"error": "Give the answer as yes or no."}), true),
            };
            // The lamp's answer may read the account back.
            mark(request);
            // Taken by the tasks part only after the question was heard, in
            // a later request, within two minutes, once.
            let line = json!({
                "op": "sign_in_answer",
                "answer": if yes { "yes" } else { "no" },
                "request": request,
            });
            let Some(answer) = ask(&socket, &line, left()) else {
                return (crate::tools::unavailable(), false);
            };
            if refused(&answer) {
                let why = match answer["error"].as_str() {
                    Some("too_late") => {
                        "The sign-in question was asked too long ago, so the sign-in ended. \
                         Say they can ask to sign in again."
                    }
                    _ => "No sign-in question is waiting for an answer now.",
                };
                return (json!({"error": why}), true);
            }
            (
                json!({"result": if yes {
                    "Passed on. Say you are signing in, and that you will say when it is done."
                } else {
                    "Not signed in. Say so in a few words."
                }}),
                true,
            )
        }
        _ => (crate::tools::unavailable(), false),
    }
}

/// The note that asks the person, unasked, once they approved in Harness.
fn asking_note(email: &str) -> String {
    let said = spoken_email(email);
    format!(
        "Harness on the person's computer was approved for this lamp, and asks to sign it in as \
         {said}. Ask them once, briefly and clearly, reading the address slowly: \"Shall I sign \
         in as {said}?\" Then, on their answer, call {ANSWER}: yes only for a clear yes."
    )
}

/// What the news thread knows of the sign-ins it has seen: the first state
/// each id was seen in, and whether its answer was a no.
#[derive(Debug, Default)]
pub struct Follow {
    seen: std::collections::BTreeMap<u64, Seen>,
    /// The code said more slowly (`LAMP_TASKS_SIGN_IN_APP=on`, #5198).
    pub slow: bool,
}

impl Follow {
    /// A follow with the code said more slowly or not (#5198).
    pub fn saying_slowly(slow: bool) -> Self {
        Self {
            slow,
            ..Self::default()
        }
    }
}

#[derive(Debug, Default)]
struct Seen {
    /// Seen first already done: the start's own answer told it.
    done_first: bool,
    said_no: bool,
}

/// The key of the sign-in `id`'s news `what`. It has no `:`, so it is never
/// taken for a task's, and neither the code nor the email.
fn key(id: u64, what: &str) -> String {
    format!("sign-in-{id}-{what}")
}

/// Whether `key` is a sign-in's news ([`key`]), not a task's.
pub fn is_news(key: &str) -> bool {
    key.starts_with("sign-in-")
}

/// The sign-in whose question `key` is, if it is one.
pub fn asked_of(key: &str) -> Option<u64> {
    key.strip_prefix("sign-in-")?
        .strip_suffix("-asking")?
        .parse()
        .ok()
}

/// A sign-in note and the code's conservative lifetime, if it is a code.
#[derive(Debug, PartialEq)]
pub struct SignInNews {
    pub key: String,
    pub note: String,
    pub until: Option<Instant>,
}

/// The news of a sign-in (read by the news thread, [`crate::task_news`]),
/// from the tasks part: a code claimed after the start's
/// answer said one, the question once approved in Harness, and how it
/// ended. Each is told once (`offered`). A sign-in first seen done gets no
/// news, since the start's answer told it; nor does one ended after the
/// person said no. Also whether one is open, to be read again soon.
pub fn news(
    directory: &Path,
    offered: &std::collections::BTreeSet<String>,
    follow: &mut Follow,
) -> (Vec<SignInNews>, bool) {
    let started = Instant::now();
    let socket = directory.join("voice.sock");
    let Some(state) = ask(&socket, &json!({"op": "sign_in_state"}), ASK_DEADLINE)
        .filter(|state| state["ok"] == true)
    else {
        return (Vec::new(), false);
    };
    let Some(id) = state["id"].as_u64() else {
        return (Vec::new(), false);
    };
    let what = state["sign_in"].as_str().unwrap_or_default();
    // Only the newest is kept: the tasks part has no other.
    follow.seen.retain(|kept, _| *kept == id);
    let seen = follow.seen.entry(id).or_insert_with(|| Seen {
        done_first: what == "done",
        said_no: false,
    });
    let mut news = Vec::new();
    match what {
        "code" if state["code_told"] != true && !offered.contains(&key(id, "code")) => {
            // State is observational. Both processes claim from the same
            // Tasks owner; neither may speak digits from this older snapshot.
            if state["code_claims"] == 1 {
                let claim_started = Instant::now();
                if let Some(claim) = ask(
                    &socket,
                    &json!({"op": "sign_in_take_code", "id": id}),
                    ASK_DEADLINE.saturating_sub(started.elapsed()),
                )
                .filter(|claim| {
                    claim["ok"] == true && claim["claim"] == "granted" && claim["id"] == id
                }) && let Some(until) = code_until(&claim, claim_started)
                    && let Some(code) = claim["code"].as_str()
                {
                    keep_said(Some(code), None);
                    let note = if follow.slow {
                        let (said, how) = code_said(code, true);
                        format!(
                            "The code to sign this lamp in to Harness is ready: {said} {how}, \
                             then that {WHERE}, and that you can say it again if they ask."
                        )
                    } else {
                        format!(
                            "The code to sign this lamp in to Harness is ready: {}. Say it digit by \
                             digit, slowly, in the two groups given, then that {WHERE}.",
                            code_to_say(code)
                        )
                    };
                    news.push(SignInNews {
                        key: key(id, "code"),
                        note,
                        until: Some(until),
                    });
                }
            }
        }
        "asking" => {
            keep_said(None, state["email"].as_str());
            if let Some(email) = state["email"].as_str()
                && !offered.contains(&key(id, "asking"))
            {
                news.push(SignInNews {
                    key: key(id, "asking"),
                    note: asking_note(email),
                    until: None,
                });
            }
        }
        "answered" => seen.said_no = state["answer"] == "no",
        "done" if !seen.done_first && !seen.said_no && !offered.contains(&key(id, "done")) => {
            let told = done_told(&state);
            let note = told["result"]
                .as_str()
                .or_else(|| told["error"].as_str())
                .unwrap_or_default()
                .to_owned();
            news.push(SignInNews {
                key: key(id, "done"),
                note,
                until: None,
            });
        }
        _ => {}
    }
    // Tagged, so the worker that says it marks its request ([`written`]).
    let news = news
        .into_iter()
        .map(|mut news| {
            news.note = format!("{NEWS_TAG}{}", news.note);
            news
        })
        .collect();
    (
        news,
        matches!(what, "starting" | "code" | "asking" | "answered"),
    )
}

/// Tell the tasks part that sign-in `id`'s question was heard whole in the
/// voice's `request`: from then its answer is taken. Whether it was taken.
pub fn tell_asked(directory: &Path, id: u64, request: u64) -> bool {
    ask(
        &directory.join("voice.sock"),
        &json!({"op": "sign_in_asked", "id": id, "request": request}),
        ASK_DEADLINE,
    )
    .is_some_and(|answer| answer["ok"] == true)
}

/// What the lamp's words in a request that said a sign-in's code or
/// account leave the worker as, in place of them (#2137's redesign, step 3;
/// the reviewer's P2 and Jarvis's P1). The audio is untouched.
pub const SAID_LINE: &str = "(a sign-in code and account were said)";
/// How each sign-in news note begins: the worker given it marks its
/// request ([`written`]).
pub const NEWS_TAG: &str = "(Sign-in news, for you alone.) ";
/// The most requests kept marked: a sign-in has a few at most.
const MOST_MARKED: usize = 16;

/// In this worker: the tasks part's folder, when signing in by voice is on
/// ([`crate::agent_tasks::SIGN_IN_FLAG`]).
static DIRECTORY: Mutex<Option<PathBuf>> = Mutex::new(None);

/// What the lamp's words in a request of a Live session that heard a
/// sign-in's code or account leave the worker as: the session may say them
/// again in any later request (Jarvis's and the reviewer's P2 on #2137).
pub const HELD_LINE: &str = "(words kept back: this conversation heard a sign-in code)";

/// In this worker: the requests that said a code or an account, those of
/// them marked only for their Live session ([`leaving_live`]), and the ones
/// whose line has left already.
#[derive(Default)]
struct Marked {
    requests: BTreeSet<u64>,
    held: BTreeSet<u64>,
    lined: BTreeSet<u64>,
}
static MARKED: Mutex<Marked> = Mutex::new(Marked {
    requests: BTreeSet::new(),
    held: BTreeSet::new(),
    lined: BTreeSet::new(),
});

std::thread_local! {
    /// The Live session that heard a code or an account. The Live worker
    /// runs on one thread (its current-thread runtime), which sees both
    /// its connections and its words, so it is kept there: each test's
    /// worker has its own.
    static HELD_SESSION: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

impl Marked {
    fn mark(&mut self, request: u64) {
        self.requests.insert(request);
        while self.requests.len() > MOST_MARKED {
            self.requests.pop_first();
        }
        let Self {
            requests,
            held,
            lined,
            ..
        } = self;
        held.retain(|kept| requests.contains(kept));
        lined.retain(|kept| requests.contains(kept));
    }
}

/// Signing in by voice is on in this worker, with the tasks part in
/// `directory`.
pub fn serve_from(directory: &Path) {
    if let Ok(mut kept) = DIRECTORY.lock() {
        *kept = Some(directory.to_path_buf());
    }
}

/// The lamp's words in `request` say a code or an account: they leave this
/// worker as [`SAID_LINE`].
pub fn mark(request: u64) {
    if let Ok(mut marked) = MARKED.lock() {
        marked.mark(request);
    }
}

pub fn marked(request: u64) -> bool {
    MARKED
        .lock()
        .is_ok_and(|marked| marked.requests.contains(&request))
}

/// A written request this worker was given (the coordinator's news): one
/// that is a sign-in's is marked, and the code and the account are read
/// from the tasks part, so that what is kept of the note and of the
/// person's words can leave them out ([`scrub`], [`scrub_piece`]); once it
/// ended, they are kept [`KEPT_AFTER`] more. The read is off the worker's
/// loop, so a slow tasks part never holds its sound (the reviewer's P3 4
/// on #2137); its request's own words are its line whatever it finds.
pub fn written(request: u64, text: &str) -> Option<std::thread::JoinHandle<()>> {
    if !text.starts_with(NEWS_TAG) {
        return None;
    }
    mark(request);
    let directory = DIRECTORY.lock().ok().and_then(|kept| kept.clone())?;
    std::thread::Builder::new()
        .name("sign-in-said".into())
        .spawn(move || {
            let Some(state) = ask(
                &directory.join("voice.sock"),
                &json!({"op": "sign_in_state"}),
                ASK_DEADLINE,
            ) else {
                return;
            };
            keep_said(state["code"].as_str(), state["email"].as_str());
            if state["sign_in"] == "done" {
                said_ended();
            }
        })
        .ok()
}

/// What leaves this worker of `output`: the lamp's words in a marked
/// request as [`SAID_LINE`], once, its later pieces empty; the person's
/// words with the code and the account taken out, piece by piece. Called
/// again on what it gave, it gives the same.
pub fn leaving(output: &mut crate::provider_worker::ProviderOutput) {
    if let crate::provider_worker::ProviderOutput::Transcript { request, text, .. } = output {
        *text = leaving_text(*request, std::mem::take(text));
    }
}

/// [`leaving`] for words of `request` (none: the person's), as they come
/// from the service, before anything keeps them.
pub fn leaving_text(request: Option<u64>, text: String) -> String {
    let Some(request) = request else {
        return scrub_piece(&text);
    };
    let Ok(mut marked) = MARKED.lock() else {
        return text;
    };
    if text == SAID_LINE || text == HELD_LINE || text.is_empty() {
        return text;
    }
    // Not marked: the model may still say the code or the account from
    // what it guesses or recalls ("Three one five eight three" on
    // lamp-75c9, 21 Oct, asked for the code again in a request of its
    // own): taken out as from the person's words (#2602 finding 5).
    if !marked.requests.contains(&request) {
        return scrub_piece(&text);
    }
    if !marked.lined.insert(request) {
        String::new()
    } else if marked.held.contains(&request) {
        HELD_LINE.to_owned()
    } else {
        SAID_LINE.to_owned()
    }
}

/// A marked `request` was heard in Live session `session`, with words or
/// none (an answer cut before its first word, the asking note): that
/// session heard the code or the account.
pub fn in_session(request: u64, session: u64) {
    if marked(request) {
        HELD_SESSION.set(Some(session));
    }
}

/// A Live connection was made as `session`: `resumed`, it goes on with the
/// conversation before it, so what that one heard is held in it too; fresh,
/// it heard nothing, and nothing is held.
pub fn connected(session: u64, resumed: bool) {
    HELD_SESSION.set(if resumed {
        HELD_SESSION.get().map(|_| session)
    } else {
        None
    });
}

/// [`leaving_text`] for the lamp's words of `request` in Live session
/// `session`: once a marked request's words come in a session, that
/// session heard the code or the account, and may say them again in any
/// later request, so each of its requests leaves as [`HELD_LINE`], in it
/// and in any connection resumed from it ([`connected`]), until a fresh
/// one (Jarvis's and the reviewer's P2 on #2137). The audio is untouched.
pub fn leaving_live(request: u64, session: u64, text: String) -> String {
    if let Ok(mut marked) = MARKED.lock() {
        if marked.requests.contains(&request) {
            HELD_SESSION.set(Some(session));
        } else if HELD_SESSION.get() == Some(session) {
            marked.mark(request);
            marked.held.insert(request);
        }
    }
    leaving_text(Some(request), text)
}

/// In this worker: the person's words of the line being heard, held while
/// a sign-in's code or account is kept ([`person_piece`]).
static PERSON: Mutex<String> = Mutex::new(String::new());
/// The most of a line held: past it, what is held leaves.
const MOST_HELD: usize = 4_000;

/// The person's words on Live as they leave this worker. While a sign-in's
/// code or account is kept, each piece is held until its line is finished,
/// and the line leaves whole, scrubbed: a piece split inside the code or
/// the account can't be scrubbed alone, and one sent can't be taken back
/// (Jarvis's P2 on #2137). Empty for a piece held. Otherwise each piece is
/// scrubbed as it comes ([`scrub_piece`]). The second route hears each line
/// whole, so it never needs this.
pub fn person_piece(text: &str, finished: bool) -> String {
    let holding = SAID.lock().is_ok_and(|mut said| {
        expire(&mut said);
        said.code.is_some() || said.email.is_some()
    });
    let Ok(mut held) = PERSON.lock() else {
        return scrub_piece(text);
    };
    if !holding && held.is_empty() {
        return scrub_piece(text);
    }
    held.push_str(text);
    if finished || !holding || held.len() > MOST_HELD {
        let whole = std::mem::take(&mut *held);
        return scrub_piece(&whole);
    }
    String::new()
}

/// [`scrub`], and for a piece of the person's words, also any run of three
/// or more of the code's digits in its order, and the account's name or its
/// domain on its own, as written or as said (Jarvis's P2: the words come
/// in pieces split anywhere).
pub fn scrub_piece(text: &str) -> String {
    let mut text = scrub(text);
    let Ok(mut said) = SAID.lock() else {
        return text;
    };
    expire(&mut said);
    if let Some(code) = said.code.as_deref() {
        text = without_code_part(&text, code);
        text = without_code_words(&text, code);
    }
    if let Some((name, domain)) = said
        .email
        .as_deref()
        .and_then(|email| email.split_once('@'))
    {
        for part in [name, domain] {
            for form in [part.to_owned(), spoken_email(part)] {
                if form.chars().filter(char::is_ascii_alphanumeric).count() >= 3 {
                    text = replace_ignoring_case(&text, &form, "their account");
                }
            }
        }
    }
    text
}

/// The digit a word says, if it says one ("four", "oh").
fn digit_word(word: &str) -> Option<char> {
    let word: String = word
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    Some(match word.as_str() {
        "zero" | "oh" => '0',
        "one" => '1',
        "two" => '2',
        "three" => '3',
        "four" => '4',
        "five" => '5',
        "six" => '6',
        "seven" => '7',
        "eight" => '8',
        "nine" => '9',
        _ => return None,
    })
}

/// `text` with each run of three or more digits said as words ("four eight
/// two"), a part of `code` in its order, said as "a sign-in code" (Jarvis's
/// test 3).
fn without_code_words(text: &str, code: &str) -> String {
    let words: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < words.len() {
        let mut end = at;
        let mut digits = String::new();
        while let Some(digit) = words.get(end).and_then(|word| digit_word(word)) {
            digits.push(digit);
            end += 1;
        }
        if digits.len() >= 3 && code.contains(&digits) {
            kept.push_str("a sign-in code");
            // The spacing and stop after the last word are kept.
            let last = words[end - 1];
            kept.extend(last.chars().filter(|c| !c.is_alphanumeric()));
            at = end;
        } else {
            kept.push_str(words[at]);
            at += 1;
        }
    }
    kept
}

/// `text` with each run of three or more digits that is a part of `code`,
/// in its order, spaced as [`without_code`] allows, said as "a sign-in
/// code".
fn without_code_part(text: &str, code: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < chars.len() {
        // The run of digits from here, with only spacing between them.
        let mut digits = String::new();
        let mut next = at;
        let mut end = at;
        while next < chars.len() {
            if chars[next].is_ascii_digit() {
                digits.push(chars[next]);
                next += 1;
                end = next;
            } else if !digits.is_empty() && matches!(chars[next], ' ' | ',' | '.' | '-') {
                next += 1;
            } else {
                break;
            }
        }
        if digits.len() >= 3 && code.contains(&digits) {
            kept.push_str("a sign-in code");
            at = end;
        } else if digits.is_empty() {
            kept.push(chars[at]);
            at += 1;
        } else {
            kept.extend(&chars[at..end]);
            at = end;
        }
    }
    kept
}

/// The code and the account, as a sign-in's would be kept, for a test of
/// a worker's path.
#[cfg(test)]
pub(crate) fn keep_said_for_test(code: &str, email: &str) {
    keep_said(Some(code), Some(email));
}

#[cfg(test)]
pub(crate) fn forget() {
    if let Ok(mut marked) = MARKED.lock() {
        *marked = Marked::default();
    }
    if let Ok(mut said) = SAID.lock() {
        *said = Said::default();
    }
    if let Ok(mut held) = PERSON.lock() {
        held.clear();
    }
    HELD_SESSION.set(None);
}

/// The Live session that heard a sign-in's code, for a test of a resumed
/// connection.
#[cfg(test)]
pub(crate) fn held_session_for_test() -> Option<u64> {
    HELD_SESSION.get()
}

/// The sign-in ended `ago` already, for a test of how long its code and
/// account are kept.
#[cfg(test)]
pub(crate) fn ended_for_test(ago: Duration) {
    said_ended();
    if let Ok(mut said) = SAID.lock() {
        said.until = said.until.and_then(|until| until.checked_sub(ago));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_newest_chat_turn_scrubs_sign_in_secrets_beyond_the_old_excerpt() {
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        keep_said(Some("58392746"), Some("synthetic@example.invalid"));
        let now = Instant::now();
        let mut thread = crate::thread::Thread::new();
        let text = format!(
            "{} Account synthetic@example.invalid, code 58392746.",
            "Synthetic context. ".repeat(30)
        );
        thread.person(&text, true, now);
        thread.line_of(1, &text);
        thread.lamp_for(1, "I heard you.", now, None);
        let recent = thread.recent_for_chat(None, now, Duration::from_secs(600), 12, None, false);
        let words = &recent[0].person;
        let clean = !words.contains("synthetic@example.invalid") && !words.contains("58392746");
        *SAID.lock().unwrap() = Said::default();
        assert!(words.len() > 300 && clean);
    }

    std::thread_local! {
        /// The owner's language, for a test on this thread only
        /// ([`super::owner_language`], #8700).
        pub(super) static LANGUAGE_HERE: std::cell::Cell<Option<crate::language::Language>> =
            const { std::cell::Cell::new(None) };
    }

    mod code_delivery {
        use super::*;
        use crate::{
            agent_tasks::{DEADLINE, Place, run as tasks_run},
            task_news::{News, TaskNews},
        };
        use lamp_bus::Bus;
        use lamp_msgs::Diagnostic;
        use lamp_tasks::{
            harness::{Launch, LaunchOutcome, Observation},
            runtime::{
                Adapter, Config, DAEMON_RETRY_AFTER, REPORT_EVERY, SystemClock, request,
                serve_with_adapter,
            },
            sign_in::{Event, Link, Starter},
        };
        use std::{
            collections::BTreeMap,
            fs,
            io::{self, BufRead, BufReader, Write},
            os::unix::{
                fs::symlink,
                net::{UnixListener, UnixStream},
            },
            sync::{
                Arc,
                atomic::{AtomicBool, AtomicUsize, Ordering},
                mpsc::{self, Receiver, Sender},
            },
            thread::{self, JoinHandle},
        };

        const WAIT: Duration = Duration::from_secs(5);
        const CODE: &str = "12345678";
        const SPOKEN: &str = "1 2 3 4, 5 6 7 8";

        /// Harness gives a line only when the test sends it. The receipt
        /// means the real Tasks owner took that line, not that time passed.
        struct CodeLink {
            lines: Receiver<Event>,
            read: Sender<()>,
        }
        impl Link for CodeLink {
            fn poll(&mut self) -> Option<Result<Event, &'static str>> {
                let event = self.lines.try_recv().ok()?;
                let _ = self.read.send(());
                Some(Ok(event))
            }
            fn answer(&mut self, _: bool) -> io::Result<()> {
                Err(io::Error::other(
                    "this fixture has no confirmation question",
                ))
            }
        }

        struct Harness {
            link: Mutex<Option<CodeLink>>,
            starts: Arc<AtomicUsize>,
        }
        impl Adapter for Harness {
            fn launch(&self, _: &Launch) -> LaunchOutcome {
                panic!("a sign-in must not launch an agent")
            }
            fn observe(&self, _: &str, _: &str) -> Result<Observation, String> {
                panic!("a sign-in must not observe an agent")
            }
            fn sign_in_starter(&self) -> Option<Starter> {
                let mut link = self.link.lock().unwrap().take();
                let starts = self.starts.clone();
                Some(Box::new(move |_| {
                    starts.fetch_add(1, Ordering::SeqCst);
                    link.take()
                        .map(|link| Box::new(link) as Box<dyn Link>)
                        .ok_or_else(|| "a second Harness sign-in was started".into())
                }))
            }
        }

        struct Tasks {
            root: PathBuf,
            stop: Arc<AtomicBool>,
            serving: Option<JoinHandle<io::Result<()>>>,
            lines: Sender<Event>,
            read: Receiver<()>,
            starts: Arc<AtomicUsize>,
        }
        impl Tasks {
            fn new(name: &str) -> Self {
                let root = PathBuf::from(format!("/tmp/lv2839-{name}-{}", std::process::id()));
                let _ = fs::remove_dir_all(&root);
                fs::create_dir_all(&root).unwrap();
                let config = Config {
                    enabled: true,
                    dir: root.join("data"),
                    socket: root.join("tasks/request.sock"),
                    voice_socket: root.join("tasks/voice.sock"),
                    bus_root: root.join("b"),
                    targets: BTreeMap::new(),
                    run_for: None,
                    watch: false,
                    progress: false,
                    push_wait: false,
                    push_watch: false,
                    close_told: false,
                    targets_newer: None,
                    set_up_later: None,
                    sign_in_by_code: true,
                    app_socket: None,
                    app_caller: lamp_tasks::runtime::app_caller_is_lamp_cloud,
                    report_every: REPORT_EVERY,
                    daemon_retry_after: DAEMON_RETRY_AFTER,
                };
                let mut ready = Bus::new(&config.bus_root)
                    .unwrap()
                    .subscribe_typed(Diagnostic::TOPIC, "code_test", Diagnostic::TYPE)
                    .unwrap();
                let (lines, received) = mpsc::channel();
                let (read, receipt) = mpsc::channel();
                let starts = Arc::new(AtomicUsize::new(0));
                let harness = Harness {
                    link: Mutex::new(Some(CodeLink {
                        lines: received,
                        read,
                    })),
                    starts: starts.clone(),
                };
                let stop = Arc::new(AtomicBool::new(false));
                let stopped = stop.clone();
                let serving = thread::spawn(move || {
                    serve_with_adapter(
                        config,
                        SystemClock::new(Some("sign-in-test")).unwrap(),
                        stopped,
                        |_| Ok(harness),
                    )
                });
                let fixture = Self {
                    root,
                    stop,
                    serving: Some(serving),
                    lines,
                    read: receipt,
                    starts,
                };
                let report: Diagnostic = ready
                    .recv(WAIT)
                    .unwrap()
                    .expect("Tasks ready")
                    .parse()
                    .unwrap();
                assert_eq!(report.name, "tasks");
                assert!(
                    report
                        .values
                        .iter()
                        .any(|v| v.key == "store_ready" && v.value == "true")
                );
                fixture
            }

            fn directory(&self) -> PathBuf {
                self.root.join("tasks")
            }

            fn code(&self) {
                self.lines
                    .send(Event::Code {
                        code: CODE.into(),
                        expires_in: 120,
                    })
                    .unwrap();
            }
        }
        impl Drop for Tasks {
            fn drop(&mut self) {
                self.stop.store(true, Ordering::Release);
                let result = self.serving.take().unwrap().join();
                let _ = fs::remove_dir_all(&self.root);
                forget();
                if !thread::panicking() {
                    result.unwrap().unwrap();
                }
            }
        }

        /// Hold only delivery of the initial `starting` reply. Its real
        /// Tasks owner stays free to receive Harness's code and answer the
        /// news reader. Later calls use the real socket directly.
        struct HeldStart {
            directory: PathBuf,
            entered: Receiver<Value>,
            release: Option<Sender<()>>,
            relay: Option<JoinHandle<()>>,
        }
        impl HeldStart {
            fn new(tasks: &Tasks) -> Self {
                let directory = tasks.root.join("held");
                fs::create_dir(&directory).unwrap();
                let socket = directory.join("voice.sock");
                let listener = UnixListener::bind(&socket).unwrap();
                let real = tasks.directory().join("voice.sock");
                let (arrived, entered) = mpsc::channel();
                let (release, released) = mpsc::channel();
                let relay = thread::spawn(move || {
                    // The capability read is observational and precedes
                    // the held START; it is never the delivery barrier.
                    let (mut capability, _) = listener.accept().unwrap();
                    capability.set_read_timeout(Some(WAIT)).unwrap();
                    capability.set_write_timeout(Some(WAIT)).unwrap();
                    let mut line = String::new();
                    if BufReader::new(&capability).read_line(&mut line).unwrap() == 0 {
                        return;
                    }
                    let line: Value = serde_json::from_str(&line).unwrap();
                    assert_eq!(line, json!({"op":"sign_in_state"}));
                    let state = request(&real, &line, ASK_DEADLINE).unwrap();
                    writeln!(capability, "{state}").unwrap();
                    let (mut stream, _) = listener.accept().unwrap();
                    stream.set_read_timeout(Some(WAIT)).unwrap();
                    stream.set_write_timeout(Some(WAIT)).unwrap();
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).unwrap() == 0 {
                        return; // The fixture was dropped before START.
                    }
                    let line: Value = serde_json::from_str(&line).unwrap();
                    assert_eq!(line, json!({"op":"sign_in_start"}));
                    let state = request(&real, &line, ASK_DEADLINE).unwrap();
                    fs::remove_file(&socket).unwrap();
                    symlink(&real, &socket).unwrap();
                    arrived.send(state.clone()).unwrap();
                    if released.recv_timeout(WAIT).is_ok() {
                        writeln!(stream, "{state}").unwrap();
                    }
                });
                Self {
                    directory,
                    entered,
                    release: Some(release),
                    relay: Some(relay),
                }
            }
        }
        impl Drop for HeldStart {
            fn drop(&mut self) {
                drop(self.release.take());
                // Also releases accept if START failed before connecting.
                let socket = self.directory.join("voice.sock");
                if !socket.is_symlink() {
                    let _ = UnixStream::connect(socket);
                }
                let result = self.relay.take().unwrap().join();
                if !thread::panicking() {
                    result.unwrap();
                }
            }
        }

        /// Keep one actual owner reply at the socket boundary. Earlier
        /// calls pass through; later calls reach Tasks directly. Releasing
        /// with false deliberately loses this reply after the owner acted.
        struct HeldReply {
            directory: PathBuf,
            seen: Receiver<(Value, Value)>,
            entered: Receiver<Value>,
            release: Option<Sender<bool>>,
            relay: Option<JoinHandle<()>>,
        }
        impl HeldReply {
            fn new(tasks: &Tasks, name: &str, operation: &'static str) -> Self {
                let directory = tasks.root.join(name);
                fs::create_dir(&directory).unwrap();
                let socket = directory.join("voice.sock");
                let listener = UnixListener::bind(&socket).unwrap();
                let real = tasks.directory().join("voice.sock");
                let (observed, seen) = mpsc::channel();
                let (arrived, entered) = mpsc::channel();
                let (release, released) = mpsc::channel();
                let relay = thread::spawn(move || {
                    loop {
                        let (mut stream, _) = listener.accept().unwrap();
                        stream.set_read_timeout(Some(WAIT)).unwrap();
                        stream.set_write_timeout(Some(WAIT)).unwrap();
                        let mut line = String::new();
                        if BufReader::new(&stream).read_line(&mut line).unwrap() == 0 {
                            return;
                        }
                        let line: Value = serde_json::from_str(&line).unwrap();
                        let state = request(&real, &line, ASK_DEADLINE).unwrap();
                        // The test may not publish Harness's code before the
                        // provider's first continuation. Forward Waiting as
                        // usual; only a terminal claim is the held handoff.
                        let waiting =
                            line["op"] == "sign_in_take_code" && state["claim"] == "waiting";
                        if line["op"] == operation && !waiting {
                            fs::remove_file(&socket).unwrap();
                            symlink(&real, &socket).unwrap();
                            arrived.send(state.clone()).unwrap();
                            if released.recv_timeout(WAIT) == Ok(true) {
                                writeln!(stream, "{state}").unwrap();
                            }
                            return;
                        }
                        observed.send((line, state.clone())).unwrap();
                        writeln!(stream, "{state}").unwrap();
                    }
                });
                Self {
                    directory,
                    seen,
                    entered,
                    release: Some(release),
                    relay: Some(relay),
                }
            }
        }
        impl Drop for HeldReply {
            fn drop(&mut self) {
                drop(self.release.take());
                let socket = self.directory.join("voice.sock");
                if !socket.is_symlink() {
                    let _ = UnixStream::connect(socket);
                }
                let result = self.relay.take().unwrap().join();
                if !thread::panicking() {
                    result.unwrap();
                }
            }
        }

        /// A separate provider process shares only the Tasks socket with
        /// coordinator news. Process-local locks cannot make this test pass.
        struct Provider {
            child: std::process::Child,
            result: PathBuf,
            stdout: PathBuf,
            stderr: PathBuf,
        }
        impl Provider {
            fn start(directory: &Path) -> Self {
                Self::launch(directory, "provider", "start", None)
            }
            fn launch(directory: &Path, name: &str, mode: &str, id: Option<u64>) -> Self {
                let result = directory.join(format!("{name}-result.json"));
                let stdout = directory.join(format!("{name}.stdout"));
                let stderr = directory.join(format!("{name}.stderr"));
                let child = std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "sign_in::tests::code_delivery::provider_process_start",
                    ])
                    .env("LAMP_TEST_SIGN_IN_DIRECTORY", directory)
                    .env("LAMP_TEST_SIGN_IN_RESULT", &result)
                    .env("LAMP_TEST_SIGN_IN_MODE", mode)
                    .env("LAMP_TEST_SIGN_IN_ID", id.unwrap_or_default().to_string())
                    .stdin(std::process::Stdio::null())
                    .stdout(fs::File::create(&stdout).unwrap())
                    .stderr(fs::File::create(&stderr).unwrap())
                    .spawn()
                    .unwrap();
                Self {
                    child,
                    result,
                    stdout,
                    stderr,
                }
            }
            fn answer(&mut self) -> Value {
                let until = Instant::now() + WAIT;
                loop {
                    if let Some(status) = self.child.try_wait().unwrap() {
                        assert!(
                            status.success(),
                            "provider fixture: {status}\nstdout:\n{}\nstderr:\n{}",
                            fs::read_to_string(&self.stdout).unwrap_or_default(),
                            fs::read_to_string(&self.stderr).unwrap_or_default()
                        );
                        return serde_json::from_slice(&fs::read(&self.result).unwrap()).unwrap();
                    }
                    if Instant::now() >= until {
                        let killed = self.child.kill();
                        let waited = self.child.wait();
                        panic!(
                            "provider did not return its answer; kill {killed:?}, wait {waited:?}\nstdout:\n{}\nstderr:\n{}",
                            fs::read_to_string(&self.stdout).unwrap_or_default(),
                            fs::read_to_string(&self.stderr).unwrap_or_default()
                        );
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        impl Drop for Provider {
            fn drop(&mut self) {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }

        #[test]
        fn provider_process_start() {
            let Some(directory) = std::env::var_os("LAMP_TEST_SIGN_IN_DIRECTORY") else {
                return;
            };
            let result = PathBuf::from(std::env::var_os("LAMP_TEST_SIGN_IN_RESULT").unwrap());
            let directory = PathBuf::from(directory);
            let mode = std::env::var("LAMP_TEST_SIGN_IN_MODE").unwrap();
            let answer = if mode == "claim" {
                // A replacement's internal continuation is never a new
                // heard START. Only the real shared owner is contacted.
                let id: u64 = std::env::var("LAMP_TEST_SIGN_IN_ID")
                    .unwrap()
                    .parse()
                    .unwrap();
                request(
                    &directory.join("voice.sock"),
                    &json!({"op":"sign_in_take_code","id":id}),
                    ASK_DEADLINE,
                )
                .unwrap()
            } else {
                assert!(matches!(mode.as_str(), "start" | "lost"));
                let call = ToolCall {
                    id: "start".into(),
                    name: START.into(),
                    args: json!({}),
                };
                let (answer, handled) = tasks_run(&place(directory), &call, 1, true, DEADLINE);
                assert_eq!(handled, mode == "start");
                answer
            };
            fs::write(result, serde_json::to_vec(&answer).unwrap()).unwrap();
        }

        fn place(directory: PathBuf) -> Place {
            Place {
                directory,
                target: crate::agent_tasks::DEFAULT_TARGET.into(),
                who: false,
                lead_in: false,
                asked: false,
                accounts: false,
                machine_names: false,
                needs: None,
                staff_note: false,
                named_only: false,
                correct: false,
                questions: false,
                now: false,
                one_yes: false,
                reply_named: false,
                harness_status: false,
                stop: false,
                sign_in: true,
                sign_in_app: false,
            }
        }

        fn ordinary_news(key: &str) -> News {
            News {
                key: key.into(),
                note: "ordinary task news".into(),
                until: None,
                progress: None,
                finished: None,
                also: Vec::new(),
                short: None,
            }
        }

        #[test]
        fn an_expired_code_leaves_other_queued_news_in_order() {
            let mut code = ordinary_news("sign-in-7-code");
            code.note = SPOKEN.into();
            code.until = Some(Instant::now());
            let (mut waiting, _heard) = TaskNews::all_waiting_for_test(
                vec![ordinary_news("before"), code, ordinary_news("after")],
                Duration::ZERO,
            );
            assert_eq!(waiting.waiting().unwrap().key, "before");
            assert!(!waiting.sign_in_first());
            assert_eq!(waiting.tell().unwrap().key, "before");
            assert_eq!(waiting.tell().unwrap().key, "after");
            assert!(waiting.waiting().is_none());
        }

        fn check_code_delivery(queued: bool) {
            let _thread = crate::provider_worker::tests::one_thread();
            let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            forget();
            let tasks = Tasks::new(if queued { "queued" } else { "direct" });
            let call = ToolCall {
                id: "start".into(),
                name: START.into(),
                args: json!({}),
            };
            let mut at = place(tasks.directory());
            at.sign_in = false;
            assert!(
                tasks_run(&at, &call, 1, true, DEADLINE)
                    .0
                    .get("error")
                    .is_some()
            );
            at.sign_in = true;
            assert!(
                tasks_run(&at, &call, 1, false, DEADLINE)
                    .0
                    .get("error")
                    .is_some()
            );
            assert_eq!(tasks.starts.load(Ordering::SeqCst), 0);

            let mut follow = Follow::default();
            let (first, mut waiting) = if queued {
                let mut held = HeldStart::new(&tasks);
                at.directory = held.directory.clone();
                {
                    let mut starting = Provider::start(&at.directory);
                    let state = held
                        .entered
                        .recv_timeout(WAIT)
                        .expect("START reached Tasks");
                    assert_eq!(state["sign_in"], "starting");
                    tasks.code();
                    tasks.read.recv_timeout(WAIT).expect("Harness code read");
                    let (offered, open) = news(&tasks.directory(), &BTreeSet::new(), &mut follow);
                    assert!(open);
                    assert_eq!(
                        offered.len(),
                        1,
                        "the code must be queued before START continues"
                    );
                    let mut notes: Vec<News> = offered
                        .into_iter()
                        .map(|news| News {
                            key: news.key,
                            note: news.note,
                            until: news.until,
                            progress: None,
                            finished: None,
                            also: Vec::new(),
                            short: None,
                        })
                        .collect();
                    notes.insert(0, ordinary_news("before"));
                    notes.push(ordinary_news("after"));
                    let (mut waiting, _heard) =
                        TaskNews::all_waiting_for_test(notes, Duration::ZERO);
                    assert_eq!(waiting.waiting().unwrap().key, "before");
                    assert!(waiting.sign_in_first());
                    assert!(waiting.waiting().unwrap().note.contains(SPOKEN));
                    held.release.take().unwrap().send(()).unwrap();
                    (starting.answer(), waiting)
                }
            } else {
                tasks.code();
                let answer = tasks_run(&at, &call, 1, true, DEADLINE).0;
                tasks.read.recv_timeout(WAIT).expect("Harness code read");
                (
                    answer,
                    TaskNews::all_waiting_for_test(Vec::new(), Duration::ZERO).0,
                )
            };
            assert!(first.get("error").is_none(), "{first}");
            // Exercise the real queue at the same note boundary as its
            // reader, including a note already queued before START returns.
            let mut deliveries = first["code_to_say"]
                .as_str()
                .map_or(0, |s| s.matches(SPOKEN).count());
            let mut order = Vec::new();
            while waiting.waiting().is_some() {
                let note = waiting.tell().unwrap();
                deliveries += note.note.matches(SPOKEN).count();
                order.push(note.key);
            }
            if queued {
                assert_eq!(order.len(), 3);
                assert!(order[0].starts_with("sign-in-") && order[0].ends_with("-code"));
                assert_eq!(&order[1..], &["before", "after"]);
            }
            let before_repeat = deliveries;

            // Harness keeps the same code alive. Reading unchanged state
            // again must not manufacture another telling.
            tasks.code();
            tasks
                .read
                .recv_timeout(WAIT)
                .expect("Harness keepalive read");
            assert!(
                news(&tasks.directory(), &BTreeSet::new(), &mut follow)
                    .0
                    .is_empty()
            );
            // A new heard request represents "say it again": the model
            // calls START again, as its tool instruction requires.
            let repeat = tasks_run(&at, &call, 2, true, DEADLINE).0;
            assert_eq!(repeat["code_to_say"], SPOKEN, "{repeat}");
            deliveries += 1;
            assert!(
                news(&tasks.directory(), &BTreeSet::new(), &mut follow)
                    .0
                    .is_empty()
            );
            assert_eq!(
                tasks.starts.load(Ordering::SeqCst),
                1,
                "one Harness session"
            );
            assert_eq!(
                before_repeat, 1,
                "code deliveries before the requested repeat (queued={queued})"
            );
            assert_eq!(
                deliveries, 2,
                "one initial telling and one requested repeat"
            );
        }

        #[test]
        fn a_sign_in_code_is_delivered_once_and_repeated_only_on_request() {
            check_code_delivery(false);
        }

        #[test]
        fn a_queued_sign_in_code_is_not_repeated_by_the_pending_start() {
            check_code_delivery(true);
        }

        #[test]
        fn a_provider_claim_wins_over_news_holding_the_earlier_unclaimed_state() {
            let _thread = crate::provider_worker::tests::one_thread();
            let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            forget();
            let tasks = Tasks::new("provider-first");
            let mut starting = HeldStart::new(&tasks);
            let mut provider = Provider::start(&starting.directory);
            let initial = starting.entered.recv_timeout(WAIT).unwrap();
            assert_eq!(initial["sign_in"], "starting");
            tasks.code();
            tasks.read.recv_timeout(WAIT).expect("Harness code read");
            let mut stale = HeldReply::new(&tasks, "stale-news", "sign_in_state");
            let directory = stale.directory.clone();
            thread::scope(|scope| {
                let reading =
                    scope.spawn(move || news(&directory, &BTreeSet::new(), &mut Follow::default()));
                let snapshot = stale.entered.recv_timeout(WAIT).unwrap();
                assert_eq!(snapshot["sign_in"], "code");
                assert_eq!(snapshot["code_told"], false);
                assert_eq!(snapshot["id"], initial["id"]);
                // The provider cannot have reached its continuation until
                // this event releases its original Starting reply.
                starting.release.take().unwrap().send(()).unwrap();
                let answer = provider.answer();
                assert_eq!(answer["code_to_say"], SPOKEN, "{answer}");
                let current = request(
                    &tasks.directory().join("voice.sock"),
                    &json!({"op":"sign_in_state"}),
                    ASK_DEADLINE,
                )
                .unwrap();
                assert_eq!(current["code_told"], true);
                stale.release.take().unwrap().send(true).unwrap();
                let (offered, open) = reading.join().unwrap();
                assert!(open);
                assert!(
                    offered.is_empty(),
                    "stale state must not supply a second code: {offered:?}"
                );
                assert_eq!(
                    answer["code_to_say"]
                        .as_str()
                        .unwrap()
                        .matches(SPOKEN)
                        .count(),
                    1
                );
            });
            assert_eq!(tasks.starts.load(Ordering::SeqCst), 1);
        }

        fn check_consumed_grant(cancelled: bool) {
            let _thread = crate::provider_worker::tests::one_thread();
            let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            forget();
            let tasks = Tasks::new(if cancelled {
                "cancel-grant"
            } else {
                "lost-grant"
            });
            let mut lost = HeldReply::new(&tasks, "lost", "sign_in_take_code");
            let mut provider = Provider::launch(&lost.directory, "lost-provider", "lost", None);
            let (capability, state) = lost.seen.recv_timeout(WAIT).unwrap();
            assert_eq!(capability["op"], "sign_in_state");
            assert_eq!(state["code_claims"], 1);
            let (start, state) = lost.seen.recv_timeout(WAIT).unwrap();
            assert_eq!(start["op"], "sign_in_start");
            assert_eq!(state["sign_in"], "starting");
            let id = state["id"].as_u64().unwrap();
            tasks.code();
            tasks.read.recv_timeout(WAIT).expect("Harness code read");
            let granted = lost.entered.recv_timeout(WAIT).unwrap();
            assert_eq!(granted["claim"], "granted");
            assert_eq!(granted["id"], id);
            assert_eq!(granted["code"], CODE);
            if cancelled {
                provider.child.kill().unwrap();
                assert!(!provider.child.wait().unwrap().success());
            }
            // Tasks has granted; no byte of that grant reaches the provider.
            lost.release.take().unwrap().send(false).unwrap();
            if !cancelled {
                let answer = provider.answer();
                assert!(answer.get("error").is_some(), "{answer}");
                assert!(answer.get("code_to_say").is_none(), "{answer}");
                assert!(!answer.to_string().contains(CODE));
                assert!(!answer.to_string().contains(SPOKEN));
            }
            drop(provider);
            let mut replacement =
                Provider::launch(&tasks.directory(), "replacement", "claim", Some(id));
            let continued = replacement.answer();
            assert_eq!(continued["claim"], "already_given");
            assert_eq!(continued["id"], id);
            assert!(continued.get("code").is_none());
            drop(replacement);

            // Model whole-Voice local-state loss, without claiming a real
            // coordinator restart: Tasks remains the same live owner.
            forget();
            let mut fresh_follow = Follow::default();
            assert!(
                news(&tasks.directory(), &BTreeSet::new(), &mut fresh_follow)
                    .0
                    .is_empty()
            );
            tasks.code();
            tasks
                .read
                .recv_timeout(WAIT)
                .expect("Harness keepalive read");
            let mut restarted =
                Provider::launch(&tasks.directory(), "fresh-voice", "claim", Some(id));
            let continued = restarted.answer();
            assert_eq!(continued["claim"], "already_given");
            assert!(continued.get("code").is_none());
            drop(restarted);
            // Only a genuinely new heard START authorizes another payload.
            let mut repeat = Provider::start(&tasks.directory());
            assert_eq!(repeat.answer()["code_to_say"], SPOKEN);
            assert!(
                news(&tasks.directory(), &BTreeSet::new(), &mut fresh_follow)
                    .0
                    .is_empty()
            );
            assert_eq!(tasks.starts.load(Ordering::SeqCst), 1);
        }

        #[test]
        fn a_lost_grant_reply_is_not_refunded_to_a_replacement_provider() {
            check_consumed_grant(false);
        }

        #[test]
        fn a_provider_killed_after_its_grant_does_not_reopen_initial_delivery() {
            check_consumed_grant(true);
        }

        #[test]
        fn a_requested_repeat_before_queued_code_drains_keeps_the_initial_news_in_order() {
            let _thread = crate::provider_worker::tests::one_thread();
            let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            forget();
            let tasks = Tasks::new("repeat-queued");
            let started = request(
                &tasks.directory().join("voice.sock"),
                &json!({"op":"sign_in_start"}),
                ASK_DEADLINE,
            )
            .unwrap();
            assert_eq!(started["sign_in"], "starting");
            tasks.code();
            tasks.read.recv_timeout(WAIT).expect("Harness code read");
            let mut follow = Follow::default();
            let (offered, open) = news(&tasks.directory(), &BTreeSet::new(), &mut follow);
            assert!(open);
            assert_eq!(offered.len(), 1);
            let code = offered.into_iter().next().unwrap();
            let code_key = code.key.clone();
            let (mut waiting, _heard) = TaskNews::all_waiting_for_test(
                vec![
                    ordinary_news("before"),
                    News {
                        key: code.key,
                        note: code.note,
                        until: code.until,
                        progress: None,
                        finished: None,
                        also: Vec::new(),
                        short: None,
                    },
                    ordinary_news("after"),
                ],
                Duration::ZERO,
            );
            assert_eq!(waiting.waiting().unwrap().key, "before");
            assert!(waiting.sign_in_first());
            let mut repeat = Provider::start(&tasks.directory());
            assert_eq!(repeat.answer()["code_to_say"], SPOKEN);
            // The minimal claim contract permits this requested payload
            // before the older initial note. It does not revoke that note.
            assert_eq!(waiting.waiting().unwrap().key, code_key);
            let initial = waiting.tell().unwrap();
            assert_eq!(initial.note.matches(SPOKEN).count(), 1);
            assert_eq!(waiting.tell().unwrap().key, "before");
            assert_eq!(waiting.tell().unwrap().key, "after");
            assert!(waiting.waiting().is_none());
            assert!(
                news(&tasks.directory(), &BTreeSet::new(), &mut follow)
                    .0
                    .is_empty()
            );
            assert_eq!(tasks.starts.load(Ordering::SeqCst), 1);
        }
    }

    /// Jarvis's P2 and the reviewer's P3 5 on #2137: while a sign-in's code
    /// and account are kept, the person's pieces on Live are held to their
    /// line's end and leave whole, scrubbed; two minutes after the sign-in
    /// ended both are forgotten, and pieces leave as they come again.
    #[test]
    fn the_code_is_kept_only_for_its_sign_in_and_held_pieces_leave_whole() {
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        assert_eq!(person_piece("four eight", false), "four eight");
        keep_said(Some("48213907"), Some("someone@example.com"));
        assert_eq!(person_piece("It said 4 8", false), "");
        assert_eq!(person_piece(" 2 1 3 9", false), "");
        assert_eq!(
            person_piece(" 0 7, someone", true),
            "It said a sign-in code, their account"
        );
        // Ended: still kept a while, for the person may say it back.
        said_ended();
        assert_eq!(person_piece("four eight two", true), "a sign-in code");
        ended_for_test(KEPT_AFTER);
        assert_eq!(scrub_piece("48213907, someone"), "48213907, someone");
        assert_eq!(person_piece("four eight", false), "four eight");
        forget();
    }

    #[test]
    fn the_code_is_said_in_two_groups_and_the_email_slowly() {
        // Said again only through the tool, never from memory (#2602
        // finding 5).
        let start = &tools()[0].description;
        assert!(
            start.contains("call it again") && start.contains("Never say"),
            "{start}"
        );
        assert_eq!(code_to_say("12345678"), "1 2 3 4, 5 6 7 8");
        assert_eq!(code_to_say("1234567"), "1 2 3 4, 5 6 7");
        assert_eq!(code_to_say("1234"), "1 2 3 4");
        assert_eq!(
            spoken_email("j.doe-x_y+z@mail.example.com"),
            "j dot doe dash x underscore y plus z at mail dot example dot com"
        );
        let note = asking_note("someone@example.com");
        assert!(note.contains("\"Shall I sign in as someone at example dot com?\""));
        assert!(note.contains(ANSWER));
        assert!(!note.contains('@'));
    }

    #[test]
    fn each_state_is_told_as_the_model_needs_it() {
        let code = told(
            &json!({"sign_in": "code", "code": "12345678", "expires_in": 120}),
            false,
        );
        assert_eq!(code["code_to_say"], "1 2 3 4, 5 6 7 8");
        assert!(code["next"].as_str().unwrap().contains("Approve a device"));
        assert!(code.get("error").is_none());
        assert!(
            told(&json!({"sign_in": "starting"}), false)["next"]
                .as_str()
                .unwrap()
                .contains("in a moment")
        );
        assert_eq!(
            told(&json!({"sign_in": "done", "result": "success"}), false)["result"],
            "The lamp is signed in to Harness. Say so in a few words."
        );
        for (code, why) in [
            ("DENIED", "not approved"),
            ("EXPIRED", "ran out of time"),
            ("harness_too_old", "needs updating"),
            ("BACKEND_ERROR", "could not sign it in"),
        ] {
            let told = told(
                &json!({"sign_in": "done", "result": "error", "code": code}),
                false,
            );
            assert!(told["error"].as_str().unwrap().contains(why), "{code}");
        }
    }

    /// #1676, through a stand-in tasks part: never without the switch, nor
    /// for a request the lamp didn't hear; the code to say; the question,
    /// once approved in Harness, as news, once; its hearing told to the
    /// tasks part with its request; the yes passed on with its own; a
    /// refusal there said; how it ended as news, once. The worker's calls
    /// and the news share nothing in this process but the tasks part, as on
    /// a lamp, where they are two processes (#2137's redesign).
    #[test]
    fn a_sign_in_by_voice_goes_from_its_code_to_its_news() {
        use crate::agent_tasks::{DEADLINE, Place, run as tasks_run};
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        let directory = std::env::temp_dir().join(format!("voice-sign-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let mut place = Place {
            directory: directory.clone(),
            target: crate::agent_tasks::DEFAULT_TARGET.into(),
            who: false,
            lead_in: false,
            asked: false,
            accounts: false,
            machine_names: false,
            needs: None,
            staff_note: false,
            named_only: false,
            correct: false,
            questions: false,
            now: false,
            one_yes: false,
            reply_named: false,
            harness_status: false,
            stop: false,
            sign_in: false,
            sign_in_app: false,
        };
        let call = |name: &str, args: Value| ToolCall {
            id: "c".into(),
            name: name.into(),
            args,
        };
        let email = "someone@example.com";
        let asking = json!({"ok":true,"sign_in":"asking","email":email,"id":1});
        let replies = CodeReplies::on_voice(
            &directory,
            vec![
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"none","code_claims":1}),
                ),
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"code","code":"12345678","expires_in":120,"code_told":true,"id":1}),
                ),
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"code","code":"12345678","expires_in":110,"code_told":true,"id":1}),
                ),
                ("voice.sock", asking.clone()),
                ("voice.sock", asking.clone()),
                ("voice.sock", asking.clone()),
                ("voice.sock", json!({"ok":false,"error":"too_late"})),
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"answered","answer":"yes","id":1}),
                ),
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"done","result":"success","id":1}),
                ),
                (
                    "voice.sock",
                    json!({"ok":true,"sign_in":"done","result":"success","id":1}),
                ),
            ],
        );
        let seen = &replies.seen;
        // Off: not even asked of the tasks part.
        let (told, _) = tasks_run(&place, &call(START, json!({})), 3, true, DEADLINE);
        assert_eq!(told, crate::tools::unavailable());
        place.sign_in = true;
        // A request the lamp wrote, or a text: refused, nothing asked.
        let (told, _) = tasks_run(&place, &call(START, json!({})), 3, false, DEADLINE);
        assert!(
            told["error"]
                .as_str()
                .unwrap()
                .contains("speaking to the lamp")
        );
        assert!(seen.try_recv().is_err());
        let (told, answered) = tasks_run(&place, &call(START, json!({})), 3, true, DEADLINE);
        assert!(answered);
        assert_eq!(told["code_to_say"], "1 2 3 4, 5 6 7 8", "{told}");
        assert_eq!(seen.recv().unwrap(), json!({"op":"sign_in_state"}));
        assert_eq!(seen.recv().unwrap(), json!({"op":"sign_in_start"}));
        // The news, with its own follow, as the coordinator's: the code was
        // said by the start's answer, so no news of it, but read again soon.
        let mut follow = Follow::default();
        let mut offered = std::collections::BTreeSet::new();
        assert_eq!(news(&directory, &offered, &mut follow), (Vec::new(), true));
        // The question, once.
        let (told_news, open) = news(&directory, &offered, &mut follow);
        assert!(open);
        assert_eq!(told_news.len(), 1, "{told_news:?}");
        let key = told_news[0].key.clone();
        assert_eq!(key, "sign-in-1-asking");
        assert_eq!(asked_of(&key), Some(1));
        assert_eq!(asked_of("s1:2:3"), None);
        assert!(told_news[0].note.contains("someone at example dot com"));
        offered.insert(key.clone());
        assert!(news(&directory, &offered, &mut follow).0.is_empty());
        for _ in 0..3 {
            assert_eq!(seen.recv().unwrap(), json!({"op":"sign_in_state"}));
        }
        // A yes, not heard: never passed on.
        let yes = call(ANSWER, json!({"answer":"yes"}));
        let (told, _) = tasks_run(&place, &yes, 5, false, DEADLINE);
        assert!(told.get("error").is_some());
        assert!(seen.try_recv().is_err());
        // Heard whole in request 4: told to the tasks part, which decides.
        assert!(tell_asked(&directory, 1, 4));
        assert_eq!(
            seen.recv().unwrap(),
            json!({"op":"sign_in_asked","id":1,"request":4})
        );
        // Refused there: said, and why.
        let (told, _) = tasks_run(&place, &yes, 5, true, DEADLINE);
        assert!(
            told["error"].as_str().unwrap().contains("too long ago"),
            "{told}"
        );
        assert_eq!(
            seen.recv().unwrap(),
            json!({"op":"sign_in_answer","answer":"yes","request":5})
        );
        let (told, _) = tasks_run(&place, &yes, 6, true, DEADLINE);
        assert!(
            told["result"].as_str().unwrap().contains("signing in"),
            "{told}"
        );
        assert_eq!(
            seen.recv().unwrap(),
            json!({"op":"sign_in_answer","answer":"yes","request":6})
        );
        // Done: said once, and not read soon again.
        let (told_news, open) = news(&directory, &offered, &mut follow);
        assert!(!open);
        assert_eq!(told_news.len(), 1);
        assert_eq!(told_news[0].key, "sign-in-1-done");
        assert!(told_news[0].note.contains("signed in to Harness"));
        offered.insert(told_news[0].key.clone());
        assert!(news(&directory, &offered, &mut follow).0.is_empty());
        drop(replies);
        forget();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The reviewer's P3 on #2137: a refused start says why; only the
    /// switch being off is "not set up".
    #[test]
    fn a_refused_start_says_why() {
        use crate::agent_tasks::{DEADLINE, Place, run as tasks_run};
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let place = Place {
            directory: directory.clone(),
            target: crate::agent_tasks::DEFAULT_TARGET.into(),
            who: false,
            lead_in: false,
            asked: false,
            accounts: false,
            machine_names: false,
            needs: None,
            staff_note: false,
            named_only: false,
            correct: false,
            questions: false,
            now: false,
            one_yes: false,
            reply_named: false,
            harness_status: false,
            stop: false,
            sign_in: true,
            sign_in_app: false,
        };
        // `bad_request`: a tasks part too old for the sign-in's ops.
        let refusals = [
            "sign_in_off",
            "timeout",
            "busy",
            "spawn_failed",
            "bad_request",
        ];
        let replies = CodeReplies::on_voice(
            &directory,
            refusals
                .iter()
                .map(|code| ("voice.sock", json!({"ok":false,"error":code})))
                .collect(),
        );
        let start = ToolCall {
            id: "c".into(),
            name: START.into(),
            args: json!({}),
        };
        let said: Vec<String> = refusals
            .iter()
            .map(|_| {
                let (told, _) = tasks_run(&place, &start, 3, true, DEADLINE);
                told["error"].as_str().unwrap().to_owned()
            })
            .collect();
        assert!(said[0].contains("not set up"), "{said:?}");
        assert!(
            said[1].contains("busy") && said[2].contains("busy"),
            "{said:?}"
        );
        assert!(said[3].contains("could not be started"), "{said:?}");
        assert!(said[1..4].iter().all(|why| !why.contains("not set up")));
        assert!(said[4].contains("finish updating"), "{said:?}");
        drop(replies);
        forget();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The privacy fixture owns the asynchronous state read even if an
    /// assertion before its normal join fails. Its existing RPC deadline
    /// still applies; joining is not a hard OS scheduling deadline.
    struct OwnedSignInRead(Option<std::thread::JoinHandle<()>>);

    impl OwnedSignInRead {
        fn new(read: std::thread::JoinHandle<()>) -> Self {
            Self(Some(read))
        }

        fn join(mut self) -> std::thread::Result<()> {
            self.0.take().unwrap().join()
        }
    }

    impl Drop for OwnedSignInRead {
        fn drop(&mut self) {
            if let Some(read) = self.0.take() {
                let result = read.join();
                if !std::thread::panicking() {
                    result.unwrap();
                }
            }
        }
    }

    /// #5198, `LAMP_TASKS_SIGN_IN_APP=on`: the code said more slowly, one
    /// digit at a time, and "say the code again" (a new heard START) gives
    /// it again while it is alive. A sign-in started in the app is never
    /// said: its START is refused without a digit, and the news, reading
    /// only `in_app`, tells nothing.
    #[test]
    fn with_the_app_switch_the_code_is_said_slowly_and_again_and_an_app_sign_in_never() {
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        assert_eq!(code_to_say_slowly("12345678"), "1, 2, 3, 4. 5, 6, 7, 8.");
        assert_eq!(code_to_say_slowly("1234"), "1, 2, 3, 4.");
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-slow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let capable = json!({"ok":true,"sign_in":"none","code_claims":1});
        let code = json!({"ok":true,"sign_in":"code","id":7,"code":"12345678","expires_in":110,"code_told":true});
        let in_app = json!({"ok":true,"sign_in":"in_app","id":8,"code_claims":1});
        let replies = CodeReplies::new(
            &directory,
            vec![
                capable.clone(),
                code.clone(),
                capable,
                code,
                in_app.clone(),
                json!({"ok":false,"error":"started_in_app"}),
                in_app,
            ],
        );
        let call = ToolCall {
            id: "slow".into(),
            name: START.into(),
            args: json!({}),
        };
        let deadline = crate::agent_tasks::DEADLINE;
        let (first, _) = run(&directory, &call, 41, true, deadline, true);
        assert_eq!(first["code_to_say"], "1, 2, 3, 4. 5, 6, 7, 8.", "{first}");
        let next = first["next"].as_str().unwrap();
        assert!(
            next.contains("one digit at a time") && next.contains("again"),
            "{next}"
        );
        // "Say the code again": the same code, while it is alive.
        let (again, _) = run(&directory, &call, 42, true, deadline, true);
        assert_eq!(again["code_to_say"], first["code_to_say"]);
        // Started in the app: nothing to say, no digit.
        let (refused, handled) = run(&directory, &call, 43, true, deadline, true);
        assert!(handled);
        assert!(
            refused["error"]
                .as_str()
                .unwrap()
                .contains("started in the app"),
            "{refused}"
        );
        assert!(!refused.to_string().contains("1234"));
        let mut follow = Follow {
            slow: true,
            ..Default::default()
        };
        let (told_news, open) = news(&directory, &BTreeSet::new(), &mut follow);
        assert!(told_news.is_empty() && !open, "{told_news:?}");
        let ops: Vec<Value> = replies
            .seen
            .try_iter()
            .map(|seen| seen["op"].clone())
            .collect();
        assert_eq!(
            ops,
            [
                "sign_in_state",
                "sign_in_start",
                "sign_in_state",
                "sign_in_start",
                "sign_in_state",
                "sign_in_start",
                "sign_in_state"
            ]
        );
        drop(replies);
        forget();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The new protocol matrices own their one trusted listener. Iterate
    /// replies before accepting, so exhausting a script never waits for an
    /// extra connection. Drop releases an idle accept and joins on panic.
    struct CodeReplies {
        seen: std::sync::mpsc::Receiver<Value>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        server: Option<std::thread::JoinHandle<()>>,
    }

    impl CodeReplies {
        /// These sign-in scripts use only the trusted socket. Preserve
        /// their reply sequence without spawning an unused public listener.
        fn on_voice(directory: &Path, answers: Vec<(&str, Value)>) -> Self {
            let answers = answers
                .into_iter()
                .map(|(socket, answer)| {
                    assert_eq!(socket, "voice.sock");
                    answer
                })
                .collect();
            Self::new(directory, answers)
        }

        fn new(directory: &Path, answers: Vec<Value>) -> Self {
            use std::{
                io::{BufRead, BufReader, Write},
                os::unix::net::UnixListener,
                sync::{
                    Arc,
                    atomic::{AtomicBool, Ordering},
                    mpsc,
                },
            };
            const WAIT: Duration = Duration::from_secs(5);
            let listener = UnixListener::bind(directory.join("voice.sock")).unwrap();
            listener.set_nonblocking(true).unwrap();
            let (sent, seen) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = stop.clone();
            let server = std::thread::spawn(move || {
                for answer in answers {
                    let until = Instant::now() + WAIT;
                    let mut stream = loop {
                        if stopped.load(Ordering::Acquire) {
                            return;
                        }
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                assert!(Instant::now() < until, "sign-in mock expected a request");
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            Err(error) => panic!("sign-in mock accept: {error}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(WAIT)).unwrap();
                    stream.set_write_timeout(Some(WAIT)).unwrap();
                    let mut line = String::new();
                    assert_ne!(BufReader::new(&stream).read_line(&mut line).unwrap(), 0);
                    sent.send(serde_json::from_str(&line).unwrap()).unwrap();
                    writeln!(stream, "{answer}").unwrap();
                }
            });
            Self {
                seen,
                stop,
                server: Some(server),
            }
        }
    }

    impl Drop for CodeReplies {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Release);
            let result = self.server.take().unwrap().join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }

    #[test]
    fn a_code_handoff_needs_the_claim_protocol_and_never_restarts_its_poll() {
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let capable = json!({"ok":true,"sign_in":"none","code_claims":1});
        let starting = json!({"ok":true,"sign_in":"starting","id":7});
        let granted = json!({"ok":true,"claim":"granted","sign_in":"code","id":7,"code":"12345678","expires_in":120});
        let cases = [
            (
                vec![json!({"ok":true,"sign_in":"none"})],
                vec!["sign_in_state"],
                "finish updating",
                false,
            ),
            (
                vec![capable.clone(), json!({"ok":false,"error":"bad_request"})],
                vec!["sign_in_state", "sign_in_start"],
                "finish updating",
                false,
            ),
            (
                vec![
                    capable.clone(),
                    starting.clone(),
                    json!({"ok":false,"error":"bad_request"}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "finish updating",
                false,
            ),
            (
                vec![
                    capable.clone(),
                    starting.clone(),
                    json!({"ok":true,"claim":"already_given","id":7}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "already being provided",
                false,
            ),
            (
                vec![capable.clone(), starting.clone(), granted.clone()],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "",
                true,
            ),
            (
                vec![
                    capable.clone(),
                    json!({"ok":true,"sign_in":"code","id":7,"code":"12345678","expires_in":0}),
                ],
                vec!["sign_in_state", "sign_in_start"],
                "no longer available",
                false,
            ),
            (
                vec![
                    capable.clone(),
                    starting.clone(),
                    json!({"ok":true,"claim":"granted","sign_in":"code","id":7,"code":"12345678","expires_in":0}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "no longer available",
                false,
            ),
            // A busy or timed-out owner while Harness is still starting:
            // nothing was granted, so the code is said to be coming.
            (
                vec![
                    capable.clone(),
                    starting.clone(),
                    json!({"ok":false,"error":"busy"}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "read it out in a moment",
                false,
            ),
            (
                vec![
                    capable.clone(),
                    starting.clone(),
                    json!({"ok":false,"error":"timeout"}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "read it out in a moment",
                false,
            ),
            (
                vec![
                    capable,
                    starting,
                    json!({"ok":true,"claim":"granted","sign_in":"code","id":8,"code":"12345678","expires_in":120}),
                ],
                vec!["sign_in_state", "sign_in_start", "sign_in_take_code"],
                "no longer available",
                false,
            ),
        ];
        for (index, (answers, operations, explanation, says_code)) in cases.into_iter().enumerate()
        {
            let directory =
                std::env::temp_dir().join(format!("voice-claim-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&directory).unwrap();
            let replies = CodeReplies::new(&directory, answers);
            let seen = &replies.seen;
            let call = ToolCall {
                id: "claim".into(),
                name: START.into(),
                args: json!({}),
            };
            let (answer, handled) = run(
                &directory,
                &call,
                41,
                true,
                crate::agent_tasks::DEADLINE,
                false,
            );
            assert!(handled, "case {index}: {answer}");
            assert_eq!(
                answer.get("code_to_say").is_some(),
                says_code,
                "case {index}: {answer}"
            );
            if says_code {
                assert_eq!(answer["code_to_say"], "1 2 3 4, 5 6 7 8");
            } else {
                assert!(
                    answer.to_string().contains(explanation),
                    "case {index}: {answer}"
                );
                assert!(!answer.to_string().contains("12345678"));
            }
            for operation in operations {
                let observed = seen.recv_timeout(Duration::from_secs(5)).unwrap();
                assert_eq!(observed["op"], operation, "case {index}");
                if operation == "sign_in_take_code" {
                    assert_eq!(observed["id"], 7);
                }
            }
            assert!(seen.try_recv().is_err());
            drop(replies);
            std::fs::remove_dir_all(directory).unwrap();
            forget();
        }
    }

    #[test]
    fn code_validity_cannot_be_extended_by_a_delayed_reply() {
        let sent = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        assert!(
            code_until(
                &json!({"sign_in":"code","code":"12345678","expires_in":1}),
                sent
            )
            .is_none()
        );
        assert!(
            code_until(
                &json!({"sign_in":"code","code":"12x45678","expires_in":120}),
                Instant::now()
            )
            .is_none()
        );
        let sent = Instant::now();
        assert_eq!(
            code_until(
                &json!({"sign_in":"code","code":"12345678","expires_in":120}),
                sent
            ),
            Some(sent + Duration::from_secs(120))
        );
    }

    #[test]
    fn news_never_reads_digits_from_an_unclaimed_or_expired_snapshot() {
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = json!({"ok":true,"sign_in":"code","id":7,"code":"11112222","expires_in":120,"code_told":false,"code_claims":1});
        let mut legacy = state.clone();
        legacy.as_object_mut().unwrap().remove("code_claims");
        let cases = [
            (vec![legacy], None),
            (
                vec![state.clone(), json!({"ok":false,"error":"bad_request"})],
                None,
            ),
            (
                vec![
                    state.clone(),
                    json!({"ok":true,"claim":"already_given","id":7}),
                ],
                None,
            ),
            (
                vec![
                    state.clone(),
                    json!({"ok":true,"claim":"granted","sign_in":"code","id":7,"code":"33334444","expires_in":0}),
                ],
                None,
            ),
            (
                vec![
                    state,
                    json!({"ok":true,"claim":"granted","sign_in":"code","id":7,"code":"33334444","expires_in":120}),
                ],
                Some("3 3 3 3, 4 4 4 4"),
            ),
        ];
        for (index, (answers, expected)) in cases.into_iter().enumerate() {
            let directory =
                std::env::temp_dir().join(format!("news-claim-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&directory).unwrap();
            let requests = answers.len();
            let replies = CodeReplies::new(&directory, answers);
            let seen = &replies.seen;
            let (notes, open) = news(&directory, &BTreeSet::new(), &mut Follow::default());
            assert!(open);
            assert_eq!(notes.len(), usize::from(expected.is_some()));
            if let Some(expected) = expected {
                assert!(notes[0].note.contains(expected));
                assert!(!notes[0].note.contains("1 1 1 1, 2 2 2 2"));
                assert!(notes[0].until.is_some_and(|until| until > Instant::now()));
            }
            assert_eq!(
                seen.recv_timeout(Duration::from_secs(5)).unwrap()["op"],
                "sign_in_state"
            );
            if requests == 2 {
                assert_eq!(
                    seen.recv_timeout(Duration::from_secs(5)).unwrap(),
                    json!({"op":"sign_in_take_code","id":7})
                );
            }
            assert!(seen.try_recv().is_err());
            drop(replies);
            std::fs::remove_dir_all(directory).unwrap();
            forget();
        }
    }

    /// The 21 Oct lamp-75c9 rerun's (3), #2602: a question taken to be told
    /// is due again once its wait has passed, once a telling, and never
    /// once heard whole; at most [`ASKED_MOST`] tellings in all. Other news
    /// isn't followed.
    #[test]
    fn a_question_not_heard_whole_is_due_again_a_few_times_at_most() {
        let after = ASK_AGAIN_AFTER;
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let none = std::collections::BTreeSet::new();
        let mut again = AskAgain::default();
        assert!(!again.told("sign-in-1-code", at(0)));
        assert!(!again.told("s1:2:3", at(0)));
        assert!(again.told("sign-in-1-asking", at(0)));
        assert!(again.heard(&none).is_empty());
        assert!(again.due(after, at(29)).is_empty());
        assert_eq!(again.due(after, at(30)), ["sign-in-1-asking"]);
        // Once a telling.
        assert!(again.due(after, at(90)).is_empty());
        assert!(again.told("sign-in-1-asking", at(40)));
        assert_eq!(again.due(after, at(70)), ["sign-in-1-asking"]);
        // The third telling is the last, and let go once its wait passed.
        assert!(again.told("sign-in-1-asking", at(80)));
        assert!(again.due(after, at(100)).is_empty());
        assert_eq!(again.followed(), 1);
        assert!(again.due(after, at(110)).is_empty());
        assert_eq!(again.followed(), 0);
        // Heard whole: let go, to be kept as told, and never due.
        assert!(again.told("sign-in-2-asking", at(0)));
        let heard = std::collections::BTreeSet::from([2]);
        assert_eq!(again.heard(&heard), ["sign-in-2-asking"]);
        assert!(again.heard(&heard).is_empty());
        assert!(again.due(after, at(100)).is_empty());
        assert_eq!(again.followed(), 0);
    }

    /// #5198: a question talked over is due at once, not
    /// [`ASK_AGAIN_AFTER`] later, once; told again, its wait begins anew.
    /// One not followed, other news, and the last of [`ASKED_MOST`]
    /// tellings are never due by a cut.
    #[test]
    fn a_question_talked_over_is_due_at_once() {
        let after = ASK_AGAIN_AFTER;
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut again = AskAgain::default();
        // Not followed: nothing to make due.
        assert!(!again.cut("sign-in-1-asking"));
        assert!(!again.cut("s1:2:3"));
        assert!(again.due(after, at(1)).is_empty());
        assert!(again.told("sign-in-1-asking", at(0)));
        assert!(again.cut("sign-in-1-asking"));
        assert_eq!(again.due(after, at(1)), ["sign-in-1-asking"]);
        // Once: offered already, a second cut makes nothing due.
        assert!(!again.cut("sign-in-1-asking"));
        assert!(again.due(after, at(2)).is_empty());
        // Told again: its own wait, unless it is cut too.
        assert!(again.told("sign-in-1-asking", at(3)));
        assert!(again.due(after, at(4)).is_empty());
        assert!(again.cut("sign-in-1-asking"));
        assert_eq!(again.due(after, at(4)), ["sign-in-1-asking"]);
        // The third telling is the last: cut, it is let go, not asked a
        // fourth time.
        assert!(again.told("sign-in-1-asking", at(5)));
        assert!(again.cut("sign-in-1-asking"));
        assert!(again.due(after, at(6)).is_empty());
        assert_eq!(again.followed(), 0);
    }

    /// The reviewer's P2 and P3 on #2137: a sign-in first seen done gets no
    /// news (the start's own answer told it); after a no, its end isn't
    /// told; a code the start's answer didn't give is; a new sign-in is
    /// followed afresh.
    #[test]
    fn a_sign_in_is_never_told_twice_nor_its_end_after_a_no() {
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let state = |value: Value| ("voice.sock", value);
        let replies = CodeReplies::on_voice(
            &directory,
            vec![
                state(json!({"ok":true,"sign_in":"none"})),
                state(
                    json!({"ok":true,"sign_in":"done","result":"error","code":"no_harness","id":1}),
                ),
                state(
                    json!({"ok":true,"sign_in":"code","code":"24681357","expires_in":120,"code_told":false,"code_claims":1,"id":2}),
                ),
                state(
                    json!({"ok":true,"claim":"granted","sign_in":"code","code":"24681357","expires_in":120,"code_told":true,"id":2}),
                ),
                state(json!({"ok":true,"sign_in":"answered","answer":"no","id":2})),
                state(
                    json!({"ok":true,"sign_in":"done","result":"error","code":"CANCELLED","id":2}),
                ),
                state(json!({"ok":true,"sign_in":"done","result":"error","code":"EXPIRED","id":3})),
                state(json!({"ok":false,"error":"sign_in_off"})),
            ],
        );
        let mut follow = Follow::default();
        let offered = std::collections::BTreeSet::new();
        let mut read = || news(&directory, &offered, &mut follow);
        assert_eq!(read(), (Vec::new(), false));
        // Started and failed at once: the start's answer said so.
        assert_eq!(read(), (Vec::new(), false));
        // A code that came after the start's answer: told, with its digits
        // to say.
        let (told, open) = read();
        assert!(open);
        assert_eq!(told[0].key, "sign-in-2-code");
        assert!(told[0].note.contains("2 4 6 8, 1 3 5 7"), "{told:?}");
        // A no, and Harness's end after it: not told.
        assert_eq!(read(), (Vec::new(), true));
        assert_eq!(read(), (Vec::new(), false));
        // Another, first seen done: nothing either.
        assert_eq!(read(), (Vec::new(), false));
        // Refused, or off: nothing, and not read soon.
        assert_eq!(read(), (Vec::new(), false));
        drop(replies);
        forget();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Step 3 of #2137's redesign (Jarvis's tests 1–3, with his planted
    /// values): a sign-in's news marks the request it is said in, and the
    /// code and the account are read from the tasks part. The lamp's words
    /// of a marked request leave the worker as one line, however they were
    /// split; the person's, piece by piece, with the code's digits however
    /// said and the account's name and domain taken out. Other numbers and
    /// requests are left as they were.
    #[test]
    fn what_leaves_the_worker_has_neither_the_code_nor_the_account() {
        use crate::provider_worker::ProviderOutput;
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-leaving-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let replies = CodeReplies::on_voice(
            &directory,
            vec![(
                "voice.sock",
                json!({"ok":true,"sign_in":"asking","email":"planted-jarvis@example.invalid","id":1}),
            )],
        );
        let seen = &replies.seen;
        serve_from(&directory);
        // Not a sign-in's: nothing marked, nothing asked.
        assert!(written(7, "Oh, Claude Code just finished.").is_none());
        assert!(!marked(7));
        assert!(seen.try_recv().is_err());
        // Read off the worker's loop: the request is marked at once.
        let read = OwnedSignInRead::new(
            written(
                8,
                &format!(
                    "{NEWS_TAG}Shall I sign in as planted dash jarvis at example dot invalid?"
                ),
            )
            .unwrap(),
        );
        assert!(marked(8));
        assert_eq!(seen.recv().unwrap(), json!({"op":"sign_in_state"}));
        read.join().unwrap();
        // The code, as the start's answer gave it in another request.
        keep_said(Some("48213907"), None);
        mark(5);
        // The lamp's words, in pieces split mid-group: one line, once.
        let lamp = |request: u64, text: &str| {
            let mut output = ProviderOutput::Transcript {
                request: Some(request),
                text: text.into(),
                finished: false,
            };
            leaving(&mut output);
            // Again, as a send tried twice: the same.
            leaving(&mut output);
            match output {
                ProviderOutput::Transcript { text, .. } => text,
                _ => unreachable!(),
            }
        };
        assert_eq!(lamp(5, "Your code is 4 8 2"), SAID_LINE);
        assert_eq!(lamp(5, "1, 3 9 0 7. Type it"), "");
        assert_eq!(lamp(8, "Shall I sign in as planted dash"), SAID_LINE);
        assert_eq!(lamp(8, " jarvis at example dot invalid?"), "");
        assert_eq!(lamp(9, "It's 10 past 4."), "It's 10 past 4.");
        // An unmarked request that says the code anyway (asked for it again,
        // lamp-75c9, 21 Oct) has it taken out, as the person's words.
        assert_eq!(lamp(10, "Four eight two one, three nine"), "a sign-in code");
        assert_eq!(
            lamp(10, " at planted-jarvis, yes."),
            " at their account, yes."
        );
        // The person's words, in pieces, in all their forms.
        for (piece, kept) in [
            ("It said 4 8 2", "It said a sign-in code"),
            ("1, 3 9 0 7", "a sign-in code"),
            ("four eight two one, three nine", "a sign-in code"),
            ("four eight two, then five", "a sign-in code, then five"),
            ("48213907", "a sign-in code"),
            ("yes, planted-jarvis", "yes, their account"),
            ("at example.invalid", "at their account"),
            ("planted dash jarvis at", "their account at"),
            ("Example Dot Invalid please", "their account please"),
            (
                "Remind me at 2 pm in 10 minutes",
                "Remind me at 2 pm in 10 minutes",
            ),
            ("one two", "one two"),
        ] {
            assert_eq!(leaving_text(None, piece.into()), kept, "{piece}");
        }
        drop(replies);
        forget();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The first builder at 09:46 on #1676: the code and the email are never
    /// kept in what the thread keeps, however the code's digits were spaced
    /// and however the email was said; other numbers are left.
    #[test]
    fn the_code_and_the_email_are_taken_out_of_what_is_kept() {
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        assert_eq!(scrub("Code 1 2 3 4, 5 6 7 8."), "Code 1 2 3 4, 5 6 7 8.");
        keep_said(Some("12345678"), Some("J.Doe_x@Example.com"));
        for (said, kept) in [
            (
                "The code is 1 2 3 4, 5 6 7 8. Type it.",
                "The code is a sign-in code. Type it.",
            ),
            ("12345678", "a sign-in code"),
            ("It's 1234-5678.", "It's a sign-in code."),
            (
                "Shall I sign in as j dot doe underscore x at example dot com?",
                "Shall I sign in as their account?",
            ),
            (
                "Signed in as j.doe_x@example.com.",
                "Signed in as their account.",
            ),
            (
                "Set a timer for 1 2 3 minutes, at 12:34.",
                "Set a timer for 1 2 3 minutes, at 12:34.",
            ),
        ] {
            assert_eq!(scrub(said), kept, "{said}");
        }
        // Through the thread: what its file keeps of the person and the
        // lamp.
        let now = Instant::now();
        let mut thread = crate::thread::Thread::default();
        thread.person("Sign in as j.doe_x@example.com.", true, now);
        thread.lamp(9, "The code is 1 2 3 4, 5 6 7 8.", now);
        thread.finished(9, now);
        let kept = thread.save(now, std::time::SystemTime::now()).unwrap();
        assert!(
            kept.contains("a sign-in code") && kept.contains("their account"),
            "{kept}"
        );
        assert!(
            !kept.contains("1 2 3 4") && !kept.contains("example"),
            "{kept}"
        );
        forget();
    }

    /// Jarvis's planted run on #2137 (P2s 1 and 2), in the thread: the
    /// person's words and the lamp's in 3-word pieces, none holding the
    /// whole code or address, are scrubbed joined; and a cut answer's played
    /// words (`heard_only`) are too.
    #[test]
    fn pieces_too_short_to_scrub_alone_are_scrubbed_joined_in_the_thread() {
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        keep_said(Some("48213907"), Some("planted-jarvis@example.invalid"));
        let now = Instant::now();
        let mut thread = crate::thread::Thread::default();
        for piece in ["Planted dash", " jarvis at example", " dot invalid"] {
            thread.person(piece, false, now);
        }
        thread.person(".", true, now);
        for piece in ["Yes, it's 4", " 8 2 1,", " 3 9 0", " 7."] {
            thread.lamp(26, piece, now);
        }
        thread.finished(26, now);
        thread.lamp(27, "Your code is 4 8 2 1, 3 9", now);
        thread.heard_only(27, "Your code is 4 8 2 1, 3 9 0 7");
        thread.finished(27, now);
        let kept = thread.save(now, std::time::SystemTime::now()).unwrap();
        for planted in ["jarvis", "example", "invalid", "4 8 2", "3 9 0", "48213907"] {
            assert!(!kept.contains(planted), "{planted}: {kept}");
        }
        assert!(kept.contains("a sign-in code"), "{kept}");
        forget();
    }

    /// `LAMP_TASKS_SIGN_IN=on` reaches the worker as its flag, after the
    /// others, and declares the two functions; anything else declares none.
    #[test]
    fn the_switch_reaches_the_worker_and_declares_the_two_functions() {
        use crate::agent_tasks::{SIGN_IN_FLAG, take};
        let flags = crate::agent_tasks::tests::arguments_for_sign_in(Some("on"));
        assert_eq!(
            flags,
            crate::agent_tasks::tests::always_with(&[], &[SIGN_IN_FLAG])
        );
        let (taken, rest) = take(&flags).unwrap();
        let place = taken.unwrap();
        assert!(place.sign_in && rest.is_empty());
        let names: Vec<String> = crate::agent_tasks::tools(&place)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert!(names.contains(&START.to_owned()) && names.contains(&ANSWER.to_owned()));
        // #5198: `LAMP_TASKS_SIGN_IN_APP=on` follows it, only with it; off,
        // the worker's place is as before.
        assert!(!place.sign_in_app);
        use crate::agent_tasks::{SIGN_IN_APP_FLAG, sign_in_app};
        assert!(sign_in_app(&flags, Some("on")));
        let without = crate::agent_tasks::tests::arguments_for_sign_in(None);
        assert!(!sign_in_app(&without, Some("on")));
        for value in [None, Some("ON"), Some("yes")] {
            assert!(!sign_in_app(&flags, value), "{value:?}");
        }
        let mut with_app = flags.clone();
        with_app.push(SIGN_IN_APP_FLAG.to_owned());
        let (taken, rest) = take(&with_app).unwrap();
        let taken = taken.unwrap();
        assert!(taken.sign_in && taken.sign_in_app && rest.is_empty());
        for value in [None, Some("yes"), Some("ON")] {
            let flags = crate::agent_tasks::tests::arguments_for_sign_in(value);
            let place = take(&flags).unwrap().0.unwrap();
            assert!(!place.sign_in, "{value:?}");
            assert!(
                crate::agent_tasks::tools(&place)
                    .iter()
                    .all(|tool| !is_tool(&tool.name)),
                "{value:?}"
            );
        }
    }

    /// The lamp's own offer when an agent can't be reached (#8700), as the
    /// tasks' status tells it to make it.
    const OFFER: &str =
        "Codex isn't available: this lamp isn't signed in to Harness. Shall I sign it in?";

    /// #8700: a start only on the person's own ask to sign in or pair a
    /// computer, or a plain yes to the lamp's question offering it, heard
    /// within CONFIRM_WITHIN and not cut. A plain ask of an agent is none.
    #[test]
    fn a_sign_in_starts_only_on_the_persons_ask_or_yes_to_the_offer() {
        let fresh = Duration::from_secs(5);
        let late = crate::agent_tasks::CONFIRM_WITHIN + Duration::from_secs(1);
        let asked = |words| may_start(Some(words), None, false);
        for words in [
            "Ask Codex to tell me the capital of Japan",
            "Hey lamp, ask Codex what time it is in Tokyo",
            "Ask Codex to sign in to GitHub and check my pull requests",
            "Lamp, connect to Claude and ask it about the moon",
            "Tell Claude to log in to the dashboard",
            "Yes.",
        ] {
            assert!(!asked(words), "{words}");
        }
        for words in [
            "Sign in my computer",
            "Can you sign the lamp in to Harness?",
            "Please sign me in",
            "Log in to my Mac",
            "Pair my laptop",
            "Connect the lamp to my computer",
            "Set up hand-overs to my computer",
        ] {
            assert!(asked(words), "{words}");
        }
        // The code asked again counts only while a sign-in's code is kept.
        assert!(may_start(Some("Say the code again"), None, true));
        assert!(!may_start(Some("Say the code again"), None, false));
        let yes = |last| may_start(Some("Yes."), Some(last), false);
        assert!(yes((OFFER, fresh, false)));
        assert!(yes((
            "Want me to sign the lamp in so it can?",
            fresh,
            false
        )));
        // Cut, too old, not a question, or no sign-in offered: no start.
        assert!(!yes((OFFER, fresh, true)));
        assert!(!yes((OFFER, late, false)));
        assert!(!yes((
            "Codex isn't available: this lamp isn't signed in to Harness.",
            fresh,
            false
        )));
        assert!(!yes((
            "Codex isn't available: this lamp isn't signed in. Want Hermes to answer instead?",
            fresh,
            false
        )));
        // More than a plain yes is not a yes to it.
        assert!(!may_start(
            Some("Yes, and ask Codex about Japan"),
            Some((OFFER, fresh, false)),
            false
        ));
        // Words not known are not refused (#6537's rule).
        assert!(may_start(None, None, false));
    }

    /// The Reviewer-lead's P2-a on #8808: while a sign-in's code is kept,
    /// any START is let through, since it only gives back the same code:
    /// the code asked again without the word "code".
    #[test]
    fn the_code_asked_again_in_any_words_starts_while_one_is_kept() {
        for words in ["Say it again", "What was the number?", "Repeat that"] {
            assert!(may_start(Some(words), None, true), "{words}");
            assert!(!may_start(Some(words), None, false), "{words}");
        }
    }

    /// P2-b on #8808: a sign-in word with no agent named is the person's
    /// own ask, whatever else is said; with an agent named, only with a
    /// computer or Harness.
    #[test]
    fn a_sign_in_asked_in_plain_words_starts_unless_an_agent_is_named() {
        for words in [
            "I want to sign in",
            "Let's sign in",
            "Help me sign in",
            "Can you sign in for me",
            "Get me signed in again",
            "Sign Codex in to my computer",
        ] {
            assert!(may_start(Some(words), None, false), "{words}");
        }
        for words in [
            "Ask Codex to sign in to GitHub",
            "Have the agent log in to the dashboard",
            "Tell Claude Code to sign in to Jira",
        ] {
            assert!(!may_start(Some(words), None, false), "{words}");
        }
    }

    /// P2-c on #8808: the lamp's offer is read by the same words as the
    /// person's ask, "signed" too.
    #[test]
    fn a_yes_to_an_offer_in_any_sign_in_words_starts() {
        let fresh = Duration::from_secs(5);
        for offer in [
            "Harness isn't signed in. Want me to set that up?",
            "Codex isn't there. Shall I link your computer?",
            "Codex isn't there. Shall I get the lamp signed in?",
            "Codex isn't there. Shall I hook up your laptop?",
        ] {
            assert!(
                may_start(Some("Yes."), Some((offer, fresh, false)), false),
                "{offer}"
            );
        }
    }

    /// Twelve's read of #8808 (1): "into" and "onto" sign in as "in" does,
    /// and "signed" on the person's side too.
    #[test]
    fn a_sign_in_said_with_into_or_signed_starts() {
        for words in [
            "Sign into my computer",
            "Log into my Mac",
            "Sign me into Harness",
            "Get my computer signed in",
        ] {
            assert!(may_start(Some(words), None, false), "{words}");
        }
    }

    /// Twelve's read of #8808 (2): a yes to the lamp's offer worded with
    /// its own verb starts the sign-in; one that refuses it never does.
    #[test]
    fn a_yes_with_the_offers_verb_starts_and_a_no_never() {
        let offer = Some((OFFER, Duration::from_secs(5), false));
        for words in [
            "Yeah, sign it in.",
            "Sure, sign it in.",
            "Okay, go ahead and sign it in",
        ] {
            assert!(yes_to_the_offer(words, offer), "{words}");
            assert!(may_start(Some(words), offer, false), "{words}");
        }
        for words in [
            "No, don't sign it in",
            "Not now, sign in later",
            "Wait, don't sign in yet",
        ] {
            assert!(!yes_to_the_offer(words, offer), "{words}");
            assert!(!may_start(Some(words), offer, false), "{words}");
        }
        // Cut or too old: the verb is no yes to it either.
        let late = crate::agent_tasks::CONFIRM_WITHIN + Duration::from_secs(1);
        assert!(!yes_to_the_offer(
            "Yeah, sign it in.",
            Some((OFFER, Duration::from_secs(5), true))
        ));
        assert!(!yes_to_the_offer(
            "Yeah, sign it in.",
            Some((OFFER, late, false))
        ));
    }

    /// Twelve's P2 on #8808 at 7879c537fc: a refusal word counts only
    /// where it governs the sign-in word (at most two words before it, in
    /// its clause) or the whole reply is a no or a not now.
    #[test]
    fn a_refusal_counts_only_where_it_governs_the_sign_in() {
        for words in [
            "It's not signed in, can you sign it in?",
            "Why is my computer not connected? Sign it in.",
            "Don't forget to sign me in to my computer",
            "Sign me in, I can't wait",
        ] {
            assert!(may_start(Some(words), None, false), "{words}");
        }
        let offer = Some((OFFER, Duration::from_secs(5), false));
        for words in ["No, don't sign it in", "Wait, don't sign in yet"] {
            assert!(!may_start(Some(words), None, false), "{words}");
            assert!(!may_start(Some(words), offer, false), "{words}");
        }
        for words in [
            "Not yet.",
            "Yes, but not now.",
            "Sign it in later.",
            "I'd rather you didn't sign it in.",
            "Không, đừng sign it in",
            "Chưa.",
        ] {
            assert!(!may_start(Some(words), offer, false), "{words}");
        }
    }

    /// The rows written blind from #8700's spec (thirteen-kit's
    /// `sign-in-table-8808.rs.txt`, 39 rows, kept as written; then 14 for
    /// Twelve's two P3s on #8808 at deab5769dc, red first: the six new
    /// allow rows, "I don't want you to sign me in" and "Why would you
    /// sign me in? Don't." fail before the fix, 44 of 53 pass): (owner's
    /// language, the lamp's last line, fresh and not cut, a code kept, the
    /// person's words, allowed, why), and 22 Vietnamese rows added
    /// with the Vietnamese words (`vi_*`), no exception left: "đừng đăng
    /// nhập" is refused as any other row. Every failing row is printed at
    /// once.
    #[test]
    fn the_blind_table_of_asks_yeses_and_refusals() {
        /// (owner's language, the lamp's last line, a code kept, words,
        /// allowed, why).
        type Row = (
            &'static str,
            Option<&'static str>,
            bool,
            &'static str,
            bool,
            &'static str,
        );
        const ROWS: [Row; 75] = [
            (
                "en",
                None,
                false,
                "I want to sign in",
                true,
                "plain ask, no object",
            ),
            (
                "en",
                None,
                false,
                "Help me sign in",
                true,
                "plain ask, no object",
            ),
            (
                "en",
                None,
                false,
                "Sign me in",
                true,
                "plain imperative, no object",
            ),
            (
                "en",
                None,
                false,
                "Sign into my computer",
                true,
                "into form",
            ),
            ("en", None, false, "Log into my Mac", true, "log into form"),
            (
                "en",
                None,
                false,
                "Pair the lamp with my laptop",
                true,
                "pair verb with device object",
            ),
            (
                "en",
                None,
                false,
                "Connect my PC to Harness",
                true,
                "connect verb, Harness object",
            ),
            (
                "en",
                None,
                false,
                "Can you hook up my computer?",
                true,
                "hook up phrasal verb",
            ),
            (
                "en",
                None,
                false,
                "Get my computer signed in",
                true,
                "passive form",
            ),
            (
                "en",
                None,
                false,
                "It's not signed in, can you sign it in?",
                true,
                "negation describes state, does not govern the ask",
            ),
            (
                "en",
                None,
                false,
                "Why is my computer not connected? Sign it in.",
                true,
                "negation in a separate question",
            ),
            (
                "en",
                None,
                false,
                "Don't forget to sign me in to my computer",
                true,
                "don't governs forget, not sign in",
            ),
            (
                "en",
                None,
                false,
                "Sign me in, I can't wait",
                true,
                "negation in a trailing clause",
            ),
            (
                "en",
                None,
                true,
                "Say it again",
                true,
                "repeat ask while code is shown",
            ),
            (
                "en",
                None,
                true,
                "What was the number?",
                true,
                "repeat ask while code is shown",
            ),
            (
                "en",
                None,
                true,
                "Repeat that",
                true,
                "repeat ask while code is shown",
            ),
            (
                "en",
                None,
                true,
                "What's the code?",
                true,
                "repeat ask while code is shown",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Yes",
                true,
                "plain yes to a fresh offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Sure",
                true,
                "plain yes to a fresh offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Go ahead",
                true,
                "plain yes to a fresh offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Yeah, sign it in",
                true,
                "yes that repeats the verb",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Hmm, sign it in",
                true,
                "filler then the verb",
            ),
            (
                "en",
                None,
                false,
                "Ask Codex to tell me the capital of Japan",
                false,
                "agent ask with a question, not a sign-in",
            ),
            (
                "en",
                None,
                false,
                "Have Claude Code write a poem",
                false,
                "agent task, not a sign-in",
            ),
            (
                "en",
                None,
                false,
                "Ask Codex to sign in to GitHub",
                false,
                "agent signing in to another service",
            ),
            (
                "en",
                None,
                false,
                "What's the weather?",
                false,
                "unrelated request",
            ),
            (
                "en",
                Some("Codex isn't available on any of your computers. Want Hermes instead?"),
                false,
                "Yes",
                false,
                "yes, but the last line offered no sign-in",
            ),
            (
                "en",
                None,
                false,
                "No, don't sign it in",
                false,
                "explicit refusal",
            ),
            (
                "en",
                None,
                false,
                "Wait, don't sign in yet",
                false,
                "deferral governs the sign-in",
            ),
            (
                "en",
                None,
                false,
                "Don't sign me in",
                false,
                "negated imperative",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Not yet",
                false,
                "deferral after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Yes, but not now",
                false,
                "yes with a deferral after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Sign it in later",
                false,
                "verb with later, a deferral",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "I'd rather you didn't sign it in",
                false,
                "soft refusal after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "No thanks",
                false,
                "refusal after the offer",
            ),
            (
                "vi",
                None,
                false,
                "đăng nhập máy tính giúp tôi",
                true,
                "Vietnamese ask: sign in my computer",
            ),
            (
                "vi",
                None,
                true,
                "nói lại mã đi",
                true,
                "Vietnamese repeat-code ask while code is shown",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "ừ, làm đi",
                true,
                "Vietnamese yes to the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "đừng đăng nhập",
                false,
                "Vietnamese refusal after the offer",
            ),
            (
                "vi",
                None,
                false,
                "kết nối máy tính của tôi đi",
                true,
                "Vietnamese connect with a computer named",
            ),
            (
                "vi",
                None,
                false,
                "dang nhap may tinh giup toi",
                true,
                "Vietnamese ask with no diacritics",
            ),
            (
                "vi",
                None,
                false,
                "\u{111}a\u{306}ng nha\u{323}\u{302}p ma\u{301}y ti\u{301}nh",
                true,
                "Vietnamese ask in decomposed (NFD) letters",
            ),
            (
                "vi",
                None,
                false,
                "log in máy tính giúp tôi",
                true,
                "English sign-in words in a Vietnamese sentence",
            ),
            (
                "vi",
                None,
                false,
                "cài đặt máy tính giúp tôi",
                true,
                "set up with a computer named",
            ),
            (
                "vi",
                None,
                false,
                "Máy tính chưa đăng nhập, đăng nhập giúp tôi",
                true,
                "negation describes state, does not govern the ask",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "vâng",
                true,
                "Vietnamese plain yes to the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "được",
                true,
                "Vietnamese plain yes to the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "dạ, đồng ý",
                true,
                "Vietnamese polite yes to the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "đăng nhập đi",
                true,
                "Vietnamese yes that repeats the verb",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "u, lam di",
                true,
                "Vietnamese yes with no diacritics",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "không",
                false,
                "Vietnamese no after the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "khong",
                false,
                "Vietnamese no with no diacritics",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "chưa, để sau",
                false,
                "Vietnamese deferral after the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "thôi",
                false,
                "Vietnamese never mind after the offer",
            ),
            (
                "vi",
                Some("Máy tính chưa đăng nhập. Tôi đăng nhập giúp nhé?"),
                false,
                "không cần đăng nhập đâu",
                false,
                "refusal two words before the verb",
            ),
            (
                "vi",
                None,
                false,
                "hỏi Codex thủ đô Nhật Bản",
                false,
                "Vietnamese agent ask, not a sign-in",
            ),
            (
                "vi",
                None,
                false,
                "nhờ Codex đăng nhập GitHub",
                false,
                "agent signing in to another service",
            ),
            (
                "vi",
                None,
                false,
                "kết nối wifi",
                false,
                "connect with no computer named",
            ),
            (
                "vi",
                None,
                false,
                "cài đặt báo thức lúc bảy giờ",
                false,
                "set up an alarm, not a computer",
            ),
            (
                "vi",
                None,
                false,
                "đừng kết nối máy tính",
                false,
                "negated imperative",
            ),
            (
                "vi",
                Some("Codex chưa sẵn sàng trên máy tính nào. Bạn muốn dùng Hermes không?"),
                false,
                "ừ",
                false,
                "yes, but the last line offered no sign-in",
            ),
            (
                "en",
                None,
                false,
                "Can't you sign me in?",
                true,
                "a question asked with a negative is an ask (Twelve's P3 on #8808, 1)",
            ),
            (
                "en",
                None,
                false,
                "Why don't you sign me in?",
                true,
                "a question asked with a negative is an ask",
            ),
            (
                "en",
                None,
                false,
                "Couldn't you sign my computer in?",
                true,
                "a question asked with a negative is an ask",
            ),
            (
                "en",
                None,
                false,
                "Won't you sign me in?",
                true,
                "a question asked with a negative is an ask",
            ),
            (
                "en",
                None,
                false,
                "I don't want you to sign me in",
                false,
                "don't want governs the sign-in",
            ),
            (
                "en",
                None,
                false,
                "You shouldn't sign me in",
                false,
                "shouldn't is no question, it refuses",
            ),
            (
                "en",
                None,
                false,
                "Why would you sign me in? Don't.",
                false,
                "the second clause refuses",
            ),
            (
                "en",
                None,
                false,
                "Sign me in now, I'll check it later",
                true,
                "later in its own clause, not the sign-in's (Twelve's P3 on #8808, 2)",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Sign it in, I'll use Codex later",
                true,
                "later governs using Codex, not the sign-in",
            ),
            (
                "en",
                None,
                false,
                "Sign it in later.",
                false,
                "later in the sign-in's clause, a deferral",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Later.",
                false,
                "a bare later after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Maybe later",
                false,
                "a bare later after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Do it later",
                false,
                "do it later after the offer",
            ),
            (
                "en",
                Some("Your computer isn't signed in. Shall I sign it in?"),
                false,
                "Not now, later",
                false,
                "not now and later after the offer",
            ),
        ];
        let fresh = Duration::from_secs(5);
        let mut failed = Vec::new();
        let mut passed = 0;
        for (language, last, kept, words, expected, why) in ROWS {
            let language = (language == "vi").then_some(crate::language::Language::Vietnamese);
            let got = allowed(
                language,
                Some(words),
                last.map(|line| (line, fresh, false)),
                kept,
            );
            if got == expected {
                passed += 1;
            } else {
                failed.push(format!("{words:?} (last {last:?}, code kept {kept}): expected {expected}, got {got}: {why}"));
            }
        }
        eprintln!("{passed} of {} rows pass", ROWS.len());
        assert!(
            failed.is_empty(),
            "{} rows fail:\n{}",
            failed.len(),
            failed.join("\n")
        );
        assert_eq!(passed, ROWS.len());
    }

    /// A Vietnamese owner (the owner's language, `language.rs`): the
    /// words are read in Vietnamese ([`vi_may_start`]), so an agent's ask
    /// is refused before the tasks part is asked anything, and their own
    /// ask, the code asked again and a yes to the offer each start a
    /// sign-in.
    #[test]
    fn a_vietnamese_owners_ask_code_again_and_yes_are_never_refused() {
        use crate::agent_tasks::tests::HEARD_HERE;
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-vi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let capable = json!({"ok":true,"sign_in":"none","code_claims":1});
        let code = |id: u64| json!({"ok":true,"sign_in":"code","id":id,"code":"12345678","expires_in":110,"code_told":true});
        let replies = CodeReplies::new(
            &directory,
            vec![
                capable.clone(),
                code(7),
                capable.clone(),
                code(7),
                capable,
                code(8),
            ],
        );
        let call = ToolCall {
            id: "c".into(),
            name: START.into(),
            args: json!({}),
        };
        let deadline = crate::agent_tasks::DEADLINE;
        let start = |request, words: &'static str| {
            HEARD_HERE.with(|here| here.set(Some(words)));
            let told = run(&directory, &call, request, true, deadline, false);
            HEARD_HERE.with(|here| here.set(None));
            told
        };
        LANGUAGE_HERE.set(Some(crate::language::Language::Vietnamese));
        let (refused, handled) = start(2, "Hỏi Codex thủ đô Nhật Bản");
        assert!(handled);
        assert_eq!(refused, json!({"error": NOT_ASKED}));
        assert!(replies.seen.try_recv().is_err(), "nothing asked");
        let (asked, _) = start(3, "Đăng nhập máy tính giúp tôi");
        assert!(asked.get("error").is_none(), "{asked}");
        // Its code is kept: asked again.
        let (again, _) = start(4, "Nói lại mã đi");
        assert!(again.get("error").is_none(), "{again}");
        forget();
        {
            let mut thread = crate::thread::THREAD.lock().unwrap();
            let now = Instant::now();
            thread.person("Nhờ Codex cho biết thủ đô của Nhật", true, now);
            thread.lamp(
                5,
                "Codex chưa sẵn sàng. Mình đăng nhập máy tính giúp bạn nhé?",
                now,
            );
        }
        let (yes, _) = start(6, "Ừ, làm đi");
        assert!(yes.get("error").is_none(), "{yes}");
        LANGUAGE_HERE.set(None);
        // In English the same words are not a sign-in ask.
        assert!(!may_start(Some("Đăng nhập máy tính giúp tôi"), None, false));
        let ops = replies.seen.try_iter().count();
        assert_eq!(ops, 6);
        drop(replies);
        forget();
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// #8700 in `run`: a plain ask of an unpaired agent is refused before
    /// the tasks part is asked anything; "sign in my computer", and a yes
    /// to the lamp's offer in the thread, each start one.
    #[test]
    fn a_start_the_person_did_not_ask_for_is_refused_before_any_sign_in() {
        use crate::agent_tasks::tests::HEARD_HERE;
        let _thread = crate::provider_worker::tests::one_thread();
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        forget();
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        let directory =
            std::env::temp_dir().join(format!("voice-sign-in-asked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let capable = json!({"ok":true,"sign_in":"none","code_claims":1});
        let code = |id: u64| json!({"ok":true,"sign_in":"code","id":id,"code":"12345678","expires_in":110,"code_told":true});
        let replies =
            CodeReplies::new(&directory, vec![capable.clone(), code(7), capable, code(8)]);
        let call = ToolCall {
            id: "c".into(),
            name: START.into(),
            args: json!({}),
        };
        let deadline = crate::agent_tasks::DEADLINE;
        let start = |request, words: &'static str| {
            HEARD_HERE.with(|here| here.set(Some(words)));
            let told = run(&directory, &call, request, true, deadline, false);
            HEARD_HERE.with(|here| here.set(None));
            told
        };
        let (refused, handled) = start(3, "Ask Codex to tell me the capital of Japan");
        assert!(handled);
        assert_eq!(refused, json!({"error": NOT_ASKED}));
        assert!(replies.seen.try_recv().is_err(), "nothing asked");
        let (asked, _) = start(4, "Sign in my computer");
        assert!(asked.get("error").is_none(), "{asked}");
        forget();
        {
            let mut thread = crate::thread::THREAD.lock().unwrap();
            let now = Instant::now();
            thread.person("Ask Codex to tell me the capital of Japan", true, now);
            thread.lamp(5, OFFER, now);
        }
        let (yes, _) = start(6, "Yes.");
        assert!(yes.get("error").is_none(), "{yes}");
        let ops: Vec<Value> = replies
            .seen
            .try_iter()
            .map(|seen| seen["op"].clone())
            .collect();
        assert_eq!(
            ops,
            [
                "sign_in_state",
                "sign_in_start",
                "sign_in_state",
                "sign_in_start"
            ]
        );
        drop(replies);
        forget();
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        let _ = std::fs::remove_dir_all(&directory);
    }
}
