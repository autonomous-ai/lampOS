//! Literal journal observations, never graded outcomes or unique interactions.
//!
//! Voice request numbers restart within a service invocation. These messages
//! lack the runtime identity and confirmed playout edges needed for 20/30 s
//! joins. Do not infer them from journal receipt time, PID or request adjacency.
use crate::journal::{Error, Unit};
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

/// Saturation refuses further observations instead of evicting a deduplication
/// key and later counting a replay twice. Only matching records occupy slots.
pub const MAX_MARKERS: usize = 4096;
const CUT: usize = 0;
const STOP: usize = 1;
const REPEAT: usize = 2;
const PULL: usize = 3;
const FALSE: usize = 4;
const ENGAGE: usize = 5;

/// The consumer contract pinned on #9158. These metrics are diagnostics only.
pub const METHODS: [(&str, &str); 6] = [
    ("cut_ins", "journal_cut_ins_v1"),
    ("stops", "journal_stops_v1"),
    ("repeats", "journal_repeats_v1"),
    ("pull_aways", "journal_pull_aways_v1"),
    ("false_starts", "journal_false_starts_v1"),
    ("engagement", "journal_engagement_v1"),
];

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Count {
    pub events: u64,
    pub unknown: u64,
}

impl Default for Count {
    fn default() -> Self {
        // A retained journal alone proves neither continuous coverage nor
        // hours of use. An empty scan is not a successful zero observation.
        Self {
            events: 0,
            unknown: 1,
        }
    }
}

/// Every exported value is a fixed label or an integer. There are no raw
/// messages, request identifiers, process/boot identifiers, or user labels.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub cut_ins: Count,
    pub stops: Count,
    pub repeats: Count,
    pub pull_aways: Count,
    pub false_starts: Count,
    pub engagement: Count,
}

impl Summary {
    pub fn counts(&self) -> [Count; 6] {
        [
            self.cut_ins,
            self.stops,
            self.repeats,
            self.pull_aways,
            self.false_starts,
            self.engagement,
        ]
    }

    fn count(&mut self, index: usize) -> &mut Count {
        match index {
            CUT => &mut self.cut_ins,
            STOP => &mut self.stops,
            REPEAT => &mut self.repeats,
            PULL => &mut self.pull_aways,
            FALSE => &mut self.false_starts,
            ENGAGE => &mut self.engagement,
            _ => unreachable!("closed diagnostic metric"),
        }
    }
}

struct Pattern {
    unit: Unit,
    event: Option<usize>,
    unknown: &'static [usize],
    regex: Regex,
}

