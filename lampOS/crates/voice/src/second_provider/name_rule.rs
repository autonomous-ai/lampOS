//! Which hearings of the lamp's name are calls, by their sound and by what
//! the speech to text wrote (`LAMP_NAME_WORDS=on`, #9697; only with
//! `LAMP_SIMPLE_CALL`). The rule as the PM froze it on 8 Dec 2026 (#9697,
//! comment 7490995218), in its form for the shipped head (C1). Nothing here
//! keeps or writes a word: a read is reduced to an [`Opening`] at once, and
//! the journal's lines are made of classes, counts and scores.
//!
//! A hearing is a call when any of these holds ([`decide`]):
//! - **sure**: its score is [`Bars::sure`] (0.999) or more;
//! - **the line's words**: the line it falls in opens with hey/hi/hello and
//!   Lamp/Lam/Lamb, one filler word before allowed, and it scored
//!   [`Bars::line`] (0.1) or more;
//! - **a vowel-only word and the name** open the line ("A lamp", "Hey" heard
//!   as "Eh"), and it scored [`Bars::vowel`] (0.5) or more;
//! - **a second read of the wake segment alone**, for a score of
//!   [`Bars::segment`] (0.3) or more: it opens as either of the two above;
//!   or it opens with a greeting and the score is [`Bars::greeting`] (0.7)
//!   or more; or it holds one or two words and the score is [`Bars::short`]
//!   (0.8) or more; or its first two words are nearly the call, within
//!   two letters of it ([`NEAR_EDITS`]), and the score is [`Bars::near`]
//!   (off unless set) or more.
//!
//! Never a call: either read opening with "OK Lamp". A hearing at lamp-name's
//! own bar that passes none of these is no longer a call.
//!
//! Why these: on lamp-52e6's recording of the 800 held-out plays (30 Nov)
//! the product's bar alone heard 344 of 400 calls and woke 6.1 times an hour
//! of public talk; this rule on the same head heard 367 and woke 0.87 times
//! an hour (the PM's stand-in table in that comment).

/// The switch, in the second worker's environment: `on` exactly.
pub const ENVIRONMENT: &str = "LAMP_NAME_WORDS";
/// The rule's bars, in [`Bars`]' order, comma-separated: six, or seven with
/// [`Bars::near`].
pub const BARS_ENVIRONMENT: &str = "LAMP_NAME_WORDS_BARS";

/// Two more steps of the rule, off unless set: `shadow` journals what they
/// would rule beside the rule's own line and changes nothing; `on` rules by
/// them ([`More`], [`decide_more`], [`Ruled::whole`]). Read with the rule
/// on only.
pub const MORE_ENVIRONMENT: &str = "LAMP_NAME_WORDS_MORE";

/// A late hearing ruled too, off unless set: `on` exactly. Read with the
/// rule on only. A hearing whose wake segment begins past its line's window
/// ([`LINE_AFTER_US`] after its first sound) and within the line's own sound
/// is ruled as a line of its own, anchored at that segment: its score is its
/// own window's best and its words its own segment's second read, never the
/// line's, which open with something else ([`Ruled::rule_late`]). Without
/// it such a hearing is ruled by nothing: lamp-dbda's play 128 on 9 Dec,
/// "Hey Lamp" at 0.914 3.5 s into a line begun before it, was held with no
/// rule's line, and 4 more such hearings in the same hour were never ruled
/// (#9697).
pub const LATE_ENVIRONMENT: &str = "LAMP_NAME_WORDS_LATE";

/// [`LATE_ENVIRONMENT`]'s three values. `shadow` rules a late hearing and
/// says so as `path=late shadow`, never acting: the line waits for nothing
/// more and its ruling stands ([`Ruled::shadow_late`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateRule {
    Off,
    Shadow,
    On,
}

impl LateRule {
    /// From [`LATE_ENVIRONMENT`]'s value: `shadow` or `on` exactly; anything
    /// else, unset included, is off.
    pub fn from(value: Option<&str>) -> Self {
        match value {
            Some("on") => Self::On,
            Some("shadow") => Self::Shadow,
            _ => Self::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Shadow => "shadow",
            Self::On => "on",
        }
    }
}

/// With the two more steps, a line whose own words open with a greeting and
/// another name is a call from this score ([`Path::LineAnother`]).
///
/// Why 0.95 (the first builder's offline replay of lamp-dbda's 800 held-out
/// plays and the played meeting of 7 to 8 Dec, #9697, tuned on 13 voices and
/// read on the other 14): with the hearing's score over its whole line, it
/// heard 192 of the held-out 209 calls against 189 with neither step (near
/// at 0.9, `LAMP_HEARD_CALL_TAKES_NEXT_LINE` on, quiet `0.999,0.8,-10`), opened
/// 2 more of the 206 non-call plays (13 against 11, both of another name
/// after a greeting), and nothing in the meeting's 0.99 h. On the base alone
/// (quiet `-5`), at 0.9 it heard the same calls as at 0.95 and opened one
/// non-call play more.
pub const ANOTHER_BAR: f32 = 0.95;

/// A hearing from this score is a call when its line's own words are
/// [`HIGH_WORDS_LEAST`] or more and open neither with a greeting and
/// another name nor with no words ([`Path::LineHigh`]); with the rule on,
/// no switch of its own.
///
/// Why (#9697, 11 Dec): on lamp-dbda's DAY yw under C1, the words rule
/// lost 4 calls the product's own 0.9 bar heard (C0); 2 of them, at 0.998
/// and 0.996, were `other` lines of 13 and 6 words, under the sure bar of
/// 0.999. Why 0.99, not 0.93 (Tests + Etc, c7609364693): at 0.93 the same
/// cell called a third of yw's (0.939) but opened 2 floor and non-call
/// plays off the neighbour's video loop (0.941, 0.984) and 5 on it (0.930
/// to 0.989, talk in a video); every one of those is under 0.99, so here it
/// opens none of the rows read (Thu w and w2's floor, DAY yw's, Wed c's
/// 100 and 8 Dec's 400 non-call plays, 1.63 h of talk), and Thursday's
/// misses gain nothing. Fitted on those rows, so the next legs are its
/// first fresh read.
/// It is [`Bars::high`] unless `LAMP_NAME_WORDS_BARS` gives an eighth bar.
pub const HIGH_WORDS_BAR: f32 = 0.99;
/// [`HIGH_WORDS_BAR`]'s least words in the line's own read, fillers too.
pub const HIGH_WORDS_LEAST: usize = 3;

/// Whether the two more steps rule, are only journalled, or are off; or
/// only the first rules, the whole line's score, without the second, a
/// greeting and another name (`Whole`, #9697: on LATE-NOW 3's talk legs
/// the second made the one off-loop would-call, ud's request 219).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum More {
    Off,
    Shadow,
    On,
    Whole,
}

impl More {
    /// From [`MORE_ENVIRONMENT`]'s value: `shadow`, `on` or `whole`
    /// exactly; anything else, unset included, is off.
    pub fn from(value: Option<&str>) -> Self {
        match value {
            Some("on") => Self::On,
            Some("shadow") => Self::Shadow,
            Some("whole") => Self::Whole,
            _ => Self::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Shadow => "shadow",
            Self::On => "on",
            Self::Whole => "whole",
        }
    }

    /// Whether its ruling is the line's: `on` or `whole`.
    pub fn rules(self) -> bool {
        matches!(self, Self::On | Self::Whole)
    }

    /// Whether a greeting and another name is a call from
    /// [`ANOTHER_BAR`] in its ruling, said or ruled: all but `whole`.
    pub fn another(self) -> bool {
        self != Self::Whole
    }
}

/// The three openings a call is written with, given to the speech to text
/// as key terms when the switch is on.
pub const KEY_TERMS: [&str; 3] = ["Hey Lamp", "Hi Lamp", "Hello Lamp"];

/// The second read's sound: from this long before a hearing's start…
pub const SEGMENT_BEFORE_US: u64 = 1_400_000;
/// …to this long after it.
pub const SEGMENT_AFTER_US: u64 = 450_000;

/// Whether the switch is on, from its value.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The score bars of the rule's paths. A path with no bar is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bars {
    /// Sure by sound alone.
    pub sure: Option<f32>,
    /// With the line's words opening as the call.
    pub line: Option<f32>,
    /// With the line opening with a vowel-only word and the name.
    pub vowel: Option<f32>,
    /// For a second read of the wake segment at all.
    pub segment: Option<f32>,
    /// With the segment's read opening with a greeting.
    pub greeting: Option<f32>,
    /// With the segment's read holding one or two words.
    pub short: Option<f32>,
    /// With the segment's read opening nearly as the call
    /// ([`Opening::near`]). The seventh bar: off unless given.
    ///
    /// Why the segment, and why 0.9 on the lamp run (the first builder's
    /// offline replay of lamp-dbda's 800 plays and the played meeting of 8
    /// Dec, #9697): at 0.9 on the segment's read it adds 4 calls of 400, no
    /// non-call play and nothing in the meeting's 0.99 h; on the line's own
    /// read, or at lower bars, it opens plays of another name after a
    /// greeting (up to 39 more), so neither is offered.
    pub near: Option<f32>,
    /// [`Path::LineHigh`]'s: a line of [`HIGH_WORDS_LEAST`] words or more,
    /// not of another name, from this score. The eighth bar: unless given,
    /// [`HIGH_WORDS_BAR`]; `off` takes the path away.
    ///
    /// Why settable (#9697, 12 Dec): on GOAL-RUN 1's yw, 3 calls heard at
    /// 0.920 to 0.963 were refused on `other` words. On nine talk sets 0.95
    /// opens no line, as 0.97 does, and brings back two of them (the PM's
    /// c7643221012, on Quiet's c7643154773). A live off-rhythm open on talk
    /// sends it back to 0.99: a setting, not a build.
    pub high: Option<f32>,
}

impl Bars {
    /// The bars as the rule was frozen on the stand-in (#9697, 8 Dec).
    pub const FROZEN: Self = Self {
        sure: Some(0.999),
        line: Some(0.1),
        vowel: Some(0.5),
        segment: Some(0.3),
        greeting: Some(0.7),
        short: Some(0.8),
        near: None,
        high: Some(HIGH_WORDS_BAR),
    };

    /// The bars unless set: the frozen ones without the second read's two
    /// loose paths. On lamp-dbda's own recording of 8 Dec (the 800 held-out
    /// plays and the meeting twice, 1.78 h of talk) all four calls the
    /// frozen rule opened in the meeting came from those two: a greeting at
    /// 0.7 (2) and one or two words at 0.8 (2). Without them it opened 1
    /// call in the 1.78 h.
    pub const DEFAULT: Self = Self {
        greeting: None,
        short: None,
        ..Self::FROZEN
    };

    /// The bars from [`BARS_ENVIRONMENT`]'s value: six of them,
    /// `sure,line,vowel,segment,greeting,short`, or seven with `near` last,
    /// or eight with `high` after it, each a score from 0.05 to 1 or `off`.
    /// Six leave `near` off, as before it was a bar; six or seven leave
    /// `high` at [`HIGH_WORDS_BAR`]. Unset: [`Self::DEFAULT`]. Anything else
    /// is refused whole, and the default ones stand.
    pub fn from(value: Option<&str>) -> Result<Self, &'static str> {
        let Some(value) = value else {
            return Ok(Self::DEFAULT);
        };
        let bars: Vec<Option<f32>> = value
            .split(',')
            .map(|bar| match bar.trim() {
                "off" => Ok(None),
                score => score
                    .parse::<f32>()
                    .ok()
                    .filter(|score| (0.05..=1.0).contains(score))
                    .map(Some)
                    .ok_or("a bar is a score from 0.05 to 1, or off"),
            })
            .collect::<Result<_, _>>()?;
        let (six, near, high) = match bars.len() {
            8 => (&bars[..6], bars[6], bars[7]),
            7 => (&bars[..6], bars[6], Some(HIGH_WORDS_BAR)),
            _ => (&bars[..], None, Some(HIGH_WORDS_BAR)),
        };
        let [sure, line, vowel, segment, greeting, short] = six[..] else {
            return Err("not six bars, seven or eight");
        };
        Ok(Self {
            sure,
            line,
            vowel,
            segment,
            greeting,
            short,
            near,
            high,
        })
    }

    /// The lowest score any path reads: lamp-name's `--steps` must be at it
    /// or under for the rule to see those hearings. None with every path off.
    pub fn lowest(&self) -> Option<f32> {
        [self.sure, self.line, self.vowel, self.segment]
            .into_iter()
            .flatten()
            .reduce(f32::min)
    }

    /// The bars as the journal says them.
    pub fn told(&self) -> String {
        let told = |bar: Option<f32>| bar.map_or("off".to_owned(), |score| score.to_string());
        format!(
            "sure={} line={} vowel={} segment={} greeting={} short={} near={} high={}",
            told(self.sure),
            told(self.line),
            told(self.vowel),
            told(self.segment),
            told(self.greeting),
            told(self.short),
            told(self.near),
            told(self.high)
        )
    }
}

/// Whether `score` is at `bar`: never at one that is off.
fn at(score: f32, bar: Option<f32>) -> bool {
    bar.is_some_and(|bar| score >= bar)
}

const GREETINGS: [&str; 3] = ["hey", "hi", "hello"];
const NAMES: [&str; 2] = ["lamp", "lamps"];
const NEAR_NAMES: [&str; 4] = ["lam", "lamb", "lamm", "lambs"];
/// Said before a call and no part of it; any number of them.
const FILLERS: [&str; 8] = ["um", "uh", "oh", "so", "well", "hmm", "er", "ah"];
/// The skeletons of the one more word a call may have before its greeting
/// ("okay", "and", "right", "so", "well", "a"…).
const FILLER_SKELETONS: [&str; 10] = ["k", "m", "_", "s", "wl", "n", "nd", "rt", "lrt", "kk"];
/// The call's three openings, joined: what [`Opening::near`] is counted
/// against.
const OPENINGS: [&str; 3] = ["heylamp", "hilamp", "hellolamp"];
/// A read's first two words are nearly the call within this many letter
/// edits of one of [`OPENINGS`], and of them at most [`NEAR_LETTERS`] count.
pub const NEAR_EDITS: usize = 2;
const NEAR_LETTERS: usize = 12;
/// The skeletons of the name as it is written: Lamp, Lam, Lamb.
const NAME_SKELETONS: [&str; 3] = ["lmp", "lm", "lmb"];

/// What a read began with, by class. Never the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    GreetingLamp,
    GreetingLamOrLamb,
    OkLamp,
    GreetingAnotherName,
    Other,
    NoWords,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GreetingLamp => "greeting_lamp",
            Self::GreetingLamOrLamb => "greeting_lam_or_lamb",
            Self::OkLamp => "ok_lamp",
            Self::GreetingAnotherName => "greeting_another_name",
            Self::Other => "other",
            Self::NoWords => "no_words",
        }
    }
}

/// What a read's words open with: flags and a count, as the lamp-side probe
/// of 7 Dec classed them (`stt_openings`), which the rule was frozen on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    pub class: Class,
    /// How many words the read holds, fillers too.
    pub words: usize,
    /// Its first word after the fillers is hey, hi or hello.
    pub greeting_first: bool,
    /// The call's own words open it: a greeting and the name, at most one
    /// filler word before them.
    pub calls: bool,
    /// A vowel-only word and the name open it.
    pub vowel_and_name: bool,
    /// Its first two words after the fillers are nearly the call: their
    /// letters joined are within [`NEAR_EDITS`] edits of one of
    /// [`OPENINGS`] ("Hay lamp", "Hey lump"), and it is not of a class with
    /// a tier of its own (the call as written, or "OK Lamp").
    pub near: bool,
}

