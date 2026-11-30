//! Bounded, counts-only reduction of a journalctl JSON stream.
//!
//! Semantics mirror tools/fleet-health/{journal_source,setup_journal,ghost_journal}.mjs
//! at 097f4f78ce890ec3b1b69737077e0d110c3ade0a. The two diagnostic methods remain
//! incomplete: these logs prove neither setup outcomes nor empty-room exposure.

use regex::Regex;
use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::OnceLock;

const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 256 * 1024;
const MAX_LINES: u64 = 2_000_000;
const MIN_US: u64 = 946_684_800_000_000;
const MAX_US: u64 = 4_102_444_800_000_000;
const MAX_SPAN_US: u64 = 31 * 86_400 * 1_000_000;
const MERGE_US: u64 = 60_000_000;
const PRESENCE_PREFIX: &str = "lamp-eyes: someone at the lamp";

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub start_us: u64,
    pub end_us: u64,
}

/// No variant contains source input, operating-system errors, or identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidWindow,
    InputLimit,
    InvalidEncoding,
    InvalidGrammar,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidWindow => "Journal reduction refused: invalid observation window.",
            Self::InputLimit => "Journal reduction refused: input limit exceeded.",
            Self::InvalidEncoding => "Journal reduction refused: invalid UTF-8.",
            Self::InvalidGrammar => "Journal reduction refused: unavailable diagnostic grammar.",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Serialize)]
pub struct Reduction {
    pub setup: Value,
    pub presence: Value,
    pub journal: Value,
    pub clusters: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implicit: Option<crate::implicit::Summary>,
}

const SETUP_KEYS: [&str; 14] = [
    "toolNoted",
    "toolRefused",
    "redoToolNoted",
    "redoToolRefused",
    "paused",
    "resumed",
    "reasked",
    "faceAdmitted",
    "faceStalled",
    "faceFailed",
    "cloudStepHanded",
    "cloudStepNotHanded",
    "cloudDoneHanded",
    "cloudDoneAcked",
];

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Unit {
    Voice,
    Eyes,
    Cloud,
    Name,
    Controls,
    Actions,
    Journald,
    Other,
}

struct Pattern {
    unit: Unit,
    counter: usize,
    regex: Regex,
}

