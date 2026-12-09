//! A line let out only as the conversation going on, with no tie to the
//! lamp, keeps no conversation going, on the second route (#3882), off
//! unless `LAMP_UNTIED_GOING_ON=on`.
//!
//! On lamp-06c1 on 28 October, with the product unit's environment, made
//! voices and no faces, desk talk after a conversation with the lamp was
//! answered line after line: "Did you send the slides to Sam yet?", "Not
//! yet, I'll do it after lunch.", "Are you coming to the meeting at four?".
//! Each was let out only as "a conversation with the lamp is going on", and
//! each answer opened a new exchange, so the next line fell inside the
//! window again. A line begun over the lamp's answer was also exempt from
//! the "may be people's talk" note, by its timing alone.
//!
//! With the switch, a line let out only as the conversation going on is
//! *tied* to the lamp when it shows any of these ([`tied`]), else it is
//! untied:
//! - it answers the lamp's question, or names the lamp's own work (the
//!   worker reads both);
//! - its name, a face turned to the lamp or a near voice (such a line is
//!   never let out only as going on);
//! - it shares a content word, by stem or prefix, with the lamp's last
//!   answer or with the line that answer was to ([`shares_a_word`]);
//! - it refers back to what was said, or is a short "and X?"/"còn X?"
//!   ([`refers_back`]).
//! - it asks the lamp a question or for its light, sound or words, with no
//!   sign of desk talk ([`asks_the_lamp`], [`desk_talk`]).
//!
//! An untied line's answer renews no window (the worker's chain, as
//! `LAMP_GOING_ON_NOT_OWN` keeps it), and the line is told it may be
//! people's talk even when it began over the lamp's answer.
//!
//! With `LAMP_UNTIED_GOING_ON=held` (#5008), an untied line is held, not
//! told: the model gets no turn on it, and it counts as talk between people
//! for the busy room. On lamp-52e6 on 3 Nov (stable 9610, 07:07 to 07:38),
//! of 15 desk lines let out only as the conversation going on, told so or
//! begun over the lamp's answer, the model answered 10: the note alone does
//! not keep it out, and each answer kept the next line inside the window,
//! so no busy room ever formed.
//!
//! `held` keeps the caller's own lines (#5110): in the first builder's 37
//! owner and companion lines on lamp-52e6 (stable 9788, 3 Nov 18:43, a
//! quiet room, #5085), OFF answered 37/37 and `held` 25/28, its three
//! misses all held as untied. With `held` the worker also ties a line said
//! right after the lamp's own answer, with nothing held between and in no
//! sure other voice, that replies to it ([`replies_to_the_lamp`]:
//! "Thanks.", "That's a good idea.") or asks a question
//! ([`asks_right_after`]: "How long does it take?", "Any tips to sleep
//! better tonight?"), and,
//! anywhere in the conversation, a question of what or who the speaker's
//! own is or was ([`asks_of_their_own`]: "Nice. And what was my sister's
//! name again?", held as untied on lamp-52e6 on 5 Nov 08:07). With `on`,
//! as before.

/// Where the worker reads the switch. `on` or `held`.
pub const ENVIRONMENT: &str = "LAMP_UNTIED_GOING_ON";

/// With `held`, a grace after the lamp's own answer (#5124,
/// `LAMP_UNTIED_ANSWER_GRACE=on`, off unless set): a line begun within
/// [`ANSWER_GRACE`] of the end of the lamp's answer to the conversation's
/// caller keeps the conversation's tie whatever its words, as a person who
/// answers you right after you spoke is talking to you. One line an answer,
/// never after a notice or a timer's line, never with another face seen
/// speaking, and needs no voice print. On lamp-c0a4's busy_day (#4175's
/// 3+3, 3 Nov), `held` held the caller's c03, "I don't know. I'll probably
/// just work late tomorrow.", begun 2 s after the lamp's answer, and every
/// line after it.
pub const GRACE_ENVIRONMENT: &str = "LAMP_UNTIED_ANSWER_GRACE";

/// How long after the lamp's answer ends a line keeps the tie with
/// [`GRACE_ENVIRONMENT`].
pub const ANSWER_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// What a line kept by the grace is let out as, for the journal.
pub const GRACE_KEPT: &str = "begun within 3 s of the end of the lamp's answer to the conversation's caller, it keeps the conversation's tie by LAMP_UNTIED_ANSWER_GRACE";

/// With `held`, the caller's face seen speaking (#5124, the first builder's
/// lever (a), `LAMP_UNTIED_CALLER_SPEAKING=on`, off unless set): a line the
/// eyes saw spoken by the conversation's caller's face, and by no other
/// face, keeps the conversation's tie whatever its words and however long
/// after the lamp's answer, so the caller's lines after desk talk are the
/// caller's again. Never a face only in view, or turned to the lamp but
/// silent: only the faces the eyes read speaking in at least half the looks
/// through the line (`speaking_faces::SpeakingFaces::speakers`), none with
/// no fresh look. On lamp-c0a4's busy_day (#4175's 3+3, 3 Nov), `held`
/// held the caller's c04 to c06 after the colleagues' d11 and d12.
pub const CALLER_SPEAKING_ENVIRONMENT: &str = "LAMP_UNTIED_CALLER_SPEAKING";

/// What a line kept by the caller's face seen speaking is let out as, for
/// the journal.
pub const CALLER_SPEAKING_KEPT: &str = "the eyes saw the conversation's caller's face speaking it, and no other face: it keeps the conversation's tie by LAMP_UNTIED_CALLER_SPEAKING";

/// What an untied line is held as, with `LAMP_UNTIED_GOING_ON=held`.
pub const HELD: &str = "a conversation with the lamp is going on, but the line has no tie to the lamp: no reply to its question, no word of its last answer, no ask of the lamp";

/// Whether the switch is on in this process's environment (`on` or `held`).
pub fn on() -> bool {
    on_for(std::env::var(ENVIRONMENT).ok().as_deref())
}

/// Whether an untied line is held, not told (`held`, #5008).
pub fn held() -> bool {
    held_for(std::env::var(ENVIRONMENT).ok().as_deref())
}

/// Whether the grace after the lamp's answer is on in this process's
/// environment (`on` only, [`GRACE_ENVIRONMENT`]).
pub fn grace() -> bool {
    grace_for(std::env::var(GRACE_ENVIRONMENT).ok().as_deref())
}