/// The Levenshtein distance between two words of ASCII letters.
fn distance(from: &str, to: &str) -> usize {
    let to = to.as_bytes();
    let mut row: Vec<usize> = (0..=to.len()).collect();
    for (i, a) in from.bytes().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in to.iter().enumerate() {
            let next = (diagonal + usize::from(a != *b))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[to.len()]
}

/// How many letter edits `rest`, a read's words after its fillers, is from
/// the call: the letters a to z of its first two words, joined, at most
/// [`NEAR_LETTERS`] of them, against the nearest of [`OPENINGS`]. None with
/// no word (the lamp-side probe's `opening_distance`, 99 there).
fn edits_from_the_call(rest: &[String]) -> Option<usize> {
    if rest.is_empty() {
        return None;
    }
    let joined: String = rest
        .iter()
        .take(2)
        .flat_map(|token| token.chars())
        .filter(char::is_ascii_lowercase)
        .take(NEAR_LETTERS)
        .collect();
    OPENINGS.iter().map(|to| distance(&joined, to)).min()
}

/// Lower-case words of a-z and apostrophes; everything else parts them.
fn tokens(words: &str) -> Vec<String> {
    let plain: String = words
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'a'..='z' | '\'' => c,
            '\u{2019}' => '\'',
            _ => ' ',
        })
        .collect();
    plain
        .split_whitespace()
        .map(|token| token.trim_matches('\'').to_owned())
        .filter(|token| !token.is_empty())
        .collect()
}

/// A token's consonant skeleton: its letters without a, e, i, o, u, y and
/// w, and without h unless it is the first; a repeated letter once; at most
/// 4 of them. `-` for no token, `_` for a token that leaves none.
fn skeleton(token: Option<&String>) -> String {
    let Some(token) = token else {
        return "-".to_owned();
    };
    let mut kept = String::new();
    let letters = token.chars().filter(char::is_ascii_lowercase);
    for (index, letter) in letters.enumerate() {
        if !"aeiouyw".contains(letter) && (letter != 'h' || index == 0) && !kept.ends_with(letter) {
            kept.push(letter);
        }
    }
    kept.truncate(4);
    if kept.is_empty() {
        kept.push('_');
    }
    kept
}

/// What `words`, a read as the speech to text wrote it, opens with.
pub fn opening(words: &str) -> Opening {
    let all = tokens(words);
    let fillers = all
        .iter()
        .take_while(|token| FILLERS.contains(&token.as_str()))
        .count();
    let rest = &all[fillers..];
    let is = |set: &[&str], token: Option<&String>| {
        token.is_some_and(|token| set.contains(&token.as_str()))
    };
    let greeting_first = is(&GREETINGS, rest.first());
    let class = if all.is_empty() {
        Class::NoWords
    } else if greeting_first && is(&NAMES, rest.get(1)) {
        Class::GreetingLamp
    } else if greeting_first && is(&NEAR_NAMES, rest.get(1)) {
        Class::GreetingLamOrLamb
    } else if is(&["ok", "okay"], rest.first()) && is(&NAMES, rest.get(1)) {
        Class::OkLamp
    } else if greeting_first && rest.len() > 1 {
        Class::GreetingAnotherName
    } else {
        Class::Other
    };
    Opening::of(
        class,
        all.len(),
        greeting_first,
        rest.iter().take(3).any(|token| is(&NAMES, Some(token))),
        &skeleton(rest.first()),
        &skeleton(rest.get(1)),
    )
    .edits(edits_from_the_call(rest))
}

impl Opening {
    /// An opening from what the probe's rows hold of a read: its class, its
    /// word count, whether a greeting is first, whether "Lamp" is among the
    /// first three words, and the first two words' skeletons, all after the
    /// fillers.
    pub fn of(
        class: Class,
        words: usize,
        greeting_first: bool,
        name_in_first_three: bool,
        first: &str,
        second: &str,
    ) -> Self {
        let calls = matches!(class, Class::GreetingLamp | Class::GreetingLamOrLamb)
            || (FILLER_SKELETONS.contains(&first)
                && matches!(second, "h" | "hl")
                && name_in_first_three);
        Self {
            class,
            words,
            greeting_first,
            calls,
            vowel_and_name: first == "_" && NAME_SKELETONS.contains(&second),
            near: false,
        }
    }

    /// With how many letter edits its first two words are from the call
    /// ([`edits_from_the_call`]): nearly the call at [`NEAR_EDITS`] or
    /// fewer, unless its class has a tier of its own.
    pub fn edits(mut self, edits: Option<usize>) -> Self {
        self.near = edits.is_some_and(|edits| edits <= NEAR_EDITS)
            && !matches!(
                self.class,
                Class::GreetingLamp | Class::GreetingLamOrLamb | Class::OkLamp
            );
        self
    }
}

/// The path a hearing is a call by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Sure,
    Line,
    LineVowel,
    Segment,
    SegmentGreeting,
    SegmentShort,
    SegmentNear,
    /// With [`MORE_ENVIRONMENT`] on: the line's own words open with a
    /// greeting and another name, from [`ANOTHER_BAR`].
    LineAnother,
    /// From [`HIGH_WORDS_BAR`], a line of [`HIGH_WORDS_LEAST`] words or
    /// more not opening with a greeting and another name.
    LineHigh,
    /// From [`UNREAD_KEEPS_FROM`], lamp-name's own bar: a hearing no other
    /// path took whose second read came back late or failed
    /// ([`unread_keeps`]).
    Unread,
}

impl Path {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sure => "sure",
            Self::Line => "line",
            Self::LineVowel => "line_vowel",
            Self::Segment => "segment",
            Self::SegmentGreeting => "segment_greeting",
            Self::SegmentShort => "segment_short",
            Self::SegmentNear => "segment_near",
            Self::LineAnother => "line_another",
            Self::LineHigh => "line_high",
            Self::Unread => "unread",
        }
    }
}

/// Why a hearing is no call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A read opened with "OK Lamp".
    OkLamp,
    /// No path held.
    NoPath,
    /// The voice took no line for it: no hearing opens a call without one,
    /// at any score.
    NoLine,
}

impl Refused {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OkLamp => "ok_lamp",
            Self::NoPath => "no_path",
            Self::NoLine => "no_line",
        }
    }
}

/// The rule on one hearing: its score, what the line's own words open with
/// (`line`; None when no line's words are back) and what a second read of
/// its wake segment opens with (`segment`; None when there is none, or it
/// came late or failed).
///
/// The first of these that holds decides, and only the last reads the
/// second read (the first builder's ruling on #9732, from lamp-dbda's 800
/// plays of 8 Dec: the second read said "OK Lamp" for 0 of the 297 lines
/// whose own words opened with the call, and for 1 of the 120 sure
/// hearings, a real call):
///
/// 1. the line's own words open with "OK Lamp": never a call;
/// 2. sure by its score: a call;
/// 3. the line's own words open with the call, or with a vowel-only word
///    and the name, each from its bar: a call;
/// 4. the second read, for a score from the segment's bar: "OK Lamp" there
///    is no call; opening as the call is one, and so are its two loose
///    paths when their bars are set; and last, opening nearly as the call
///    ([`Opening::near`]) from [`Bars::near`], off unless set. That one is
///    of the second read only, never of the line's own words;
/// 5. from [`HIGH_WORDS_BAR`], a line of [`HIGH_WORDS_LEAST`] words or more
///    not opening with a greeting and another name ([`Path::LineHigh`]):
///    a call. Its line waits for the second read, as one ruled at 4 does.
pub fn decide(
    score: f32,
    line: Option<&Opening>,
    segment: Option<&Opening>,
    bars: &Bars,
) -> Result<Path, Refused> {
    if let Some(decided) = decided_by_the_line(score, line, bars) {
        return decided;
    }
    if let Some(segment) = segment
        && at(score, bars.segment)
    {
        if segment.class == Class::OkLamp {
            return Err(Refused::OkLamp);
        }
        if segment.calls || segment.vowel_and_name {
            return Ok(Path::Segment);
        }
        if at(score, bars.greeting) && segment.greeting_first {
            return Ok(Path::SegmentGreeting);
        }
        if at(score, bars.short) && (1..=2).contains(&segment.words) {
            return Ok(Path::SegmentShort);
        }
        if at(score, bars.near) && segment.near {
            return Ok(Path::SegmentNear);
        }
    }
    // Last, the line's own words again: many of them, high, and not of
    // another name. After the second read, so its "OK Lamp" still refuses.
    if line.is_some_and(|line| high_words(score, line, bars)) {
        return Ok(Path::LineHigh);
    }
    Err(Refused::NoPath)
}

/// [`decide`] with the two more steps ([`MORE_ENVIRONMENT`]): `score` is
/// the hearing's best over its whole line ([`Ruled::whole`]), not over its
/// first 2.5 s only; and when [`decide`] finds no path, a line whose own
/// words open with a greeting and another name is a call from
/// [`ANOTHER_BAR`], unless the second read opens with "OK Lamp". Every
/// other ruling is [`decide`]'s own, in its own order: a sure score or the
/// line's own words still rule before the second read is looked at.
/// `ruling` from [`decide_more`] on the whole line's `whole` score, but a
/// [`Path::LineHigh`] call stands only if the hearing in the line's own
/// window (`start`) holds it: the whole line's best is any step anywhere in
/// it, and on a meeting's long lines a 0.95 step somewhere opened talk
/// (Quiet's c7647930440: gd 2 and gm 1 at 0.95 under `whole`). Otherwise
/// no path, as with MORE unset.
pub fn line_high_on_its_window(
    ruling: Result<Path, Refused>,
    start: Option<f32>,
    line: Option<&Opening>,
    bars: &Bars,
) -> Result<Path, Refused> {
    match ruling {
        Ok(Path::LineHigh)
            if !start
                .is_some_and(|start| line.is_some_and(|line| high_words(start, line, bars))) =>
        {
            Err(Refused::NoPath)
        }
        ruling => ruling,
    }
}

pub fn decide_more(
    score: f32,
    line: Option<&Opening>,
    segment: Option<&Opening>,
    bars: &Bars,
    another: bool,
) -> Result<Path, Refused> {
    match decide(score, line, segment, bars) {
        Err(Refused::NoPath)
            if another
                && score >= ANOTHER_BAR
                && line.is_some_and(|line| line.class == Class::GreetingAnotherName) =>
        {
            if segment.is_some_and(|segment| segment.class == Class::OkLamp) {
                Err(Refused::OkLamp)
            } else {
                Ok(Path::LineAnother)
            }
        }
        decided => decided,
    }
}

/// The journal's line for what the two more steps would rule on a line
/// ruled without them ([`More::Shadow`]): their ruling, the score over the
/// whole line, and the rule's own call. No words.
///
/// `ruled` is None when the rule had no step in the line's window to rule
/// on (it said no call), and the line's whole had one.
pub fn more_shadowed(
    request: u64,
    more: Result<Path, Refused>,
    whole: f32,
    ruled: Option<Result<Path, Refused>>,
) -> String {
    let said = |ruling: Result<Path, Refused>| match ruling {
        Ok(path) => format!("call path={}", path.as_str()),
        Err(refused) => format!("no call path={}", refused.as_str()),
    };
    format!(
        "lamp-voice second: request {request}: name words more shadow: would be {} score_whole={whole:.3}; ruled {} ({MORE_ENVIRONMENT})",
        said(more),
        ruled.map_or_else(|| "no call path=no_steps".to_owned(), said)
    )
}

/// What the score and the line's own words decide with no second read
/// ([`decide`]'s 1 to 3): None when only the second read can make it a
/// call. A line so decided waits for no second read and ignores one.
pub fn decided_by_the_line(
    score: f32,
    line: Option<&Opening>,
    bars: &Bars,
) -> Option<Result<Path, Refused>> {
    if line.is_some_and(|line| line.class == Class::OkLamp) {
        return Some(Err(Refused::OkLamp));
    }
    if at(score, bars.sure) {
        return Some(Ok(Path::Sure));
    }
    let line = line?;
    if at(score, bars.line) && line.calls {
        return Some(Ok(Path::Line));
    }
    if at(score, bars.vowel) && line.vowel_and_name {
        return Some(Ok(Path::LineVowel));
    }
    None
}

/// lamp-name's own bar (`deploy/product/lamp-name.service` `--least 0.9`):
/// from it, a hearing keeps its call when its second read was late or
/// failed ([`unread_keeps`]).
pub const UNREAD_KEEPS_FROM: f32 = 0.9;

/// `ruling` as it stands, but a hearing at `score` from [`UNREAD_KEEPS_FROM`]
/// that no path took ([`Refused::NoPath`]) and whose second read never
/// came is a call by [`Path::Unread`]: late or failed, or wanted
/// ([`reads_the_segment`]) and never sent (its segment's sound not whole
/// when the line was ruled, or too short to read). A read that never came
/// is no evidence against the hearing, so a call lamp-name takes on its
/// own is never lost to the read's machinery. A read that came back and
/// said something else still refuses, and so does "OK Lamp" (Reviewer 3's
/// two P2s on #10175, the first taken by the PM), and so does a line whose
/// own words open with a greeting and another name (`line`): that is a
/// call to someone else, heard, not a read missing (the neighbour's "Hey
/// Sam", which `line_high` never takes either).
pub fn unread_keeps(
    ruling: Result<Path, Refused>,
    score: f32,
    read: &Read,
    line: Option<&Opening>,
    bars: &Bars,
) -> Result<Path, Refused> {
    if line.is_some_and(|line| line.class == Class::GreetingAnotherName) {
        return ruling;
    }
    let never_came = match read {
        Read::Late | Read::Failed => true,
        Read::None => reads_the_segment(score, bars),
        Read::Back(_) => false,
    };
    match ruling {
        Err(Refused::NoPath) if never_came && score >= UNREAD_KEEPS_FROM => Ok(Path::Unread),
        ruling => ruling,
    }
}

/// Whether `score` and `line` hold [`Path::LineHigh`]: from [`Bars::high`]
/// ([`HIGH_WORDS_BAR`] unless set), [`HIGH_WORDS_LEAST`] words or more, and not a
/// greeting and another name (nor "OK Lamp", ruled before it).
fn high_words(score: f32, line: &Opening, bars: &Bars) -> bool {
    at(score, bars.high)
        && line.words >= HIGH_WORDS_LEAST
        && !matches!(
            line.class,
            Class::GreetingAnotherName | Class::OkLamp | Class::NoWords
        )
}

/// Whether `score`'s hearing needs a second read of its wake segment: the
/// segment's bar or over, and not sure by sound alone.
pub fn reads_the_segment(score: f32, bars: &Bars) -> bool {
    at(score, bars.segment) && !at(score, bars.sure)
}

/// How the second read of a hearing's segment ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// It was not asked for.
    None,
    /// Its words came back in time.
    Back(Opening),
    /// It did not come back in time.
    Late,
    /// It failed.
    Failed,
}

impl Read {
    pub fn opening(&self) -> Option<&Opening> {
        match self {
            Self::Back(opening) => Some(opening),
            _ => None,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Back(opening) => opening.class.as_str(),
            Self::Late => "late",
            Self::Failed => "failed",
        }
    }
}

/// The journal's line for one ruled hearing: the path or the refusal, the
/// score, each read's class and word count, and how long the call waited
/// for the rule from the hearing's start. No words.
pub fn ruled(
    request: Option<u64>,
    ruling: Result<Path, Refused>,
    score: f32,
    line: Option<&Opening>,
    segment: &Read,
    after_ms: u64,
) -> String {
    let of = request.map_or_else(
        || "no line".to_owned(),
        |request| format!("request {request}"),
    );
    let (call, how) = match ruling {
        Ok(path) => ("call", path.as_str()),
        Err(refused) => ("no call", refused.as_str()),
    };
    let count = |read: Option<&Opening>| read.map_or(0, |read| read.words);
    format!(
        "lamp-voice second: {of}: name words: {call} path={how} score={score:.3} line={} line_words={} segment={} segment_words={} after_ms={after_ms} ({ENVIRONMENT})",
        line.map_or("none", |line| line.class.as_str()),
        count(line),
        segment.as_str(),
        count(segment.opening()),
    )
}

/// Scores are kept this long: a line's window and a read's wait are inside it.
pub const STEPS_KEPT_US: u64 = 20_000_000;
/// A step at the segment's bar after this long with none there begins a new
/// wake segment: a call's scores stay up about a second with no gap.
pub const SEGMENT_APART_US: u64 = 1_000_000;

/// lamp-name's scores at the rule's lowest bar or over, each with the time
/// of its sound (`name/step`): what the bench ruled on, so the product rules
/// on the same numbers. A hearing's score for a line is the highest step in
/// the line's window so far; its wake segment is cut around the first step
/// at the segment's bar.
#[derive(Debug, Default)]
pub struct Steps {
    /// (the sound's time, its score), in time's order.
    kept: std::collections::VecDeque<(u64, f32)>,
    /// When each wake segment began: the first step at the segment's bar
    /// after [`SEGMENT_APART_US`] with none there.
    segments: std::collections::VecDeque<u64>,
    /// The newest step at the segment's bar.
    last_at_the_bar: Option<u64>,
}