fn patterns() -> Result<&'static Vec<Pattern>, Error> {
    static PATTERNS: OnceLock<Result<Vec<Pattern>, Error>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let uint = r"(?:0|[1-9][0-9]{0,19})";
        let request = format!(r"lamp-voice second: request {uint}");
        let played = format!("{request}: its answer is played: ");
        // The fixed stop response can be localized. It is discarded, never
        // captured or exported. No free-form user words determine a metric.
        let fixed = r#"[^"\r\n]{1,256}"#;
        let definitions: Vec<(Unit, Option<usize>, &'static [usize], String)> = vec![
            (Unit::Voice, Some(CUT), &[], format!(r"{request}: it began over the lamp's answer, and the model is told so \((?:NOTE|ASKED_MORE)\)")),
            (Unit::Voice, Some(CUT), &[], format!(r"lamp-voice provider: request {uint}: the model is told the person cut in over it")),
            (Unit::Voice, None, &[CUT], format!(r"{request}: it began over the lamp's answer, but has no tie to it: the model is told it may be people's talk, not that it cut in \(LAMP_UNTIED_GOING_ON\)")),
            (Unit::Voice, Some(STOP), &[], format!(r#"{request}: a stop said over the lamp's answer: answered "{fixed}", the model not asked \(LAMP_SPOKEN_STOP_ENDS\)"#)),
            // An observer's tap line and a detector threshold are not an owned
            // cancellation. Do not mix them with classified spoken stops.
            (Unit::Voice, None, &[STOP], "lamp-voice provider: a head tap that stopped the lamp's speech is no call".into()),
            (Unit::Name, None, &[STOP], r"lamp-name: heard a stop word: score=(?:0\.[0-9]{3}|1\.000)".into()),
            (Unit::Voice, None, &[REPEAT, ENGAGE], format!(r#"{played}lamp-name heard "Hey Lamp" at its start, or a tap or a computer's turn called it"#)),
            (Unit::Voice, Some(ENGAGE), &[REPEAT], format!(r"{played}begun within 20 s of the end of the lamp's last words \(LAMP_SIMPLE_CALL\)")),
            (Unit::Voice, None, &[REPEAT, ENGAGE], format!(r#"{played}begun within 15 s of "Hey Lamp" \(LAMP_SIMPLE_CALL\)"#)),
            // This is a no-answer re-sleep decision, not proof of no words.
            (Unit::Voice, Some(FALSE), &[], "lamp-voice: woken by its name, and nothing to answer within 15 s: back to sleep".into()),
            (Unit::Voice, None, &[FALSE], format!(r"{request} heard 0 words, the last {uint} ms after the line ended")),
            (Unit::Voice, None, &[FALSE], format!(r"{request}: its answer is held back: no words heard in it \(LAMP_SIMPLE_CALL\)")),
            (Unit::Voice, None, &[FALSE], format!(r"{request}'s words, cut short, are let go: request {uint} says stop or never mind")),
            // Neither receipt time nor the electrical edge proves an applied
            // physical action within 30 s of confirmed speech. Keep unknown.
            (Unit::Controls, None, &[PULL], format!(r"lamp-controls: privacy slide closed, at_us {uint}, change {uint}, open for {uint} ms")),
            (Unit::Controls, None, &[PULL], format!(r"lamp-controls: hand: gesture LongPress on [a-z_]+ \(SoftwareMute\), {uint} ms, acted on: true")),
            (Unit::Controls, None, &[STOP], format!(r"lamp-controls: hand: gesture Tap on [a-z_]+ \(Stop\), {uint} ms, acted on: true")),
            // The action log omits direction, old value and initiating origin.
            (Unit::Actions, None, &[PULL], format!(r"lamp-actions: (?:volume_step|volume_to): done in {uint} ms")),
        ];
        definitions.into_iter().map(|(unit, event, unknown, body)| {
            let regex = Regex::new(&format!(r"\A{body}\z"))
                .map_err(|_| Error::InvalidGrammar)?;
            Ok(Pattern { unit, event, unknown, regex })
        }).collect()
    }).as_ref().map_err(|error| *error)
}

pub(crate) struct Reducer {
    patterns: &'static Vec<Pattern>,
    summary: Summary,
    seen: BTreeSet<[u8; 32]>,
}

impl Reducer {
    pub(crate) fn new() -> Result<Self, Error> {
        Ok(Self {
            patterns: patterns()?,
            summary: Summary::default(),
            seen: BTreeSet::new(),
        })
    }

    pub(crate) fn gap(&mut self) {
        for index in 0..METHODS.len() {
            self.summary.count(index).unknown += 1;
        }
    }

    pub(crate) fn entry(&mut self, unit: Unit, message: &str, cursor: Option<&str>) {
        if message.len() > 4096 || message.chars().any(char::is_control) {
            return;
        }
        let Some(pattern) = self
            .patterns
            .iter()
            .find(|pattern| pattern.unit == unit && pattern.regex.is_match(message))
        else {
            return;
        };
        // Identity is the journal record, never (request, PID, timestamp).
        // Hashes are ephemeral and are not included in Summary.
        let key = cursor.map(|cursor| <[u8; 32]>::from(Sha256::digest(cursor.as_bytes())));
        if key.is_some_and(|key| self.seen.contains(&key)) {
            return;
        }
        let numbers_valid = message
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .all(|part| part.parse::<u64>().is_ok());
        let accepted = if let Some(key) = key
            && self.seen.len() < MAX_MARKERS
            && numbers_valid
        {
            self.seen.insert(key);
            true
        } else {
            false
        };
        if let Some(index) = pattern.event {
            let count = self.summary.count(index);
            if accepted {
                count.events += 1;
            } else {
                count.unknown += 1;
            }
        }
        for index in pattern.unknown {
            self.summary.count(*index).unknown += 1;
        }
    }

    pub(crate) fn finish(self) -> Summary {
        self.summary
    }
}
