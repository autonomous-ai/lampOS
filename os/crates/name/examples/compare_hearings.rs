//! Offline #10792 experiment. One independent recording per input line:
//! its 80 ms name scores in sound order, separated by spaces. No audio,
//! filenames or transcripts. Output: current and candidate hearing counts.
//! This measures completed hearings, not rising edges or spoken replies.
#![allow(clippy::print_stdout)]

use pai_name::said::Hearings;
use std::io::{self, BufRead};
use std::time::{Duration, Instant};

const BAR: f32 = 0.90;

// A weak peak needs support from at least one adjacent model step.
// The next score is already available when a fall closes a hearing.
// Keep an unresolved boundary peak if its next step was lost.
fn supported(scores: &[f32], i: usize) -> bool {
    let score = scores[i];
    !(BAR..0.95).contains(&score)
        || i == 0
        || i + 1 == scores.len()
        || scores[i - 1] >= 0.80
        || scores[i + 1] >= 0.80
}

fn compare(scores: &[f32]) -> [usize; 2] {
    let start = Instant::now();
    let mut runs = [Hearings::new(BAR), Hearings::new(BAR)];
    let mut counts = [0; 2];
    for (i, &score) in scores.iter().enumerate() {
        let now = start + Duration::from_millis(80 * i as u64);
        let candidate = if supported(scores, i) { score } else { 0.0 };
        for (side, value) in [score, candidate].into_iter().enumerate() {
            counts[side] += usize::from(runs[side].score(value, now).is_some());
        }
    }
    let end = start + Duration::from_millis(80 * scores.len() as u64);
    for (run, count) in runs.iter_mut().zip(&mut counts) {
        *count += usize::from(run.cut(end).is_some());
    }
    counts
}

fn main() -> io::Result<()> {
    for (i, line) in io::stdin().lock().lines().enumerate() {
        let scores = line?
            .split_whitespace()
            .map(|word| {
                word.parse::<f32>()
                    .ok()
                    .filter(|s| (0.0..=1.0).contains(s))
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("invalid score on line {}", i + 1),
                        )
                    })
            })
            .collect::<io::Result<Vec<_>>>()?;
        if scores.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("empty line {}", i + 1),
            ));
        }
        let [current, candidate] = compare(&scores);
        println!("{current}\t{candidate}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_weak_peaks_drop_but_either_neighbor_can_support_one() {
        assert_eq!(compare(&[0.267, 0.904, 0.455]), [1, 0]);
        assert_eq!(compare(&[0.80, BAR, 0.1]), [1, 1]);
        assert_eq!(compare(&[0.1, BAR, 0.80]), [1, 1]);
        assert_eq!(compare(&[0.1, 0.95, 0.1]), [1, 1]);
        assert_eq!(compare(&[0.88, 0.89, 0.88]), [0, 0]);
    }

    #[test]
    fn preserve_edges_and_count_distinct_calls_in_a_continuous_stream() {
        assert_eq!(compare(&[BAR, 0.0]), [1, 1]);
        assert_eq!(compare(&[0.0, BAR]), [1, 1]);
        assert_eq!(
            compare(&[0.1, BAR, BAR, 0.1, 0.1, 0.1, 0.1, 0.99, 0.0]),
            [2, 2]
        );
    }
}
