//! Score historical expression reads against a labelled session (#1671).
use pai_msgs::{SeemsKind, SeemsReader};
use serde::Deserialize;

/// A read counts against a label at most this far from it, either side.
pub const WINDOW_S: u64 = 10;
/// The confidences the error is counted at: a read is judged at each of
/// these it is at or over.
pub const AT_CONFIDENCE: [f32; 5] = [0.5, 0.6, 0.7, 0.8, 0.9];
/// The bar: wrong at most 1 in 10 at the confidence used (#1671).
pub const BAR: f64 = 0.1;
/// Fewer reads judged than this say nothing of the bar: one right read is
/// not "wrong at most 1 in 10" (Reviewer-lead on #2306).
pub const FEWEST_JUDGED: u32 = 20;

#[derive(Debug, Deserialize)]
struct Read {
    t: u64,
    kind: SeemsKind,
    confidence: f32,
    #[serde(default)]
    from: SeemsReader,
}

/// What the person said they felt, at a time a builder noted.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Says {
    Positive,
    Negative,
    /// Neither: a read that names a kind is wrong here.
    Neutral,
}

#[derive(Debug, Deserialize)]
struct Label {
    t: u64,
    says: Says,
}

/// The error at one confidence, for one reader.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub from: SeemsReader,
    pub at: f32,
    /// Reads at or over `at` that named a kind, near a label.
    pub judged: u32,
    pub wrong: u32,
}

impl Row {
    pub fn rate(&self) -> Option<f64> {
        (self.judged > 0).then(|| f64::from(self.wrong) / f64::from(self.judged))
    }
}

/// The reads' lines against the labels' lines: for each reader and each
/// confidence, the reads that named a kind within [`WINDOW_S`] of a label,
/// and how many named the wrong one. An `unsure` read names none and isn't
/// judged. A line that isn't a read or a label is an error, with its number.
pub fn measure(reads: &str, labels: &str) -> Result<Vec<Row>, String> {
    let parse = |text: &str, what: &str| -> Result<Vec<serde_json::Value>, String> {
        text.lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(n, line)| {
                serde_json::from_str(line).map_err(|_| format!("{what} line {} isn't one", n + 1))
            })
            .collect()
    };
    let reads: Vec<Read> = parse(reads, "read")?
        .into_iter()
        .enumerate()
        .map(|(n, v)| serde_json::from_value(v).map_err(|_| format!("read {} isn't one", n + 1)))
        .collect::<Result<_, _>>()?;
    let labels: Vec<Label> = parse(labels, "label")?
        .into_iter()
        .enumerate()
        .map(|(n, v)| serde_json::from_value(v).map_err(|_| format!("label {} isn't one", n + 1)))
        .collect::<Result<_, _>>()?;
    let mut rows = Vec::new();
    for from in [
        SeemsReader::FerPlus,
        SeemsReader::Blendshapes,
        SeemsReader::Expression,
    ] {
        for at in AT_CONFIDENCE {
            let mut row = Row {
                from,
                at,
                judged: 0,
                wrong: 0,
            };
            for read in reads.iter().filter(|read| {
                read.from == from && read.confidence >= at && read.kind != SeemsKind::Unsure
            }) {
                // The nearest label within the window.
                let Some(label) = labels
                    .iter()
                    .filter(|label| label.t.abs_diff(read.t) <= WINDOW_S)
                    .min_by_key(|label| label.t.abs_diff(read.t))
                else {
                    continue;
                };
                row.judged += 1;
                let right = matches!(
                    (read.kind, label.says),
                    (SeemsKind::Positive, Says::Positive) | (SeemsKind::Negative, Says::Negative)
                );
                row.wrong += u32::from(!right);
            }
            if row.judged > 0 {
                rows.push(row);
            }
        }
    }
    Ok(rows)
}