fn patterns() -> Result<&'static Vec<Pattern>, Error> {
    static PATTERNS: OnceLock<Result<Vec<Pattern>, Error>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let step = "(?:where_you_sit|who_you_are|how_you_sound|touch|privacy|giving_way|room_sounds|face_expressions|preferences|try_skill|make_skill)";
        let outcome = "(?:done|skipped|failed|not_available|later)";
        let tool_outcome = "(?:done|skipped|failed|not_available|later|none)";
        let uint = "(?:0|[1-9][0-9]{0,19})";
        // JS bounds this capture in UTF-16 units, checked after matching below.
        let detail = r"(?P<detail>[^\r\n]+)";
        let refused = format!(r"refused \({detail}\)");
        let tool_step = format!("(?:{step}|none)?");
        let redo_step = format!("(?:{step}|all|none)?");
        let geometry = "(?:NoFace|MultipleFaces|Invalid|NativeUnavailable|LowScore|Small|Clipped|Turned)";
        let stall = format!(r"(?:Notice|CuePlayback|Camera|Geometry\({geometry}\)|Pose|Distance|Print|Gallery|Capture|Storage)");
        let step_write = format!(r"(?:, not kept \({detail}\): tried again after a restart)?");
        let done_kept = format!(r"(?:kept|not kept \({detail}\): said again after a restart)");
        let definitions = [
            (Unit::Voice, 0, format!("lamp-voice: onboarding: setup_step step {tool_step} outcome {tool_outcome}: noted")),
            (Unit::Voice, 1, format!("lamp-voice: onboarding: setup_step step {tool_step} outcome {tool_outcome}: {refused}")),
            (Unit::Voice, 2, format!("lamp-voice: onboarding: redo_setup step {redo_step} outcome {tool_outcome}: noted")),
            (Unit::Voice, 3, format!("lamp-voice: onboarding: redo_setup step {redo_step} outcome {tool_outcome}: {refused}")),
            (Unit::Voice, 6, format!(r"lamp-voice: onboarding: {step} not done \({outcome}\): asked again, coached, time {uint}: every walk step is needed")),
            (Unit::Voice, 6, format!("lamp-voice: onboarding: {step}: nothing said in {uint} s: asked again, coached, time {uint}")),
            (Unit::Voice, 4, "lamp-voice: onboarding: paused by voice: nothing asked until they carry on".into()),
            (Unit::Voice, 5, "lamp-voice: onboarding: carried on by voice".into()),
            (Unit::Eyes, 7, format!(r"lamp-eyes: required-face Admitted \{{ at_us: {uint} \}}")),
            (Unit::Eyes, 8, format!(r"lamp-eyes: required-face Stalled \{{ reason: {stall} \}}")),
            (Unit::Eyes, 9, format!(r"lamp-eyes: required-face Failed \{{ reason: {stall} \}}")),
            (Unit::Cloud, 10, format!(r"lamp-cloud: onboarding\.step: {step} handed to the client, walk {uint}{step_write}")),
            (Unit::Cloud, 11, format!(r"lamp-cloud: onboarding\.step: {step} not handed to the client, not tried again, walk {uint}{step_write}")),
            (Unit::Cloud, 12, format!(r"lamp-cloud: onboarding\.done: handed to the client, at {uint}")),
            (Unit::Cloud, 13, format!(r"lamp-cloud: onboarding\.done: acked by the broker, at {uint} {done_kept}")),
        ];
        definitions.into_iter().map(|(unit, counter, body)| {
            // Match the complete message, including any Unicode line separator
            // at its end. None of the JS reference patterns use multiline mode.
            let regex = Regex::new(&format!(r"\A{body}\z"))
                .map_err(|_| Error::InvalidGrammar)?;
            Ok(Pattern { unit, counter, regex })
        }).collect()
    }).as_ref().map_err(|error| *error)
}

struct Presence {
    markers: u64,
    clusters: u64,
    face: u64,
    voice: u64,
    nothing: u64,
    duplicates: u64,
    malformed: u64,
    reversals: u64,
    ignored: u64,
    previous_us: Option<u64>,
    keys: [bool; 103],
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            markers: 0,
            clusters: 0,
            face: 0,
            voice: 0,
            nothing: 0,
            duplicates: 0,
            malformed: 0,
            reversals: 0,
            ignored: 0,
            previous_us: None,
            keys: [false; 103],
        }
    }
}

impl Presence {
    fn entry(&mut self, at_us: u64, unit: Unit, message: &str) {
        if unit != Unit::Eyes {
            self.ignored += 1;
            return;
        }
        let key = match message {
            "lamp-eyes: someone at the lamp (voice)" => Some(101),
            "lamp-eyes: someone at the lamp (nothing)" => Some(102),
            _ => message
                .strip_prefix("lamp-eyes: someone at the lamp (face, ")
                .and_then(|value| value.strip_suffix(" of the picture tall)"))
                .and_then(|height| match height.as_bytes() {
                    [b'0', b'.', a @ b'0'..=b'9', b @ b'0'..=b'9'] => {
                        Some(usize::from(a - b'0') * 10 + usize::from(b - b'0'))
                    }
                    b"1.00" => Some(100),
                    _ => None,
                }),
        };
        let Some(key) = key else {
            if message.starts_with(PRESENCE_PREFIX) {
                self.malformed += 1;
            } else {
                self.ignored += 1;
            }
            return;
        };
        if self.previous_us == Some(at_us) && self.keys[key] {
            self.duplicates += 1;
            return;
        }
        if self.previous_us.is_some_and(|previous| at_us < previous) {
            self.reversals += 1;
        }
        if self
            .previous_us
            .is_none_or(|previous| at_us < previous || at_us - previous > MERGE_US)
        {
            self.clusters += 1;
        }
        if self.previous_us != Some(at_us) {
            self.keys.fill(false);
        }
        self.keys[key] = true;
        self.previous_us = Some(at_us);
        self.markers += 1;
        match key {
            101 => self.voice += 1,
            102 => self.nothing += 1,
            _ => self.face += 1,
        }
    }