impl Steps {
    /// A step of `score` for the sound at `at_us`. The wake segment's start
    /// when this step begins one.
    pub fn push(&mut self, at_us: u64, score: f32, bars: &Bars) -> Option<u64> {
        let after = self.kept.partition_point(|(at, _)| *at <= at_us);
        self.kept.insert(after, (at_us, score));
        let newest = self.kept.back().map_or(at_us, |(at, _)| *at);
        while self
            .kept
            .front()
            .is_some_and(|(at, _)| at.saturating_add(STEPS_KEPT_US) < newest)
        {
            self.kept.pop_front();
        }
        while self
            .segments
            .front()
            .is_some_and(|at| at.saturating_add(STEPS_KEPT_US) < newest)
        {
            self.segments.pop_front();
        }
        if !at(score, bars.segment) {
            return None;
        }
        let begins = self
            .last_at_the_bar
            .is_none_or(|last| at_us > last.saturating_add(SEGMENT_APART_US));
        self.last_at_the_bar = Some(self.last_at_the_bar.map_or(at_us, |last| last.max(at_us)));
        if begins {
            self.segments.push_back(at_us);
            Some(at_us)
        } else {
            None
        }
    }

    /// The highest step of the sound from `from_us` to `to_us`, so far.
    pub fn best(&self, from_us: u64, to_us: u64) -> Option<f32> {
        self.kept
            .iter()
            .filter(|(at, _)| (from_us..=to_us).contains(at))
            .map(|(_, score)| *score)
            .reduce(f32::max)
    }

    /// The time of the newest step's sound.
    pub fn newest(&self) -> u64 {
        self.kept.back().map_or(0, |(at, _)| *at)
    }

    /// The first wake segment begun from `from_us` to `to_us`.
    pub fn segment(&self, from_us: u64, to_us: u64) -> Option<u64> {
        self.segments
            .iter()
            .copied()
            .find(|at| (from_us..=to_us).contains(at))
    }
}

/// A line's window for its hearing: from this long before its first sound…
pub const LINE_BEFORE_US: u64 = 300_000;
/// …to this long after it.
pub const LINE_AFTER_US: u64 = 2_500_000;
/// The second read is waited for this long from when it was sent; then the
/// hearing is ruled without it.
pub const SEGMENT_WAIT: std::time::Duration = std::time::Duration::from_millis(3_000);

/// How much longer a read past [`SEGMENT_WAIT`] is still listened for, only
/// to say in the journal how long it took and what class it came back as
/// ([`read_timed`]): it is ruled late all the same, and nothing more of its
/// sound is sent. Why (#9697, 11 Dec): 2 of 80 reads on lamp-dbda's DAY yw
/// and Thursday's w and w2 were late, one of them a call missed (yw play
/// 391, 0.939; the counts helper's read of the kept lines, #9697
/// c7609684639), and no kept line said how late, or what they said, so
/// whether a longer wait would hear such a call can't be read.
pub const LATE_READ_MEASURED_FOR: std::time::Duration = std::time::Duration::from_millis(7_000);

/// The journal's line for a second read of `request`'s line: how it ended
/// and how many ms after it was asked for; for a late one, also how it
/// ended after the wait, measured only ([`LATE_READ_MEASURED_FOR`]). Its
/// class and word count only, never a word.
pub fn read_timed(request: u64, read: &Read, ms: u64, late: bool) -> String {
    let how = match read {
        Read::Back(opening) => format!(
            "back class={} words={}",
            opening.class.as_str(),
            opening.words
        ),
        Read::Failed => "failed".to_owned(),
        Read::None => "given up".to_owned(),
        Read::Late => "not back".to_owned(),
    };
    if late {
        format!(
            "lamp-voice second: request {request}: name words second read: late past {} ms, then {how} at {ms} ms, measured only ({ENVIRONMENT})",
            SEGMENT_WAIT.as_millis()
        )
    } else {
        format!(
            "lamp-voice second: request {request}: name words second read: {how} at {ms} ms ({ENVIRONMENT})"
        )
    }
}

/// A second read ended before it answered, `ms` after it was asked for:
/// its turn was over, stopped, muted or made private, or the voice ended.
/// `late`: it was past [`SEGMENT_WAIT`] already, only being measured. So
/// every read that is sent says one line, whether it answers or not (the
/// Reviewer-lead's P2 on #10279: a late read whose turn ended first said
/// nothing, so the late reads' lines leaned to the turns that stayed).
pub fn read_ended(request: u64, ms: u64, late: bool) -> String {
    if late {
        format!(
            "lamp-voice second: request {request}: name words second read: late past {} ms, then ended unanswered at {ms} ms, measured only ({ENVIRONMENT})",
            SEGMENT_WAIT.as_millis()
        )
    } else {
        format!(
            "lamp-voice second: request {request}: name words second read: ended unanswered at {ms} ms ({ENVIRONMENT})"
        )
    }
}

/// The most of a turn's sound kept for a wake segment: 5 s.
const SOUND_KEPT: usize = 16_000 * 5;
/// A wake segment with less sound than this is not read: 0.6 s.
const SEGMENT_LEAST: usize = 16_000 * 6 / 10;
/// A wake segment no turn's sound reached in this long is read by nobody.
const SEGMENT_UNHEARD_US: u64 = 5_000_000;
/// The most wake segments followed at once.
const READINGS_KEPT: usize = 16;

/// A wake segment's second read, as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reading {
    /// Its sound is not whole yet.
    Waiting,
    /// Sent at this time for this request's turn; its words are waited for.
    Sent(std::time::Instant, u64),
    Done(Read),
}

/// What the rule knows while the voice runs: lamp-name's steps, the sound
/// of the turn in hand (only what the voice already sends to the speech to
/// text, nothing more of the room), and each wake segment's second read.
/// No word is ever in it.
#[derive(Debug, Default)]
pub struct Ruled {
    steps: Steps,
    /// The turn in hand's sound, and the time of its last sample.
    sound: std::collections::VecDeque<i16>,
    sound_of: Option<u64>,
    sound_end_us: u64,
    /// The request whose sound came last, and the time of its last sample:
    /// where its line ends, for [`Self::whole`]. Kept past the sound itself,
    /// which [`Self::retire`] drops; read only for a request not retired.
    line_end: Option<(u64, u64)>,
    /// Each wake segment's start and its read.
    readings: std::collections::VecDeque<(u64, Reading)>,
    /// Sure hearings no line has been ruled with yet: when each began and
    /// its best score.
    sure: std::collections::VecDeque<(u64, f32)>,
    /// Turns through this request are over or were stopped: no sound of
    /// theirs is kept or read again.
    retired_through: u64,
    /// When each wake segment's second read came back, on the steps'
    /// clock: for the anchored check's shadow ([`Self::anchored`]) only.
    backs: std::collections::VecDeque<(u64, u64)>,
    /// Second reads that came too late, and that failed.
    pub late: u64,
    pub failed: u64,
}

impl Ruled {
    /// A step of lamp-name's (`name/step`).
    pub fn step(&mut self, at_us: u64, score: f32, bars: &Bars) {
        if at(score, bars.sure) {
            match self.sure.back_mut() {
                Some((began, best)) if at_us <= began.saturating_add(SEGMENT_APART_US) => {
                    *best = best.max(score);
                }
                _ => {
                    if self.sure.len() == READINGS_KEPT {
                        self.sure.pop_front();
                    }
                    self.sure.push_back((at_us, score));
                }
            }
        }
        if let Some(segment) = self.steps.push(at_us, score, bars) {
            if self.readings.len() == READINGS_KEPT {
                self.readings.pop_front();
            }
            self.readings.push_back((segment, Reading::Waiting));
        }
    }

    /// `samples` of `request`'s turn, the last of them heard at `end_us`:
    /// what the voice sends to the speech to text for the line.
    pub fn sound(&mut self, request: u64, samples: &[i16], end_us: u64) {
        if request <= self.retired_through {
            return;
        }
        if self.sound_of != Some(request) {
            self.sound.clear();
            self.sound_of = Some(request);
        }
        self.sound.extend(samples.iter().copied());
        let over = self.sound.len().saturating_sub(SOUND_KEPT);
        self.sound.drain(..over);
        self.sound_end_us = end_us;
        self.line_end = Some((
            request,
            match self.line_end {
                Some((of, end)) if of == request => end.max(end_us),
                _ => end_us,
            },
        ));
    }

    /// The wake segments whose sound is whole now, each with its start: to
    /// be sent for their second read, at `now`. One whose hearing is sure
    /// already is not read, and neither is one no turn's sound holds.
    pub fn due(&mut self, bars: &Bars, now: std::time::Instant) -> Vec<(u64, Vec<i16>)> {
        let mut out = Vec::new();
        let sound_us = self.sound.len() as u64 * 1_000_000 / 16_000;
        let sound_from_us = self.sound_end_us.saturating_sub(sound_us);
        for (segment, reading) in &mut self.readings {
            if *reading != Reading::Waiting {
                continue;
            }
            let (from, to) = (
                segment.saturating_sub(SEGMENT_BEFORE_US),
                segment.saturating_add(SEGMENT_AFTER_US),
            );
            if self.sound_end_us < to {
                if self.steps.newest().saturating_sub(*segment) > SEGMENT_UNHEARD_US {
                    *reading = Reading::Done(Read::None);
                }
                continue;
            }
            let best = self
                .steps
                .best(segment.saturating_sub(LINE_AFTER_US), to)
                .unwrap_or(0.0);
            let at = |us: u64| (us.saturating_sub(sound_from_us) * 16 / 1_000) as usize;
            let (first, last) = (at(from.max(sound_from_us)), at(to).min(self.sound.len()));
            if !reads_the_segment(best, bars) || last.saturating_sub(first) < SEGMENT_LEAST {
                *reading = Reading::Done(Read::None);
                continue;
            }
            out.push((*segment, self.sound.range(first..last).copied().collect()));
            *reading = Reading::Sent(now, self.sound_of.unwrap_or(0));
        }
        out
    }

    /// The second read of the segment begun at `segment_us` ended as `read`.
    /// One already given up as late stays late.
    pub fn back(&mut self, segment_us: u64, read: Read) {
        self.back_at(segment_us, read, lamp_ipc::monotonic_us());
    }

    /// [`Self::back`], come back at `now_us` on the steps' clock.
    pub fn back_at(&mut self, segment_us: u64, read: Read, now_us: u64) {
        if let Some((_, reading)) = self
            .readings
            .iter_mut()
            .find(|(segment, _)| *segment == segment_us)
            && matches!(reading, Reading::Sent(..))
        {
            self.failed += u64::from(read == Read::Failed);
            self.late += u64::from(read == Read::Late);
            *reading = Reading::Done(read);
            if self.backs.len() == READINGS_KEPT {
                self.backs.pop_front();
            }
            self.backs.push_back((segment_us, now_us));
        }
    }

    /// The turns through `through` are over, or were stopped, muted or made
    /// private: their kept sound goes, no wake segment of theirs is read,
    /// and a read of theirs still out is given up, so its result, if one
    /// comes, puts nothing back ([`Self::back`] takes only a read still
    /// out). No later sound of theirs is kept.
    pub fn retire(&mut self, through: u64) {
        self.retire_but(through, &[]);
    }

    /// [`Self::retire`], but the reads still out of the requests in `keep`
    /// stay out, and so does their sound in hand: lines given up for a newer
    /// one while their rule waited on its read, whose rule finishes on its own
    /// ([`super::name_ruler::Ruler::turn_dropped`], #9697). It is retired
    /// all the same: no later sound of theirs is kept, and their late
    /// hearings are not ruled.
    pub fn retire_but(&mut self, through: u64, keep: &[u64]) {
        self.retired_through = self.retired_through.max(through);
        let kept = |of: u64| keep.contains(&of);
        let in_hand = self.sound_of.is_some_and(|of| of <= through && !kept(of));
        if in_hand {
            self.sound.clear();
            self.sound_of = None;
        }
        for (_, reading) in &mut self.readings {
            match reading {
                Reading::Sent(_, of) if *of <= through && !kept(*of) => {
                    *reading = Reading::Done(Read::None)
                }
                // Only the turn in hand's sound could have been cut for it.
                Reading::Waiting if in_hand => *reading = Reading::Done(Read::None),
                _ => {}
            }
        }
    }

    /// [`Self::retire`] for every turn so far: a mute, a privacy change or
    /// the voice's end.
    pub fn retire_all(&mut self) {
        let through = self.sound_of.unwrap_or(0).max(
            self.readings
                .iter()
                .filter_map(|(_, reading)| match reading {
                    Reading::Sent(_, of) => Some(*of),
                    _ => None,
                })
                .max()
                .unwrap_or(0),
        );
        self.retire(through);
    }

    /// The sure hearings that fell before the window of the line begun at
    /// `began_us` and in no line's: the voice took no line for them, so
    /// they opened nothing. Each score, once.
    pub fn no_line(&mut self, began_us: u64) -> Vec<f32> {
        let (from, _) = Self::window(began_us);
        let mut out = Vec::new();
        while let Some((at, score)) = self.sure.front().copied()
            && at < from
        {
            self.sure.pop_front();
            out.push(score);
        }
        out
    }

    /// The hearing's best over the whole of `request`'s line, begun at
    /// `began_us`: from its window's start to the last sample of the sound
    /// the voice sent for it ([`Self::sound`]), never to less than its
    /// window's end. Not to when it is ruled: a step after the line's own
    /// sound, while its words or its second read are waited for, is another
    /// sound's. A request retired, or whose sound is not the last kept, has
    /// its window only. Steps are kept [`STEPS_KEPT_US`]: of a line longer
    /// than that, the last of it only.
    pub fn whole(&self, request: u64, began_us: u64) -> Option<f32> {
        let (from, to) = Self::window(began_us);
        let end = match self.line_end {
            Some((of, end)) if of == request && request > self.retired_through => end,
            _ => to,
        };
        self.steps.best(from, to.max(end))
    }

    /// The window of a line begun at `began_us`.
    pub fn window(began_us: u64) -> (u64, u64) {
        (
            began_us.saturating_sub(LINE_BEFORE_US),
            began_us.saturating_add(LINE_AFTER_US),
        )
    }

    /// Until when the line begun at `began_us`, whose own words open with
    /// `line`, waits for its segment's second read: none when no read of
    /// its is out, and none when the score and the line's own words decide
    /// it already ([`decided_by_the_line`]): only a line the second read
    /// decides waits for it.
    pub fn waits_until(
        &self,
        began_us: u64,
        line: Option<&Opening>,
        bars: &Bars,
    ) -> Option<std::time::Instant> {
        let (from, to) = Self::window(began_us);
        let score = self.steps.best(from, to)?;
        if decided_by_the_line(score, line, bars).is_some() {
            return None;
        }
        let segment = self.steps.segment(from, to)?;
        self.readings
            .iter()
            .find(|(of, _)| *of == segment)
            .and_then(|(_, reading)| match reading {
                Reading::Sent(sent, _) => Some(*sent + SEGMENT_WAIT),
                _ => None,
            })
    }

    /// The rule on the line begun at `began_us`, whose own words open with
    /// `line` (None: no words are back): the hearing's score, the ruling and
    /// its segment's read. None when lamp-name gave no step in its window:
    /// there is no hearing to rule on. A read still out, of a line only it decides, is late from now on.
    pub fn rule(
        &mut self,
        began_us: u64,
        line: Option<&Opening>,
        bars: &Bars,
    ) -> Option<(f32, Result<Path, Refused>, Read)> {
        let (from, to) = Self::window(began_us);
        self.sure.retain(|(at, _)| !(from..=to).contains(at));
        let score = self.steps.best(from, to)?;
        // Decided with no second read: one still out is not waited for, not
        // read and not counted late.
        if let Some(decided) = decided_by_the_line(score, line, bars) {
            return Some((score, decided, Read::None));
        }
        let read = self.read_of(self.steps.segment(from, to));
        Some((
            score,
            unread_keeps(
                decide(score, line, read.opening(), bars),
                score,
                &read,
                line,
                bars,
            ),
            read,
        ))
    }

    /// The second read of the wake segment begun at `segment`, as the rule
    /// takes it now: one still out is late from now on.
    fn read_of(&mut self, segment: Option<u64>) -> Read {
        match segment.and_then(|segment| {
            self.readings
                .iter_mut()
                .find(|(of, _)| *of == segment)
                .map(|(_, reading)| reading)
        }) {
            Some(Reading::Done(read)) => *read,
            Some(reading @ Reading::Sent(..)) => {
                *reading = Reading::Done(Read::Late);
                self.late += 1;
                Read::Late
            }
            Some(Reading::Waiting) | None => Read::None,
        }
    }

