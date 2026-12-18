//! What made a new OS's unit exit while it started (the Lead's item 3,
//! #9961): `pai-voice` restarted once in Core Loop's 22108 guest, and
//! nothing said why. Each unit's stop is already noted by systemd's
//! `ExecStopPost=` hook (`pai-cloud exit-note`, `deploy/product/
//! exit-note.conf`) in `/run/pai-exits/<unit>@<monotonic µs>.json`: the
//! result, code and status systemd gave, never a success. After the
//! settle, every note since the switch's start mark is said, one line a
//! unit, its first exit first. Said only; never a refusal.
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

/// `pai_cloud::reports::EXITS`.
const EXITS: &str = "run/pai-exits";

/// The fields of `pai_cloud::reports::ExitNote` said here: systemd's own
/// words for a stop, no value of the person's.
#[derive(Deserialize)]
struct Note {
    unit: String,
    result: String,
    code: String,
    status: String,
    at_us: u64,
}

/// The exits noted since `cut` (the host's monotonic clock), by unit: how
/// many, and the first one's result, code and status.
fn since(root: &Path, cut: u64) -> BTreeMap<String, (usize, String)> {
    let mut first: BTreeMap<String, (u64, usize, String)> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(root.join(EXITS)) else {
        return BTreeMap::new();
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Some(note) = crate::regular_file::read(&entry.path(), 4096)
            .ok()
            .and_then(|b| serde_json::from_slice::<Note>(&b).ok())
        else {
            continue;
        };
        // An `ExecCondition=` that said no is a skip, not an exit: the
        // bridge with the kit off (`pai-setup kit check`, Core Loop on 22232).
        if note.at_us < cut || !plain(&note.unit) || note.result == "exec-condition" {
            continue;
        }
        let said = format!(
            "{} ({} {})",
            word(&note.result),
            word(&note.code),
            word(&note.status)
        );
        let seen = first
            .entry(note.unit)
            .or_insert((note.at_us, 0, said.clone()));
        seen.1 += 1;
        if note.at_us < seen.0 {
            (seen.0, seen.2) = (note.at_us, said);
        }
    }
    first
        .into_iter()
        .map(|(unit, (_, n, said))| (unit, (n, said)))
        .collect()
}

/// A unit name as systemd writes it, nothing else.
fn plain(unit: &str) -> bool {
    !unit.is_empty()
        && unit.len() <= 128
        && unit
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.@".contains(&b))
}

/// One of systemd's words, or `?`.
fn word(text: &str) -> &str {
    if !text.is_empty()
        && text.len() <= 32
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        text
    } else {
        "?"
    }
}

/// Each new OS's unit that exited since the switch's start mark, in one
/// line: how many times, and why the first time.
pub(super) fn say(root: &Path, cut: u64) {
    for (unit, (n, first)) in since(root, cut) {
        eprintln!("lamp-update: {}", line(&unit, n, &first));
    }
}

/// `pai_cloud::reports::NOTES_PER_UNIT`: `exit-note` keeps only a unit's
/// newest notes, so at this many the first exit may be gone.
const KEPT: usize = 8;

fn line(unit: &str, n: usize, first: &str) -> String {
    if n >= KEPT {
        format!(
            "{unit} exited {KEPT} or more times while the new OS started; the earliest kept: {first}"
        )
    } else {
        format!("{unit} exited {n} time(s) while the new OS started; the first: {first}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(root: &Path, unit: &str, at: u64, status: &str) {
        let dir = root.join(EXITS);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{unit}@{at}.json")),
            format!(
                r#"{{"unit":"{unit}","result":"exit-code","code":"exited","status":"{status}","at_us":{at},"boot":"b","ran_s":1,"restarts":0}}"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn exits_since_the_start_are_said_first_one_first() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert!(since(root, 0).is_empty(), "no folder, nothing said");
        note(root, "pai-voice.service", 900, "9");
        note(root, "pai-voice.service", 1_200, "2");
        note(root, "pai-voice.service", 1_100, "1");
        note(root, "pai-name.service", 1_500, "SEGV");
        note(root, "bad unit", 1_600, "1");
        note(root, "pai-eyes.service", 1_700, "1; rm -rf");
        let said = since(root, 1_000);
        assert_eq!(
            said["pai-voice.service"],
            (2, "exit-code (exited 1)".to_owned())
        );
        assert_eq!(
            said["pai-name.service"],
            (1, "exit-code (exited SEGV)".to_owned())
        );
        assert_eq!(
            said["pai-eyes.service"],
            (1, "exit-code (exited ?)".to_owned())
        );
        assert_eq!(said.len(), 3);
        say(root, 1_000);
    }

    // Reviewer 1 and Reviewer 4 on #11573, Core Loop on 22232.
    #[test]
    fn a_condition_that_said_no_is_no_exit_and_eight_is_eight_or_more() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join(EXITS);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("pai-bridge.service@1100.json"),
            r#"{"unit":"pai-bridge.service","result":"exec-condition","code":"","status":"","at_us":1100,"boot":"b","ran_s":0,"restarts":0}"#,
        )
        .unwrap();
        // A whole note, but past the bound: never read.
        let mut big = br#"{"unit":"pai-air.service","result":"exit-code","code":"exited","status":"1","at_us":1200,"boot":"b","ran_s":1,"restarts":0}"#.to_vec();
        big.resize(5000, b' ');
        fs::write(dir.join("pai-air.service@1200.json"), big).unwrap();
        for at in 2_000..2_008 {
            note(root, "pai-body.service", at, "1");
        }
        let said = since(root, 1_000);
        assert_eq!(said.keys().collect::<Vec<_>>(), ["pai-body.service"]);
        let (n, first) = &said["pai-body.service"];
        assert_eq!(
            line("pai-body.service", *n, first),
            "pai-body.service exited 8 or more times while the new OS started; the earliest kept: exit-code (exited 1)"
        );
        assert_eq!(
            line("pai-voice.service", 1, "exit-code (exited 1)"),
            "pai-voice.service exited 1 time(s) while the new OS started; the first: exit-code (exited 1)"
        );
    }
}