    fn diagnostics(&self) -> Value {
        json!({"markers":self.markers,"clusters":self.clusters,"faceMarkers":self.face,
            "voiceMarkers":self.voice,"unknownCauseMarkers":self.nothing,
            "duplicates":self.duplicates,"malformedMarkers":self.malformed,
            "timestampReversals":self.reversals,"invalidTimestamps":0,
            "ignoredEntries":self.ignored,"counting":"consecutive_rising_markers_60s",
            "counterState":"exact"})
    }
}

/// Mutable state contains one bounded line, fixed counters, one boot identifier
/// and one marker timestamp/key set. Opt-in implicit diagnostics add a bounded
/// set of journal cursor hashes, never messages or conversation identifiers.
pub struct Reducer {
    window: Window,
    patterns: &'static Vec<Pattern>,
    line: Vec<u8>,
    error: Option<Error>,
    digest: Sha256,
    bytes: u64,
    lines: u64,
    entries: u64,
    in_window: u64,
    unparsed: u64,
    boots: u64,
    reversals: u64,
    unterminated: u64,
    loss_notices: u64,
    first_us: Option<u64>,
    last_us: Option<u64>,
    previous_us: Option<u64>,
    previous_boot: Option<[u8; 32]>,
    setup: [u64; 14],
    presence: Presence,
    implicit: Option<crate::implicit::Reducer>,
}

impl Reducer {
    pub fn new(window: Window) -> Result<Self, Error> {
        Self::with_implicit(window, false)
    }

    pub fn with_implicit(window: Window, enabled: bool) -> Result<Self, Error> {
        if window.start_us < MIN_US
            || window.end_us > MAX_US
            || window.start_us >= window.end_us
            || window.end_us - window.start_us > MAX_SPAN_US
        {
            return Err(Error::InvalidWindow);
        }
        Ok(Self {
            window,
            patterns: patterns()?,
            line: Vec::with_capacity(MAX_LINE_BYTES),
            error: None,
            digest: Sha256::new(),
            bytes: 0,
            lines: 0,
            entries: 0,
            in_window: 0,
            unparsed: 0,
            boots: 0,
            reversals: 0,
            unterminated: 0,
            loss_notices: 0,
            first_us: None,
            last_us: None,
            previous_us: None,
            previous_boot: None,
            setup: [0; 14],
            presence: Presence::default(),
            implicit: enabled.then(crate::implicit::Reducer::new).transpose()?,
        })
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let result = self.feed_inner(bytes);
        if let Err(error) = result {
            self.error = Some(error);
            self.line.clear();
        }
        result
    }

    fn feed_inner(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let total = self
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or(Error::InputLimit)?;
        if total > MAX_BYTES {
            return Err(Error::InputLimit);
        }
        self.bytes = total;
        self.digest.update(bytes);
        let mut remaining = bytes;
        while let Some(end) = remaining.iter().position(|byte| *byte == b'\n') {
            self.append(&remaining[..end])?;
            self.consume_line()?;
            remaining = &remaining[end + 1..];
        }
        self.append(remaining)
    }

    fn append(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > MAX_LINE_BYTES - self.line.len() {
            return Err(Error::InputLimit);
        }
        self.line.extend_from_slice(bytes);
        Ok(())
    }

    fn consume_line(&mut self) -> Result<(), Error> {
        if self.lines == MAX_LINES {
            return Err(Error::InputLimit);
        }
        self.lines += 1;
        let mut line = std::mem::take(&mut self.line);
        let result = self.reduce_line(&mut line);
        line.clear();
        self.line = line;
        result
    }

