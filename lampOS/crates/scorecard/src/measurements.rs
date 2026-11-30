//! The closed fleet-health interchange. Only the two existing, incomplete
//! journal methods are emitted; diagnostic counts are not labelled outcomes.
use crate::{
    journal::Reduction,
    schedule::{self, Day},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_FILE: usize = 16 * 1024;
pub const SCHEMA: &str = "lamp-scorecard-measurements/1";
const COHORT: &str = "nightly-journal-v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub schema: String,
    pub records: Vec<Record>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub metric: String,
    pub lamp_id: String,
    pub sample: bool,
    pub channel: String,
    pub measured_at: String,
    pub window_start: String,
    pub window_end: String,
    pub clock_trusted: bool,
    pub complete: bool,
    pub build: String,
    pub cohort: String,
    pub method: String,
    pub source: Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opportunities: Option<u64>,
    pub unknown: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<u64>,
    // None means absent (setup); Some(None) means the explicitly unknown
    // exposure required by journal_presence_markers_v1.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_null"
    )]
    pub duration_seconds: Option<Option<u64>>,
}

fn present_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<u64>>, D::Error> {
    Option::<u64>::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: String,
    pub sha256: String,
    pub reference: Option<String>,
}

#[derive(Debug)]
pub struct Bundle {
    pub measurements: Vec<u8>,
    pub source: Vec<u8>,
}

pub fn token(text: &str) -> bool {
    (1..=160).contains(&text.len())
        && text.as_bytes()[0].is_ascii_alphanumeric()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:+-".contains(&b))
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn json<T: Serialize>(value: &T) -> Result<Vec<u8>, &'static str> {
    let mut bytes = serde_json::to_vec(value).map_err(|_| "cannot encode counts")?;
    bytes.push(b'\n');
    if bytes.len() > MAX_FILE {
        return Err("counts file exceeds limit");
    }
    Ok(bytes)
}

pub fn make(
    lamp_id: &str,
    day: &Day,
    measured_us: u64,
    reduced: Reduction,
) -> Result<Bundle, &'static str> {
    if !token(lamp_id) || measured_us < day.end_us || day.start_us >= day.end_us {
        return Err("invalid scorecard metadata");
    }
    let start = schedule::utc(day.start_us)?;
    let end = schedule::utc(day.end_us)?;
    let measured = schedule::utc(measured_us)?;
    // The projection has only fixed vocabulary, counters, times and digests.
    // Its exact private bytes are the source to which both public rows bind.
    let source = json(&serde_json::json!({
        "schema": "lamp-scorecard-journal-source/1",
        "windowStart": start, "windowEnd": end,
        "complete": false, "build": "unknown",
        "journal": reduced.journal,
        "setup": reduced.setup, "presence": reduced.presence,
    }))?;
    let source_hash = hash(&source);
    let record = |metric: &str, method: &str, kind: &str| Record {
        id: format!(
            "nightly-{}",
            hash(format!("{lamp_id}\n{}\n{metric}\n{COHORT}", day.date).as_bytes())
        ),
        metric: metric.into(),
        lamp_id: lamp_id.into(),
        sample: false,
        channel: "current".into(),
        measured_at: measured.clone(),
        window_start: start.clone(),
        window_end: end.clone(),
        // A synchronized clock now does not attest the retained journal's
        // clock on an earlier boot or before synchronization.
        clock_trusted: false,
        complete: false,
        // A scan cannot prove which build produced every retained entry.
        build: "unknown".into(),
        cohort: COHORT.into(),
        method: method.into(),
        source: Source {
            kind: kind.into(),
            sha256: source_hash.clone(),
            reference: None,
        },
        passed: None,
        opportunities: None,
        unknown: 0,
        events: None,
        duration_seconds: None,
    };
    let mut setup = record("setup", "journal_setup_diagnostics_v1", "setup_export");
    setup.passed = Some(0);
    setup.opportunities = Some(0);
    let mut presence = record("ghosts", "journal_presence_markers_v1", "nightly_export");
    presence.events = Some(reduced.clusters);
    presence.unknown = 1;
    presence.duration_seconds = Some(None);
    let measurements = json(&Envelope {
        schema: SCHEMA.into(),
        records: vec![setup, presence],
    })?;
    validate(&measurements, &source)?;
    Ok(Bundle {
        measurements,
        source,
    })
}

