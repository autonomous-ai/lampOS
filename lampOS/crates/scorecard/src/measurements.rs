//! The closed fleet-health interchange. Incomplete journal diagnostics never
//! claim graded outcomes. Optional implicit signals require consumer activation.
use crate::{
    implicit::METHODS,
    journal::Reduction,
    schedule::{self, Day},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_FILE: usize = 16 * 1024;
pub const SCHEMA: &str = "lamp-scorecard-measurements/1";
const COHORT: &str = "nightly-journal-v1";
const IMPLICIT_COHORT: &str = "nightly-implicit-v1";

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
    // exposure required by presence and implicit journal diagnostics.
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
    // Its exact private bytes are the source to which all public rows bind.
    let mut projection = serde_json::json!({
        "schema": "lamp-scorecard-journal-source/1",
        "windowStart": start, "windowEnd": end,
        "complete": false, "build": "unknown",
        "journal": reduced.journal,
        "setup": reduced.setup, "presence": reduced.presence,
    });
    if let Some(implicit) = &reduced.implicit {
        projection["implicit"] =
            serde_json::to_value(implicit).map_err(|_| "cannot encode implicit counts")?;
    }
    let source = json(&projection)?;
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
    let mut records = vec![setup, presence];
    if let Some(implicit) = reduced.implicit {
        for ((metric, method), count) in METHODS.into_iter().zip(implicit.counts()) {
            let mut row = record(metric, method, "nightly_export");
            // Method remains part of identity even if a future contract maps
            // several diagnostics to one metric. Existing record IDs stay put.
            row.id = format!(
                "nightly-{}",
                hash(
                    format!(
                        "{lamp_id}\n{}\n{metric}\n{method}\n{IMPLICIT_COHORT}",
                        day.date
                    )
                    .as_bytes()
                )
            );
            row.cohort = IMPLICIT_COHORT.into();
            row.events = Some(count.events);
            row.unknown = count.unknown;
            // Retained event timestamps cannot prove hours of use.
            row.duration_seconds = Some(None);
            records.push(row);
        }
    }
    let measurements = json(&Envelope {
        schema: SCHEMA.into(),
        records,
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
    if envelope.schema != SCHEMA || ![2, 2 + METHODS.len()].contains(&envelope.records.len()) {
        return Err("invalid counts envelope");
    }
    let digest = hash(source);
    let mut previous: Option<&Record> = None;
    let mut ids = std::collections::BTreeSet::new();
    for (index, row) in envelope.records.iter().enumerate() {
        if ![&row.id, &row.lamp_id].into_iter().all(|s| token(s))
            || row.sample
            || row.channel != "current"
            || row.complete
            || row.clock_trusted
            || row.build != "unknown"
            || row.cohort != if index < 2 { COHORT } else { IMPLICIT_COHORT }
            || row.source.sha256 != digest
            || row.source.reference.is_some()
            || !ids.insert(&row.id)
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
            2..=7 => {
                let (metric, method) = METHODS[index - 2];
                row.metric == metric
                    && row.method == method
                    && row.source.kind == "nightly_export"
                    && row.passed.is_none()
                    && row.opportunities.is_none()
                    && (1..=1_000_000_000).contains(&row.unknown)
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
    fn implicit_rows_are_closed_incomplete_counts_and_legacy_days_still_open() {
        let legacy = bundle();
        assert_eq!(
            validate(&legacy.measurements, &legacy.source)
                .unwrap()
                .records
                .len(),
            2
        );
        let day = Day {
            date: "2026-11-29".into(),
            start_us: 1_795_910_400_000_000,
            end_us: 1_795_996_800_000_000,
        };
        let mut reduction = Reducer::new(Window {
            start_us: day.start_us,
            end_us: day.end_us,
        })
        .unwrap()
        .finish()
        .unwrap();
        reduction.implicit = Some(crate::implicit::Summary::default());
        let expanded = make("fixture-lamp", &day, day.end_us + 60_000_000, reduction).unwrap();
        let envelope = validate(&expanded.measurements, &expanded.source).unwrap();
        assert_eq!(envelope.records.len(), 8);
        for (row, &(metric, method)) in envelope.records[2..].iter().zip(&METHODS) {
            assert_eq!((&*row.metric, &*row.method), (metric, method));
            assert_eq!(row.events, Some(0));
            assert_eq!(row.unknown, 1);
            assert_eq!(row.duration_seconds, Some(None));
            assert!(!row.complete && !row.clock_trusted);
            assert_eq!(row.cohort, IMPLICIT_COHORT);
        }
        let ids: std::collections::BTreeSet<_> =
            envelope.records.iter().map(|row| &row.id).collect();
        assert_eq!(ids.len(), 8);
        assert!(expanded.measurements.len() <= MAX_FILE && expanded.source.len() <= MAX_FILE);
        let original: serde_json::Value = serde_json::from_slice(&expanded.measurements).unwrap();
        for (field, value) in [
            ("unknown", serde_json::json!(0)),
            ("events", serde_json::json!(1_000_000_001u64)),
            ("durationSeconds", serde_json::json!(86_400)),
            ("complete", serde_json::json!(true)),
            ("method", serde_json::json!("through_lamp_room_talk_1h")),
            ("words", serde_json::json!("private-canary")),
        ] {
            let mut changed = original.clone();
            changed["records"][2][field] = value;
            assert!(
                validate(&serde_json::to_vec(&changed).unwrap(), &expanded.source).is_err(),
                "{field}"
            );
        }
        let mut duplicate = original;
        duplicate["records"][7]["id"] = duplicate["records"][2]["id"].clone();
        assert!(validate(&serde_json::to_vec(&duplicate).unwrap(), &expanded.source).is_err());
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
