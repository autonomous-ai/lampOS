//! Only a reply admitted by the conversation may authorize a pending action.
//! Keep two turn stamps, never the transcript. Tool stores retain their exact
//! payloads until their read-back and speaker checks have succeeded.
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const WRITE: Duration = Duration::from_secs(120);
pub(crate) const MEMORY: Duration = Duration::from_secs(60);
pub(crate) const ONE_FACE: Duration = Duration::from_secs(30);
pub(crate) const FACE: Duration = Duration::from_secs(45);

#[derive(PartialEq, Eq)]
struct Conversation {
    session: u64,
    person: Option<String>,
}

/// Tool-specific vocabulary is scoped to the operation it can authorize.
/// A service-specific imperative must never authorize a different action.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Service,
    Task,
    Skill,
    Activate,
    Remove,
    Forget,
    Keep,
    Face,
}

struct Agreement {
    plain: bool,
    activate: bool,
    send: bool,
    face: bool,
    keep: bool,
    forget: bool,
    remove: bool,
}

impl Agreement {
    fn from_line(line: &str) -> Self {
        let question = line.contains(['?', '？']);
        Self {
            plain: task_yes(line),
            activate: plain_yes_with(line, &[], &[&["yes", "turn", "it", "on"]]),
            send: plain_yes(line),
            face: !question && face::agrees(line) && !face::takes_rename_back(line),
            keep: !question && (face::plain_agreement(line) || face::plain_agreement_to_keep(line)),
            forget: !question && (task_yes(line) || face::plain_agreement(line)),
            // The named skill is checked against the held package at approval.
            remove: plain_answer(line, YES_SAID, &[], &[])
                || crate::skill_write_yes::agrees_to_removal(line),
        }
    }
    fn permits(&self, kind: Kind) -> bool {
        match kind {
            Kind::Service => self.send,
            Kind::Task | Kind::Skill => self.plain,
            Kind::Activate => self.activate,
            Kind::Remove => self.remove,
            Kind::Face => self.face,
            Kind::Keep => self.keep,
            Kind::Forget => self.forget,
        }
    }
}

struct Turn {
    request: u64,
    who: Option<Conversation>,
    // Only a pending keep may name a person while the line's scope is the room.
    keep_for: Option<String>,
    at: Instant,
    agrees: Agreement,
    spent: bool,
}

#[derive(Default)]
struct Dialogue {
    previous: Option<Turn>,
    current: Option<Turn>,
    creation: Option<Pending<[u8; 32]>>,
}

#[cfg(not(test))]
static VOICE: Mutex<Dialogue> = Mutex::new(Dialogue::new());

// Each unit test models its own worker.
#[cfg(test)]
thread_local! {
    static VOICE: std::cell::RefCell<std::sync::Arc<Mutex<Dialogue>>> =
        std::cell::RefCell::new(std::sync::Arc::new(Mutex::new(Dialogue::new())));
}

fn with_voice<T>(apply: impl FnOnce(&mut Dialogue) -> T) -> Option<T> {
    #[cfg(test)]
    {
        VOICE.with(|voice| Some(apply(&mut *voice.borrow().lock().ok()?)))
    }
    #[cfg(not(test))]
    {
        Some(apply(&mut *VOICE.lock().ok()?))
    }
}