    fn reduce_line(&mut self, bytes: &mut [u8]) -> Result<(), Error> {
        std::str::from_utf8(bytes).map_err(|_| Error::InvalidEncoding)?;
        // TextDecoder in the JS scanner strips one leading BOM on each line.
        let bytes = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            &mut bytes[3..]
        } else {
            bytes
        };
        let bytes = if bytes.last() == Some(&b'\r') {
            let end = bytes.len() - 1;
            &mut bytes[..end]
        } else {
            bytes
        };
        if bytes.is_empty()
            || bytes == b"-- No entries --"
            || bytes.starts_with(b"-- Journal begins at ")
        {
            return Ok(());
        }
        if bytes.len() == 43
            && bytes.starts_with(b"-- Boot ")
            && bytes.ends_with(b" --")
            && lower_hex(&bytes[8..40])
        {
            self.boots += 1;
            if let Some(implicit) = &mut self.implicit {
                implicit.gap();
            }
            return Ok(());
        }
        // JSON.parse accepts lone escaped surrogates and overflowing numeric
        // values. Normalize only irrelevant scalar representations in place,
        // after hashing the original bytes, without retaining another line.
        normalize_json_scalars(bytes);
        let row = if bytes.first() == Some(&b'{') {
            serde_json::from_slice::<Fields>(bytes).ok()
        } else {
            None
        };
        let Some(row) = row.and_then(Fields::entry) else {
            self.unparsed += 1;
            if let Some(implicit) = &mut self.implicit {
                implicit.gap();
            }
            return Ok(());
        };
        self.entries += 1;
        if let Some(boot) = row.boot {
            if self.previous_boot.is_some_and(|previous| previous != boot) {
                self.boots += 1;
            }
            self.previous_boot = Some(boot);
        }
        if row.unit == Unit::Journald && loss_notice(&row.message) {
            self.loss_notices += 1;
            if let Some(implicit) = &mut self.implicit {
                implicit.gap();
            }
        }
        if self
            .previous_us
            .is_some_and(|previous| row.at_us < previous)
        {
            self.reversals += 1;
            if let Some(implicit) = &mut self.implicit {
                implicit.gap();
            }
        }
        self.previous_us = Some(row.at_us);
        self.first_us = Some(
            self.first_us
                .map_or(row.at_us, |value| value.min(row.at_us)),
        );
        self.last_us = Some(self.last_us.map_or(row.at_us, |value| value.max(row.at_us)));
        if row.at_us >= self.window.start_us && row.at_us < self.window.end_us {
            self.in_window += 1;
            self.presence.entry(row.at_us, row.unit, &row.message);
            self.setup_entry(row.unit, &row.message);
            if let Some(implicit) = &mut self.implicit {
                implicit.entry(row.unit, &row.message, row.cursor.as_deref());
            }
        }
        Ok(())
    }

    fn setup_entry(&mut self, unit: Unit, message: &str) {
        if message.encode_utf16().count() > 4096
            || message
                .chars()
                .any(|c| c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c))
        {
            return;
        }
        for pattern in self.patterns.iter().filter(|pattern| pattern.unit == unit) {
            if let Some(captures) = pattern.regex.captures(message) {
                if captures
                    .name("detail")
                    .is_some_and(|detail| detail.as_str().encode_utf16().count() > 2048)
                {
                    continue;
                }
                self.setup[pattern.counter] += 1;
                break;
            }
        }
    }

    pub fn finish(mut self) -> Result<Reduction, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if !self.line.is_empty() {
            self.unterminated = 1;
            self.consume_line()?;
        }
        let mut setup = serde_json::Map::new();
        for (key, count) in SETUP_KEYS.iter().zip(self.setup) {
            setup.insert((*key).into(), json!(count));
        }
        setup.extend([
            ("counting".into(), json!("matching_journal_lines")),
            ("attemptBoundary".into(), json!("unavailable")),
            ("replayOrRedo".into(), json!("not_distinguishable")),
            ("countLimit".into(), json!("not_reached")),
        ]);
        // The 2M-line input cap keeps every counter below the JS 1B saturation
        // threshold. Stream availability is the caller's responsibility; no
        // adjacent .unavailable file or other filesystem state is inspected.
        let journal = json!({"sha256":format!("{:x}",self.digest.finalize()),
            "bytes":self.bytes,"lines":self.lines,"entries":self.entries,"inWindow":self.in_window,
            "unparsed":self.unparsed,"bootMarkers":self.boots,"clockReversals":self.reversals,
            "unterminatedLines":self.unterminated,"messageLossNotices":self.loss_notices,
            "firstAt":self.first_us.map(iso),"lastAt":self.last_us.map(iso),"unavailable":false});
        Ok(Reduction {
            setup: Value::Object(setup),
            presence: self.presence.diagnostics(),
            journal,
            clusters: self.presence.clusters,
            implicit: self.implicit.map(crate::implicit::Reducer::finish),
        })
    }
}

