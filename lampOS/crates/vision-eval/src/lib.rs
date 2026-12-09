//! Measuring the lamp's vision (`docs/vision-eval.md`, scholes-P1).
//!
//! A recorded session is two files in one folder: the eyes' `looks.jsonl`
//! (`lamp_eyes::record`, `--record on`) and the session runner's
//! `timeline.jsonl` (who sat in the seat, and what they were asked to do,
//! stamped on the lamp's clock). From them this crate makes one label and one
//! answer per second and scores the identity rubric, and reads the score
//! bands of same-person and different-person likeness.

pub mod agree;
pub mod attention;
pub mod bands;
pub mod input;
pub mod labels;
pub mod looks;
pub mod score;
pub mod script;
pub mod settle;

/// Read the lines of a JSONL file, skipping blank lines; a line that is not
/// JSON is an error naming its number.
pub fn read_jsonl<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
) -> Result<Vec<T>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))
        })
        .collect()
}