/// The rows as a table, each against [`BAR`].
pub fn table(rows: &[Row]) -> String {
    let mut out = String::from("reader\tat\tjudged\twrong\trate\tunder the bar\n");
    for row in rows {
        let rate = row.rate().unwrap_or(0.0);
        let under = if row.judged < FEWEST_JUDGED {
            "too few"
        } else if rate <= BAR {
            "yes"
        } else {
            "no"
        };
        out.push_str(&format!(
            "{}\t{:.1}\t{}\t{}\t{:.3}\t{}\n",
            match row.from {
                SeemsReader::FerPlus => "fer_plus",
                SeemsReader::Blendshapes => "blendshapes",
                SeemsReader::Expression => "expression",
            },
            row.at,
            row.judged,
            row.wrong,
            rate,
            under
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The measure judges the reader's own confidence: 0.695 is under 0.7.
    #[test]
    fn a_read_just_under_a_cut_off_is_not_judged_at_it() {
        let line = r#"{"t":100,"kind":"positive","confidence":0.695}"#;
        let rows = measure(line, r#"{"t":100,"says":"positive"}"#).unwrap();
        assert!(rows.iter().any(|row| (row.at - 0.6).abs() < 1e-6));
        assert!(
            !rows.iter().any(|row| (row.at - 0.7).abs() < 1e-6),
            "{rows:?}"
        );
    }

    #[test]
    fn reads_are_counted_wrong_or_right_against_the_nearest_label_by_reader_and_confidence() {
        let reads = [
            // Near "positive" at 100: right, then wrong.
            r#"{"t":98,"kind":"positive","confidence":0.92,"from":"blendshapes"}"#,
            r#"{"t":103,"kind":"negative","confidence":0.65,"from":"blendshapes"}"#,
            // Unsure: not judged.
            r#"{"t":104,"kind":"unsure","confidence":0.4,"from":"blendshapes"}"#,
            // Too far from any label: not judged.
            r#"{"t":150,"kind":"negative","confidence":0.95,"from":"blendshapes"}"#,
            // Near "neutral" at 200: any named kind is wrong.
            r#"{"t":205,"kind":"positive","confidence":0.55,"from":"blendshapes"}"#,
            // FER+, from a line before `from` was written: right.
            r#"{"t":301,"kind":"negative","confidence":0.8}"#,
        ]
        .join("\n");
        let labels = [
            r#"{"t":100,"says":"positive"}"#,
            r#"{"t":200,"says":"neutral"}"#,
            r#"{"t":300,"says":"negative"}"#,
        ]
        .join("\n");
        let rows = measure(&reads, &labels).unwrap();
        let at = |from, at: f32| {
            rows.iter()
                .find(|row| row.from == from && (row.at - at).abs() < 1e-6)
                .map(|row| (row.judged, row.wrong))
        };
        assert_eq!(at(SeemsReader::Blendshapes, 0.5), Some((3, 2)));
        assert_eq!(at(SeemsReader::Blendshapes, 0.6), Some((2, 1)));
        assert_eq!(at(SeemsReader::Blendshapes, 0.7), Some((1, 0)));
        assert_eq!(at(SeemsReader::FerPlus, 0.8), Some((1, 0)));
        assert_eq!(at(SeemsReader::FerPlus, 0.9), None);
        let table = table(&rows);
        // So few reads say nothing of the bar, either way.
        assert!(
            table.contains("blendshapes\t0.5\t3\t2\t0.667\ttoo few"),
            "{table}"
        );
        assert!(
            table.contains("blendshapes\t0.7\t1\t0\t0.000\ttoo few"),
            "{table}"
        );
        let many = |judged, wrong| Row {
            from: SeemsReader::FerPlus,
            at: 0.8,
            judged,
            wrong,
        };
        assert!(super::table(&[many(20, 2)]).contains("\tyes\n"));
        assert!(super::table(&[many(20, 3)]).contains("\tno\n"));
        assert!(super::table(&[many(19, 0)]).contains("\ttoo few\n"));
        assert!(measure("not json", &labels).is_err());
        assert!(measure(&reads, r#"{"t":1,"says":"happy"}"#).is_err());
    }
}