fn lower_hex(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

fn loss_notice(message: &str) -> bool {
    let text = message
        .strip_prefix("systemd-journald: ")
        .unwrap_or(message);
    let (tail, suffix) = if let Some(tail) = text.strip_prefix("Suppressed ") {
        (tail, " messages")
    } else if let Some(tail) = text.strip_prefix("Missed ") {
        (tail, " kernel messages")
    } else {
        return false;
    };
    if !matches!(tail.as_bytes().first(), Some(b'1'..=b'9')) {
        return false;
    }
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    let Some(rest) = tail[digits..].strip_prefix(suffix) else {
        return false;
    };
    // JavaScript's non-Unicode \b uses ASCII word characters.
    rest.as_bytes()
        .first()
        .is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
}

fn iso(us: u64) -> String {
    let millis = us / 1000;
    let mut days = millis / 86_400_000 - 10_957; // 2000-01-01 in Unix days.
    let mut year = 2000u64;
    loop {
        let length =
            if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
                366
            } else {
                365
            };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while days >= lengths[month] {
        days -= lengths[month];
        month += 1;
    }
    let seconds = millis / 1000;
    format!(
        "{year:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        month + 1,
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        millis % 1000
    )
}

fn normalize_json_scalars(bytes: &mut [u8]) {
    fn code(bytes: &[u8]) -> Option<u16> {
        if bytes.len() < 6 || &bytes[..2] != b"\\u" {
            return None;
        }
        bytes[2..6].iter().try_fold(0u16, |value, byte| {
            (*byte as char)
                .to_digit(16)
                .map(|digit| value * 16 + digit as u16)
        })
    }
    let mut quoted = false;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                quoted = !quoted;
                index += 1;
            }
            b'\\' if quoted => {
                if let Some(value) = code(&bytes[index..]) {
                    if (0xd800..=0xdbff).contains(&value)
                        && code(&bytes[index + 6..])
                            .is_some_and(|next| (0xdc00..=0xdfff).contains(&next))
                    {
                        index += 12;
                        continue;
                    }
                    if (0xd800..=0xdfff).contains(&value) {
                        bytes[index + 2..index + 6].copy_from_slice(b"fffd");
                    }
                    index += 6;
                } else {
                    index += 2;
                }
            }
            b'-' | b'0'..=b'9' if !quoted => {
                let end = bytes[index..]
                    .iter()
                    .position(|byte| {
                        matches!(byte, b',' | b']' | b'}' | b' ' | b'\t' | b'\r' | b'\n')
                    })
                    .map_or(bytes.len(), |offset| index + offset);
                // All relevant journal values are strings, null, or an invalid
                // type; a JSON number's magnitude is never used. Keep its type
                // while allowing the infinities JSON.parse accepts (1e400).
                if valid_json_number(&bytes[index..end]) {
                    bytes[index] = b'0';
                    bytes[index + 1..end].fill(b' ');
                }
                index = end;
            }
            _ => index += 1,
        }
    }
}