pub(crate) fn grace_for(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the caller's face seen speaking keeps the tie in this process's
/// environment (`on` only, [`CALLER_SPEAKING_ENVIRONMENT`]).
pub fn caller_speaking() -> bool {
    caller_speaking_for(std::env::var(CALLER_SPEAKING_ENVIRONMENT).ok().as_deref())
}

pub(crate) fn caller_speaking_for(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether a line begun at `began_us` began within [`ANSWER_GRACE`] of the
/// end of the lamp's answer, played by `until_us` (both on the monotonic
/// clock), and not before it: a line begun over the answer is not in it.
/// Never with no answer played yet (`until_us` 0) or no start known.
pub fn in_grace(began_us: u64, until_us: u64) -> bool {
    began_us != 0
        && until_us != 0
        && began_us >= until_us
        && began_us <= until_us.saturating_add(ANSWER_GRACE.as_micros() as u64)
}

pub(crate) fn on_for(value: Option<&str>) -> bool {
    matches!(value, Some("on" | "held"))
}

pub(crate) fn held_for(value: Option<&str>) -> bool {
    value == Some("held")
}

/// Small words any line has, beside the memory's own list
/// (`remember::SEARCH_COMMON`), which say nothing of what it is about.
const SMALL_WORDS: &[&str] = &[
    "also", "back", "bit", "just", "yet", "now", "today", "then", "well", "right", "here", "okay",
    "yeah", "sure", "really", "very", "too", "much", "lot", "one", "get", "got", "going", "gonna",
    "want", "need", "let", "make", "know", "think", "like", "good", "fine", "great", "thanks",
    "thank", "yes", "hey", "hello", "lamp", "i'm", "i'll", "it's", "that's", "you're", "don't",
    "can't", "didn't", "isn't", "what's", "there's", "let's", "maybe", "might", "still", "say",
    "said", "see", "out", "off", "into", "over", "after", "before", "than", "only", "even", "all",
];

/// Phrases that refer back to what was just said, as whole words anywhere
/// in a line.
const REFERS_BACK: &[&str] = &[
    "say that",
    "said that",
    "what about",
    "how about",
    "and you",
    "pardon",
    "what do you mean",
    "nói lại",
    "lần nữa",
    "thêm nữa",
    "thì sao",
    "cái đó",
    "gì cơ",
    "đợi đã",
];

/// Words that refer back only in a short line ([`SHORT_WORDS`] or fewer):
/// "Why is that?", "Is it?", "What?", "How come?", "Tại sao?", "Wait,
/// what?", "Tell me more.", "Stop.", "Sorry?". In a longer line they are
/// any sentence's ("Not yet, I'll do it after lunch.", "Sorry, did you send
/// the slides to Sam?", "I'll be back again after lunch.", Tests on #4562).
const REFERS_BACK_SHORT: &[&str] = &[
    "that",
    "it",
    "what",
    "why",
    "how",
    "when",
    "where",
    "who",
    "huh",
    "really",
    "again",
    "more",
    "wait",
    "stop",
    "sorry",
    "đó",
    "nó",
    "hả",
    "sao",
    "khoan",
    "dừng",
    "xin lỗi",
];

/// How many words a line may have for [`REFERS_BACK_SHORT`] to count.
const SHORT_WORDS: usize = 4;

/// Words that, opening a short question ([`FOLLOW_ON_WORDS`] or fewer),
/// carry the last one on with a new thing: "And in Hanoi?", "And
/// tomorrow?", "Còn Hà Nội?".
const FOLLOWS_ON: &[&str] = &["and", "còn"];

/// How many words a question opening with [`FOLLOWS_ON`] may have.
const FOLLOW_ON_WORDS: usize = 6;

/// A line's words, lower-cased, apostrophes kept, padded with a space each
/// side for whole-word matching.
fn words_of(text: &str) -> String {
    let lower = text.to_lowercase().replace('\u{2019}', "'");
    let spaced: String = lower
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    format!(
        " {} ",
        spaced.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

/// A word with its quotes and a `'s` taken off: "what's" is "what",
/// "that's" "that", "Saigon's" "saigon".
fn plain(word: &str) -> &str {
    let word = word.trim_matches('\'');
    word.strip_suffix("'s").unwrap_or(word)
}

/// A line's words as [`plain`] words, padded as [`words_of`] pads them.
fn plain_words(text: &str) -> String {
    let words = words_of(text);
    let words: Vec<&str> = words.split_whitespace().map(plain).collect();
    format!(" {} ", words.join(" "))
}

/// Words that, opening a question, ask it of the one who knows: the
/// person asks about themselves or a thing ("Should I bring an umbrella?",
/// "Is it safe to go running?", "Is that hot for October?"), not about
/// the one they ask ("Are you coming to the meeting at four?").
const ASKS_OF_A_KNOWER: &[&str] = &[
    "should i",
    "shall i",
    "do i",
    "can i",
    "could i",
    "would i",
    "will i",
    "am i",
    "is it",
    "is that",
    "is this",
    "is there",
    "will it",
    "would it",
    "does it",
    "did it",
    "was it",
    "was that",
    "are there",
    "will there",
];

/// Words that, opening a question after any of [`ASK_LEADS`], ask what or
/// who the speaker's own is or was, of the one who knows them: "And what
/// was my sister's name again?" (#5110, `talk_sis-3`), "What's my wifi
/// password?". Not of where a thing is ("Where's my charger?", asked of
/// the room), and not of the one asked ("What was your sister's name?").
/// Read with "what's" whole, as [`words_of`] keeps it. Only `held` reads
/// them ([`asks_of_their_own`]).
const ASKS_OF_THEIR_OWN: &[&str] = &[
    "what was my",
    "what were my",
    "what is my",
    "what's my",
    "what are my",
    "who was my",
    "who is my",
    "who's my",
];

/// Words that ask for the lamp's own work at a line's start, its light,
/// sound and words: "Make the light a bit warmer.", "Turn the light down
/// please.", "Play some music.", "Tell me a joke.", "Can you check Hanoi
/// instead?". Asks of things a lamp has no hand in ("Can you pass me the
/// charger?") are not.
const LAMP_ASKS: &[&str] = &[
    "make",
    "turn",
    "play",
    "tell",
    "check",
    "set",
    "dim",
    "brighten",
    "show",
    "read",
    "look up",
    "switch",
    "change",
    "mute",
    "unmute",
    "pause",
    "resume",
    "skip",
    "sing",
    "remind",
    "explain",
    "bật",
    "tắt",
    "mở",
    "kể",
    "kiểm tra",
    "đặt",
    "chỉnh",
    "giảm",
    "tăng",
    "hát",
    "nhắc",
];

/// Words before an ask that leave it the same ask: "Can you check …",
/// "Please play …".
const ASK_LEADS: &[&str] = &[
    "please",
    "can you",
    "could you",
    "would you",
    "will you",
    "can you please",
    "could you please",
    "okay",
    "ok",
    "so",
    "now",
    "and",
    "then",
    "lamp",
    "hey lamp",
    "lamp ơi",
];

/// Whether `heard` asks the lamp a question or for its own work, by the
/// opening words of any of its parts (split at commas and stops):
/// [`ASKS_OF_A_KNOWER`] in a question, or [`LAMP_ASKS`] after any of
/// [`ASK_LEADS`]; and it shows no desk talk ([`desk_talk`]).
pub fn asks_the_lamp(heard: &str) -> bool {
    asks_the_lamp_read(heard, false)
}

/// [`asks_the_lamp`], with `no_name_set_off` as [`desk_talk_read`] reads
/// it.
pub fn asks_the_lamp_read(heard: &str, no_name_set_off: bool) -> bool {
    let question = heard.contains('?');
    let asks = |part: &str| {
        let words = plain_words(part);
        let opens = |phrase: &&str| words.starts_with(&format!(" {phrase} "));
        let rest = ASK_LEADS
            .iter()
            .filter(|lead| opens(lead))
            .max_by_key(|lead| lead.len())
            .map_or(words.as_str(), |lead| &words[lead.len() + 1..]);
        (question && ASKS_OF_A_KNOWER.iter().any(opens))
            || LAMP_ASKS
                .iter()
                .any(|phrase| rest.starts_with(&format!(" {phrase} ")))
    };
    heard.split([',', '.', ';', '!', '?']).any(asks) && !desk_talk_read(heard, no_name_set_off)
}

/// Words a line opens with that set off no name: "Okay, play some music.",
/// "Sorry, tell me again.".
const NOT_NAMES: &[&str] = &[
    "okay", "ok", "yes", "yeah", "no", "nope", "well", "so", "oh", "hey", "sorry", "wait",
    "please", "thanks", "lamp", "alright", "right", "hmm", "um", "uh", "and", "but", "now",
    // Sounds, not names: "Ooh, that sounds nice. How long does it take?"
    // (`talk_cook-3`, lamp-52e6, 6 Nov 00:09).
    "ooh", "ah", "aw", "wow", "hm", "mm", "huh",
];

/// Words after which a capitalised word is someone else's name: "Tell Sam
/// the meeting moved", "Ask Linh if she's coming".
const TO_A_NAME: &[&str] = &["tell", "ask", "remind"];

/// Whether `heard` shows it is said between people, whatever it asks:
/// it turns to someone else ([`crate::turned_away::turns_to_another`]),
/// calls "you guys", "hey" someone other than the lamp, or "anh"/"chị"/"em"
/// someone at its start, sets off a name before a comma at its start
/// ("Sam, should I bring an umbrella?"), or tells or asks someone by name.
pub fn desk_talk(heard: &str) -> bool {
    desk_talk_read(heard, false)
}

/// Whether `heard` opens with a word set off before a comma that may be
/// someone's name: one word, in capitals, not one of [`NOT_NAMES`] ("Sam,
/// …", but not "Okay, …" or "Lamp, …").
pub fn opens_with_a_set_off_name(heard: &str) -> bool {
    heard.split_once(',').is_some_and(|(start, _)| {
        let start = start.trim();
        !start.contains(' ')
            && start.chars().next().is_some_and(char::is_uppercase)
            && !NOT_NAMES.contains(&start.to_lowercase().as_str())
    })
}

/// [`desk_talk`], where with `no_name_set_off` a word set off at the
/// line's start ([`opens_with_a_set_off_name`]) is no sign of it: the
/// worker says so when the rule's own reading of names finds no one else
/// called there ([`crate::attention::addresses_someone_else_on`]), so the
/// word is the lamp's name written as another ("Ma'am, tell me a joke.",
/// "Look, …"). #5110, lamp-52e6 on 5 Nov 00:07: owner_b-2 ("its first
/// word, set off, doesn't sound like it: not the name") and owner_b-3 were
/// let out as the conversation going on, and held as untied. Its other
/// signs stand.
pub fn desk_talk_read(heard: &str, no_name_set_off: bool) -> bool {
    let words = plain_words(heard);
    // "Anh Minh", "Chị Lan": a title, then a name; "Em muốn …" is the
    // speaker's own "I".
    let first: Vec<&str> = heard.split_whitespace().take(2).collect();
    let vietnamese_call = matches!(first.as_slice(), [title, name]
        if ["anh", "chị", "em"].contains(&title.to_lowercase().as_str())
            && name.chars().next().is_some_and(char::is_uppercase));
    // "hey" with no comma after it, then a word that is not the lamp's.
    let lower = heard.to_lowercase();
    let hey_someone = lower
        .split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|pair| pair[0] == "hey" && words_of(pair[1]).trim() != "lamp");
    let set_off_name = !no_name_set_off && opens_with_a_set_off_name(heard);
    let tells_a_name = heard
        .split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|pair| {
            TO_A_NAME.contains(&pair[0].to_lowercase().as_str())
                && pair[1].chars().next().is_some_and(char::is_uppercase)
                && pair[1] != "I"
        });
    crate::turned_away::turns_to_another(heard)
        || words.contains(" you guys ")
        || vietnamese_call
        || hey_someone
        || set_off_name
        || tells_a_name
}

/// Words that, anywhere in a line, correct what the person just asked the
/// lamp ([`corrects`]): "No, I meant Spain.", "No, not that one, the other
/// story." (the Reviewer-lead's row condition on #8689, 26 Nov 2026).
const CORRECTS: &[&str] = &["i meant", "not that one", "the other story"];

/// Words a correction may open with before what it changes: "Wait, make it
/// about a dog instead.", "No, make it two." ([`CORRECT_OPENERS`]).
const CORRECT_LEADS: &[&str] = &[
    "no", "wait", "actually", "oh", "sorry", "um", "uh", "okay", "ok",
];

/// What a correction opens with, after any of [`CORRECT_LEADS`]: "Make it
/// shorter.", "Wait, make it about a dog.", "No, not that, the weather.".
/// Only at the start: "We can't make it tonight." is desk talk.
const CORRECT_OPENERS: &[&str] = &[
    "make it",
    "change it",
    "change that",
    "not that",
    "the other",
    "i meant",
];

/// Whether `heard` corrects or changes what the person just asked:
/// [`CORRECTS`] anywhere, or after any of [`CORRECT_LEADS`] it opens with
/// one of [`CORRECT_OPENERS`]. Read only for a line said over the lamp's
/// own answer, where such words are the asker's and the room's talk mostly
/// isn't. A line opening "No," alone is not one: "No, it's fine, I'll do it
/// later." is desk talk.
pub fn corrects(heard: &str) -> bool {
    let words = plain_words(heard);
    let says = |phrase: &&str| words.contains(&format!(" {phrase} "));
    let mut rest = words.as_str();
    while let Some(lead) = CORRECT_LEADS
        .iter()
        .find(|lead| rest.starts_with(&format!(" {lead} ")))
    {
        rest = &rest[lead.len() + 1..];
    }
    CORRECTS.iter().any(says)
        || CORRECT_OPENERS
            .iter()
            .any(|opener| rest.starts_with(&format!(" {opener} ")))
}

/// Words that open a short reply to the lamp's question: "Yes, keep
/// going.", "No thanks.", "Sure, go ahead." ([`a_short_reply`]).
const REPLY_OPENERS: &[&str] = &[
    "yes", "yeah", "yep", "yup", "sure", "no", "nope", "okay", "ok", "please", "go", "keep",
];

/// Most words of a short reply opening with one of [`REPLY_OPENERS`].
const SHORT_REPLY_WORDS: usize = 5;

/// Whether `heard` is short enough to be a reply to the lamp's question:
/// at most three words ("Spain.", "The second one."), or at most
/// [`SHORT_REPLY_WORDS`] opening with one of [`REPLY_OPENERS`] ("Yeah, tell
/// me more."). "Don't stop now, you're almost done." is neither.
pub fn a_short_reply(heard: &str) -> bool {
    let words = plain_words(heard);
    let count = words.split_whitespace().count();
    let opens = words
        .split_whitespace()
        .next()
        .is_some_and(|first| REPLY_OPENERS.contains(&first));
    count > 0 && (count <= 3 || (count <= SHORT_REPLY_WORDS && opens))
}

/// Words a question about what the lamp is saying may open with before its
/// question words: "Wait, what was the keeper's name?", "Hold on, why did
/// she leave the village?", "Sorry, how old was he then?" (Sixth's row on
/// #8689, lamp-52e6, 26 Nov 2026).
const ABOUT_LEADS: &[&str] = &[
    "wait",
    "hold on",
    "hang on",
    "sorry",
    "oh",
    "um",
    "uh",
    "hmm",
    "and",
    "but",
    "so",
    "okay",
    "ok",
    "actually",
    "excuse me",
];

/// Question words that ask about what is said: what, why, how, who, where,
/// when or which, "what's" as [`words_of`] keeps it.
const ASKS_ABOUT: &[&str] = &[
    "what", "what's", "why", "how", "how's", "who", "who's", "whose", "where", "where's", "when",
    "when's", "which",
];

/// Words after one of [`ASKS_ABOUT`] that make it a question with no "?",
/// which speech to text may leave off: "what was …", "why did …", "how
/// old …".
const ASK_ON: &[&str] = &[
    "is", "was", "are", "were", "do", "does", "did", "can", "could", "will", "would", "should",
    "has", "have", "had", "old", "many", "much", "long", "far", "big", "tall", "come", "often",
];

/// The opening of a yes-or-no question about a thing or someone in what is
/// said, read with a "?": "Was he the keeper?", "Did she find it?". Not of
/// the one asked ("Did you lock the car?", "Are you coming?"), who in the
/// room may be anyone.
const ASKS_IF: &[&str] = &[
    "is it",
    "is that",
    "is this",
    "is he",
    "is she",
    "are they",
    "was it",
    "was that",
    "was he",
    "was she",
    "were they",
    "did it",
    "did he",
    "did she",
    "did they",
    "does it",
    "does he",
    "does she",
    "do they",
    "will it",
    "will he",
    "will she",
    "will they",
    "would it",
    "would he",
    "would she",
    "can it",
    "can he",
    "can she",
    "could it",
    "could he",
    "could she",
    "has it",
    "has he",
    "has she",
    "have they",
    "had he",
    "had she",
];

/// Questions of the room's own, not of what the lamp is saying: "Where's my
/// phone?", "Who wants coffee?", "What do you want for dinner?".
const ASKS_OF_THE_ROOM: &[&str] = &[
    "where's my",
    "where is my",
    "where are my",
    "where did i",
    "where did my",
    "who wants",
    "who's coming",
    "what do you want",
    "what are you doing",
    "what are we",
    "where are we",
    "when are we",
];

/// Whether `heard` is a question about what is said: after any of
/// [`ABOUT_LEADS`], one of [`ASKS_ABOUT`] in a question (with a "?", a
/// "'s", or one of [`ASK_ON`] after it), or one of [`ASKS_IF`] with a "?";
/// not one of [`ASKS_OF_THE_ROOM`], and with no sign of desk talk
/// ([`desk_talk`]). Read only for a line said over the lamp's own answer,
/// where a question is the asker's about it and the room's talk is mostly
/// not a question: Sixth's row on #8689 held all three of the asker's
/// questions about the story it was telling, which share no word with what
/// the thread holds before the answer ends.
pub fn asks_about_it(heard: &str) -> bool {
    let question = heard.contains('?');
    let words = words_of(heard);
    let opens = |text: &str, phrase: &str| text.starts_with(&format!(" {phrase} "));
    let mut rest = words.as_str();
    while let Some(lead) = ABOUT_LEADS
        .iter()
        .filter(|lead| opens(rest, lead))
        .max_by_key(|lead| lead.len())
    {
        rest = &rest[lead.len() + 1..];
    }
    if ASKS_OF_THE_ROOM.iter().any(|phrase| opens(rest, phrase)) || desk_talk(heard) {
        return false;
    }
    let mut words = rest.split_whitespace();
    let (first, second) = (words.next(), words.next());
    let asks_about = first.is_some_and(|word| {
        ASKS_ABOUT.contains(&word)
            && (question || word.ends_with("'s") || second.is_some_and(|on| ASK_ON.contains(&on)))
    });
    asks_about || (question && ASKS_IF.iter().any(|phrase| opens(rest, phrase)))
}

/// Whether `heard` refers back to what was just said: [`REFERS_BACK`]
/// anywhere, [`REFERS_BACK_SHORT`] in a short line, or a short question
/// opening with [`FOLLOWS_ON`].
pub fn refers_back(heard: &str) -> bool {
    let words = plain_words(heard);
    let says = |phrase: &&str| words.contains(&format!(" {phrase} "));
    let count = words.split_whitespace().count();
    let follows_on = heard.contains('?')
        && count <= FOLLOW_ON_WORDS
        && words
            .split_whitespace()
            .next()
            .is_some_and(|first| FOLLOWS_ON.contains(&first));
    REFERS_BACK.iter().any(says)
        || (count <= SHORT_WORDS && REFERS_BACK_SHORT.iter().any(says))
        || follows_on
}

/// Endings taken off an English word for its stem, the longest first.
const ENDINGS: &[&str] = &["iest", "ier", "est", "ing", "ed", "er", "ly", "y"];

/// The stem of a content word: a plural's `s` or `es` off ("glasses" is
/// "glass", "cities" "city"), then for an English word one of
/// [`ENDINGS`], and a consonant doubled before it ("sunny" is "sun",
/// "hotter" "hot", "rainy" "rain"). At least three letters are kept.
fn stem(word: &str) -> String {
    let long = |stem: &str| stem.chars().count() >= 3;
    let mut word = if let Some(stem) = word.strip_suffix("ies").filter(|s| long(s)) {
        format!("{stem}y")
    } else if let Some(stem) = ["sses", "xes", "zes", "ches", "shes"]
        .iter()
        .find_map(|ending| word.strip_suffix(ending).map(|s| (s, ending)))
        .map(|(s, ending)| format!("{s}{}", &ending[..ending.len() - 2]))
        .filter(|s| long(s))
    {
        stem
    } else {
        match word.strip_suffix('s') {
            Some(stem) if long(stem) && !stem.ends_with('s') => stem.to_owned(),
            _ => word.to_owned(),
        }
    };
    if !word.is_ascii() {
        return word;
    }
    if let Some(stem) = ENDINGS
        .iter()
        .find_map(|ending| word.strip_suffix(ending))
        .filter(|s| long(s))
    {
        let bytes = stem.as_bytes();
        let doubled = bytes.len() >= 4
            && bytes[bytes.len() - 1] == bytes[bytes.len() - 2]
            && !b"aeiouls".contains(&bytes[bytes.len() - 1]);
        word = if doubled {
            stem[..stem.len() - 1].to_owned()
        } else {
            stem.to_owned()
        };
    }
    word
}

/// The words of `text` that can say what it is about: of three letters or
/// more, not small words, each as its [`stem`].
fn content_words(text: &str) -> Vec<String> {
    words_of(text)
        .split_whitespace()
        .map(plain)
        .filter(|word| word.chars().count() >= 3)
        .filter(|word| {
            !SMALL_WORDS.contains(word) && !crate::remember::SEARCH_COMMON.contains(word)
        })
        .map(stem)
        .collect()
}

/// How long a stem must be for another word it begins to share it: "rain"
/// begins "rainfall", but "car" is no part of "card".
const PREFIX_CHARS: usize = 4;

/// How many letters a word must run on past a stem it begins for the two to
/// be one word: "rainfall" runs on four past "rain", but "store" runs on one
/// past "stor", the stem of "story", and is another word, as "plane" is of
/// "plan" and "start" of "star" (Sixth's row on #8689, lamp-52e6, 26 Nov
/// 2026: "We should stop at the store on the way home.", said over the
/// lamp's story, was tied to "tell me a long story").
const PREFIX_RUNS_ON: usize = 2;

/// Whether two stems are of one word: the same, or the shorter, of
/// [`PREFIX_CHARS`] or more, begins the longer, which runs on past it by
/// [`PREFIX_RUNS_ON`] letters or more.
fn same_word(one: &str, other: &str) -> bool {
    let (short, long) = if one.len() <= other.len() {
        (one, other)
    } else {
        (other, one)
    };
    let short_chars = short.chars().count();
    short == long
        || (short_chars >= PREFIX_CHARS
            && long.chars().count() >= short_chars + PREFIX_RUNS_ON
            && long.starts_with(short))
}

/// Whether `heard` shares a content word with any of `said`: the lamp's
/// last answer, and the line it answered.
pub fn shares_a_word(heard: &str, said: &[&str]) -> bool {
    let theirs: Vec<String> = said.iter().flat_map(|text| content_words(text)).collect();
    content_words(heard)
        .iter()
        .any(|word| theirs.iter().any(|their| same_word(word, their)))
}

/// Words a line opens with in reply to what was just said to it: a thanks,
/// or taking up the idea (#5110: `talk_day-5`'s "That's a good idea." and
/// `talk_day-6`'s "Thanks. You're a good listener.", held on lamp-52e6;
/// `talk_cook-6`'s "Perfect. I'll try that on Saturday.", held on
/// lamp-52e6 on 5 Nov 12:21, answered with it off).
const REPLIES: &[&str] = &[
    "thanks",
    "thank you",
    "thank u",
    "cheers",
    "much appreciated",
    "appreciate it",
    "i appreciate it",
    "that's a good idea",
    "that's a great idea",
    "that is a good idea",
    "good idea",
    "great idea",
    "that sounds good",
    "that sounds great",
    "sounds good",
    "sounds great",
    "that makes sense",
    "makes sense",
    "that's helpful",
    "that helps",
    "good to know",
    "that's good to know",
    "you're right",
    "got it",
    "perfect",
    "that's perfect",
    "i'll try that",
    "i will try that",
    "cảm ơn",
    "cám ơn",
    "ý hay",
    "hay đấy",
    "đúng rồi",
];

/// Words before a reply that leave it a reply: "Okay, thanks.", "Oh, that
/// makes sense.".
const REPLY_LEADS: &[&str] = &[
    "oh", "ah", "aw", "okay", "ok", "well", "yeah", "yes", "wow", "hmm", "alright", "lamp",
];

/// Whether `heard` opens in reply to what was just said to it
/// ([`REPLIES`], after any of [`REPLY_LEADS`]), says no one's name right
/// after ("Thanks Sam, …") and shows no desk talk ([`desk_talk`]). The
/// worker asks it only of a line said right after the lamp's own answer:
/// after a held desk line, a thanks may be a person's to another. With
/// `no_name_set_off`, desk talk as [`desk_talk_read`] reads it.
pub fn replies_to_the_lamp(heard: &str, no_name_set_off: bool) -> bool {
    reply_names_someone(heard) == Some(false) && !desk_talk_read(heard, no_name_set_off)
}

/// Whether `heard` opens with a reply ([`REPLIES`], after any of
/// [`REPLY_LEADS`]) that names someone right after it ("Thanks Sam, I'll
/// send it after lunch."): a reply to them, not to the lamp, whenever it
/// was said (#5124's grace).
pub fn names_someone_after_a_reply(heard: &str) -> bool {
    reply_names_someone(heard) == Some(true)
}

/// With `heard` opening with a reply, whether a name follows it; `None`
/// when it opens with none.
fn reply_names_someone(heard: &str) -> Option<bool> {
    let words = words_of(heard);
    let mut rest = words.as_str();
    while let Some(lead) = REPLY_LEADS
        .iter()
        .find(|lead| rest.starts_with(&format!(" {lead} ")))
    {
        rest = &rest[lead.len() + 1..];
    }
    let reply = REPLIES
        .iter()
        .filter(|reply| rest.starts_with(&format!(" {reply} ")))
        .max_by_key(|reply| reply.len())?;
    // The words heard up to the reply's end, and the one after it: a word
    // in capitals there, in the same sentence, is someone's name ("Thanks
    // Sam", "Thanks, Linh"), unless it is the speaker or the lamp.
    let opened = words[..words.len() - rest.len() + reply.len() + 1]
        .split_whitespace()
        .count();
    let tokens: Vec<&str> = heard
        .split_whitespace()
        .filter(|token| token.chars().any(char::is_alphanumeric))
        .collect();
    let names_someone = tokens.get(opened).is_some_and(|next| {
        let ends_a_sentence = tokens
            .get(opened.wrapping_sub(1))
            .is_some_and(|last| last.ends_with(['.', '!', '?']));
        let word = words_of(next);
        !ends_a_sentence
            && next.chars().next().is_some_and(char::is_uppercase)
            && !["i", "i'm", "i'll", "i've", "i'd", "lamp"].contains(&word.trim())
    });
    Some(names_someone)
}

/// Calls to more than one person: a question to them is not the caller's
/// to the lamp ("What do you think, you guys?").
const TO_MANY: &[&str] = &[
    "you guys",
    "you all",
    "y'all",
    "you two",
    "both of you",
    "everyone",
];

/// Words that open a question of the addressee's own doings when "you"
/// and a verb follow: "Did you send …?", "Are you coming …?", "Can you
/// pass me …?".
const ASKS_ITS_DOINGS: &[&str] = &["did", "are", "can", "could", "will", "would", "have"];

/// Verbs after those that ask the one addressed for a view, not of their
/// doings: "Did you think about it?", "Would you suggest …?".
const ASKS_A_VIEW: &[&str] = &[
    "think",
    "say",
    "suggest",
    "recommend",
    "prefer",
    "reckon",
    "pick",
];

/// Words before a question's opening that leave it the same question:
/// "So did you send it?", "Okay, how long does it take?".
const QUESTION_LEADS: &[&str] = &[
    "so", "and", "but", "then", "okay", "ok", "hey", "well", "oh", "um", "hmm", "lamp",
];

/// Whether `heard` is a question the worker may tie when it is said right
/// after the lamp's own answer (the first builder's 01:23 ruling on #5400,
/// 6 Nov): any question ("How long does it take?", "What would you do?",
/// "Is that enough?", "Any tips to sleep better tonight?"), called to no
/// more than one ([`TO_MANY`]), with no sign of desk talk
/// ([`desk_talk_read`] with `no_name_set_off`), and no part asking of the
/// addressee's own doings: [`ASKS_ITS_DOINGS`], "you", then a verb not in
/// [`ASKS_A_VIEW`] ("Did you send the slides yet?", "Can you pass me the
/// charger?"): the case `held` exists for. Only the call's seven openers:
/// "Do you know how long it takes?" ties. lamp-52e6, 5 Nov 21:10 and 6 Nov
/// 00:09: `talk_day-4` and `talk_cook-3` were held as untied, tied before
/// only when they shared a word with the lamp's answer.
pub fn asks_right_after(heard: &str, no_name_set_off: bool) -> bool {
    let all = words_of(heard);
    if !(heard.contains('?') || heard.contains('？'))
        || TO_MANY
            .iter()
            .any(|call| all.contains(&format!(" {call} ")))
        || desk_talk_read(heard, no_name_set_off)
    {
        return false;
    }
    let of_its_doings = |part: &str| {
        let words = words_of(part);
        let mut words: Vec<&str> = words.split_whitespace().collect();
        while words
            .first()
            .is_some_and(|word| QUESTION_LEADS.contains(word))
        {
            words.remove(0);
        }
        matches!(words.as_slice(), [aux, "you", verb, ..]
            if ASKS_ITS_DOINGS.contains(aux) && !ASKS_A_VIEW.contains(verb))
    };
    !heard
        .split([',', '.', ';', '!', '?', '？'])
        .any(of_its_doings)
}

/// Whether `heard` asks what or who the speaker's own is or was
/// ([`ASKS_OF_THEIR_OWN`] opening any part of a question, after any of
/// [`ASK_LEADS`]) with no sign of desk talk ([`desk_talk`]): "Nice. And
/// what was my sister's name again?". With `held`, the worker ties such a
/// line wherever it comes in the conversation, as the lamp is the one who
/// keeps what the person told it. With `no_name_set_off`, desk talk as
/// [`desk_talk_read`] reads it.
pub fn asks_of_their_own(heard: &str, no_name_set_off: bool) -> bool {
    let asks = |part: &str| {
        let words = words_of(part);
        let rest = ASK_LEADS
            .iter()
            .filter(|lead| words.starts_with(&format!(" {lead} ")))
            .max_by_key(|lead| lead.len())
            .map_or(words.as_str(), |lead| &words[lead.len() + 1..]);
        ASKS_OF_THEIR_OWN
            .iter()
            .any(|phrase| rest.starts_with(&format!(" {phrase} ")))
    };
    heard.contains('?')
        && heard.split([',', '.', ';', '!', '?']).any(asks)
        && !desk_talk_read(heard, no_name_set_off)
}

/// Whether a line let out only as the conversation going on is tied to the
/// lamp by its words: it refers back, shares a content word with what the
/// lamp last said or the line that was to (`said`), or asks the lamp a
/// question or for its own work with no sign of desk talk
/// ([`asks_the_lamp`]). The worker adds the lamp's question and its own
/// work.
pub fn tied(heard: &str, said: &[&str]) -> bool {
    tied_read(heard, said, false)
}

/// [`tied`], with `no_name_set_off` as [`desk_talk_read`] reads it.
pub fn tied_read(heard: &str, said: &[&str], no_name_set_off: bool) -> bool {
    refers_back(heard) || shares_a_word(heard, said) || asks_the_lamp_read(heard, no_name_set_off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_only() {
        assert!(on_for(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!on_for(value), "{value:?}");
        }
    }

    /// `held` is on and holds; `on` is on and only tells (#5008).
    #[test]
    fn held_is_on_and_holds() {
        assert!(on_for(Some("held")) && held_for(Some("held")));
        for value in [None, Some("on"), Some("off"), Some("HELD"), Some("hold")] {
            assert!(!held_for(value), "{value:?}");
        }
    }

    /// The asker's corrections over the lamp's answer (the Reviewer-lead's
    /// row condition on #8689) correct; desk talk opening "No," or saying
    /// "make it" further in does not.
    #[test]
    fn a_correction_of_what_was_asked_corrects() {
        for line in [
            "No, I meant Spain.",
            "No, not that one, the other story.",
            "Wait, make it about a dog instead.",
            "Make it shorter.",
            "Actually, change it to ten minutes.",
            "Sorry, I meant tomorrow.",
        ] {
            assert!(corrects(line), "{line}");
        }
        for line in [
            "No, it's fine, I'll do it later.",
            "We can't make it tonight.",
            "Don't stop now, you're almost done.",
            "Did you finish the report?",
            "",
        ] {
            assert!(!corrects(line), "{line}");
        }
    }

    /// A short reply to the lamp's question, not a room line of more words.
    #[test]
    fn a_short_reply_is_short() {
        for line in [
            "Spain.",
            "The second one.",
            "Yes please.",
            "Yeah, tell me more.",
            "Sure, go ahead with it.",
        ] {
            assert!(a_short_reply(line), "{line}");
        }
        for line in [
            "Don't stop now, you're almost done.",
            "Did you finish the report?",
            "Yeah, I'll call you back after lunch.",
            "",
        ] {
            assert!(!a_short_reply(line), "{line}");
        }
    }

    /// Sixth's row on #8689 (lamp-52e6, 26 Nov 2026): the asker's questions
    /// about the story the lamp is telling, said over it, ask about it by
    /// their form, with or without the "?" speech to text may leave off.
    /// The room's talk does not, nor a question of the room's own or of the
    /// one asked, nor one to a name.
    #[test]
    fn a_question_about_what_is_said_asks_about_it() {
        for line in [
            "Wait, what was the keeper's name?",
            "Hold on, why did she leave the village?",
            "Sorry, how old was he then?",
            "Wait, what's the fox called",
            "hold on why did she go",
            "And how many people live there?",
            "Was he the keeper?",
            "Um, did she find her way home?",
            "Who's the old man in the boat?",
        ] {
            assert!(asks_about_it(line), "{line}");
        }
        for line in [
            "We should stop at the store on the way home.",
            "Don't stop now, you're almost done.",
            "Oh, what a twist.",
            "Where's my phone?",
            "Wait, who wants coffee?",
            "Did you lock the car?",
            "Sorry, did you send the slides to Sam?",
            "Are you coming to lunch?",
            "Hey Helen, what time is the meeting?",
            "Was he",
            "",
        ] {
            assert!(!asks_about_it(line), "{line}");
        }
    }

    /// #5124's grace: `on` only, and a line begun from the answer's end to
    /// 3 s after it, never over the answer or with none played.
    #[test]
    fn the_grace_is_on_only_and_three_seconds_after_the_answer() {
        assert!(grace_for(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("held")] {
            assert!(!grace_for(value), "{value:?}");
        }
        let end = 20_000_000;
        assert!(in_grace(end, end));
        assert!(in_grace(end + 2_000_000, end), "c03, 2 s after");
        assert!(in_grace(end + 3_000_000, end));
        assert!(!in_grace(end + 3_000_001, end));
        assert!(!in_grace(end - 1, end), "over the answer");
        assert!(!in_grace(end, 0), "no answer played");
        assert!(!in_grace(0, end), "no start known");
    }

    /// #5124's caller seen speaking: `on` only.
    #[test]
    fn the_callers_face_speaking_is_on_only() {
        assert!(caller_speaking_for(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("held")] {
            assert!(!caller_speaking_for(value), "{value:?}");
        }
    }

    /// #3882's desk1 lines, after the lamp's Saigon answer, show no tie.
    #[test]
    fn desk_talk_after_an_answer_is_untied() {
        let said = [
            "Lamp, what's the weather in Saigon?",
            "It's sunny in Saigon, about thirty-three degrees.",
        ];
        for line in [
            "Did you send the slides to Sam yet?",
            "Not yet, I'll do it after lunch.",
            "Are you coming to the meeting at four?",
            "I think so, but I might be a bit late.",
            "Can you pass me the charger? The white one.",
        ] {
            assert!(!tied(line, &said), "{line}");
        }
    }

    /// Real follow-ups refer back or share a word, in English and
    /// Vietnamese.
    #[test]
    fn follow_ups_are_tied() {
        let said = [
            "Lamp, what's the weather in Saigon?",
            "It's sunny in Saigon, about thirty-three degrees.",
        ];
        for line in [
            "What about tomorrow?",
            "And what about tomorrow?",
            "Say that again.",
            "Sorry, can you say that last part again?",
            "Wait, what?",
            "What?",
            "Why is that?",
            "Tell me more.",
            "Stop.",
            "Is Saigon always this hot?",
            "Will it be sunny tomorrow too?",
            "How many degrees in Fahrenheit?",
            "Nói lại đi.",
            "Còn ngày mai thì sao?",
        ] {
            assert!(tied(line, &said), "{line}");
        }
    }

    /// Sixth's P2s on #4562: a wh-word or "tại sao"/"sao" alone in a short
    /// line, a short question opening "and"/"còn" with a new thing, and
    /// "what's"/"that's" read as "what"/"that". Nothing of the last answer
    /// is needed.
    #[test]
    fn short_questions_and_follow_ons_refer_back() {
        for line in [
            "Why?",
            "How come?",
            "When?",
            "Where is that?",
            "Who said?",
            "Tại sao?",
            "Sao vậy?",
            "And in Hanoi?",
            "And tomorrow?",
            "and in ho chi minh city?",
            "Còn Hà Nội?",
            "Còn thành phố Hồ Chí Minh?",
            "What's that?",
            "That's weird, why?",
            "What\u{2019}s it?",
        ] {
            assert!(refers_back(line), "{line}");
            assert!(tied(line, &[]), "{line}");
        }
        for line in [
            // Not a question, or too long to be a short follow-on.
            "And then I went home.",
            "And did you send the slides to Sam before the meeting?",
            "Còn sớm mà.",
            // A wh-word in a longer line is any sentence's.
            "When is the meeting with the design team?",
            "Not yet, I'll do it after lunch.",
            "That's the one I bought at the market last week.",
        ] {
            assert!(!refers_back(line), "{line}");
        }
    }

    /// Tests' P2 on #4562: a question asked of the one who knows, or an ask
    /// for the lamp's light, sound or words, is tied with no word of the
    /// answer; with a sign of desk talk it is not.
    #[test]
    fn questions_and_asks_of_the_lamp_are_tied() {
        let said = [
            "Lamp, what's the weather in Saigon?",
            "It's sunny in Saigon, about thirty-three degrees.",
        ];
        for line in [
            "Should I bring an umbrella?",
            "Do I need a jacket then?",
            "Should I take a jacket?",
            "Is it safe to go running?",
            "Is that hot for October?",
            "Can you check Hanoi instead?",
            "Make the light a bit warmer.",
            "Turn the light down please.",
            "Play some music.",
            "Tell me a joke.",
            "Please play something calm.",
            "Okay, tell me a joke.",
            "Bật nhạc đi.",
            "Em muốn nghe nhạc, bật nhạc đi.",
        ] {
            assert!(asks_the_lamp(line), "{line}");
            assert!(tied(line, &said), "{line}");
        }
        for line in [
            "Sam, should I bring an umbrella?",
            "Hey Sam, play some music.",
            "Should I bring an umbrella, you guys?",
            "Tell Sam the meeting moved to four.",
            "Anh Minh, bật nhạc đi.",
            "Mom, can you turn the light down?",
            // desk1's lines ask nothing of the lamp.
            "Did you send the slides to Sam yet?",
            "Are you coming to the meeting at four?",
            "Can you pass me the charger? The white one.",
            "Not yet, I'll do it after lunch.",
        ] {
            assert!(!asks_the_lamp(line), "{line}");
            assert!(!tied(line, &said), "{line}");
        }
        assert!(desk_talk("Hey Sam, play some music."));
        assert!(!desk_talk("Hey, play some music."));
        assert!(!desk_talk("Hey lamp, play some music."));
    }

    /// Tests' P3 on #4562: "wait", "stop", "more", "again" and "sorry" refer
    /// back only in a short line; in a longer one they are any sentence's.
    #[test]
    fn refer_back_words_tie_only_short_lines() {
        let said = [
            "Lamp, what's the weather in Saigon?",
            "It's sunny in Saigon, about thirty-three degrees.",
        ];
        for line in [
            "Sorry, did you send the slides to Sam?",
            "Wait for me at the door, I'm almost done.",
            "Can you do more of the report tonight?",
            "I'll be back again after lunch.",
        ] {
            assert!(!refers_back(line), "{line}");
            assert!(!tied(line, &said), "{line}");
        }
        for line in [
            "Wait, what?",
            "Tell me more.",
            "Stop.",
            "Sorry?",
            "Again?",
            "Khoan đã.",
        ] {
            assert!(refers_back(line), "{line}");
        }
    }

    /// Sixth's P3 on #4562: a word ties to another of its stem or that it
    /// begins, not only by a plural's `s`, and "glasses" is "glass".
    #[test]
    fn words_tie_by_a_shared_stem_or_a_prefix() {
        for (one, other) in [
            ("sun", "sunny"),
            ("rain", "rainy"),
            ("hot", "hotter"),
            ("hot", "hottest"),
            ("glasses", "glass"),
            ("boxes", "box"),
            ("cities", "city"),
            ("degrees", "degree"),
            ("forecast", "forecasting"),
            ("rain", "rainfall"),
        ] {
            assert!(shares_a_word(one, &[other]), "{one} {other}");
            assert!(shares_a_word(other, &[one]), "{other} {one}");
        }
        assert_eq!(stem("glasses"), "glass");
        assert_eq!(stem("sunny"), "sun");
        assert_eq!(stem("hotter"), "hot");
        assert_eq!(stem("rainy"), "rain");
        // A short word is no part of a longer one; Vietnamese is not
        // stemmed as English.
        for (one, other) in [("car", "card"), ("son", "song"), ("sam", "saigon")] {
            assert!(!shares_a_word(one, &[other]), "{one} {other}");
        }
        // Nor a word a letter longer (Sixth's row on #8689): "store" is no
        // form of "story" ("stor").
        for (one, other) in [("store", "story"), ("plane", "plan"), ("start", "star")] {
            assert!(!shares_a_word(one, &[other]), "{one} {other}");
            assert!(!shares_a_word(other, &[one]), "{other} {one}");
        }
        assert!(!tied(
            "We should stop at the store on the way home.",
            &["Tell me a long story about a fox."]
        ));
        assert_eq!(stem("ngày"), "ngày");
        assert!(tied(
            "Will it be this hot again?",
            &["It's hotter than yesterday."]
        ));
        assert!(!tied(
            "Did you send the slides to Sam yet?",
            &["It's sunny in Saigon, about thirty-three degrees."]
        ));
    }

    /// #5110: `talk_day-6`'s thank-you and `talk_day-5`'s "That's a good
    /// idea." reply to what was just said; a thanks to someone by name, or
    /// with desk talk, does not.
    #[test]
    fn replies_open_with_thanks_or_taking_up_the_idea() {
        for line in [
            "Thanks. You're a good listener.",
            "Thank you, that was nice.",
            "Okay, thanks a lot.",
            "Oh, that makes sense.",
            "That's a good idea. Any tips to sleep better tonight?",
            "Sounds good, I'll try it.",
            "Thanks, I'll try that.",
            "Thanks Lamp.",
            "Cảm ơn nhé.",
            "Perfect. I'll try that on Saturday.",
            "Okay, I'll try that tonight.",
        ] {
            assert!(replies_to_the_lamp(line, false), "{line}");
        }
        for line in [
            "Thanks Sam, I'll send it after lunch.",
            "Thanks, Linh.",
            "Sam, thanks for the coffee.",
            "Thanks, you guys.",
            "No thanks.",
            "I'm thankful it's Friday.",
            "Did you send the slides to Sam yet?",
            "Not yet, I'll do it after lunch.",
            "Perfect, Sam.",
            "I'll try the new place on Saturday.",
        ] {
            assert!(!replies_to_the_lamp(line, false), "{line}");
        }
    }

    /// The first builder's 01:23 ruling on #5400 (6 Nov): every talk_*
    /// follow-up question ties right after the lamp's answer, and so do
    /// phrasings the kit never plays; a question of the addressee's own
    /// doings, to many, to a name, or no question at all does not.
    #[test]
    fn a_question_right_after_the_answer() {
        for line in [
            "Maybe. What would you do?",
            "That's a good idea. Any tips to sleep better tonight?",
            "Ooh, that sounds nice. How long does it take?",
            "And what do I need to buy for it?",
            "Hmm, I don't have coconut milk. What can I use instead?",
            "She loves hiking. Any ideas for the two of us?",
            "Nice. And what was my sister's name again?",
            "Is that enough?",
            "How about you?",
            "Did you think about it?",
            "Where do I get them?",
            "Really? Even in winter?",
            "What's your take?",
            "So would you recommend it?",
            "Is that enough？",
            "Do you know how long it takes?",
            "Do you have a recipe for that?",
            "That's your best one. How long does it take?",
            "How long does your recipe take?",
            "Nice. And what was your sister's name again?",
        ] {
            assert!(asks_right_after(line, false), "{line}");
        }
        for line in [
            "Did you send the slides to Sam yet?",
            "Are you coming to the meeting at four?",
            "Can you pass me the charger? The white one.",
            "Would you grab me a coffee?",
            "Have you seen my keys?",
            "So will you be at lunch?",
            "Okay, could you close the door?",
            "Sam, what do you think?",
            "What do you think, you guys?",
            "And you all?",
            "Should I bring an umbrella, you guys?",
            "I think you're right.",
            "What would you do.",
        ] {
            assert!(!asks_right_after(line, false), "{line}");
        }
    }

    /// #5110 (lamp-52e6, 5 Nov 00:07): a word set off at a line's start
    /// that is no one's name, as the worker reads it, is no desk talk, and
    /// the line's words tie it; its other signs of desk talk stand.
    #[test]
    fn a_set_off_word_that_is_no_name_ties_by_the_words() {
        let said = [
            "Lamp, what time is it in London?",
            "Twenty-seven past ten at night in London, still Saturday.",
        ];
        for line in [
            "Ma'am, tell me a joke.",
            "Ma'am, I'm going out later. Do I need an umbrella?",
            "Look, tell me a joke.",
        ] {
            assert!(opens_with_a_set_off_name(line), "{line}");
            assert!(desk_talk(line) && !tied(line, &said), "{line}");
            assert!(!desk_talk_read(line, true), "{line}");
            assert!(tied_read(line, &said, true), "{line}");
        }
        for line in [
            "Ma'am, did you send the slides to Sam yet?",
            "Look, hey Sam, play some music.",
            "Look, tell Sam the meeting moved to four.",
        ] {
            assert!(!tied_read(line, &said, true), "{line}");
        }
        for line in [
            "Okay, tell me a joke.",
            "Lamp, tell me a joke.",
            "Tell me a joke.",
        ] {
            assert!(!opens_with_a_set_off_name(line), "{line}");
        }
    }

    /// #5110 (Seventh, lamp-52e6, 5 Nov 08:07, sw5008f): `talk_sis-3`,
    /// "Nice. And what was my sister's name again?", asks the lamp what it
    /// knows of the person's own, after an answer sharing no word with it,
    /// and was held as untied. A question of what or who the speaker's own
    /// is or was asks the one who knows them; one about the one asked
    /// ("your"), of where a thing is, a statement, or one with desk talk
    /// does not. Only `held` reads it: `tied`, as `on` reads it, is
    /// unchanged.
    #[test]
    fn a_question_of_the_speakers_own_asks_the_lamp() {
        let said = [
            "What should I cook tonight?",
            "Try a warm noodle soup with ginger.",
        ];
        for line in [
            "Nice. And what was my sister's name again?",
            "What was my sister's name again?",
            "What's my sister's name?",
            "What is my wifi password?",
            "Who was my doctor again?",
            "Okay, what were my plans for Saturday?",
            "Can you please... what's my sister's name?",
        ] {
            assert!(asks_of_their_own(line, false), "{line}");
        }
        assert!(!tied("Nice. And what was my sister's name again?", &said));
        for line in [
            "What was your sister's name again?",
            "Where's my charger?",
            "Sam, what was my sister's name again?",
            "What was my sister's name again, you guys?",
            "Hey Sam, what's my sister's name?",
            "My sister's name was hard to spell.",
            "What was my sister's name, I forget.",
            "Did you send the slides to Sam yet?",
            "What time is my meeting?",
        ] {
            assert!(!asks_of_their_own(line, false), "{line}");
        }
        // A set-off word the rule reads as no one's name is the lamp's.
        let line = "Ma'am, what was my sister's name again?";
        assert!(!asks_of_their_own(line, false) && asks_of_their_own(line, true));
    }
}