    /// Whether the rule on the line begun at `began_us`, whose own words
    /// open with `line`, is a call by what it knows now, changing nothing:
    /// a read still out is no call yet.
    pub fn calls_now(&self, began_us: u64, line: Option<&Opening>, bars: &Bars) -> bool {
        let (from, to) = Self::window(began_us);
        let Some(score) = self.steps.best(from, to) else {
            return false;
        };
        if let Some(decided) = decided_by_the_line(score, line, bars) {
            return decided.is_ok();
        }
        decide(score, line, self.window_read_back(from, to).as_ref(), bars).is_ok()
    }

    /// Whether the start of the line begun at `began_us`, whose own words
    /// open with `line`, is kept as a call by [`Path::Unread`] once its
    /// read's wait is over, changing nothing: a hearing from lamp-name's
    /// own bar no other path takes, whose read never came ([`unread_keeps`]).
    /// A read still out then is late: called after the line's wait only.
    pub fn start_kept_unread(&self, began_us: u64, line: Option<&Opening>, bars: &Bars) -> bool {
        let (from, to) = Self::window(began_us);
        let Some(score) = self.steps.best(from, to) else {
            return false;
        };
        if decided_by_the_line(score, line, bars).is_some() {
            return false;
        }
        let read = match self.steps.segment(from, to).and_then(|segment| {
            self.readings
                .iter()
                .find(|(of, _)| *of == segment)
                .map(|(_, reading)| *reading)
        }) {
            Some(Reading::Done(read)) => read,
            Some(Reading::Sent(..)) => Read::Late,
            Some(Reading::Waiting) | None => Read::None,
        };
        unread_keeps(
            decide(score, line, read.opening(), bars),
            score,
            &read,
            line,
            bars,
        ) == Ok(Path::Unread)
    }

    /// Whether the start of `request`'s line, begun at `began_us`, is a call
    /// by what is in hand now, changing nothing: the ruling
    /// `Ruler::rule` gives the line's start, with the two more steps as
    /// `more` says. Off or in shadow, [`Self::calls_now`]. On, the hearing's
    /// best over the line's own sound ([`Self::whole`]) ruled by
    /// [`decide_more`], also with no step in the first 2.5 s, as the rule
    /// does. A read still out is no call yet. The settle and the rule share
    /// it, so a line whose start the rule makes a call never waits for a
    /// late hearing's read (the Reviewer-lead's P2 on #10018).
    pub fn start_calls_now(
        &self,
        request: u64,
        began_us: u64,
        line: Option<&Opening>,
        bars: &Bars,
        more: More,
    ) -> bool {
        if !more.rules() {
            return self.calls_now(began_us, line, bars);
        }
        let (from, to) = Self::window(began_us);
        let first = self.steps.best(from, to);
        let whole = match (self.whole(request, began_us), first) {
            (Some(whole), Some(first)) => Some(whole.max(first)),
            (whole, first) => whole.or(first),
        };
        let Some(whole) = whole else {
            return false;
        };
        // As the rule takes it: no second read when the window's best and
        // the line's own words decide it, else the read in hand.
        let read = first
            .filter(|first| decided_by_the_line(*first, line, bars).is_none())
            .and_then(|_| self.window_read_back(from, to));
        line_high_on_its_window(
            decide_more(whole, line, read.as_ref(), bars, more.another()),
            first,
            line,
            bars,
        )
        .is_ok()
    }

    /// The second read of the window `from..=to`'s segment, if it is back.
    fn window_read_back(&self, from: u64, to: u64) -> Option<Opening> {
        self.steps.segment(from, to).and_then(|segment| {
            self.readings
                .iter()
                .find(|(of, _)| *of == segment)
                .and_then(|(_, reading)| match reading {
                    Reading::Done(Read::Back(opening)) => Some(*opening),
                    _ => None,
                })
        })
    }

    /// The late hearings of `request`'s line, begun at `began_us`
    /// ([`LATE_ENVIRONMENT`]): the wake segments begun past its window and
    /// no later than the last sample of the sound the voice sent for it
    /// ([`Self::sound`]). None for a request retired, or whose sound is not
    /// the last kept: as [`Self::whole`], a step after the line's own sound
    /// is another sound's.
    fn late_segments(&self, request: u64, began_us: u64) -> Vec<u64> {
        let (_, to) = Self::window(began_us);
        match self.line_end {
            Some((of, end)) if of == request && request > self.retired_through => self
                .steps
                .segments
                .iter()
                .copied()
                .filter(|segment| *segment > to && *segment <= end)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The first late hearing of `request`'s line, begun at `began_us`,
    /// that is a call by what is in hand: sure by its score, or its own
    /// second read back as the call. A line with one waits for no other
    /// late read: in a busy room the next line begins about a second after
    /// this one's words, and a line still waiting then is dropped unruled
    /// (#9697: qt1's request 252, a 36 s line with a sure late hearing
    /// that waited on a later one's read).
    fn late_call_in_hand(&self, request: u64, began_us: u64, bars: &Bars) -> Option<Late> {
        self.late_segments(request, began_us)
            .into_iter()
            .find_map(|segment| {
                let (from, to) = Self::window(segment);
                let score = self.steps.best(from, to)?;
                let late = Self::late(segment, score, bars, || self.read_in_hand(segment));
                late.ruling.is_ok().then_some(late)
            })
    }

    /// Whether `request`'s line, begun at `began_us`, has a late hearing
    /// that is a call by what is in hand, changing nothing
    /// ([`Self::late_call_in_hand`]).
    pub fn late_calls_now(&self, request: u64, began_us: u64, bars: &Bars) -> bool {
        self.late_call_in_hand(request, began_us, bars).is_some()
    }

    /// A late call in hand on `request`'s line, begun at `began_us`, while
    /// other late reads are still out: its path and how many reads it ends
    /// the wait for. None with no call in hand or no read out. Said in the
    /// journal, so a leg counts the calls the line makes without waiting
    /// (#9697, Quiet's read of `hear/late-no-wait`).
    pub fn late_call_ends_the_wait(
        &self,
        request: u64,
        began_us: u64,
        bars: &Bars,
    ) -> Option<(Path, usize)> {
        let path = self
            .late_call_in_hand(request, began_us, bars)?
            .ruling
            .ok()?;
        let out = self
            .late_segments(request, began_us)
            .into_iter()
            .filter(|segment| self.read_in_hand(*segment) == Read::Late)
            .count();
        (out > 0).then_some((path, out))
    }

    /// Until when `request`'s line, begun at `began_us`, waits for a late
    /// hearing's second read: the latest of those still out whose hearing
    /// only the read can make a call. None when none is out.
    pub fn late_waits_until(
        &self,
        request: u64,
        began_us: u64,
        bars: &Bars,
    ) -> Option<std::time::Instant> {
        if self.late_call_in_hand(request, began_us, bars).is_some() {
            return None;
        }
        self.late_segments(request, began_us)
            .into_iter()
            .filter_map(|segment| {
                let (from, to) = Self::window(segment);
                let score = self.steps.best(from, to)?;
                if decided_by_the_line(score, None, bars).is_some() {
                    return None;
                }
                self.readings
                    .iter()
                    .find(|(of, _)| *of == segment)
                    .and_then(|(_, reading)| match reading {
                        Reading::Sent(sent, _) => Some(*sent + SEGMENT_WAIT),
                        _ => None,
                    })
            })
            .max()
    }

    /// The rule on `request`'s late hearings ([`LATE_ENVIRONMENT`]), its
    /// line begun at `began_us`: each as a line of its own begun at its
    /// segment's start, on its own window's best and its own segment's
    /// second read, with no line's words of its own (the line's open with
    /// something else). The first that is a call; else the one of the
    /// highest score, no call. None when the line has no late hearing.
    pub fn rule_late(&mut self, request: u64, began_us: u64, bars: &Bars) -> Option<Late> {
        // A call in hand is the line's, whatever reads are still out: they
        // were not waited for, so none is given up or counted late.
        if let Some(call) = self.late_call_in_hand(request, began_us, bars) {
            for segment in self.late_segments(request, began_us) {
                let (from, to) = Self::window(segment);
                self.sure.retain(|(at, _)| !(from..=to).contains(at));
            }
            return Some(call);
        }
        let mut highest: Option<Late> = None;
        let mut unread: Option<Late> = None;
        for segment in self.late_segments(request, began_us) {
            let (from, to) = Self::window(segment);
            // A sure one ruled here fell in this line: not in no line.
            self.sure.retain(|(at, _)| !(from..=to).contains(at));
            let Some(score) = self.steps.best(from, to) else {
                continue;
            };
            let late = Self::late(segment, score, bars, || self.read_of(Some(segment)));
            if late.ruling.is_ok() {
                return Some(late);
            }
            // Its read late or failed, from lamp-name's own bar: kept, but
            // only if no hearing of the line calls on what came back.
            if unread.is_none()
                && let Ok(path) = unread_keeps(late.ruling, score, &late.read, None, bars)
            {
                unread = Some(Late {
                    ruling: Ok(path),
                    ..late
                });
            }
            if highest.is_none_or(|highest| score > highest.score) {
                highest = Some(late);
            }
        }
        unread.or(highest)
    }

    /// [`Self::rule_late`] as `LAMP_NAME_WORDS_LATE=shadow` has it, changing
    /// nothing: no sure hearing leaves the no-line count, and a second read
    /// still out is not waited for, not given up and not counted late. It
    /// is said as `late` (`segment=late`): not measured, never a call.
    pub fn shadow_late(&self, request: u64, began_us: u64, bars: &Bars) -> Option<Late> {
        let mut highest: Option<Late> = None;
        for segment in self.late_segments(request, began_us) {
            let (from, to) = Self::window(segment);
            let Some(score) = self.steps.best(from, to) else {
                continue;
            };
            let late = Self::late(segment, score, bars, || self.read_in_hand(segment));
            if late.ruling.is_ok() {
                return Some(late);
            }
            if highest.is_none_or(|highest| score > highest.score) {
                highest = Some(late);
            }
        }
        highest
    }

    /// A late hearing at `segment` of `score` ruled: by the score alone
    /// when that decides, else by its own second read, as `read` gives it.
    /// Its read as given, never kept by [`unread_keeps`]: a read still out
    /// is not yet late (the shadow, a call in hand), and where reads are
    /// final the rule keeps an unread hearing only when no hearing calls
    /// on what came back ([`Self::rule_late`]).
    fn late(segment: u64, score: f32, bars: &Bars, read: impl FnOnce() -> Read) -> Late {
        let (ruling, read) = match decided_by_the_line(score, None, bars) {
            Some(decided) => (decided, Read::None),
            None => {
                let read = read();
                (decide(score, None, read.opening(), bars), read)
            }
        };
        Late {
            at_us: segment,
            score,
            ruling,
            read,
        }
    }

    /// The second read of the wake segment begun at `segment` as it is in
    /// hand, changing nothing: one still out is `Late`.
    fn read_in_hand(&self, segment: u64) -> Read {
        match self
            .readings
            .iter()
            .find(|(of, _)| *of == segment)
            .map(|(_, reading)| reading)
        {
            Some(Reading::Done(read)) => *read,
            Some(Reading::Sent(..)) => Read::Late,
            Some(Reading::Waiting) | None => Read::None,
        }
    }

    /// The anchored check's shadow (#9697), changing nothing: each hearing
    /// of `request`'s line, begun at `began_us` (its start's and its late
    /// ones'), ruled as a check anchored on the hearing itself would rule
    /// it, with no line's words: on its own window's best and its own
    /// segment's second read, once both are in hand. Read as the line is
    /// ruled, so a read the line gave up before it came back has no time.
    pub fn anchored(&self, request: u64, began_us: u64, bars: &Bars) -> Vec<Anchored> {
        let (from, to) = Self::window(began_us);
        let start = self.steps.segment(from, to);
        let late = self.late_segments(request, began_us);
        start
            .into_iter()
            .map(|segment| (segment, true))
            .chain(late.into_iter().map(|segment| (segment, false)))
            .filter_map(|(segment, start)| {
                let (from, to) = Self::window(segment);
                let score = self.steps.best(from, to)?;
                let (ruling, read, ruled_us) = match decided_by_the_line(score, None, bars) {
                    Some(decided) => (decided, Read::None, Some(to)),
                    None => {
                        let read = self.read_in_hand(segment);
                        let back = self
                            .backs
                            .iter()
                            .rev()
                            .find(|(of, _)| *of == segment)
                            .map(|(_, back)| (*back).max(to));
                        (decide(score, None, read.opening(), bars), read, back)
                    }
                };
                Some(Anchored {
                    at_us: segment,
                    start,
                    score,
                    ruling,
                    read,
                    ruled_us,
                })
            })
            .collect()
    }

    /// Where `request`'s line's sound ended, on the steps' clock, if it is
    /// the last kept and not retired.
    pub fn line_end_of(&self, request: u64) -> Option<u64> {
        match self.line_end {
            Some((of, end)) if of == request && request > self.retired_through => Some(end),
            _ => None,
        }
    }
}

/// A hearing as the anchored check's shadow rules it ([`Ruled::anchored`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchored {
    /// Its wake segment's start.
    pub at_us: u64,
    /// The line's start's hearing, or a late one.
    pub start: bool,
    pub score: f32,
    pub ruling: Result<Path, Refused>,
    pub read: Read,
    /// When it would have been ruled: its window's end, or its read's
    /// return if later. None when its read did not come back.
    pub ruled_us: Option<u64>,
}

/// The journal's line for the anchored check's shadow (#9697): what a check
/// anchored on the hearing would have ruled, how long after the hearing
/// (`ruled_ms`), how much sooner than the line's own ruling at `now_us`
/// (`saved_ms`), and how long the line's sound went on after it
/// (`ran_on_ms`, speech the lamp would have spoken over). `window=open`:
/// its window was not over when the line was ruled, so its best is of a
/// cut-off window and its ruling may still change (a late hearing near the
/// line's end). No `path=`, so no kit scorer counts it. Numbers and codes
/// only, no words.
pub fn anchored_line(
    request: u64,
    anchored: &Anchored,
    line_end_us: Option<u64>,
    now_us: u64,
) -> String {
    let (call, by) = match anchored.ruling {
        Ok(path) => ("call", path.as_str()),
        Err(refused) => ("no call", refused.as_str()),
    };
    let ms = |us: Option<u64>| us.map_or_else(|| "none".to_owned(), |us| (us / 1_000).to_string());
    let ruled = anchored.ruled_us;
    let (_, window_end) = Ruled::window(anchored.at_us);
    format!(
        "lamp-voice second: request {request}: anchored check: {call} hearing={} window={} score={:.3} segment={} by={by} ruled_ms={} saved_ms={} ran_on_ms={} (shadow, #9697)",
        if anchored.start { "start" } else { "late" },
        if window_end > now_us { "open" } else { "whole" },
        anchored.score,
        anchored.read.as_str(),
        ms(ruled.map(|ruled| ruled.saturating_sub(anchored.at_us))),
        ms(ruled.map(|ruled| now_us.saturating_sub(ruled))),
        ms(ruled
            .zip(line_end_us)
            .map(|(ruled, end)| end.saturating_sub(ruled))),
    )
}

/// A late hearing as the rule ruled it ([`Ruled::rule_late`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Late {
    /// Its wake segment's start: where its window is anchored.
    pub at_us: u64,
    /// Its window's best.
    pub score: f32,
    pub ruling: Result<Path, Refused>,
    /// Its own segment's second read.
    pub read: Read,
}

/// The journal's line for a line that waits for no other late read, a late
/// call being in hand ([`Ruled::late_call_ends_the_wait`]): its path and
/// the count of reads still out, numbers and classes only.
pub fn waits_for_no_late_read(request: u64, path: Path, out: usize) -> String {
    format!(
        "lamp-voice second: request {request}: name words: a late call in hand: path={} reads_not_waited={out} ({LATE_ENVIRONMENT})",
        path.as_str()
    )
}