fn valid_json_number(bytes: &[u8]) -> bool {
    let mut index = usize::from(bytes.first() == Some(&b'-'));
    match bytes.get(index) {
        Some(b'0') => index += 1,
        Some(b'1'..=b'9') => {
            index += 1;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
        }
        _ => return false,
    }
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let first = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == first {
            return false;
        }
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(bytes.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        let first = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == first {
            return false;
        }
    }
    index == bytes.len()
}

#[derive(Default)]
enum Field {
    #[default]
    Missing,
    Null,
    Text(String),
    Other,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;
        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = Field;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Field, E> {
                Ok(Field::Text(value.into()))
            }
            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Field, E> {
                Ok(Field::Text(value))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Field, E> {
                Ok(Field::Null)
            }
            fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Field, E> {
                Ok(Field::Other)
            }
            fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Field, E> {
                Ok(Field::Other)
            }
            fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Field, E> {
                Ok(Field::Other)
            }
            fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Field, E> {
                Ok(Field::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Field, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Field::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Field, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Field::Other)
            }
        }
        deserializer.deserialize_any(FieldVisitor)
    }
}

#[derive(Default)]
struct Fields {
    message: Field,
    stamp: Field,
    boot: Field,
    unit: Field,
    identifier: Field,
    cursor: Field,
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldsVisitor;
        impl<'de> Visitor<'de> for FieldsVisitor {
            type Value = Fields;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a journal JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut value = Fields::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "MESSAGE" => value.message = map.next_value()?,
                        "__REALTIME_TIMESTAMP" => value.stamp = map.next_value()?,
                        "_BOOT_ID" => value.boot = map.next_value()?,
                        "_SYSTEMD_UNIT" => value.unit = map.next_value()?,
                        "SYSLOG_IDENTIFIER" => value.identifier = map.next_value()?,
                        "__CURSOR" => value.cursor = map.next_value()?,
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(value)
            }
        }
        deserializer.deserialize_map(FieldsVisitor)
    }
}

struct Entry {
    at_us: u64,
    unit: Unit,
    message: String,
    boot: Option<[u8; 32]>,
    cursor: Option<String>,
}

impl Fields {
    fn entry(self) -> Option<Entry> {
        let Field::Text(message) = self.message else {
            return None;
        };
        let Field::Text(stamp) = self.stamp else {
            return None;
        };
        if !(15..=16).contains(&stamp.len()) || !stamp.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let at_us = stamp.parse::<u64>().ok()?;
        if !(MIN_US..MAX_US).contains(&at_us) {
            return None;
        }
        let boot = match self.boot {
            Field::Missing => None,
            Field::Text(text) if text.len() == 32 && lower_hex(text.as_bytes()) => {
                Some(text.as_bytes().try_into().ok()?)
            }
            _ => return None,
        };
        let cursor = match self.cursor {
            Field::Text(text)
                if !text.is_empty()
                    && text.len() <= 512
                    && text.bytes().all(|byte| byte.is_ascii_graphic()) =>
            {
                Some(text)
            }
            _ => None,
        };
        let unit = if matches!(self.unit, Field::Missing | Field::Null) {
            self.identifier
        } else {
            self.unit
        };
        let unit = if let Field::Text(unit) = unit {
            match unit.strip_suffix(".service").unwrap_or(&unit) {
                "lamp-voice" => Unit::Voice,
                "lamp-eyes" => Unit::Eyes,
                "lamp-cloud" => Unit::Cloud,
                "lamp-name" => Unit::Name,
                "lamp-controls" => Unit::Controls,
                "lamp-actions" => Unit::Actions,
                "systemd-journald" => Unit::Journald,
                _ => Unit::Other,
            }
        } else {
            Unit::Other
        };
        Some(Entry {
            at_us,
            unit,
            message,
            boot,
            cursor,
        })
    }
}