/// Keep a test worker isolated while its blocking task shares the same
/// single-use grants, just as the production process does.
#[cfg(test)]
pub(crate) fn in_worker<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let voice = VOICE.with(|voice| voice.borrow().clone());
    move || {
        let prior = VOICE.replace(voice);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        VOICE.set(prior);
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

/// A replacement voice worker starts a new request number space.
pub(crate) fn begin_worker() {
    with_voice(|voice| *voice = Dialogue::new());
}

#[cfg(test)]
pub(crate) fn prompt(request: u64) {
    begin_worker();
    addressed(request, 1, None, "", Instant::now());
}

#[cfg(test)]
pub(crate) fn exchange(asked: u64, request: u64, line: &str) {
    begin_worker();
    let now = Instant::now();
    addressed(asked, 1, None, "", now);
    addressed(request, 1, None, line, now);
}

static CHAT: Mutex<Dialogue> = Mutex::new(Dialogue::new());

impl Dialogue {
    const fn new() -> Self {
        Self {
            previous: None,
            current: None,
            creation: None,
        }
    }

    fn admit(&mut self, turn: Turn) {
        if self
            .current
            .as_ref()
            .is_some_and(|last| turn.request <= last.request)
        {
            return;
        }
        self.previous = self.current.replace(turn);
        if self.creation.as_ref().is_some_and(|p| !matches!(p.origin, Origin::Prepared(id, _) if self.previous.as_ref().is_some_and(|last| last.request == id))) {
            self.creation = None;
        }
    }

    // A heard question about a skill is not permission to install one.
    // The model can propose a make. Only the next turn can release exactly
    // that proposal, after the question was actually spoken in full.
    fn creation(
        &mut self,
        request: u64,
        digest: [u8; 32],
        spoken_in: Option<u64>,
        now: Instant,
    ) -> Option<u64> {
        let current = self.current.as_ref()?;
        if current.request != request || current.spent || current.who.is_none() {
            return None;
        }
        if let Some(pending) = self.creation.take()
            && let Origin::Prepared(asked, _) = pending.origin
            && spoken_in == Some(asked)
            && pending.action == digest
            && self.grant(pending, request, now).is_some()
        {
            return Some(asked);
        }
        self.creation = Some(Pending::new(Kind::Skill, request, now, WRITE, digest));
        None
    }

    fn grant<T>(&mut self, pending: Pending<T>, request: u64, now: Instant) -> Option<T> {
        let reply = self.current.as_mut()?;
        if reply.request != request || reply.spent || !reply.agrees.permits(pending.kind) {
            return None;
        }
        let (asked, at) = match pending.origin {
            Origin::Prepared(asked, at) => (asked, at),
            Origin::ReadBack => {
                let last = self.previous.as_ref()?;
                (last.request, last.at)
            }
        };
        let same = if crate::messages::is_text(request) {
            crate::messages::same_chat(asked, request) && asked.checked_add(1) == Some(request)
        } else {
            self.previous.as_ref().is_some_and(|last| {
                let (Some(from), Some(to)) = (&last.who, &reply.who) else {
                    return false;
                };
                let person = match pending.kind {
                    Kind::Keep => last.keep_for.as_ref().or(from.person.as_ref()),
                    _ => from.person.as_ref(),
                };
                last.request == asked && from.session == to.session && person == to.person.as_ref()
            })
        };
        if !same || now.checked_duration_since(at)? > pending.within {
            return None;
        }
        reply.spent = true;
        Some(pending.action)
    }
}

enum Origin {
    Prepared(u64, Instant),
    // A full spoken read-back verified against the action before the
    // model supplied the call. Never use the call's time as the question.
    ReadBack,
}

pub(crate) struct Pending<T> {
    kind: Kind,
    origin: Origin,
    within: Duration,
    action: T,
}

impl<T> Pending<T> {
    pub(crate) fn new(kind: Kind, request: u64, at: Instant, within: Duration, action: T) -> Self {
        Self {
            kind,
            origin: Origin::Prepared(request, at),
            within,
            action,
        }
    }

    pub(crate) fn read_back(kind: Kind, within: Duration, action: T) -> Self {
        Self {
            kind,
            origin: Origin::ReadBack,
            within,
            action,
        }
    }

    pub(crate) fn take(self, request: u64, now: Instant) -> Option<T> {
        if crate::messages::is_text(request) {
            CHAT.lock().ok()?.grant(self, request, now)
        } else {
            with_voice(|voice| voice.grant(self, request, now))?
        }
    }
}

/// Keep only a fingerprint of the proposed arguments. The model's call ID
/// and its description of what the person said are never evidence of consent.
pub(crate) fn skill_creation(
    request: u64,
    args: &serde_json::Value,
    question: &str,
    now: Instant,
) -> Option<u64> {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(serde_json::to_vec(args).ok()?).into();
    let spoken_in = crate::thread::THREAD
        .lock()
        .ok()
        .and_then(|thread| creation_question(&thread, request, question, now));
    with_voice(|voice| voice.creation(request, digest, spoken_in, now))?
}

fn creation_question(
    thread: &crate::thread::Thread,
    request: u64,
    question: &str,
    now: Instant,
) -> Option<u64> {
    let (line, ago, cut) = thread.answered_last_but_cut(request, now)?;
    if cut || ago > WRITE || !line.split_whitespace().eq(question.split_whitespace()) {
        return None;
    }
    thread.answered_request_but(request)
}

/// An app or scheduled skill may initiate its own read-back. Give the
/// verified wait an origin, never an affirmative reply from the note.
pub(crate) fn skill_prompt(
    request: u64,
    session: u64,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) {
    if crate::skill_write_yes::noted_in(request) {
        addressed(request, session, scope, "", now);
    }
}

pub(crate) fn addressed(
    request: u64,
    session: u64,
    scope: Option<&crate::memory_scope::ScopeLease>,
    line: &str,
    now: Instant,
) {
    let who = scope
        .is_none_or(|s| s.is_current() && s.key().session == session)
        .then(|| Conversation {
            session,
            person: scope
                .and_then(|s| s.scope())
                .and_then(|s| s.person())
                .map(str::to_owned),
        });
    let turn = Turn {
        request,
        who,
        keep_for: scope.and_then(|s| s.saves_carried()).map(str::to_owned),
        at: now,
        agrees: Agreement::from_line(line),
        spent: false,
    };
    with_voice(|voice| voice.admit(turn));
}

// Text requests run serially. Each chat has its own block of request numbers.
pub(crate) fn typed(request: u64, line: &str) {
    if let Ok(mut chat) = CHAT.lock() {
        if chat
            .current
            .as_ref()
            .is_some_and(|last| last.request == request)
        {
            return;
        }
        chat.current = Some(Turn {
            request,
            who: None,
            keep_for: None,
            at: Instant::now(),
            agrees: Agreement::from_line(line),
            spent: false,
        });
    }
}

/// Lower-case words of letters and digits; an apostrophe stays inside one.
pub(crate) fn plain_words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .map(|word| {
            word.trim_matches(|c: char| c == '\'' || c == '’')
                .to_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

pub(crate) fn task_yes(line: &str) -> bool {
    plain_yes_with(line, &[], &[])
}

pub(crate) fn plain_yes_with(line: &str, more_yes: &[&str], more_phrases: &[&[&str]]) -> bool {
    if line.contains(['?', '？']) {
        return false;
    }
    let words = plain_words(line);
    if words.len() > 6 {
        return false;
    }
    const YES: &[&[&str]] = &[
        &["yes"],
        &["yeah"],
        &["yep"],
        &["yup"],
        &["sure"],
        &["ok"],
        &["okay"],
        &["go", "ahead"],
        &["do", "it"],
        &["please", "do"],
    ];
    let extra: Vec<_> = more_yes
        .iter()
        .map(std::slice::from_ref)
        .chain(more_phrases.iter().copied())
        .collect();
    matches_words(
        &words,
        &[YES, &extra].concat(),
        &[&["please"], &["lamp"], &["hey"]],
        &[],
    )
}

pub fn plain_yes(words: &str) -> bool {
    plain_yes_with(
        words,
        &["gửi", "có", "ừ"],
        &[&["send", "it"], &["gửi", "đi"]],
    )
}

/// The answers that confirm a remove, each as its words: the only ones the
/// code takes ([`plain_answer`]). English and Vietnamese.
pub const YES_SAID: &[&[&str]] = &[
    &["yes"],
    &["yeah"],
    &["yep"],
    &["yup"],
    &["sure"],
    &["ok"],
    &["okay"],
    &["go", "ahead"],
    &["do", "it"],
    &["remove", "it"],
    &["delete", "it"],
    &["vâng"],
    &["ừ"],
    &["xoá", "đi"],
    &["xóa", "đi"],
    &["xoá", "nó", "đi"],
    &["xóa", "nó", "đi"],
];

/// Words that may stand beside a plain answer and add nothing: please,
/// the call's "hey" and Vietnamese "ơi", and the words around a skill's
/// name ("the moon fact skill", "my one").
const SAID_BESIDE: &[&str] = &["please", "hey", "ơi", "the", "my", "skill"];

/// Words that make a line a question, whatever else it holds.
const ASKING: &[&str] = &[
    "what", "which", "who", "whom", "whose", "why", "how", "where", "when", "gì", "nào", "sao",
    "không",
];

/// The words of `line`, lower case, cut at anything not a letter or digit
/// ("what's" is "what", "s"), the lamp's own name left out.
fn skill_words(line: &str) -> Vec<String> {
    let line = crate::call_name::without_call(line);
    let name = crate::call_name::name().to_lowercase();
    line.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .filter(|word| *word != name)
        .collect()
}

/// Whether `line`, as the code reads it, is only a plain answer: no "?",
/// no word that asks ([`ASKING`]), and every word, past the lamp's name
/// and the words said beside ([`SAID_BESIDE`]), one of `answers` (one at
/// least), `also` (words that may come with one, never alone), or a
/// skill's own name of `names`, as its folder's name is written
/// ("moon-fact": "moon fact"). "Hey Lamp, yes, remove it" and "Yes
/// please" are; "Sure, and make me a skill that …", "Is it the moon
/// one?" and "Hey Lamp, what?" are not.
pub fn plain_answer(line: &str, answers: &[&[&str]], also: &[&[&str]], names: &[String]) -> bool {
    if line.contains(['?', '？']) {
        return false;
    }
    let words: Vec<String> = skill_words(line)
        .into_iter()
        .filter(|word| !SAID_BESIDE.contains(&word.as_str()))
        .collect();
    if words.iter().any(|word| ASKING.contains(&word.as_str())) {
        return false;
    }
    matches_words(&words, answers, also, names)
}

fn matches_words(
    words: &[String],
    answers: &[&[&str]],
    also: &[&[&str]],
    names: &[String],
) -> bool {
    let names: Vec<Vec<String>> = names
        .iter()
        .map(|name| {
            name.split(['-', '_', ' '])
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        })
        .filter(|name| !name.is_empty())
        .collect();
    let starts = |at: usize, phrase: &[&str]| {
        !phrase.is_empty()
            && words.len() >= at + phrase.len()
            && phrase
                .iter()
                .zip(&words[at..])
                .all(|(said, word)| *said == word.as_str())
    };
    let mut answered = false;
    let mut at = 0;
    while at < words.len() {
        // The longest phrase that begins here.
        let answer = answers
            .iter()
            .filter(|phrase| starts(at, phrase))
            .map(|phrase| phrase.len())
            .max();
        let with = also
            .iter()
            .filter(|phrase| starts(at, phrase))
            .map(|phrase| phrase.len())
            .max();
        let name = names
            .iter()
            .filter(|name| {
                words.len() >= at + name.len()
                    && name.iter().zip(&words[at..]).all(|(one, word)| one == word)
            })
            .map(Vec::len)
            .max();
        let longest = [answer, with, name].into_iter().flatten().max();
        let Some(longest) = longest else {
            return false;
        };
        answered |= answer == Some(longest);
        at += longest;
    }
    answered
}

pub(crate) mod face {
    use crate::known_faces::{folded_words, lower_words};
    /// What agrees to what the lamp said back, a word or words in a row:
    /// "Yes.", "That's right.", "Of course.", "Go ahead.", "Uh-huh.", and the
    /// Vietnamese "Vâng.", "Dạ.", "Đúng rồi." (the reviewer on #1057).
    const AGREE: &[&[&str]] = &[
        &["yes"],
        &["yeah"],
        &["yep"],
        &["yup"],
        &["correct"],
        &["right"],
        &["exactly"],
        &["sure"],
        &["ok"],
        &["okay"],
        &["absolutely"],
        &["definitely"],
        &["certainly"],
        &["of", "course"],
        &["please", "do"],
        &["go", "ahead"],
        &["uh", "huh"],
        &["mm", "hmm"],
        &["that's", "it"],
        &["vâng"],
        &["dạ"],
        &["ừ"],
        &["có"],
        &["được"],
        &["đúng", "rồi"],
    ];
    /// Words that take a turn's agreement back, anywhere in it: "No, it's…",
    /// "Yeah, no, it's Kim.", "Of course not.", "Dạ không." (Ten and the
    /// reviewer on #1208: a correction mostly comes right after the yes word).
    pub(crate) const DISAGREE: &[&str] = &[
        "no", "nope", "not", "wrong", "don't", "dont", "isn't", "isnt", "nah", "không", "chưa",
        "sai",
    ];
    /// Yeses that hold a word that would take one back: "Sure, no problem!",
    /// "Yes, I don't mind.", "Sure, why not?". Its words take nothing back.
    const AGREE_WITH_A_NO: &[&[&str]] = &[
        &["no", "problem"],
        &["no", "worries"],
        &["why", "not"],
        &["don't", "mind"],
        &["dont", "mind"],
        &["do", "not", "mind"],
    ];

    /// Words that take a rename's yes back besides [`DISAGREE`]: "Yes, but
    /// it's Kess.", "Okay, actually it's Kess.", "Sure, it's Kess though." (the
    /// reviewer on #1208), and a maybe: "Có lẽ." ("maybe", whose "có" is a
    /// yes word), "Yes, maybe.", "Perhaps."; a hesitant yes, asked once more
    /// as #5572 asks an unclear one: "Okay, wait.", "Yes, hold on.", "Okay,
    /// let me think."; and the Vietnamese "nhưng" (but) and "khoan" (wait):
    /// "Ừ, nhưng thôi.", "Khoan đã." (Thirteen on #5586). Whole words or
    /// phrases of them in a row ([`lower_words`], accents kept, so "nhưng" is
    /// not "nhung"), never part of a word: "holding" or "think" alone take
    /// nothing back.
    const TAKE_BACK: &[&[&str]] = &[
        &["but"],
        &["actually"],
        &["though"],
        &["maybe"],
        &["perhaps"],
        &["lẽ"],
        &["wait"],
        &["hold", "on"],
        &["hang", "on"],
        &["let", "me", "think"],
        &["nhưng"],
        &["khoan"],
    ];

    pub(crate) fn takes_rename_back(turn: &str) -> bool {
        let words = lower_words(turn);
        (0..words.len()).any(|at| TAKE_BACK.iter().any(|phrase| phrase_at(&words, at, phrase)))
    }

    /// Whether the turn agrees to what the lamp said back: something that
    /// agrees ([`AGREE`]), and nothing anywhere in it that takes it back
    /// ([`DISAGREE`]) but in a yes that holds one ([`AGREE_WITH_A_NO`]).
    /// Refusing a yes costs a turn; keeping a wrong name does not fail safe.
    pub(crate) fn agrees(said: &str) -> bool {
        let words = lower_words(said);
        let pleasantry = pleasantries(&words);
        let agreeing = (0..words.len())
            .any(|at| pleasantry[at] || AGREE.iter().any(|phrase| phrase_at(&words, at, phrase)));
        agreeing && !takes_back(&words, &pleasantry)
    }

    /// Whether `phrase` is said in `words` from `at`.
    fn phrase_at(words: &[String], at: usize, phrase: &[&str]) -> bool {
        phrase
            .iter()
            .enumerate()
            .all(|(next, word)| words.get(at + next).is_some_and(|said| said == word))
    }

    /// Which of `words` are in a yes that holds a no word ([`AGREE_WITH_A_NO`]:
    /// "No problem", "why not").
    pub(crate) fn pleasantries(words: &[String]) -> Vec<bool> {
        let mut pleasantry = vec![false; words.len()];
        for at in 0..words.len() {
            if let Some(phrase) = AGREE_WITH_A_NO
                .iter()
                .find(|phrase| phrase_at(words, at, phrase))
            {
                pleasantry[at..at + phrase.len()].fill(true);
            }
        }
        pleasantry
    }

    /// Whether a [`DISAGREE`] word stands in `words` outside a pleasantry
    /// (`pleasantry`, [`pleasantries`]): the half of [`agrees`] that takes a
    /// yes back, and of [`refuses`].
    pub(crate) fn takes_back(words: &[String], pleasantry: &[bool]) -> bool {
        words
            .iter()
            .zip(pleasantry)
            .any(|(word, kept)| !kept && DISAGREE.contains(&word.as_str()))
    }
    /// Words that may stand beside a yes to the lamp's read-back without
    /// changing it: "Yes, please.", "Sure, that's fine.", "Yeah, call me
    /// Kesh.", "Vâng ạ.".
    const BESIDE_A_YES: &[&str] = &[
        "please", "call", "me", "that's", "that", "is", "it", "it's", "fine", "good", "great",
        "perfect", "i", "i'd", "my", "name", "thanks", "thank", "you", "lamp", "do", "go", "for",
        "like", "would", "be", "ạ", "gọi", "tôi", "là", "tên",
    ];

    /// Whether `turn` is a plain yes to the lamp's saying `name` back: an
    /// agreeing turn ([`agrees`]) holding nothing but yeses, the name itself and
    /// words that stand beside a yes ([`BESIDE_A_YES`]). Anything else, a
    /// correction with no "no" in it among them ("Yes, but it's Kess.", "Sure,
    /// why not Kess?", "Yes, K, E, S, S.") or "Có lẽ." ("maybe"), is asked
    /// about again (the reviewer on #1208): that costs a turn, and a misheard
    /// name put in place costs the right one. So is a yes said as a question:
    /// "Yes?", "Right?", and "Dạ?", which in Vietnamese is "sorry, what?".
    pub(crate) fn plain_yes(name: &str, turn: &str) -> bool {
        plain_yes_beside(name, turn, &[])
    }

    /// The save's own ask, said with the yes to the read-back at setup: "Yes.
    /// That's right. Please remember my face." (lamp-52e6 on stable 10226, 5
    /// Nov, R1 and the walk's face step: the yes went past [`BESIDE_A_YES`],
    /// so the face was never kept and the walk ended with the name only).
    /// Only for the first save at setup ([`said_back_and_agreed`]); a rename's
    /// yes and a held forget's keep [`plain_yes`].
    pub(crate) const BESIDE_THE_SAVE: &[&str] = &[
        "remember", "face", "save", "keep", "and", "now", "go", "ahead", "can", "you",
    ];

    /// Which of `words` are a yes's own ([`AGREE`], [`AGREE_WITH_A_NO`]).
    fn agreeing_words(words: &[String]) -> Vec<bool> {
        let mut covered = vec![false; words.len()];
        for at in 0..words.len() {
            for phrase in AGREE.iter().chain(AGREE_WITH_A_NO) {
                if phrase_at(words, at, phrase) {
                    covered[at..at + phrase.len()].fill(true);
                }
            }
        }
        covered
    }

    /// [`plain_yes`], with `beside` also standing beside the yes.
    pub(crate) fn plain_yes_beside(name: &str, turn: &str, beside: &[&str]) -> bool {
        if turn.trim_end().ends_with('?') {
            return false;
        }
        let words = lower_words(turn);
        let name = folded_words(name);
        let covered = agreeing_words(&words);
        agrees(turn)
            && words.iter().zip(&covered).all(|(word, covered)| {
                *covered
                    || BESIDE_A_YES.contains(&word.as_str())
                    || beside.contains(&word.as_str())
                    || name.contains(&folded_words(word).concat())
            })
    }

    /// Whether `turn` is a plain yes and nothing else ([`plain_yes`] with no
    /// name): "Yes.", "OK.", "Vâng ạ.", never "OK, what's my name?" or "Yes?".
    /// What runs a forget held for a person's yes on the second route.
    pub(crate) fn plain_agreement(turn: &str) -> bool {
        plain_yes("", turn)
    }

    /// What a yes to a held keep may say it keeps, right after "keep"
    /// ([`plain_agreement_to_keep`]): "keep that", "keep it".
    const KEEP_WHAT: &[&str] = &["that", "it", "this", "those", "them"];

    /// [`plain_agreement`], or a plain yes that also says to keep it: "Yes,
    /// please keep that.", "Yes, keep it." (lamp-06c1, 5 Nov, S4: the held
    /// keep was dropped as not a plain yes). Also, with no yes word, the keep
    /// said back alone, "Please keep that.", "Keep it.", and, beside a yes,
    /// "keep off", which is how speech to text heard "keep that" on lamp-06c1
    /// (5 Nov, S14 run 14:21, request 424: "Yes. Please keep off.", and the
    /// brother fact was never kept). "Off" only right after "keep", and never
    /// without a yes word: "Keep off." alone, or "Yes, keep it off.", is not
    /// one ([`unclear_answer_to_keep`]). Any no ([`DISAGREE`]) refuses. Only
    /// for a keep held for the person's yes; a held forget, and every other
    /// ask, takes [`plain_agreement`].
    pub(crate) fn plain_agreement_to_keep(turn: &str) -> bool {
        if turn.trim_end().ends_with('?') {
            return false;
        }
        let words = lower_words(turn);
        let after_keep = |at: usize, these: &[&str]| {
            at > 0 && words[at - 1] == "keep" && these.contains(&words[at].as_str())
        };
        let agreeing = agrees(turn);
        let keeps_it = (1..words.len()).any(|at| after_keep(at, KEEP_WHAT))
            && !words.iter().any(|word| DISAGREE.contains(&word.as_str()));
        if !agreeing {
            // The keep said back with no yes word: only "please", "lamp", "for",
            // "me" and a thanks may stand around it, never a word that makes it a
            // question whose "?" was lost ("Do you keep that", "I'd keep it";
            // #5572's privacy read, Jarvis, 18:41).
            return keeps_it
                && (0..words.len()).all(|at| {
                    words[at] == "keep"
                        || after_keep(at, KEEP_WHAT)
                        || BESIDE_A_KEEP_ALONE.contains(&words[at].as_str())
                        || (words[at] == "you" && at > 0 && words[at - 1] == "thank")
                });
        }
        let covered = agreeing_words(&words);
        (0..words.len()).all(|at| {
            covered[at]
                || BESIDE_A_YES.contains(&words[at].as_str())
                || words[at] == "keep"
                || after_keep(at, KEEP_WHAT)
                || after_keep(at, &["off"])
        })
    }

    /// What may stand around a keep said back with no yes word
    /// ([`plain_agreement_to_keep`]): "Please keep that for me, thanks.", "Lamp,
    /// keep it.". Not [`BESIDE_A_YES`]'s "do", "would", "i", "i'd" or a "you" of
    /// its own, which make the keep a question: "Do you keep that" is asked about
    /// once more ([`unclear_answer_to_keep`]).
    const BESIDE_A_KEEP_ALONE: &[&str] = &["please", "lamp", "for", "me", "thanks", "thank"];

    /// The most words an answer to a held keep is asked about again in
    /// ([`unclear_answer_to_keep`]): a line that says more says something else.
    const UNCLEAR_MOST: usize = 6;

    /// Whether `turn`, the person's answer to the lamp's offer to keep a held
    /// keep, is neither a yes to it ([`plain_agreement_to_keep`]) nor a no: a
    /// yes or a keep with a word misheard ("Yes. Please key that.", "Please
    /// keep of."), "Keep off." with no yes, or a yes asked back ("Yes?"). At
    /// most [`UNCLEAR_MOST`] words, a yes word or "keep"/"save" among them,
    /// and no word of a no ([`DISAGREE`]). The lamp asks once more, "Should I
    /// keep that?", rather than dropping the keep unsaid
    /// (`second_provider::take_held_forget`).
    pub(crate) fn unclear_answer_to_keep(turn: &str) -> bool {
        let words = lower_words(turn);
        !words.is_empty()
            && words.len() <= UNCLEAR_MOST
            && !plain_agreement_to_keep(turn)
            && !words.iter().any(|word| DISAGREE.contains(&word.as_str()))
            && (agrees(turn)
                || words
                    .iter()
                    .any(|word| matches!(word.as_str(), "keep" | "save")))
    }
}

pub(crate) mod setup {
    use crate::onboarding::words_of;
    /// "yup", "exactly", "perfect", "uh-huh", "mm-hmm" and "mhm" too: common
    /// answers to the name's read-back that were read as a new name (the
    /// first builder's P2 on #5677).
    pub(crate) const YES: [&str; 17] = [
        "yes", "yeah", "yep", "sure", "ok", "okay", "fine", "right", "correct", "please",
        "alright", "yup", "exactly", "perfect", "uh-huh", "mm-hmm", "mhm",
    ];
    /// "wrong" and "incorrect" too: with the read-back's yes phrases, "You got it
    /// wrong." must stay a no (the Reviewer-lead's P2 on #5677). "didn't" is no no
    /// of its own: "I didn't catch that." asks again. "uh-uh", "mm-mm" and
    /// "nuh-uh" too: they were kept as a name (Jarvis's P2 on #5677).
    pub(crate) const NO: [&str; 11] = [
        "no",
        "nope",
        "not",
        "don't",
        "never",
        "none",
        "wrong",
        "incorrect",
        "uh-uh",
        "mm-mm",
        "nuh-uh",
    ];

    /// Common ways of saying yes that hold a no word or none of [`YES`]: "No
    /// problem", "I don't mind", "Of course", "Go ahead". On lamp-29e7 on 27 Oct
    /// "who you are" took 5 minutes (#3883); a "no problem" there also cleared
    /// the name heard.
    const YES_PHRASES: [&[&str]; 7] = [
        &["no", "problem"],
        &["don't", "mind"],
        &["do", "not", "mind"],
        // "Yes, I wouldn't mind" (Third's P3 on #4529).
        &["wouldn't", "mind"],
        &["would", "not", "mind"],
        &["of", "course"],
        &["go", "ahead"],
    ];

    /// Answers to the name's read-back (the first builder's P2 on #5677), a yes
    /// there only: beside [`YES_PHRASES`] they would reach the consents, and
    /// "That's it, forget it." would be a yes to face expressions.
    pub(crate) const READ_BACK_YES_PHRASES: [&[&str]; 4] = [
        &["you", "got", "it"],
        &["that's", "it"],
        &["you", "did"],
        &["that's", "me"],
    ];

    /// The read-back's no beside [`NO`] and any "…n't": the "…n't" words
    /// written without their apostrophe, and "nah" (the Reviewer-lead's P3s at
    /// e659c04e5b on #5768).
    pub(crate) const READ_BACK_NO: [&str; 8] = [
        "not", "nah", "isnt", "wasnt", "didnt", "doesnt", "arent", "dont",
    ];

    /// Lines no longer than this are an answer as a whole: "Sure, go ahead."
    pub(crate) const SHORT_ANSWER_WORDS: usize = 4;

    /// Yes phrases that are a yes only as the whole answer, after yes words
    /// alone, or followed by "right" or "exactly": "You got it!", "Yep, you
    /// did.", "You got it right." but never "You got it backwards." nor "You
    /// did it backwards." (Jarvis's P2 on #5677).
    const WHOLE_YES_PHRASES: [&[&str]; 2] = [&["you", "got", "it"], &["you", "did"]];

    /// Where a [`YES_PHRASES`] phrase, or one of `more`, starting at `at` in
    /// `words` ends, when one counts there as an answer.
    pub(crate) fn yes_phrase_at(words: &[String], at: usize, more: &[&[&str]]) -> Option<usize> {
        YES_PHRASES.iter().chain(more).find_map(|phrase| {
            let end = at + phrase.len();
            let said = end <= words.len()
                && words[at..end]
                    .iter()
                    .zip(phrase.iter())
                    .all(|(w, p)| w == p);
            let whole = !WHOLE_YES_PHRASES.contains(phrase)
                || (words[..at].iter().all(|w| YES.contains(&w.as_str()))
                    && words
                        .get(end)
                        .is_none_or(|next| next == "right" || next == "exactly"));
            (said && whole).then_some(end)
        })
    }

    /// A line's words with its [`YES_PHRASES`] (and `more`) taken out, and
    /// whether it had one. A phrase counts only as an answer: leading the line,
    /// or in a short one. In a statement ("I'll go ahead and sit down", "There is
    /// no problem with the wifi") it is only words (Fourteen's P2 on #3893).
    pub(crate) fn without_yes_phrases<'a>(
        words: &'a [String],
        more: &[&[&str]],
    ) -> (Vec<&'a str>, bool) {
        let mut rest = Vec::with_capacity(words.len());
        let mut found = false;
        let mut at = 0;
        let short = words.len() <= SHORT_ANSWER_WORDS;
        while at < words.len() {
            if let Some(end) = yes_phrase_at(words, at, more).filter(|_| short || at == 0) {
                found = true;
                at = end;
                continue;
            }
            rest.push(words[at].as_str());
            at += 1;
        }
        (rest, found)
    }

    /// A yes, with no no word; `more` yes phrases count too: the read-back's.
    pub(crate) fn agrees(words: &[String], more: &[&[&str]]) -> bool {
        let (rest, phrase) = without_yes_phrases(words, more);
        (phrase || rest.iter().any(|word| YES.contains(word)))
            && !rest.iter().any(|word| NO.contains(word))
    }

    pub(crate) fn refuses(words: &[String]) -> bool {
        let (rest, _) = without_yes_phrases(words, &[]);
        rest.iter().any(|word| NO.contains(word))
    }
    /// A short line's yes or no; anything else is neither.
    pub(crate) fn yes_or_no(text: &str) -> Option<bool> {
        let words = words_of(text);
        if words.is_empty() || words.len() > 4 {
            return None;
        }
        let (rest, phrase) = without_yes_phrases(&words, &[]);
        let has = |set: &[&str]| rest.iter().any(|word| set.contains(word));
        // A "…n't" left once the yes phrases are out ("don't mind" is one) is a
        // no: "Right, I don't." and "Yeah, I won't." were a yes, and a consent
        // with them (Fourth's P3 on #4469).
        if has(&["no", "nope", "nah", "not", "wrong"])
            || rest.iter().any(|word| word.ends_with("n't"))
        {
            Some(false)
        } else if phrase
            || has(&[
                "yes", "yeah", "yep", "yup", "right", "correct", "exactly", "sure",
            ])
        {
            Some(true)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(request: u64, session: u64, person: &str, line: &str, at: Instant) -> Turn {
        Turn {
            request,
            keep_for: None,
            who: Some(Conversation {
                session,
                person: Some(person.into()),
            }),
            at,
            agrees: Agreement::from_line(line),
            spent: false,
        }
    }

    fn question(at: Instant) -> Dialogue {
        let mut d = Dialogue::new();
        d.admit(turn(1, 3, "owner", "", at));
        d
    }

    #[test]
    fn a_carried_identity_only_binds_the_keep_to_its_recipient() {
        let now = Instant::now();
        for (kind, person, granted) in [
            (Kind::Keep, "owner", true),
            (Kind::Keep, "visitor", false),
            (Kind::Forget, "owner", false),
            (Kind::Service, "owner", false),
        ] {
            let mut d = Dialogue::new();
            let mut ask = turn(1, 3, "owner", "", now);
            ask.who.as_mut().unwrap().person = None;
            ask.keep_for = Some("owner".into());
            d.admit(ask);
            d.admit(turn(2, 3, person, "Yes.", now));
            let pending = Pending::new(kind, 1, now, MEMORY, ());
            assert_eq!(d.grant(pending, 2, now).is_some(), granted);
        }
    }

    #[test]
    fn a_code_activation_cannot_grant_creation_or_another_tool() {
        let at = Instant::now();
        for (kind, allow) in [
            (Kind::Activate, true),
            (Kind::Skill, false),
            (Kind::Service, false),
            (Kind::Task, false),
            (Kind::Remove, false),
        ] {
            let mut d = question(at);
            d.admit(turn(2, 3, "owner", "Yes, turn it on.", at));
            assert_eq!(
                d.grant(Pending::new(kind, 1, at, WRITE, ()), 2, at)
                    .is_some(),
                allow
            );
        }
    }

    #[test]
    fn an_unverified_written_note_cannot_create_a_grant() {
        crate::skill_write_yes::clear_for_test();
        begin_worker();
        let at = Instant::now();
        skill_prompt(1, 1, None, at);
        addressed(2, 1, None, "Yes.", at);
        assert!(
            Pending::new(Kind::Activate, 1, at, WRITE, ())
                .take(2, at)
                .is_none()
        );
    }

    #[test]
    fn a_reply_releases_the_held_action_once_across_tools() {
        let at = Instant::now();
        let mut d = question(at);
        // Internal request numbers can intervene without being replies.
        d.admit(turn(8, 3, "owner", "yes please", at));
        let exact = Pending::new(Kind::Task, 1, at, WRITE, (7, "digest"));
        assert_eq!(d.grant(exact, 8, at), Some((7, "digest")));
        d.admit(turn(8, 3, "owner", "yes", at));
        assert_eq!(
            d.grant(Pending::new(Kind::Service, 1, at, WRITE, "send"), 8, at),
            None
        );
    }

    #[test]
    fn only_the_addressed_next_turn_can_grant() {
        let at = Instant::now();
        let pending = || Pending::new(Kind::Task, 1, at, WRITE, 7);
        for (session, person, words) in [
            (4, "owner", "yes"),
            (3, "other", "yes"),
            (3, "owner", "no"),
            (3, "owner", "yes?"),
            (3, "owner", "yes, but change it"),
            (3, "owner", "send it"),
            (3, "owner", ""),
        ] {
            let mut d = question(at);
            assert_eq!(d.grant(pending(), 2, at), None);
            d.admit(turn(2, session, person, words, at));
            assert_eq!(d.grant(pending(), 2, at), None);
            d.admit(turn(3, 3, "owner", "yes", at));
            assert_eq!(d.grant(pending(), 3, at), None);
        }
    }

    #[test]
    fn a_later_call_cannot_extend_the_question_deadline() {
        let at = Instant::now();
        for (kind, within) in [
            (Kind::Task, WRITE),
            (Kind::Service, WRITE),
            (Kind::Skill, WRITE),
            (Kind::Face, FACE),
            (Kind::Forget, ONE_FACE),
            (Kind::Keep, MEMORY),
            (Kind::Remove, WRITE),
        ] {
            for extra in [Duration::ZERO, Duration::from_nanos(1)] {
                let now = at + within + extra;
                let mut d = question(at);
                d.admit(turn(2, 3, "owner", "yes", now));
                assert_eq!(
                    d.grant(Pending::read_back(kind, within, 42), 2, now),
                    extra.is_zero().then_some(42)
                );
            }
        }
    }

    #[test]
    fn creation_rejects_an_unspoken_different_or_interrupted_question() {
        let now = Instant::now();
        let mut thread = crate::thread::Thread::new();
        let question = "Light up every morning. Should I create this skill?";
        thread.person("Make a daily light skill", true, now);
        assert_eq!(creation_question(&thread, 2, question, now), None);
        thread.lamp(1, question, now);
        assert_eq!(creation_question(&thread, 2, question, now), Some(1));
        assert_eq!(
            creation_question(&thread, 2, "Should I create this skill?", now),
            None
        );
        thread.began_over_the_lamps_voice(2);
        assert_eq!(creation_question(&thread, 2, question, now), None);
    }

    #[test]
    fn creation_needs_the_exact_read_back_and_cannot_replay_or_change_the_skill() {
        let now = Instant::now();
        for (reply, action, prompt, allowed) in [
            ("Yes.", [1; 32], Some(1), true),
            ("Yes.", [2; 32], Some(1), false),
            ("Yes.", [1; 32], Some(3), false),
            ("Yes.", [1; 32], None, false),
            ("No.", [1; 32], Some(1), false),
            ("Yes, but later.", [1; 32], Some(1), false),
        ] {
            let mut d = question(now);
            assert_eq!(d.creation(1, [1; 32], None, now), None);
            assert_eq!(d.creation(1, [1; 32], Some(1), now), None);
            d.admit(turn(2, 3, "owner", reply, now));
            assert_eq!(d.creation(2, action, prompt, now), allowed.then_some(1));
            assert_eq!(d.creation(2, action, prompt, now), None);
        }
    }

    #[test]
    fn a_chat_cannot_grant_a_voice_request_or_another_chats_request() {
        let at = Instant::now();
        let mut chats = crate::messages::Chats::default();
        let first = chats.next_request("first");
        let second = chats.next_request("second");
        let reply = chats.next_request("first");
        let mut d = Dialogue::new();
        d.admit(turn(reply, 3, "owner", "yes", at));
        let pending = |asked| Pending::new(Kind::Task, asked, at, WRITE, 42);
        assert_eq!(d.grant(pending(1), reply, at), None);
        assert_eq!(d.grant(pending(second), reply, at), None);
        assert_eq!(d.grant(pending(first), reply, at), Some(42));
    }
}