/// Validate our narrower producer subset before writing and when reopening a
/// completed day. Foreign/future shapes are never silently sent as our rows.
pub fn validate(bytes: &[u8], source: &[u8]) -> Result<Envelope, &'static str> {
    if bytes.len() > MAX_FILE || source.len() > MAX_FILE {
        return Err("counts file exceeds limit");
    }
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|_| "invalid counts envelope")?;
    if envelope.schema != SCHEMA || envelope.records.len() != 2 {
        return Err("invalid counts envelope");
    }
    let digest = hash(source);
    let mut previous: Option<&Record> = None;
    for (index, row) in envelope.records.iter().enumerate() {
        if ![&row.id, &row.lamp_id].into_iter().all(|s| token(s))
            || row.sample
            || row.channel != "current"
            || row.complete
            || row.clock_trusted
            || row.build != "unknown"
            || row.cohort != COHORT
            || row.source.sha256 != digest
            || row.source.reference.is_some()
        {
            return Err("invalid counts metadata");
        }
        let time = |text: &str| -> Result<jiff::Timestamp, &'static str> {
            if !text.starts_with("20") || !text.ends_with('Z') || text.len() != 24 {
                return Err("invalid counts timestamp");
            }
            text.parse().map_err(|_| "invalid counts timestamp")
        };
        if time(&row.window_start)? >= time(&row.window_end)?
            || time(&row.measured_at)? < time(&row.window_end)?
        {
            return Err("invalid counts window");
        }
        if let Some(before) = previous
            && (before.id == row.id
                || before.lamp_id != row.lamp_id
                || before.window_start != row.window_start
                || before.window_end != row.window_end
                || before.measured_at != row.measured_at)
        {
            return Err("inconsistent counts envelope");
        }
        let valid = match index {
            0 => {
                row.metric == "setup"
                    && row.method == "journal_setup_diagnostics_v1"
                    && row.source.kind == "setup_export"
                    && row.passed == Some(0)
                    && row.opportunities == Some(0)
                    && row.unknown == 0
                    && row.events.is_none()
                    && row.duration_seconds.is_none()
            }
            1 => {
                row.metric == "ghosts"
                    && row.method == "journal_presence_markers_v1"
                    && row.source.kind == "nightly_export"
                    && row.passed.is_none()
                    && row.opportunities.is_none()
                    && row.unknown == 1
                    && row.events.is_some_and(|n| n <= 1_000_000_000)
                    && row.duration_seconds == Some(None)
            }
            _ => false,
        };
        if !valid {
            return Err("invalid counts method");
        }
        previous = Some(row);
    }
    Ok(envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{Reducer, Window};

    pub fn bundle() -> Bundle {
        let day = Day {
            date: "2026-11-29".into(),
            start_us: 1_795_910_400_000_000,
            end_us: 1_795_996_800_000_000,
        };
        let reduced = Reducer::new(Window {
            start_us: day.start_us,
            end_us: day.end_us,
        })
        .unwrap()
        .finish()
        .unwrap();
        make("fixture-lamp", &day, day.end_us + 60_000_000, reduced).unwrap()
    }

    #[test]
    fn incomplete_diagnostics_remain_incomplete_even_with_no_events() {
        let bundle = bundle();
        let result = validate(&bundle.measurements, &bundle.source).unwrap();
        assert_eq!(result.records[0].opportunities, Some(0));
        assert_eq!(result.records[1].duration_seconds, Some(None));
        assert_eq!(result.records[1].unknown, 1);
        assert!(
            result
                .records
                .iter()
                .all(|r| !r.complete && r.build == "unknown")
        );
    }

    #[test]
    fn closed_fields_provenance_and_unknown_exposure_cannot_be_changed() {
        let bundle = bundle();
        let original: serde_json::Value = serde_json::from_slice(&bundle.measurements).unwrap();
        for (field, value) in [
            ("text", serde_json::json!("private canary")),
            ("complete", serde_json::json!(true)),
            ("durationSeconds", serde_json::json!(3600)),
            ("method", serde_json::json!("empty_room_12h")),
        ] {
            let mut changed = original.clone();
            changed["records"][1][field] = value;
            assert!(validate(&serde_json::to_vec(&changed).unwrap(), &bundle.source).is_err());
        }
        assert!(validate(&bundle.measurements, b"changed").is_err());
    }
}
