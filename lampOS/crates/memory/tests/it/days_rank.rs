//! #9762, `LAMP_MEMORY_RANK_MATCH_FIRST`: a word search ranks by how many
//! of the query's content words an entry holds, one per day first among an
//! equal count. Off, the index's order as before.
use lamp_memory::{
    Options, Person,
    days::Days,
    store::{Ask, LocalTime},
};
use std::{
    fs::{self, DirBuilder},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const NOW: u64 = 1_791_892_800_000;
const DAY: u64 = 86_400_000;
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "lamp-rank-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self(root)
    }

    fn open(&self, on: bool) -> Days {
        let mut days = Days::open(
            Options {
                dir: self.0.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            NOW,
        )
        .unwrap();
        if on {
            days.enable_rank_match_first();
        }
        days
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mai() -> Person {
    Person::new("mai").unwrap()
}

fn ask(query: &str, limit: usize) -> Ask<'_> {
    Ask {
        query: Some(query),
        day: None,
        limit,
        max_bytes: 4096,
    }
}

/// Search and recall ids for `person`, in the order given.
fn found(store: &mut Days, person: &Person, query: &str, limit: usize) -> (Vec<u64>, Vec<u64>) {
    let search = store
        .search(person, &ask(query, limit), false)
        .unwrap()
        .into_iter()
        .map(|record| record.id)
        .collect();
    // Recall gives its entries oldest first: put them back newest first is
    // not needed, only which ones.
    let mut recall: Vec<u64> = store
        .recall(person, &ask(query, limit))
        .unwrap()
        .iter()
        .map(|entry| entry.id())
        .collect();
    recall.sort_unstable();
    (search, recall)
}

/// An old line holding three of the question's words, and six newer ones
/// each holding one of them many times (which the index's score favours).
fn seed(store: &mut Days, person: &Person) -> u64 {
    let old = store
        .append(
            person,
            NOW - 28 * DAY,
            "the old ferry bell went to the Kilbride museum",
            "Good to know.",
            &[],
        )
        .unwrap();
    for (days, line) in [
        (1, "ferry ferry ferry ferry timetable"),
        (2, "bell bell bell bell practice"),
        (3, "museum museum museum museum tickets"),
        (4, "ferry ferry ferry ferry delayed"),
        (5, "bell bell bell bell choir"),
        (6, "museum museum museum museum queue"),
    ] {
        store
            .append(person, NOW - days * DAY, line, "Okay.", &[])
            .unwrap();
    }
    old
}

/// Only the three words: a common word only the old line held would
/// outscore the rest in the index.
const WORDS: &str = "ferry bell museum";

const QUESTION: &str = "where did the ferry bell go, the museum?";

#[test]
fn an_old_entry_with_three_words_beats_newer_one_word_entries() {
    let scratch = Scratch::new("three");
    let mut store = scratch.open(true);
    let old = seed(&mut store, &mai());
    let (search, recall) = found(&mut store, &mai(), QUESTION, 3);
    assert_eq!(search.first(), Some(&old), "{search:?}");
    assert!(recall.contains(&old), "{recall:?}");
}

/// The miss the switch is for: newer short lines holding two of the words
/// many times outscore a long old line holding all three once. Off, the newest three
/// lines exactly (the index's order, as before); on, the old line that holds
/// all three words first.
#[test]
fn off_keeps_the_index_order() {
    let scratch = Scratch::new("off");
    let mut store = scratch.open(false);
    let old = store
        .append(
            &mai(),
            NOW - 28 * DAY,
            "the ferry bell went on a long cart past the harbour and the old church to the town museum with the choir",
            "Okay.",
            &[],
        )
        .unwrap();
    let mut newer = vec![];
    for (days, line) in [
        (1, "ferry ferry ferry bell bell bell"),
        (2, "bell bell bell museum museum museum"),
        (3, "ferry ferry ferry museum museum museum"),
        (4, "ferry ferry ferry bell bell bell"),
        (5, "bell bell bell museum museum museum"),
        (6, "ferry ferry ferry museum museum museum"),
    ] {
        newer.push(
            store
                .append(&mai(), NOW - days * DAY, line, "Okay.", &[])
                .unwrap(),
        );
    }
    let off = found(&mut store, &mai(), WORDS, 3);
    assert_eq!(off.0, newer[..3], "{off:?}");
    assert!(!off.1.contains(&old), "{off:?}");
    drop(store);
    let mut on = scratch.open(true);
    let (search, recall) = found(&mut on, &mai(), WORDS, 3);
    assert_eq!(search.first(), Some(&old), "{search:?}");
    assert!(recall.contains(&old), "{recall:?}");
    drop(on);
    // Off again, the same answer as before the switch was on.
    let mut again = scratch.open(false);
    assert_eq!(found(&mut again, &mai(), WORDS, 3), off);
}

#[test]
fn an_equal_count_takes_one_per_day_first() {
    let scratch = Scratch::new("spread");
    let mut store = scratch.open(true);
    let person = mai();
    // Three lines on one day, one on another, each holding "kiln" once.
    let mut same_day = vec![];
    for hour in 1..=3 {
        same_day.push(
            store
                .append(
                    &person,
                    NOW - DAY + hour * 3_600_000,
                    "the kiln is hot",
                    "Okay.",
                    &[],
                )
                .unwrap(),
        );
    }
    let other_day = store
        .append(&person, NOW - 9 * DAY, "the kiln is hot", "Okay.", &[])
        .unwrap();
    let (search, _) = found(&mut store, &person, "where is the kiln", 2);
    assert_eq!(search.len(), 2, "{search:?}");
    assert!(search.contains(&other_day), "{search:?}");
    assert!(same_day.contains(&search[0]) || same_day.contains(&search[1]));
}

#[test]
fn never_crosses_a_person_or_the_room() {
    let scratch = Scratch::new("scope");
    let mut store = scratch.open(true);
    let an = Person::new("an").unwrap();
    let theirs = seed(&mut store, &an);
    let room = seed(&mut store, &Person::everyone());
    let mine = store
        .append(
            &mai(),
            NOW - 2 * DAY,
            "the ferry timetable changed",
            "Okay.",
            &[],
        )
        .unwrap();
    let (search, recall) = found(&mut store, &mai(), QUESTION, 6);
    assert_eq!(search, [mine]);
    assert_eq!(recall, [mine]);
    let (room_search, _) = found(&mut store, &Person::everyone(), QUESTION, 6);
    assert_eq!(room_search.first(), Some(&room));
    let records = store.search(&an, &ask(QUESTION, 6), false).unwrap();
    assert_eq!(records.first().map(|record| record.id), Some(theirs));
    assert!(records.iter().all(|record| record.person == "an"));
}