/// The journal's line for a late hearing ([`LATE_ENVIRONMENT`]): `path=late`
/// in the rule's own form, so the kit's pattern and scorer keep it; how
/// long the ruling came after the hearing began (`after_ms`), how far into
/// its line it began (`into_ms`), and the path or refusal it was ruled by
/// (`by`). No words.
pub fn ruled_late(request: u64, late: &Late, after_ms: u64, into_ms: u64, shadow: bool) -> String {
    let (call, by) = match late.ruling {
        Ok(path) => ("call", path.as_str()),
        Err(refused) => ("no call", refused.as_str()),
    };
    format!(
        "lamp-voice second: request {request}: name words: {call} path=late{} score={:.3} line=none line_words=0 segment={} segment_words={} after_ms={after_ms} into_ms={into_ms} by={by} ({LATE_ENVIRONMENT})",
        if shadow { " shadow" } else { "" },
        late.score,
        late.read.as_str(),
        late.read.opening().map_or(0, |read| read.words),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Bars = Bars::FROZEN;

    /// #9697, C1 in the product: the voice's unit turns the words rule on
    /// with profile (4a)'s bars, the quiet path at its bars, and the two
    /// switches they need; LATE stays off; and lamp-name says its steps from
    /// the rule's lowest bar or under, or the rule hears no step at all.
    #[test]
    fn the_product_runs_the_words_rule_as_profile_4a_with_late_on() {
        let voice = include_str!("../../../../deploy/product/lamp-voice.service");
        let name = include_str!("../../../../deploy/product/lamp-name.service");
        let set = |key: &str| {
            voice
                .lines()
                .filter_map(|line| line.trim().strip_prefix("Environment="))
                .filter_map(|pair| pair.split_once('='))
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.to_owned())
                .collect::<Vec<_>>()
        };
        for (key, value) in [
            ("LAMP_SIMPLE_CALL", "on"),
            (ENVIRONMENT, "on"),
            (crate::name_bright::QUIET_ENVIRONMENT, "on"),
            ("LAMP_HEARD_CALL_TAKES_NEXT_LINE", "on"),
            (BARS_ENVIRONMENT, "0.999,0.2,0.5,0.1,off,off,0.9,0.95"),
            (crate::name_bright::QUIET_BARS_ENVIRONMENT, "0.999,0.9,-5"),
        ] {
            assert_eq!(set(key), [value], "{key}");
        }
        // SEQ step 2a (#9697): late hearings are ruled and act.
        assert_eq!(set(LATE_ENVIRONMENT), ["on"], "{LATE_ENVIRONMENT}");
        assert_eq!(
            LateRule::from(set(LATE_ENVIRONMENT).first().map(String::as_str)),
            LateRule::On
        );
        let bars = Bars::from(set(BARS_ENVIRONMENT).first().map(String::as_str)).unwrap();
        crate::name_bright::QuietBars::from(
            set(crate::name_bright::QUIET_BARS_ENVIRONMENT)
                .first()
                .map(String::as_str),
        )
        .unwrap();
        let exec: Vec<&str> = name
            .lines()
            .filter_map(|line| line.trim().strip_prefix("ExecStart="))
            .flat_map(str::split_whitespace)
            .collect();
        let steps: f32 = exec
            .windows(2)
            .find(|pair| pair[0] == "--steps")
            .map(|pair| pair[1].parse().unwrap())
            .expect("lamp-name runs with --steps");
        assert!(
            steps <= bars.lowest().unwrap(),
            "--steps {steps} over the lowest bar"
        );
    }

    /// #9697: a late hearing's line is the rule's own form with
    /// `path=late`, so the kit's pattern keeps it, and how far into its line
    /// it began and what it was ruled by after `after_ms`. No word.
    #[test]
    fn a_late_hearing_is_said_in_the_rules_own_form_with_no_word() {
        let call = Late {
            at_us: 13_400_000,
            score: 0.914,
            ruling: Ok(Path::Segment),
            read: Read::Back(opening("Hey Lamp.")),
        };
        let said = ruled_late(240, &call, 2_640, 3_400, false);
        assert_eq!(
            said,
            "lamp-voice second: request 240: name words: call path=late score=0.914 line=none line_words=0 segment=greeting_lamp segment_words=2 after_ms=2640 into_ms=3400 by=segment (LAMP_NAME_WORDS_LATE)"
        );
        assert!(!said.contains("Lamp."));
        let refused = Late {
            ruling: Err(Refused::NoPath),
            read: Read::Late,
            ..call
        };
        assert_eq!(
            ruled_late(240, &refused, 3_000, 3_400, false),
            "lamp-voice second: request 240: name words: no call path=late score=0.914 line=none line_words=0 segment=late segment_words=0 after_ms=3000 into_ms=3400 by=no_path (LAMP_NAME_WORDS_LATE)"
        );
        // `shadow`: the same, said as `path=late shadow`. The live kit's
        // scorers count `path=WORD score=` lines only, so a shadow line is
        // kept by the saver and counted by neither goal.
        let shadowed = ruled_late(240, &call, 2_640, 3_400, true);
        assert_eq!(
            shadowed,
            "lamp-voice second: request 240: name words: call path=late shadow score=0.914 line=none line_words=0 segment=greeting_lamp segment_words=2 after_ms=2640 into_ms=3400 by=segment (LAMP_NAME_WORDS_LATE)"
        );
        assert!(!shadowed.contains("path=late score="));
    }

    #[test]
    fn the_late_switch_is_shadow_or_on_exactly() {
        assert_eq!(LateRule::from(Some("on")), LateRule::On);
        assert_eq!(LateRule::from(Some("shadow")), LateRule::Shadow);
        for off in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("Shadow"),
            Some("1"),
        ] {
            assert_eq!(LateRule::from(off), LateRule::Off, "{off:?}");
        }
    }

    #[test]
    fn the_switch_is_on_exactly() {
        assert!(on(Some("on")));
        for off in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!on(off), "{off:?}");
        }
    }

    #[test]
    fn the_bars_are_the_default_ones_unless_six_are_given_and_each_may_be_off() {
        assert_eq!(Bars::from(None), Ok(Bars::DEFAULT));
        assert_eq!(
            Bars::from(Some("0.999,0.1,0.5,0.3,off,off")),
            Ok(Bars::DEFAULT)
        );
        assert_eq!(
            Bars::from(Some("0.999,0.1,0.5,0.3,0.7,0.8")),
            Ok(Bars::FROZEN)
        );
        assert_eq!(
            Bars::DEFAULT.told(),
            "sure=0.999 line=0.1 vowel=0.5 segment=0.3 greeting=off short=off near=off high=0.99"
        );
        let set = Bars::from(Some("0.99, 0.2,0.6,0.4,0.75,0.85")).unwrap();
        assert_eq!(
            (
                set.sure,
                set.line,
                set.vowel,
                set.segment,
                set.greeting,
                set.short
            ),
            (
                Some(0.99),
                Some(0.2),
                Some(0.6),
                Some(0.4),
                Some(0.75),
                Some(0.85)
            )
        );
        assert_eq!(set.lowest(), Some(0.2));
        assert_eq!(Bars::FROZEN.lowest(), Some(0.1));
        assert_eq!(
            Bars::from(Some("0.999,off,off,off,off,off"))
                .unwrap()
                .lowest(),
            Some(0.999)
        );
        assert_eq!(
            Bars::from(Some("off,off,off,off,off,off"))
                .unwrap()
                .lowest(),
            None
        );
        for not in [
            "",
            "on",
            "0.999",
            "0.999,0.1,0.5,0.3,0.7",
            // Eight is `high` too (#9697, 12 Dec); nine is none.
            "1,1,1,1,1,1,1,1,1",
        ] {
            assert!(Bars::from(Some(not)).is_err(), "{not:?}");
        }
        for not in [
            "0.999,0.01,0.5,0.3,0.7,0.8",
            "1.5,0.1,0.5,0.3,0.7,0.8",
            "NaN,0.1,0.5,0.3,0.7,0.8",
            "0.999,0.1,0.5,0.3,0.7,OFF",
        ] {
            assert!(Bars::from(Some(not)).is_err(), "{not:?}");
        }
    }

    /// Each bar off shuts its own path and no other.
    #[test]
    fn a_path_whose_bar_is_off_opens_no_call() {
        let call = opening("Hey Lamp");
        let vowel = opening("A lamp");
        // A greeting and more than two words, so only the greeting's path
        // can open it.
        let greeting = opening("Hey, what time");
        let short = opening("Halem");
        let long = opening("What time is it");
        let off = |bars: &str| Bars::from(Some(bars)).unwrap();
        // sure
        let bars = off("off,0.1,0.5,0.3,0.7,0.8");
        assert_eq!(decide(1.0, None, None, &bars), Err(Refused::NoPath));
        assert_eq!(decide(1.0, Some(&call), None, &bars), Ok(Path::Line));
        assert!(reads_the_segment(1.0, &bars), "nothing is sure");
        // line
        let bars = off("0.999,off,0.5,0.3,0.7,0.8");
        assert_eq!(decide(0.95, Some(&call), None, &bars), Err(Refused::NoPath));
        assert_eq!(decide(0.95, Some(&vowel), None, &bars), Ok(Path::LineVowel));
        assert_eq!(
            decide(0.95, Some(&long), Some(&call), &bars),
            Ok(Path::Segment)
        );
        // vowel
        let bars = off("0.999,0.1,off,0.3,0.7,0.8");
        assert_eq!(
            decide(0.95, Some(&vowel), None, &bars),
            Err(Refused::NoPath)
        );
        assert_eq!(decide(0.95, Some(&call), None, &bars), Ok(Path::Line));
        // segment: no second read at all, whatever its two loose bars are
        let bars = off("0.999,0.1,0.5,off,0.7,0.8");
        assert!(!reads_the_segment(0.95, &bars));
        for read in [&call, &vowel, &greeting, &short] {
            assert_eq!(
                decide(0.95, Some(&long), Some(read), &bars),
                Err(Refused::NoPath)
            );
        }
        // greeting and short, the default: the read's own call still opens
        for bars in [off("0.999,0.1,0.5,0.3,off,0.8"), Bars::DEFAULT] {
            assert_eq!(
                decide(0.998, None, Some(&greeting), &bars),
                Err(Refused::NoPath)
            );
            assert_eq!(decide(0.35, None, Some(&call), &bars), Ok(Path::Segment));
            assert_eq!(decide(0.35, None, Some(&vowel), &bars), Ok(Path::Segment));
        }
        assert_eq!(
            decide(0.85, None, Some(&short), &off("0.999,0.1,0.5,0.3,off,0.8")),
            Ok(Path::SegmentShort)
        );
        for bars in [off("0.999,0.1,0.5,0.3,0.7,off"), Bars::DEFAULT] {
            assert_eq!(
                decide(0.998, None, Some(&short), &bars),
                Err(Refused::NoPath)
            );
        }
        assert_eq!(
            decide(
                0.75,
                None,
                Some(&greeting),
                &off("0.999,0.1,0.5,0.3,0.7,off")
            ),
            Ok(Path::SegmentGreeting)
        );
        // OK Lamp refuses whatever is off.
        assert_eq!(
            decide(1.0, Some(&opening("OK Lamp")), None, &Bars::DEFAULT),
            Err(Refused::OkLamp)
        );
    }

    /// The probe's own cases (`stt_openings`), by what the rule reads of them.
    #[test]
    fn a_read_is_classed_by_its_first_words_after_the_fillers() {
        use Class::*;
        // (words, class, word count, greeting first, calls, vowel and name)
        for (words, class, count, greeting, calls, vowel) in [
            (
                "Hey, Lamp. What's the time?",
                GreetingLamp,
                5,
                true,
                true,
                false,
            ),
            ("Um, uh, hello lamps!", GreetingLamp, 4, true, true, false),
            (
                "So, hi Lamb, are you there",
                GreetingLamOrLamb,
                6,
                true,
                true,
                false,
            ),
            ("HEY LAM", GreetingLamOrLamb, 2, true, true, false),
            ("Okay, lamp.", OkLamp, 2, false, false, false),
            ("OK Lamps", OkLamp, 2, false, false, false),
            (
                "Hey Alexa, stop.",
                GreetingAnotherName,
                3,
                true,
                false,
                false,
            ),
            ("Hi Liam", GreetingAnotherName, 2, true, false, false),
            (
                "Hello lampshade",
                GreetingAnotherName,
                2,
                true,
                false,
                false,
            ),
            ("Hello.", Other, 1, true, false, false),
            ("Halem, what time is it", Other, 5, false, false, false),
            ("Okay, then.", Other, 2, false, false, false),
            ("What time is it, lamp?", Other, 5, false, false, false),
            ("Turn the lamp on", Other, 4, false, false, false),
            ("Uh.", Other, 1, false, false, false),
            (" ... 42 !", NoWords, 0, false, false, false),
            ("", NoWords, 0, false, false, false),
            // One filler word before the greeting is still the call.
            (
                "Okay, hey Lamp, what's the weather?",
                Other,
                6,
                false,
                true,
                false,
            ),
            ("And hey lamp", Other, 3, false, true, false),
            ("Now, hello Lamp.", Other, 3, false, true, false),
            ("Right, hello Lamp.", Other, 3, false, false, false),
            // Two are not, and neither is the name further on.
            ("Okay and hey lamp", Other, 4, false, false, false),
            (
                "Okay, hey can you see the lamp",
                Other,
                7,
                false,
                false,
                false,
            ),
            // A vowel-only word and the name.
            ("A lamp.", Other, 2, false, false, true),
            ("Eh, Lam, what time is it", Other, 6, false, false, true),
            ("I, Lamb", Other, 2, false, false, true),
            ("A lamps", Other, 2, false, false, false),
            ("The lamp", Other, 2, false, false, false),
        ] {
            assert_eq!(
                opening(words),
                Opening {
                    class,
                    words: count,
                    greeting_first: greeting,
                    calls,
                    vowel_and_name: vowel,
                    near: opening(words).near,
                },
                "{words:?}"
            );
        }
    }

    #[test]
    fn a_skeleton_is_the_consonants_kept() {
        for (token, kept) in [
            ("hey", "h"),
            ("hello", "hl"),
            ("lamp", "lmp"),
            ("lamb", "lmb"),
            ("okay", "k"),
            ("a", "_"),
            ("why", "_"),
            ("right", "rgt"),
            ("lampshade", "lmps"),
        ] {
            assert_eq!(skeleton(Some(&token.to_owned())), kept, "{token}");
        }
        assert_eq!(skeleton(None), "-");
    }

    /// Every path, at its bar and just under it.
    #[test]
    fn each_path_opens_a_call_at_its_bar_and_not_under_it() {
        let call = opening("Hey Lamp, what time is it?");
        let lam = opening("Hi Lam");
        let filler = opening("Okay, hey Lamp");
        let vowel = opening("A lamp");
        let greeting = opening("Hey, what");
        let greeting_name = opening("Hey Lynn, are you coming?");
        let short = opening("Halem");
        let two = opening("Hail am");
        let long = opening("What time is it");
        let none = opening("");
        // Sure: by sound alone, whatever the words or with none.
        assert_eq!(decide(0.999, None, None, &B), Ok(Path::Sure));
        assert_eq!(decide(1.0, Some(&long), Some(&long), &B), Ok(Path::Sure));
        assert_eq!(decide(0.9989, None, None, &B), Err(Refused::NoPath));
        // The line's words.
        for line in [&call, &lam, &filler] {
            assert_eq!(decide(0.1, Some(line), None, &B), Ok(Path::Line));
            assert_eq!(decide(0.95, Some(line), None, &B), Ok(Path::Line));
            assert_eq!(decide(0.09, Some(line), None, &B), Err(Refused::NoPath));
        }
        // A vowel-only word and the name.
        assert_eq!(decide(0.5, Some(&vowel), None, &B), Ok(Path::LineVowel));
        assert_eq!(decide(0.49, Some(&vowel), None, &B), Err(Refused::NoPath));
        // The segment's second read: the call's words or a vowel and the name.
        for segment in [&call, &lam, &filler, &vowel] {
            assert_eq!(
                decide(0.3, Some(&long), Some(segment), &B),
                Ok(Path::Segment)
            );
            assert_eq!(decide(0.3, None, Some(segment), &B), Ok(Path::Segment));
            assert_eq!(
                decide(0.29, Some(&long), Some(segment), &B),
                Err(Refused::NoPath)
            );
        }
        // …a greeting.
        for segment in [&greeting, &greeting_name] {
            assert_eq!(
                decide(0.7, None, Some(segment), &B),
                Ok(Path::SegmentGreeting)
            );
            assert_eq!(decide(0.69, None, Some(segment), &B), Err(Refused::NoPath));
        }
        // …one or two words.
        for segment in [&short, &two] {
            assert_eq!(decide(0.8, None, Some(segment), &B), Ok(Path::SegmentShort));
            assert_eq!(decide(0.79, None, Some(segment), &B), Err(Refused::NoPath));
        }
        // No words in the segment's read, or many, open nothing.
        for segment in [&none, &long] {
            assert_eq!(decide(0.99, None, Some(segment), &B), Err(Refused::NoPath));
        }
    }

    /// What lamp-name alone calls today and the rule does not.
    #[test]
    fn a_hearing_at_lamp_names_bar_that_passes_no_path_is_no_call() {
        // Two words: a long line from 0.99 is [`Path::LineHigh`]'s (#9697,
        // 11 Dec), so it is no call here only under that bar.
        let other = opening("What now?");
        let long = opening("What time is the meeting tomorrow");
        let lynn = opening("Hey Lynn, are you coming to lunch?");
        let none = opening("");
        assert_eq!(decide(0.989, Some(&long), None, &B), Err(Refused::NoPath));
        assert_eq!(decide(0.995, Some(&long), None, &B), Ok(Path::LineHigh));
        for score in [0.9, 0.95, 0.998] {
            assert_eq!(decide(score, None, None, &B), Err(Refused::NoPath));
            for line in [&other, &lynn, &none] {
                assert_eq!(decide(score, Some(line), None, &B), Err(Refused::NoPath));
                assert_eq!(
                    decide(score, Some(line), Some(&long), &B),
                    Err(Refused::NoPath)
                );
                assert_eq!(
                    decide(score, Some(line), Some(&none), &B),
                    Err(Refused::NoPath)
                );
            }
        }
        // The line's "Hey Lynn" opens nothing; only the segment's greeting
        // does, at its own bar.
        assert_eq!(decide(0.95, Some(&lynn), None, &B), Err(Refused::NoPath));
    }

    #[test]
    fn ok_lamp_in_the_lines_own_read_is_never_a_call_and_in_the_second_only_where_it_decides() {
        let ok = opening("OK Lamp, turn the light on.");
        let call = opening("Hey Lamp");
        let vowel = opening("A lamp");
        let long = opening("What time is it");
        // The line's own read: a veto on every path, at every score.
        for score in [0.3, 0.9, 0.999, 1.0] {
            assert_eq!(decide(score, Some(&ok), None, &B), Err(Refused::OkLamp));
            assert_eq!(
                decide(score, Some(&ok), Some(&call), &B),
                Err(Refused::OkLamp)
            );
            assert_eq!(
                decided_by_the_line(score, Some(&ok), &B),
                Some(Err(Refused::OkLamp))
            );
        }
        // The second read's: no call where the second read decides.
        for score in [0.3, 0.9, 0.998] {
            assert_eq!(decide(score, None, Some(&ok), &B), Err(Refused::OkLamp));
            assert_eq!(
                decide(score, Some(&long), Some(&ok), &B),
                Err(Refused::OkLamp)
            );
            assert_eq!(decided_by_the_line(score, Some(&long), &B), None);
            // It overrules no line whose own words open with the call.
            assert_eq!(decide(score, Some(&call), Some(&ok), &B), Ok(Path::Line));
        }
        assert_eq!(
            decide(0.6, Some(&vowel), Some(&ok), &B),
            Ok(Path::LineVowel)
        );
        // Nor a sure hearing.
        for score in [0.999, 1.0] {
            assert_eq!(decide(score, None, Some(&ok), &B), Ok(Path::Sure));
            assert_eq!(decide(score, Some(&long), Some(&ok), &B), Ok(Path::Sure));
        }
        // "Okay, hey Lamp" is the call.
        assert_eq!(
            decide(0.4, Some(&opening("Okay, hey Lamp")), None, &B),
            Ok(Path::Line)
        );
    }

    #[test]
    fn the_segment_is_read_from_its_bar_to_under_sure() {
        assert!(!reads_the_segment(0.29, &B));
        assert!(reads_the_segment(0.3, &B));
        assert!(reads_the_segment(0.95, &B));
        assert!(!reads_the_segment(0.999, &B));
    }

    #[test]
    fn the_journal_line_holds_classes_and_counts_and_no_words() {
        let line = opening("Hey Lynn, the password is swordfish");
        let segment = Read::Back(opening("Hey Lamp"));
        let said = ruled(
            Some(7),
            Ok(Path::Segment),
            0.4123,
            Some(&line),
            &segment,
            1840,
        );
        assert_eq!(
            said,
            "lamp-voice second: request 7: name words: call path=segment score=0.412 line=greeting_another_name line_words=6 segment=greeting_lamp segment_words=2 after_ms=1840 (LAMP_NAME_WORDS)"
        );
        assert!(!said.to_lowercase().contains("lynn") && !said.contains("swordfish"));
        assert_eq!(
            ruled(None, Err(Refused::NoPath), 0.95, None, &Read::Late, 3000),
            "lamp-voice second: no line: name words: no call path=no_path score=0.950 line=none line_words=0 segment=late segment_words=0 after_ms=3000 (LAMP_NAME_WORDS)"
        );
        assert_eq!(
            ruled(
                Some(9),
                Err(Refused::OkLamp),
                0.97,
                Some(&opening("Okay Lamp")),
                &Read::Failed,
                0
            ),
            "lamp-voice second: request 9: name words: no call path=ok_lamp score=0.970 line=ok_lamp line_words=2 segment=failed segment_words=0 after_ms=0 (LAMP_NAME_WORDS)"
        );
    }

    #[test]
    fn the_steps_give_a_windows_best_so_far_and_each_wake_segments_start() {
        let mut steps = Steps::default();
        assert_eq!(steps.best(0, u64::MAX), None);
        // A call: 0.1 at 5.00 s, 0.3 first at 5.08 s, its top at 5.40 s.
        assert_eq!(steps.push(5_000_000, 0.12, &B), None);
        assert_eq!(steps.push(5_080_000, 0.34, &B), Some(5_080_000));
        assert_eq!(steps.best(4_700_000, 7_500_000), Some(0.34), "so far");
        assert_eq!(steps.push(5_160_000, 0.81, &B), None);
        assert_eq!(steps.push(5_400_000, 0.97, &B), None);
        // A woken grid's score comes late, for an earlier sound.
        assert_eq!(steps.push(5_240_000, 0.9, &B), None);
        assert_eq!(steps.best(4_700_000, 7_500_000), Some(0.97));
        assert_eq!(steps.best(5_100_000, 5_300_000), Some(0.9));
        assert_eq!(steps.best(5_500_000, 7_500_000), None);
        assert_eq!(steps.segment(4_700_000, 7_500_000), Some(5_080_000));
        assert_eq!(steps.segment(5_100_000, 7_500_000), None);
        // Within a second of the last step at the bar: the same segment.
        assert_eq!(steps.push(6_300_000, 0.5, &B), None);
        // Over a second after: a new one. Under the bar begins none.
        assert_eq!(steps.push(7_200_000, 0.2, &B), None);
        assert_eq!(steps.push(7_400_000, 0.4, &B), Some(7_400_000));
        assert_eq!(steps.segment(5_100_000, 7_500_000), Some(7_400_000));
        // Nothing is kept past its time.
        assert_eq!(steps.push(40_000_000, 0.15, &B), None);
        assert_eq!(steps.best(0, 30_000_000), None);
        assert_eq!(steps.segment(0, 30_000_000), None);
        assert_eq!(steps.best(0, u64::MAX), Some(0.15));
    }

    /// A line's hearing through the second read, as the voice runs it.
    fn heard(ruled: &mut Ruled, began_us: u64, scores: &[f32]) {
        for (index, score) in scores.iter().enumerate() {
            ruled.step(began_us + 80_000 * index as u64, *score, &B);
        }
    }

    /// The anchored check's shadow (#9697): each hearing of a line is ruled
    /// on its own window and its own read with no line's words, at its
    /// window's end or its read's return, whichever is later, and said with
    /// how much sooner that is than the line's ruling and how long the
    /// line's sound went on after it. It changes nothing the rule keeps.
    #[test]
    fn the_anchored_shadow_rules_each_hearing_on_its_own_window_and_read() {
        let now = std::time::Instant::now();
        let mut ruled = Ruled::default();
        // The line began at 10.0 s with the name; a second call at 13.4 s
        // inside it, and the room's sound went on to 18.0 s.
        heard(&mut ruled, 10_500_000, &[0.2, 0.45, 0.62, 0.55]);
        heard(&mut ruled, 13_400_000, &[0.3, 0.6, 0.914, 0.7]);
        heard(&mut ruled, 17_900_000, &[0.1]);
        // The sound as the voice sends it, each segment read once whole.
        let mut due = Vec::new();
        for end_us in [11_200_000, 14_200_000, 18_000_000] {
            ruled.sound(4, &vec![7; 16_000 * 3], end_us);
            due.extend(ruled.due(&B, now).into_iter().map(|(at, _)| at));
        }
        assert_eq!(due.len(), 2, "{due:?}");
        let (start, late) = (due[0], due[1]);
        ruled.back_at(start, Read::Back(opening("Turn it up")), 11_600_000);
        ruled.back_at(late, Read::Back(opening("Hey Lamp")), 14_500_000);
        let before = format!("{ruled:?}");
        let anchored = ruled.anchored(4, 10_000_000, &B);
        assert_eq!(format!("{ruled:?}"), before);
        assert_eq!(anchored.len(), 2, "{anchored:?}");
        assert!(anchored[0].start && !anchored[1].start);
        assert_eq!(anchored[0].ruled_us, Some(start + LINE_AFTER_US));
        let call = anchored[1];
        assert_eq!((call.at_us, call.score), (late, 0.914));
        assert_eq!(call.ruling, Ok(Path::Segment));
        assert_eq!(call.ruled_us, Some(late + LINE_AFTER_US));
        assert_eq!(ruled.line_end_of(4), Some(18_000_000));
        // Ruled by the line at 21.0 s: 5.1 s sooner, 2.1 s of speech after.
        let said = anchored_line(4, &call, ruled.line_end_of(4), 21_000_000);
        assert_eq!(
            said,
            format!(
                "lamp-voice second: request 4: anchored check: call hearing=late window=whole score=0.914 segment=greeting_lamp by=segment ruled_ms=2500 saved_ms={} ran_on_ms={} (shadow, #9697)",
                (21_000_000 - late - LINE_AFTER_US) / 1_000,
                (18_000_000 - late - LINE_AFTER_US) / 1_000,
            )
        );
        assert!(!said.contains("Lamp") && !said.contains("path="));

        // A read the line gave up before it came back: no time, no call.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.2, 0.45, 0.62, 0.55]);
        ruled.sound(5, &vec![7; 16_000 * 4], 13_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        let anchored = ruled.anchored(5, 10_000_000, &B);
        assert_eq!(anchored.len(), 1);
        assert_eq!((anchored[0].read, anchored[0].ruled_us), (Read::Late, None));
        assert!(anchored[0].ruling.is_err());
        assert_eq!(
            anchored_line(5, &anchored[0], ruled.line_end_of(5), 14_000_000),
            "lamp-voice second: request 5: anchored check: no call hearing=start window=whole score=0.620 segment=late by=no_path ruled_ms=none saved_ms=none ran_on_ms=none (shadow, #9697)"
        );
        // Ruled before its window was over: said as `window=open`.
        assert!(
            anchored_line(5, &anchored[0], None, anchored[0].at_us + LINE_AFTER_US - 1)
                .contains(" window=open ")
        );
        // Retired, its line's end is no more.
        ruled.retire(5);
        assert_eq!(ruled.line_end_of(5), None);
    }

    #[test]
    fn a_segment_is_read_once_its_sound_is_whole_and_ruled_when_it_is_back() {
        let now = std::time::Instant::now();
        let mut ruled = Ruled::default();
        // The line began at 10.0 s; the name's score rose at 10.5 s.
        heard(&mut ruled, 10_500_000, &[0.2, 0.45, 0.62, 0.55]);
        // 0.3 s of the turn's sound before the line, then to 10.9 s: the
        // segment's end, 10.58 + 0.45 s, is not in it yet.
        ruled.sound(4, &vec![7; 16_000 * 12 / 10], 10_900_000);
        assert!(ruled.due(&B, now).is_empty());
        assert_eq!(ruled.waits_until(10_000_000, None, &B), None);
        ruled.sound(4, &vec![9; 3_200], 11_100_000);
        let due = ruled.due(&B, now);
        assert_eq!(due.len(), 1);
        let (segment, sound) = &due[0];
        assert_eq!(*segment, 10_580_000);
        // From the turn's first sound, 9.7 s (the segment's 1.4 s before
        // reach back to 9.18 s, before the turn: not sent), to 11.03 s.
        assert_eq!(sound.len(), 16 * 1_330);
        assert_eq!((sound[0], sound[sound.len() - 1]), (7, 9));
        assert!(ruled.due(&B, now).is_empty(), "once");
        assert_eq!(
            ruled.waits_until(10_000_000, None, &B),
            Some(now + SEGMENT_WAIT)
        );
        // Only a line the second read decides waits for it: not one whose
        // own words open with the call, a vowel-only word and the name, or
        // "OK Lamp".
        assert_eq!(
            ruled.waits_until(10_000_000, Some(&opening("Halem, what time")), &B),
            Some(now + SEGMENT_WAIT)
        );
        for decided in ["Hey Lamp, what time is it?", "A lamp.", "OK Lamp."] {
            assert_eq!(
                ruled.waits_until(10_000_000, Some(&opening(decided)), &B),
                None,
                "{decided}"
            );
        }
        ruled.back(10_580_000, Read::Back(opening("Hey Lamp")));
        assert_eq!(ruled.waits_until(10_000_000, None, &B), None);
        let line = opening("Halem, what time is it");
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((0.62, Ok(Path::Segment), Read::Back(opening("Hey Lamp"))))
        );
        // Another line, with no step in its window: no hearing to rule on.
        assert_eq!(ruled.rule(20_000_000, Some(&line), &B), None);
    }

    /// Quiet's c7647930440: under MORE `whole`, `line_high` stands only on
    /// the hearing in the line's own window. A 0.95 step late in a long
    /// line opens nothing by it; the same step in the window still does.
    #[test]
    fn under_whole_line_high_reads_only_the_lines_own_window() {
        let bars = Bars::from(Some("0.999,0.2,0.5,0.1,off,off,0.9,0.95")).unwrap();
        let talk = opening("So then we moved the whole budget to next week");
        let ruled = decide_more(0.962, Some(&talk), None, &bars, false);
        assert_eq!(ruled, Ok(Path::LineHigh));
        // The step was late in the line; the window's own best was 0.4.
        assert_eq!(
            line_high_on_its_window(ruled, Some(0.4), Some(&talk), &bars),
            Err(Refused::NoPath)
        );
        assert_eq!(
            line_high_on_its_window(ruled, None, Some(&talk), &bars),
            Err(Refused::NoPath)
        );
        // In the window: it stands.
        assert_eq!(
            line_high_on_its_window(ruled, Some(0.962), Some(&talk), &bars),
            Ok(Path::LineHigh)
        );
        // Other paths are untouched.
        assert_eq!(
            line_high_on_its_window(Ok(Path::Sure), Some(0.1), Some(&talk), &bars),
            Ok(Path::Sure)
        );
    }

    /// Reviewer 3's second P2 on #10175: a read the rule wanted and never
    /// sent is no evidence either. A segment whose sound is under 0.6 s, or
    /// not yet whole when the line is ruled, keeps a hearing from 0.9
    /// ([`Path::Unread`]); under 0.9, no call. With the segment's bar off
    /// no read is wanted, and nothing is kept.
    #[test]
    fn a_read_wanted_and_never_sent_keeps_lamp_names_own_bar() {
        let now = std::time::Instant::now();
        let line = opening("What time is it");
        for (top, ruled) in [(0.95, Ok(Path::Unread)), (0.85, Err(Refused::NoPath))] {
            // Too short: 0.4 s of the turn's sound holds the segment.
            let mut ruled_now = Ruled::default();
            heard(&mut ruled_now, 10_500_000, &[0.6, top]);
            ruled_now.sound(4, &vec![1; 16_000 * 4 / 10], 11_000_000);
            assert!(ruled_now.due(&B, now).is_empty(), "{top}");
            assert_eq!(
                ruled_now.rule(10_000_000, Some(&line), &B),
                Some((top, ruled, Read::None)),
                "short, {top}"
            );
            // Not yet whole: the line ruled before its segment's end.
            let mut ruled_now = Ruled::default();
            heard(&mut ruled_now, 10_500_000, &[0.6, top]);
            ruled_now.sound(4, &vec![1; 16_000], 10_700_000);
            assert!(ruled_now.due(&B, now).is_empty(), "{top}");
            assert_eq!(
                ruled_now.rule(10_000_000, Some(&line), &B),
                Some((top, ruled, Read::None)),
                "not whole, {top}"
            );
        }
        // A line of another name after a greeting: a call to someone else.
        let another = opening("Hey Sam, what time is it?");
        assert_eq!(
            unread_keeps(Err(Refused::NoPath), 0.998, &Read::Late, Some(&another), &B),
            Err(Refused::NoPath)
        );
        // No read wanted: the segment's bar off.
        let off = Bars { segment: None, ..B };
        assert_eq!(
            unread_keeps(Err(Refused::NoPath), 0.95, &Read::None, None, &off),
            Err(Refused::NoPath)
        );
        // A read that came back and said something else: no keep.
        assert_eq!(
            unread_keeps(
                Err(Refused::NoPath),
                0.95,
                &Read::Back(opening("What time")),
                None,
                &B
            ),
            Err(Refused::NoPath)
        );
    }

    /// Late hearings (#10175, Reviewer 3's P2): one that calls on what its
    /// read said is the line's before one kept only because its read never
    /// came; with no such call, the unread one from lamp-name's bar is kept.
    #[test]
    fn a_late_hearing_called_by_its_read_wins_over_one_kept_unread() {
        let now = std::time::Instant::now();
        let feed = |ruled: &mut Ruled, with_second: bool| {
            heard(ruled, 13_400_000, &[0.6, 0.95]);
            if with_second {
                heard(ruled, 15_000_000, &[0.4, 0.6]);
            }
            let mut segments = Vec::new();
            for end_us in [14_200_000, 16_000_000, 17_000_000] {
                ruled.sound(4, &vec![1; 16_000], end_us);
                segments.extend(ruled.due(&B, now).into_iter().map(|(at, _)| at));
            }
            segments
        };
        let mut ruled = Ruled::default();
        let segments = feed(&mut ruled, true);
        assert_eq!(segments.len(), 2, "{segments:?}");
        // The first's read never comes; the second's opens with the call.
        ruled.back(segments[1], Read::Back(opening("Hey Lamp")));
        let late = ruled.rule_late(4, 10_000_000, &B).unwrap();
        assert_eq!((late.at_us, late.ruling), (segments[1], Ok(Path::Segment)));
        // Alone, the unread one is kept from lamp-name's bar.
        let mut ruled = Ruled::default();
        let segments = feed(&mut ruled, false);
        assert_eq!(segments.len(), 1, "{segments:?}");
        let late = ruled.rule_late(4, 10_000_000, &B).unwrap();
        assert_eq!(
            (late.at_us, late.ruling, late.read),
            (segments[0], Ok(Path::Unread), Read::Late)
        );
    }

    /// A late or failed second read is counted, and is no evidence against
    /// the hearing: from lamp-name's own bar (0.9) the hearing keeps its
    /// call ([`Path::Unread`]); under it, no call. A read that came back
    /// and said something else still refuses (Reviewer 3's P2 on #10175).
    #[test]
    fn a_late_or_failed_second_read_is_counted_and_keeps_lamp_names_own_bar() {
        let now = std::time::Instant::now();
        let line = opening("What time is it");
        // Late: ruled while the read is out, and its words coming after
        // change nothing.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.95, 0.97]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((0.97, Ok(Path::Unread), Read::Late))
        );
        ruled.back(10_500_000, Read::Back(opening("Hey Lamp")));
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((0.97, Ok(Path::Unread), Read::Late))
        );
        assert_eq!((ruled.late, ruled.failed), (1, 0));
        // Under lamp-name's own bar, a late read keeps nothing.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.6, 0.85]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((0.85, Err(Refused::NoPath), Read::Late))
        );
        // Back, and something else: it refuses at any score under sure.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.95, 0.97]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        ruled.back(10_500_000, Read::Back(opening("What time is it")));
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((
                0.97,
                Err(Refused::NoPath),
                Read::Back(opening("What time is it"))
            ))
        );
        // Failed.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.95, 0.97]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        ruled.back(10_500_000, Read::Failed);
        assert_eq!(
            ruled.rule(10_000_000, Some(&line), &B),
            Some((0.97, Ok(Path::Unread), Read::Failed))
        );
        assert_eq!((ruled.late, ruled.failed), (0, 1));
        // The line's own words open a call without it: the read still out
        // is not read, and not counted late.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.4]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        assert_eq!(
            ruled.rule(10_000_000, Some(&opening("Hey Lamp, hi")), &B),
            Some((0.4, Ok(Path::Line), Read::None))
        );
        assert_eq!((ruled.late, ruled.failed), (0, 0));
    }

    #[test]
    fn a_sure_hearing_and_one_under_the_segments_bar_have_no_second_read() {
        let now = std::time::Instant::now();
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.5, 0.9995]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert!(ruled.due(&B, now).is_empty());
        assert_eq!(
            ruled.rule(10_000_000, None, &B),
            Some((0.9995, Ok(Path::Sure), Read::None))
        );
        // Its line's own words opening with OK Lamp: no call.
        assert_eq!(
            ruled.rule(10_000_000, Some(&opening("OK Lamp")), &B),
            Some((0.9995, Err(Refused::OkLamp), Read::None))
        );
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.15, 0.29]);
        ruled.sound(4, &vec![1; 16_000 * 2], 11_500_000);
        assert!(ruled.due(&B, now).is_empty());
        assert_eq!(
            ruled.rule(10_000_000, Some(&opening("Hi Lam")), &B),
            Some((0.29, Ok(Path::Line), Read::None))
        );
    }

    /// Only a turn's own sound is ever cut: a hearing no turn holds is not
    /// read, and another turn's sound is not this one's.
    #[test]
    fn a_segment_is_cut_from_its_own_turns_sound_only() {
        let now = std::time::Instant::now();
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.6]);
        assert!(ruled.due(&B, now).is_empty(), "no turn");
        // A turn whose sound begins after the segment's end holds none of it.
        ruled.sound(5, &vec![1; 16_000], 13_000_000);
        assert!(ruled.due(&B, now).is_empty());
        assert_eq!(
            ruled.rule(10_000_000, None, &B),
            Some((0.6, Err(Refused::NoPath), Read::None))
        );
        // A new turn starts its sound afresh.
        let mut ruled = Ruled::default();
        ruled.sound(4, &vec![1; 16_000 * 3], 9_000_000);
        heard(&mut ruled, 10_500_000, &[0.6]);
        ruled.sound(5, &vec![2; 16_000], 11_000_000);
        let due = ruled.due(&B, now);
        assert_eq!(due.len(), 1);
        assert!(due[0].1.iter().all(|sample| *sample == 2));
        assert_eq!(due[0].1.len(), 16_000 * 95 / 100);
        // Steps going on with no turn: the segment is let go after 5 s.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.6]);
        ruled.step(16_000_000, 0.12, &B);
        assert!(ruled.due(&B, now).is_empty());
        ruled.sound(6, &vec![1; 16_000 * 5], 12_000_000);
        assert!(ruled.due(&B, now).is_empty(), "let go");
    }

    /// No hearing opens a call without a line the voice took, at any score:
    /// a sure one that fell in no line's window is told once, as no call.
    #[test]
    fn a_sure_hearing_in_no_line_is_told_once_and_opens_nothing() {
        let mut ruled = Ruled::default();
        // Sure at 3.0 s, and again at 6.0 s; a line begins at 10.0 s with a
        // sure hearing of its own.
        heard(&mut ruled, 3_000_000, &[0.5, 0.9995, 0.9999]);
        heard(&mut ruled, 6_000_000, &[0.9992]);
        heard(&mut ruled, 10_400_000, &[0.9996]);
        assert_eq!(ruled.no_line(10_000_000), vec![0.9999, 0.9992]);
        assert_eq!(ruled.no_line(10_000_000), Vec::<f32>::new(), "once");
        assert_eq!(
            ruled.rule(10_000_000, None, &B),
            Some((0.9996, Ok(Path::Sure), Read::None))
        );
        // The line's own is not told as no line's by the next line.
        assert_eq!(ruled.no_line(30_000_000), Vec::<f32>::new());
        // With sure off nothing is sure, so nothing is told.
        let off = Bars::from(Some("off,0.1,0.5,0.3,off,off")).unwrap();
        let mut ruled = Ruled::default();
        ruled.step(3_000_000, 1.0, &off);
        assert_eq!(ruled.no_line(10_000_000), Vec::<f32>::new());
    }

    /// The first builder's ruling on #9732: a line the score or its own
    /// words decide waits for no second read, ignores one that is back, and
    /// counts one still out as nothing.
    #[test]
    fn a_line_decided_without_the_second_read_neither_waits_for_it_nor_reads_it() {
        let now = std::time::Instant::now();
        let sent = |ruled: &mut Ruled| {
            heard(ruled, 10_500_000, &[0.45, 0.62, 0.55]);
            ruled.sound(4, &vec![7; 16_000 * 2], 11_500_000);
            assert_eq!(ruled.due(&B, now).len(), 1);
        };
        // Sure only after the read was sent.
        let mut ruled = Ruled::default();
        sent(&mut ruled);
        heard(&mut ruled, 10_900_000, &[0.9995]);
        let long = opening("What time is it?");
        assert_eq!(ruled.waits_until(10_000_000, Some(&long), &B), None);
        assert_eq!(
            ruled.rule(10_000_000, Some(&long), &B),
            Some((0.9995, Ok(Path::Sure), Read::None))
        );
        assert_eq!((ruled.late, ruled.failed), (0, 0));
        // The line's own words, above the segment's bar, with the read out,
        // and with it back as "OK Lamp".
        for (line, path) in [
            ("Hey Lamp, what time is it?", Path::Line),
            ("A lamp, what time is it?", Path::LineVowel),
        ] {
            for back in [false, true] {
                let mut ruled = Ruled::default();
                sent(&mut ruled);
                if back {
                    ruled.back(10_500_000, Read::Back(opening("OK Lamp")));
                }
                let line = opening(line);
                assert_eq!(ruled.waits_until(10_000_000, Some(&line), &B), None);
                assert_eq!(
                    ruled.rule(10_000_000, Some(&line), &B),
                    Some((0.62, Ok(path), Read::None))
                );
                assert_eq!((ruled.late, ruled.failed), (0, 0));
            }
        }
    }

    /// Reviewer-three's P2 on #9732: a turn over, stopped, muted or made
    /// private takes its kept sound and its reads with it, and a result
    /// that comes afterwards puts nothing back.
    #[test]
    fn a_retired_turns_sound_and_reads_go_and_a_late_result_restores_nothing() {
        let now = std::time::Instant::now();
        let long = opening("What time is it?");
        for all in [false, true] {
            // A read out for request 4.
            let mut ruled = Ruled::default();
            heard(&mut ruled, 10_500_000, &[0.45, 0.62, 0.55]);
            ruled.sound(4, &vec![7; 16_000 * 2], 11_500_000);
            assert_eq!(ruled.due(&B, now).len(), 1);
            if all {
                ruled.retire_all();
            } else {
                ruled.retire(4);
            }
            assert_eq!(ruled.waits_until(10_000_000, Some(&long), &B), None);
            ruled.back(10_500_000, Read::Back(opening("Hey Lamp")));
            assert_eq!(
                ruled.rule(10_000_000, Some(&long), &B),
                Some((0.62, Err(Refused::NoPath), Read::None)),
                "the result came after: no evidence"
            );
            assert_eq!((ruled.late, ruled.failed), (0, 0));
            // A segment waiting for its sound is never cut from sound
            // heard before, nor from more of the retired turn's.
            let mut ruled = Ruled::default();
            heard(&mut ruled, 10_500_000, &[0.45, 0.62]);
            ruled.sound(4, &vec![7; 16_000], 10_700_000);
            assert!(ruled.due(&B, now).is_empty(), "not whole yet");
            if all {
                ruled.retire_all();
            } else {
                ruled.retire(4);
            }
            ruled.sound(4, &vec![7; 16_000], 11_700_000);
            assert!(ruled.due(&B, now).is_empty());
            // The next turn's own hearing is read as ever.
            heard(&mut ruled, 20_500_000, &[0.45, 0.62]);
            ruled.sound(5, &vec![7; 16_000 * 2], 21_500_000);
            assert_eq!(ruled.due(&B, now).len(), 1);
        }
        // Retiring an older turn leaves the turn in hand's read alone.
        let mut ruled = Ruled::default();
        heard(&mut ruled, 10_500_000, &[0.45, 0.62, 0.55]);
        ruled.sound(4, &vec![7; 16_000 * 2], 11_500_000);
        assert_eq!(ruled.due(&B, now).len(), 1);
        ruled.retire(3);
        ruled.back(10_500_000, Read::Back(opening("Hey Lamp")));
        assert_eq!(
            ruled.rule(10_000_000, Some(&long), &B),
            Some((0.62, Ok(Path::Segment), Read::Back(opening("Hey Lamp"))))
        );
    }

    /// How far a read's first two words are from the call, in letter edits
    /// (the lamp-side probe's `opening_distance`): after the fillers, the
    /// letters a to z only, at most 12 of them, the nearest of the three
    /// openings.
    #[test]
    fn a_reads_distance_from_the_call_is_counted_as_the_probe_counts_it() {
        let edits = |words: &str| {
            let all = tokens(words);
            let fillers = all
                .iter()
                .take_while(|token| FILLERS.contains(&token.as_str()))
                .count();
            edits_from_the_call(&all[fillers..])
        };
        for (words, distance) in [
            ("Hey Lamp", 0),
            ("Hay lamp, what time is it?", 1),
            ("Hey Liam", 2),
            ("Hey Dan", 3),
            ("Hi Lamp.", 0),
            ("Hello, Lamp!", 0),
            ("Um, uh, hey lump", 1),
            ("Heylamp", 0),
            ("Hey", 4),
            ("He'll amp it", 1),
            ("Hello lamplighters all", 3),
            ("What time is it", 6),
        ] {
            assert_eq!(edits(words), Some(distance), "{words:?}");
        }
        assert_eq!(edits(""), None);
        assert_eq!(edits("um, uh"), None);
        assert_eq!(distance("heylamp", "heylamp"), 0);
        assert_eq!(distance("haylamp", "heylamp"), 1);
        assert_eq!(distance("heyliam", "heylamp"), 2);
        assert_eq!(distance("heydan", "heylamp"), 3);
        assert_eq!(distance("", "hilamp"), 6);
        // Near: two edits or fewer, and not a class with its own tier.
        for (words, near) in [
            ("Hay lamp", true),
            ("Hey lump, lights", true),
            ("Hey Liam", true),
            ("Hey Dan", false),
            ("Hey Lamp", false),
            ("Hey Lamb", false),
            ("OK Lamp", false),
            ("Okay lamp", false),
            ("", false),
            ("What time is it", false),
        ] {
            assert_eq!(opening(words).near, near, "{words:?}");
        }
    }

    /// The seventh bar: a second read of the segment that opens nearly as
    /// the call makes a hearing at that bar a call, after every other
    /// path. Off unless given, and six bars mean what they did.
    #[test]
    fn a_segment_read_nearly_the_call_is_one_from_the_seventh_bar_only() {
        let seven = Bars::from(Some("0.999,0.1,0.5,0.3,off,off,0.9")).unwrap();
        assert_eq!(seven.near, Some(0.9));
        assert_eq!(
            Bars {
                near: None,
                ..seven
            },
            Bars::DEFAULT
        );
        let six = Bars::from(Some("0.999,0.1,0.5,0.3,off,off")).unwrap();
        assert_eq!(six, Bars::DEFAULT);
        assert_eq!((six.near, Bars::FROZEN.near), (None, None));
        let off = Bars::from(Some("0.999,0.1,0.5,0.3,off,off,off")).unwrap();
        assert_eq!(off, Bars::DEFAULT);
        assert_eq!(
            seven.told(),
            "sure=0.999 line=0.1 vowel=0.5 segment=0.3 greeting=off short=off near=0.9 high=0.99"
        );
        // The bar reads no score under the segment's, so `--steps` is as it was.
        assert_eq!(seven.lowest(), Some(0.1));

        let line = opening("Tell me what time it is");
        let near = opening("Hay lamp");
        let far = opening("Hey Dan");
        let ok = opening("OK Lamp");
        assert!(near.near && !far.near && !line.near);
        // Opens at the bar, closed under it.
        assert_eq!(
            decide(0.9, Some(&line), Some(&near), &seven),
            Ok(Path::SegmentNear)
        );
        assert_eq!(
            decide(0.998, Some(&line), Some(&near), &seven),
            Ok(Path::SegmentNear)
        );
        assert_eq!(
            decide(0.89, Some(&line), Some(&near), &seven),
            Err(Refused::NoPath)
        );
        // A far read; the bar off; six bars; the frozen bars.
        assert_eq!(
            decide(0.95, Some(&line), Some(&far), &seven),
            Err(Refused::NoPath)
        );
        for bars in [off, six, Bars::DEFAULT] {
            assert_eq!(
                decide(0.95, Some(&line), Some(&near), &bars),
                Err(Refused::NoPath)
            );
        }
        assert_ne!(
            decide(
                0.95,
                Some(&line),
                Some(&opening("Hay lamp, what is the time")),
                &Bars::FROZEN
            ),
            Ok(Path::SegmentNear)
        );
        // "OK Lamp" on either side still refuses.
        assert_eq!(
            decide(0.95, Some(&ok), Some(&near), &seven),
            Err(Refused::OkLamp)
        );
        assert_eq!(
            decide(0.95, Some(&line), Some(&ok), &seven),
            Err(Refused::OkLamp)
        );
        // The line's own words nearly the call open nothing: the tier is
        // the second read's alone. From 0.99 a line of three words or more
        // is [`Path::LineHigh`]'s, near or not.
        let near_line = opening("Hay lamp, what time is it?");
        assert!(near_line.near);
        assert_eq!(
            decide(0.95, Some(&near_line), None, &seven),
            Err(Refused::NoPath)
        );
        assert_eq!(
            decide(0.995, Some(&near_line), None, &seven),
            Ok(Path::LineHigh)
        );
        assert_eq!(
            decide(0.95, Some(&near_line), Some(&far), &seven),
            Err(Refused::NoPath)
        );
        // A read of a class with its own tier is ruled by that tier and
        // never reaches this one, also under this bar.
        for own in ["Hey Lamp", "Hi Lamb", "Um, hello lamp"] {
            let own = opening(own);
            assert!(!own.near);
            for score in [0.3, 0.95] {
                assert_eq!(
                    decide(score, Some(&line), Some(&own), &seven),
                    Ok(Path::Segment),
                    "{score}"
                );
            }
        }
        // With the segment's bar off no second read is made, so none opens.
        let unread = Bars::from(Some("0.999,0.1,0.5,off,off,off,0.9")).unwrap();
        assert!(!reads_the_segment(0.95, &unread));
        assert_eq!(
            decide(0.95, Some(&line), Some(&near), &unread),
            Err(Refused::NoPath)
        );
        // The journal's line: the path and classes, never a word.
        let said = ruled(
            Some(7),
            decide(0.93, Some(&line), Some(&near), &seven),
            0.93,
            Some(&line),
            &Read::Back(near),
            1_210,
        );
        assert_eq!(
            said,
            "lamp-voice second: request 7: name words: call path=segment_near score=0.930 line=other line_words=6 segment=other segment_words=2 after_ms=1210 (LAMP_NAME_WORDS)"
        );
        assert!(!said.to_lowercase().contains("hay") && !said.contains("Tell"));
    }

    #[test]
    fn the_more_steps_are_shadow_or_on_exactly_and_off_otherwise() {
        assert_eq!(More::from(Some("on")), More::On);
        assert_eq!(More::from(Some("shadow")), More::Shadow);
        assert_eq!(More::from(Some("whole")), More::Whole);
        assert!(More::Whole.rules() && More::On.rules());
        assert!(!More::Shadow.rules() && !More::Off.rules());
        assert!(!More::Whole.another() && More::On.another() && More::Shadow.another());
        for off in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("Shadow"),
            Some("1"),
        ] {
            assert_eq!(More::from(off), More::Off, "{off:?}");
        }
        assert_eq!(Path::LineAnother.as_str(), "line_another");
    }

    /// #9697, 12 Dec (GOAL-RUN 1's yw, plays 159 and 175 at 0.962 and
    /// 0.963 on `other` lines): `line_high`'s bar is the eighth of
    /// `LAMP_NAME_WORDS_BARS`. Unless given it is 0.99, as before; given,
    /// the path calls from it, never under it; `off` takes the path away.
    /// What it never takes stays untaken at any bar.
    #[test]
    fn line_highs_bar_is_the_eighth_and_settable() {
        let seven = Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9")).unwrap();
        assert_eq!(seven.high, Some(HIGH_WORDS_BAR));
        assert_eq!(Bars::DEFAULT.high, Some(HIGH_WORDS_BAR));
        let low = Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9,0.95")).unwrap();
        assert_eq!((low.near, low.high), (Some(0.9), Some(0.95)));
        let off = Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9,off")).unwrap();
        assert_eq!(off.high, None);
        assert!(Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9,0.95,0.9")).is_err());
        assert!(Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9,0.01")).is_err());
        assert!(low.told().ends_with(" near=0.9 high=0.95"));

        let long = opening("Okay so what time is it now");
        for (bars, score, ruled) in [
            (&seven, 0.962, Err(Refused::NoPath)),
            (&low, 0.962, Ok(Path::LineHigh)),
            (&low, 0.95, Ok(Path::LineHigh)),
            (&low, 0.949, Err(Refused::NoPath)),
            (&off, 0.998, Err(Refused::NoPath)),
        ] {
            assert_eq!(
                decide(score, Some(&long), None, bars),
                ruled,
                "{score} {:?}",
                bars.high
            );
        }
        // Never by it, at any bar: two words, another name, "OK Lamp".
        for (words, ruled) in [
            ("Okay then", Err(Refused::NoPath)),
            ("Hey Sam, what time is it?", Err(Refused::NoPath)),
            ("OK Lamp, what time is it?", Err(Refused::OkLamp)),
        ] {
            assert_eq!(
                decide(0.97, Some(&opening(words)), None, &low),
                ruled,
                "{words}"
            );
        }
    }

    /// #9697, 11 Dec (DAY yw's plays 14 and 161): a high hearing on a
    /// line of three words or more is a call from 0.99 by its own path,
    /// and never one of one or two words, of another name after a
    /// greeting, of no words, or "OK Lamp".
    #[test]
    fn a_high_hearing_on_a_line_of_three_words_or_more_is_a_call() {
        let bars = Bars::DEFAULT;
        let long = opening("Okay so what time is it now");
        assert_eq!(long.class, Class::Other);
        for score in [HIGH_WORDS_BAR, 0.996, 0.998] {
            assert_eq!(
                decide(score, Some(&long), None, &bars),
                Ok(Path::LineHigh),
                "{score}"
            );
        }
        // Under it: yw's 391 (0.939), and every floor, non-call and video
        // row the cell read at 0.93 (0.930 to 0.989).
        for score in [0.939, 0.989] {
            assert_eq!(
                decide(score, Some(&long), None, &bars),
                Err(Refused::NoPath),
                "{score}"
            );
        }
        // Sure is still sure, and the call in the words still the line's.
        assert_eq!(decide(0.999, Some(&long), None, &bars), Ok(Path::Sure));
        let call = opening("Hey Lamp, what time is it?");
        assert_eq!(decide(0.95, Some(&call), None, &bars), Ok(Path::Line));
        // One or two words: the talk rows at 0.951 and 0.994.
        for short in ["Okay", "Okay then"] {
            assert_eq!(
                decide(0.994, Some(&opening(short)), None, &bars),
                Err(Refused::NoPath),
                "{short}"
            );
        }
        // Three words, fillers too, is the least.
        assert_eq!(
            decide(0.995, Some(&opening("Okay then right")), None, &bars),
            Ok(Path::LineHigh)
        );
        // Another name after a greeting: the neighbour's loop's lines.
        let another = opening("Hey Sam, what time is it?");
        assert_eq!(another.class, Class::GreetingAnotherName);
        assert_eq!(
            decide(0.998, Some(&another), None, &bars),
            Err(Refused::NoPath)
        );
        // "OK Lamp" and no words are never this path's.
        assert_eq!(
            decide(
                0.998,
                Some(&opening("OK Lamp, what time is it?")),
                None,
                &bars
            ),
            Err(Refused::OkLamp)
        );
        assert_eq!(
            decide(0.998, Some(&opening("")), None, &bars),
            Err(Refused::NoPath)
        );
        // No line's words back: nothing for it to read.
        assert_eq!(decide(0.998, None, None, &bars), Err(Refused::NoPath));
        assert_eq!(Path::LineHigh.as_str(), "line_high");
        // After the second read: its "OK Lamp" still refuses, its call
        // still calls by its own path, and the line waits for it.
        let ok_lamp = opening("OK Lamp");
        assert_eq!(
            decide(0.995, Some(&long), Some(&ok_lamp), &bars),
            Err(Refused::OkLamp)
        );
        assert_eq!(
            decide(0.95, Some(&long), Some(&call), &bars),
            Ok(Path::Segment)
        );
        assert_eq!(decided_by_the_line(0.95, Some(&long), &bars), None);
    }

    /// #9697, 11 Dec: each second read is said with how it ended and when,
    /// classes and counts only; a late one also with what came after the
    /// wait, measured only.
    #[test]
    fn a_second_read_is_said_with_its_time_and_class_never_a_word() {
        let back = Read::Back(opening("Hey Lamp, what time is it?"));
        assert_eq!(
            read_timed(7, &back, 812, false),
            "lamp-voice second: request 7: name words second read: back class=greeting_lamp words=6 at 812 ms (LAMP_NAME_WORDS)"
        );
        assert_eq!(
            read_timed(7, &back, 4_210, true),
            "lamp-voice second: request 7: name words second read: late past 3000 ms, then back class=greeting_lamp words=6 at 4210 ms, measured only (LAMP_NAME_WORDS)"
        );
        for (read, said) in [
            (Read::Failed, "failed"),
            (Read::None, "given up"),
            (Read::Late, "not back"),
        ] {
            assert!(
                read_timed(7, &read, 10_000, true).contains(&format!("then {said} at 10000 ms")),
                "{said}"
            );
        }
        assert!(!read_timed(7, &back, 812, false).contains("Lamp,"));
        assert_eq!(
            read_ended(7, 4_010, true),
            "lamp-voice second: request 7: name words second read: late past 3000 ms, then ended unanswered at 4010 ms, measured only (LAMP_NAME_WORDS)"
        );
        assert_eq!(
            read_ended(7, 520, false),
            "lamp-voice second: request 7: name words second read: ended unanswered at 520 ms (LAMP_NAME_WORDS)"
        );
    }

    /// #9697: a greeting and another name in the line's own words is a call
    /// from 0.95 with the more steps, and only when no path held: every
    /// other ruling, OK Lamp in either read above all, is decide's own.
    #[test]
    fn another_name_after_a_greeting_is_a_call_from_its_bar_only_with_the_more_steps() {
        let another = opening("Hey Sam, what time is it?");
        assert_eq!(another.class, Class::GreetingAnotherName);
        let bars = Bars::DEFAULT;
        assert_eq!(
            decide(0.97, Some(&another), None, &bars),
            Err(Refused::NoPath)
        );
        assert_eq!(
            decide_more(0.97, Some(&another), None, &bars, true),
            Ok(Path::LineAnother)
        );
        assert_eq!(
            decide_more(ANOTHER_BAR, Some(&another), None, &bars, true),
            Ok(Path::LineAnother)
        );
        assert_eq!(
            decide_more(0.94, Some(&another), None, &bars, true),
            Err(Refused::NoPath)
        );
        // Only the line's own words: another name in the second read alone
        // is no call.
        let other = opening("What time is it?");
        assert_eq!(
            decide_more(0.97, Some(&other), Some(&another), &bars, true),
            Err(Refused::NoPath)
        );
        assert_eq!(
            decide_more(0.97, None, Some(&another), &bars, true),
            Err(Refused::NoPath)
        );
        // OK Lamp in the second read refuses, also where decide does not
        // read it (the segment's bar off).
        let ok = opening("OK Lamp");
        let unread = Bars {
            segment: None,
            ..Bars::DEFAULT
        };
        assert_eq!(
            decide(0.97, Some(&another), Some(&opening("OK Lamp")), &unread),
            Err(Refused::NoPath)
        );
        assert_eq!(
            decide_more(0.97, Some(&another), Some(&ok), &unread, true),
            Err(Refused::OkLamp)
        );
        assert_eq!(
            decide_more(0.97, Some(&another), Some(&ok), &bars, true),
            Err(Refused::OkLamp)
        );
        assert_eq!(
            decide_more(0.97, Some(&ok), None, &bars, true),
            Err(Refused::OkLamp)
        );
        // `whole`: no greeting and another name is a call, at any score;
        // every other ruling as with it.
        assert_eq!(
            decide_more(0.97, Some(&another), None, &bars, false),
            Err(Refused::NoPath)
        );
        assert_eq!(
            decide_more(0.9995, Some(&another), None, &bars, false),
            decide_more(0.9995, Some(&another), None, &bars, true)
        );
        // What decide rules a call, it rules the same.
        let call = opening("Hey Lamp, what time is it?");
        for (score, line) in [(0.2, Some(&call)), (0.9995, Some(&another)), (0.9995, None)] {
            assert_eq!(
                decide_more(score, line, None, &bars, true),
                decide(score, line, None, &bars),
                "{score}"
            );
        }
    }

    /// #9697: the hearing's best over its whole line, from its window's
    /// start to the last sample of its own sound, never less than its
    /// window; the window only for a retired request or another's sound.
    #[test]
    fn a_lines_whole_score_runs_from_its_window_to_its_own_sounds_end() {
        let bars = Bars::DEFAULT;
        let ruled = |end_us: Option<u64>| {
            let mut ruled = Ruled::default();
            ruled.step(9_600_000, 0.99, &bars); // before the window
            ruled.step(10_100_000, 0.2, &bars);
            ruled.step(13_500_000, 0.97, &bars); // after the window's 2.5 s
            if let Some(end_us) = end_us {
                ruled.sound(7, &[3; 1_600], end_us);
            }
            ruled
        };
        assert_eq!(ruled(Some(15_000_000)).whole(7, 10_000_000), Some(0.97));
        assert_eq!(ruled(Some(13_000_000)).whole(7, 10_000_000), Some(0.2));
        // Its sound ended inside its window: the window stands.
        assert_eq!(ruled(Some(11_000_000)).whole(7, 10_000_000), Some(0.2));
        // No sound of it, or another request's: the window only.
        assert_eq!(ruled(None).whole(7, 10_000_000), Some(0.2));
        assert_eq!(ruled(Some(15_000_000)).whole(8, 10_000_000), Some(0.2));
        let mut retired = ruled(Some(15_000_000));
        retired.retire(7);
        assert_eq!(retired.whole(7, 10_000_000), Some(0.2));
        // The rule's own score is still the window's.
        let (score, ruling, _) = ruled(Some(15_000_000))
            .rule(
                10_000_000,
                Some(&opening("Hey Sam, what time is it?")),
                &bars,
            )
            .unwrap();
        assert_eq!((score, ruling), (0.2, Err(Refused::NoPath)));
        assert_eq!(Ruled::default().whole(7, 10_000_000), None);
    }

    #[test]
    fn the_more_steps_shadow_line_holds_rulings_and_scores_and_no_word() {
        let said = more_shadowed(7, Ok(Path::LineAnother), 0.97, Some(Err(Refused::NoPath)));
        assert_eq!(
            said,
            "lamp-voice second: request 7: name words more shadow: would be call path=line_another score_whole=0.970; ruled no call path=no_path (LAMP_NAME_WORDS_MORE)"
        );
        assert!(
            more_shadowed(7, Ok(Path::LineAnother), 0.97, None)
                .ends_with("ruled no call path=no_steps (LAMP_NAME_WORDS_MORE)")
        );
        // Not the rule's own line: the kit's scorer reads `name words: `.
        assert!(!said.contains("name words: "));
    }
}
