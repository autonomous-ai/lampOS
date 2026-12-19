//! #2176, recall's second version: a question's common words match
//! nothing, a span of days is asked, and a day finds what was kept on it.
//! Only a request that asks for it (`recall_v2`, `day_from`/`day_to`)
//! changes; the same requests without those fields answer as before.
use pai_memory::{
    Options, Person,
    days::Days,
    days_protocol,
    store::{Day, LocalTime},
};
use serde_json::{Value, json};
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
            "lamp-recall-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self(root)
    }

    fn open(&self) -> Days {
        Days::open(
            Options {
                dir: self.0.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            NOW,
        )
        .unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn send(store: &mut Days, request: Value) -> Value {
    let answer = days_protocol::answer(store, &serde_json::to_vec(&request).unwrap(), NOW);
    serde_json::from_str(&answer.line).unwrap()
}

fn ids(answer: &Value) -> Vec<u64> {
    answer["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|entry| entry["id"].as_u64().unwrap())
        .collect()
}

/// The local day `days` days before now, as the memory names it.
fn day(days: u64) -> String {
    Day::of(NOW - days * DAY, 0).unwrap().to_string()
}

fn everyone() -> Person {
    Person::everyone()
}

/// An unrelated exchange that shares only "my" with the question.
fn sister(store: &mut Days) -> u64 {
    store
        .append(
            &everyone(),
            NOW - DAY,
            "my sister lives in Hue",
            "How lovely.",
            &[],
        )
        .unwrap()
}

#[test]
fn what_is_my_drink_order_does_not_match_an_exchange_on_my_alone() {
    let scratch = Scratch::new("drink");
    let mut store = scratch.open();
    let sister = sister(&mut store);
    let question = "what is my drink order";
    // Before, and still without the option: "my" alone matched it.
    for op in ["search", "recall"] {
        let plain = send(&mut store, json!({"op":op,"query":question}));
        assert_eq!(ids(&plain), [sister], "{op}: {plain}");
        let second = send(
            &mut store,
            json!({"op":op,"query":question,"recall_v2":true}),
        );
        assert_eq!(second["ok"], true, "{op}: {second}");
        assert_eq!(ids(&second), Vec::<u64>::new(), "{op}: {second}");
    }
}

#[test]
fn a_question_of_common_words_only_searches_nothing() {
    let scratch = Scratch::new("common");
    let mut store = scratch.open();
    sister(&mut store);
    store
        .remember(&everyone(), NOW - DAY, "Tôi thích trà của mẹ")
        .unwrap();
    for question in [
        "what is my",
        "What did you tell me about it?",
        "của tôi là gì",
    ] {
        for op in ["search", "recall"] {
            let second = send(
                &mut store,
                json!({"op":op,"query":question,"recall_v2":true}),
            );
            assert_eq!(ids(&second), Vec::<u64>::new(), "{op} {question}: {second}");
        }
    }
    // Without the option the same question still matches, as before.
    assert!(
        !ids(&send(
            &mut store,
            json!({"op":"search","query":"what is my"})
        ))
        .is_empty()
    );
    // Folded as the index is: a different composition of "tôi" is the same word.
    let decomposed = "to\u{302}i";
    let second = send(
        &mut store,
        json!({"op":"search","query":decomposed,"recall_v2":true}),
    );
    assert_eq!(ids(&second), Vec::<u64>::new(), "{second}");
}

#[test]
fn a_keyword_with_common_words_still_finds_its_exchange() {
    let scratch = Scratch::new("keyword");
    let mut store = scratch.open();
    sister(&mut store);
    let coffee = store
        .append(
            &everyone(),
            NOW - 2 * DAY,
            "my coffee is black",
            "Noted.",
            &[],
        )
        .unwrap();
    let tea = store
        .remember(&everyone(), NOW - 2 * DAY, "Mẹ thích trà")
        .unwrap();
    let second = send(
        &mut store,
        json!({"op":"search","query":"what is my coffee","recall_v2":true}),
    );
    assert_eq!(ids(&second), [coffee], "{second}");
    // Vietnamese: "của tôi là" are common; "trà" is the word.
    let second = send(
        &mut store,
        json!({"op":"search","query":"trà của tôi là gì","recall_v2":true}),
    );
    assert_eq!(ids(&second), [tea], "{second}");
    // An accented word that folds to a common one is not common: "chó"
    // (a dog) is not "cho" (for).
    let dog = store
        .append(&everyone(), NOW - DAY, "con chó tên Mực", "Dễ thương.", &[])
        .unwrap();
    let second = send(
        &mut store,
        json!({"op":"search","query":"chó","recall_v2":true}),
    );
    assert_eq!(ids(&second), [dog], "{second}");
}

#[test]
fn an_accented_word_that_folds_onto_a_common_one_still_matches_it() {
    // A known limit: "chó" (a dog) is kept as a key word, but the index
    // folds accents, so it also matches "cho" (for). Ranking does not
    // prefer the exact accent either: both fold to the same token, so
    // BM25 orders them by length alone. Folding before the common-word
    // check would drop "chó" from the query instead, which is worse.
    let scratch = Scratch::new("folds");
    let mut store = scratch.open();
    let dog = store
        .append(&everyone(), NOW - DAY, "con chó của tôi", "Dễ thương.", &[])
        .unwrap();
    let coffee = store
        .append(
            &everyone(),
            NOW - DAY,
            "cho tôi một ly cà phê",
            "Có ngay.",
            &[],
        )
        .unwrap();
    let second = send(
        &mut store,
        json!({"op":"search","query":"chó","recall_v2":true}),
    );
    let mut found = ids(&second);
    found.sort_unstable();
    assert_eq!(found, [dog, coffee], "{second}");
}

#[test]
fn a_span_of_seven_days_to_one_finds_three_days_ago_and_not_nine() {
    let scratch = Scratch::new("span");
    let mut store = scratch.open();
    let three = store
        .append(
            &everyone(),
            NOW - 3 * DAY,
            "the plumber fixed the sink",
            "Good.",
            &[],
        )
        .unwrap();
    store
        .append(
            &everyone(),
            NOW - 9 * DAY,
            "the plumber was late",
            "Oh no.",
            &[],
        )
        .unwrap();
    store
        .append(&everyone(), NOW, "the plumber called today", "Okay.", &[])
        .unwrap();
    let span = json!({"day_from":day(7),"day_to":day(1)});
    let mut recall = json!({"op":"recall"});
    let mut search = json!({"op":"search","query":"plumber"});
    for (key, value) in span.as_object().unwrap() {
        recall[key] = value.clone();
        search[key] = value.clone();
    }
    assert_eq!(ids(&send(&mut store, recall)), [three]);
    assert_eq!(ids(&send(&mut store, search)), [three]);
}

#[test]
fn a_thing_kept_two_days_ago_is_found_by_a_span_with_the_option() {
    let scratch = Scratch::new("kept");
    let mut store = scratch.open();
    let kept = store
        .remember(&everyone(), NOW - 2 * DAY, "the dentist is on Friday")
        .unwrap();
    let talk = store
        .append(
            &everyone(),
            NOW - 2 * DAY,
            "the dentist called",
            "Okay.",
            &[],
        )
        .unwrap();
    store
        .remember(&everyone(), NOW - 9 * DAY, "the dentist moved")
        .unwrap();
    let (from, to) = (day(7), day(1));
    // Without the option a day finds exchanges only, as before.
    let plain = send(
        &mut store,
        json!({"op":"recall","day_from":from,"day_to":to}),
    );
    assert_eq!(ids(&plain), [talk], "{plain}");
    let second = send(
        &mut store,
        json!({"op":"recall","day_from":from,"day_to":to,"recall_v2":true}),
    );
    let mut found = ids(&second);
    found.sort_unstable();
    assert_eq!(found, [kept, talk], "{second}");
    let kept_entry = second["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == kept)
        .unwrap();
    assert_eq!(kept_entry["kind"], "kept");
    let second = send(
        &mut store,
        json!({"op":"search","query":"dentist","day_from":from,"day_to":to,"recall_v2":true}),
    );
    let mut found = ids(&second);
    found.sort_unstable();
    assert_eq!(found, [kept, talk], "{second}");
    // One day, too.
    let second = send(
        &mut store,
        json!({"op":"recall","day":day(2),"recall_v2":true}),
    );
    let mut found = ids(&second);
    found.sort_unstable();
    assert_eq!(found, [kept, talk], "{second}");
}

#[test]
fn a_span_is_both_ends_oldest_first_at_most_fourteen_days_and_not_with_a_day() {
    let scratch = Scratch::new("bad-span");
    let mut store = scratch.open();
    for request in [
        json!({"op":"recall","day_from":day(14),"day_to":day(0)}),
        json!({"op":"recall","day_from":day(1),"day_to":day(7)}),
        json!({"op":"recall","day_from":day(7)}),
        json!({"op":"recall","day_to":day(1)}),
        json!({"op":"recall","day":day(2),"day_from":day(7),"day_to":day(1)}),
        json!({"op":"search","query":"x","day_from":day(20),"day_to":day(1)}),
        json!({"op":"recall","day_from":"2026-13-01","day_to":day(1)}),
    ] {
        let answer = send(&mut store, request.clone());
        assert_eq!(answer["error"], "bad_day", "{request}: {answer}");
    }
    // Fourteen days, inclusive, is a span.
    let answer = send(
        &mut store,
        json!({"op":"recall","day_from":day(14),"day_to":day(1)}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
}

#[test]
fn without_the_option_answers_are_what_they_were() {
    let scratch = Scratch::new("off");
    let mut store = scratch.open();
    sister(&mut store);
    store
        .append(
            &everyone(),
            NOW - 2 * DAY,
            "my coffee is black",
            "Noted.",
            &[],
        )
        .unwrap();
    store
        .remember(&everyone(), NOW - 2 * DAY, "the dentist is on Friday")
        .unwrap();
    for request in [
        json!({"op":"search","query":"what is my drink order"}),
        json!({"op":"search","query":"what is my coffee","day":day(2)}),
        json!({"op":"recall","query":"what is my"}),
        json!({"op":"recall","day":day(2)}),
        json!({"op":"recall"}),
    ] {
        let before = send(&mut store, request.clone());
        let mut off = request.clone();
        off["recall_v2"] = json!(false);
        assert_eq!(send(&mut store, off), before, "{request}");
    }
}

#[test]
fn a_question_about_an_finds_an_likes_tea() {
    // "An" is a Vietnamese given name, so it is not a common word.
    let scratch = Scratch::new("an");
    let mut store = scratch.open();
    sister(&mut store);
    let tea = store
        .remember(&everyone(), NOW - DAY, "An likes tea")
        .unwrap();
    for op in ["search", "recall"] {
        let second = send(
            &mut store,
            json!({"op":op,"query":"what does An like","recall_v2":true}),
        );
        assert_eq!(ids(&second), [tea], "{op}: {second}");
    }
}

/// `newer_first` (the memory
/// owner's Tiers-ideas plan, 3 Nov, adapted from memory-tiers): of what a
/// search or recall found, a later line of the person's own that corrects
/// an earlier one goes before it, and the earlier one says
/// `"earlier":true`. Only the order and that flag change.
mod newer_first {
    use super::*;

    const OLD: &str = "it is jasmine tea";
    const NEW: &str = "Actually, my tea is now peppermint, no longer jasmine";

    const MAI: &str = "p-0123456789abcdef";
    const BAO: &str = "p-00000000000b0b0b";

    fn mai() -> Person {
        Person::new(MAI).unwrap()
    }

    fn line(store: &mut Days, answer: Value) -> String {
        days_protocol::answer(store, &serde_json::to_vec(&answer).unwrap(), NOW).line
    }

    fn earlier(answer: &Value) -> Vec<bool> {
        answer["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"))
            .iter()
            .map(|entry| entry.get("earlier") == Some(&json!(true)))
            .collect()
    }

    #[test]
    fn newer_correction_ranks_first() {
        let scratch = Scratch::new("newer-first");
        let mut store = scratch.open();
        let old = store
            .append(&mai(), NOW - 3 * DAY, OLD, "Lovely.", &[])
            .unwrap();
        let new = store.append(&mai(), NOW - DAY, NEW, "Noted.", &[]).unwrap();
        let ask = |newer_first: bool| json!({"op":"search","person":MAI,"query":"jasmine tea","newer_first":newer_first});
        // Today: the shorter, older line ranks first on the words alone.
        let today = send(&mut store, ask(false));
        assert_eq!(ids(&today), [old, new], "{today}");
        assert_eq!(earlier(&today), [false, false], "{today}");
        let first = send(&mut store, ask(true));
        assert_eq!(ids(&first), [new, old], "{first}");
        assert_eq!(earlier(&first), [false, true], "{first}");
        // A recall keeps its time order; only the flag says it.
        let recalled = send(
            &mut store,
            json!({"op":"recall","person":MAI,"query":"jasmine tea","newer_first":true}),
        );
        assert_eq!(ids(&recalled), [old, new], "{recalled}");
        assert_eq!(earlier(&recalled), [true, false], "{recalled}");
    }

    #[test]
    fn no_cue_keeps_fts_rank() {
        let scratch = Scratch::new("no-cue");
        let mut store = scratch.open();
        store
            .append(&mai(), NOW - 3 * DAY, OLD, "Lovely.", &[])
            .unwrap();
        store
            .append(
                &mai(),
                NOW - DAY,
                "my mother brought jasmine tea and cake",
                "Nice.",
                &[],
            )
            .unwrap();
        // A cue with only one shared word ("tea") is no correction either.
        store
            .append(&mai(), NOW - DAY / 2, "actually I want tea", "Sure.", &[])
            .unwrap();
        let ask = |field: Option<bool>| {
            let mut ask = json!({"op":"search","person":MAI,"query":"jasmine tea"});
            if let Some(on) = field {
                ask["newer_first"] = json!(on);
            }
            ask
        };
        let today = send(&mut store, ask(None));
        let on = send(&mut store, ask(Some(true)));
        assert_eq!(ids(&on), ids(&today), "{on}");
        assert_eq!(earlier(&on), vec![false; ids(&on).len()], "{on}");
    }

    #[test]
    fn other_person_never_reordered_in() {
        let scratch = Scratch::new("other-person");
        let mut store = scratch.open();
        let bao = Person::new(BAO).unwrap();
        let old = store
            .append(&mai(), NOW - 3 * DAY, OLD, "Lovely.", &[])
            .unwrap();
        store.append(&bao, NOW - DAY, NEW, "Noted.", &[]).unwrap();
        store
            .append(&everyone(), NOW - DAY, NEW, "Noted.", &[])
            .unwrap();
        for op in ["search", "recall"] {
            let on = send(
                &mut store,
                json!({"op":op,"person":MAI,"query":"jasmine tea","newer_first":true}),
            );
            assert_eq!(ids(&on), [old], "{op}: {on}");
            assert_eq!(earlier(&on), [false], "{op}: {on}");
        }
    }

    /// The room's set is many speakers' lines: one's correction never
    /// marks another's `earlier`, so `newer_first` is ignored there (the
    /// Reviewer-lead's HOLD on #5049: A's "my jasmine tea", then B's
    /// "actually my tea is now peppermint, no longer jasmine").
    #[test]
    fn room_scope_is_never_reordered() {
        let scratch = Scratch::new("room-scope");
        let mut store = scratch.open();
        store
            .append(&everyone(), NOW - 3 * DAY, "my jasmine tea", "Lovely.", &[])
            .unwrap();
        store
            .append(
                &everyone(),
                NOW - DAY,
                "actually my tea is now peppermint, no longer jasmine",
                "Noted.",
                &[],
            )
            .unwrap();
        for op in ["search", "recall"] {
            let ask = |newer_first: Option<bool>| {
                let mut ask = json!({"op":op,"query":"jasmine tea"});
                if let Some(on) = newer_first {
                    ask["newer_first"] = json!(on);
                }
                ask
            };
            let off = send(&mut store, ask(Some(false)));
            let on = send(&mut store, ask(Some(true)));
            assert_eq!(ids(&off).len(), 2, "{op}: {off}");
            assert_eq!(ids(&on), ids(&off), "{op}: {on}");
            assert_eq!(earlier(&on), [false, false], "{op}: {on}");
            assert_eq!(on, off, "{op}");
        }
    }

    #[test]
    fn off_is_byte_identical() {
        let scratch = Scratch::new("off-identical");
        let mut store = scratch.open();
        store
            .append(&mai(), NOW - 3 * DAY, OLD, "Lovely.", &[])
            .unwrap();
        store.append(&mai(), NOW - DAY, NEW, "Noted.", &[]).unwrap();
        store
            .remember(&mai(), NOW - 2 * DAY, "my tea is jasmine")
            .unwrap();
        for base in [
            json!({"op":"search","person":MAI,"query":"jasmine tea"}),
            json!({"op":"search","person":MAI,"query":"jasmine tea","history":true,"limit":2}),
            json!({"op":"search","person":MAI,"query":"jasmine tea","recall_v2":true,"day_from":day(4),"day_to":day(0)}),
            json!({"op":"recall","person":MAI,"query":"jasmine tea","recall_v2":true}),
        ] {
            let absent = line(&mut store, base.clone());
            let mut off = base.clone();
            off["newer_first"] = json!(false);
            assert_eq!(line(&mut store, off), absent, "{base}");
            assert!(!absent.contains("earlier"), "{absent}");
        }
        // The legacy recall, with no new field, is answered as it was: the
        // same line as before this switch, by the legacy path.
        let legacy = json!({"op":"recall","person":MAI,"query":"jasmine tea"});
        let answer = line(&mut store, legacy.clone());
        assert!(!answer.contains("earlier"), "{answer}");
        assert_eq!(line(&mut store, legacy), answer);
    }
}

/// Corpus ask beatrix-a18.p1 (kit cor14, 7 Dec; part of #9674's memory
/// goal): "what was my best dish yesterday?" while the person's line of the
/// day before is "the crab salad at the Gull and Lantern was lovely, I'd go
/// again." No word is shared, so both lookups came back empty. With
/// `day_lines` (#9706; sent by no voice since #10529 group 4) a day or span
/// asked gives its lines, the asker's only. Synthetic words only.
mod day_lines_no_word {
    use super::*;

    const BEATRIX: &str = "p-00000000000be0a1";
    const OSWIN: &str = "p-0000000000005e1f";
    const CRAB: &str = "the crab salad at the Gull and Lantern was lovely, I'd go again.";

    fn seeded(name: &str) -> (Scratch, Days, u64) {
        let scratch = Scratch::new(name);
        let mut store = scratch.open();
        let crab = store
            .append(
                &Person::new(BEATRIX).unwrap(),
                NOW - DAY,
                CRAB,
                "Okay.",
                &[],
            )
            .unwrap();
        (scratch, store, crab)
    }

    fn spanned(day_lines: bool) -> Value {
        let mut ask = json!({"op":"search","person":BEATRIX,"query":"best dish","recall_v2":true,"day_from":day(1),"day_to":day(1),"limit":10});
        if day_lines {
            ask["day_lines"] = json!(true);
        }
        ask
    }

    /// The turn's shape: "best dish" over the span yesterday.
    #[test]
    fn a18_spanned_ask_finds_the_days_crab_salad_line() {
        let (_scratch, mut store, crab) = seeded("a18-span");
        let answer = send(&mut store, spanned(true));
        assert_eq!(ids(&answer), [crab], "{answer}");
        // A recall with that one day, as the voice sends it.
        let answer = send(
            &mut store,
            json!({"op":"recall","person":BEATRIX,"query":"best dish cooking dinner meal","day":day(1),"day_lines":true}),
        );
        assert_eq!(ids(&answer), [crab], "{answer}");
    }

    /// The recall's shape: six words and no day. The memory cannot know the
    /// day: the voice takes it from "yesterday" (`about_span`); with no day
    /// at all only a search by meaning would find it.
    #[test]
    fn a18_recall_words_with_no_day_find_nothing() {
        let (_scratch, mut store, _) = seeded("a18-recall");
        let answer = send(
            &mut store,
            json!({"op":"search","person":BEATRIX,"query":"best dish yesterday cooking dinner meal","recall_v2":true,"limit":10,"day_lines":true}),
        );
        assert_eq!(ids(&answer), Vec::<u64>::new(), "{answer}");
    }

    /// Another person's line on the same day never comes back, and a line
    /// that shares a word is found by it as before.
    #[test]
    fn another_persons_line_on_the_day_is_never_given() {
        let (_scratch, mut store, crab) = seeded("a18-other");
        store
            .append(
                &Person::new(OSWIN).unwrap(),
                NOW - DAY,
                "we had a picnic on the pier.",
                "Nice.",
                &[],
            )
            .unwrap();
        store
            .append(
                &everyone(),
                NOW - DAY,
                "someone left a kite on the bench.",
                "Okay.",
                &[],
            )
            .unwrap();
        // Ids are per person, so the words say whose line came back.
        let answer = send(&mut store, spanned(true));
        assert_eq!(ids(&answer), [crab], "{answer}");
        assert_eq!(answer["entries"][0]["heard"], CRAB, "{answer}");
        let mut matched = spanned(true);
        matched["query"] = json!("crab");
        assert_eq!(ids(&send(&mut store, matched)), [crab]);
    }

    /// RL's P2-1 on #9706: a day asked with only common words ("what did I
    /// tell you yesterday") gives the day's lines too; without the field,
    /// nothing, as before.
    #[test]
    fn a_day_asked_with_only_common_words_gives_its_lines() {
        let (_scratch, mut store, crab) = seeded("a18-common");
        let mut ask = spanned(true);
        ask["query"] = json!("what did I tell you");
        assert_eq!(ids(&send(&mut store, ask.clone())), [crab]);
        ask.as_object_mut().unwrap().remove("day_lines");
        assert_eq!(ids(&send(&mut store, ask)), Vec::<u64>::new());
    }

    /// #9773 with #9706: a day asked with only common words gives its lines
    /// with `also` (the voice's the recall's other words) too, whether the
    /// other words are common as well or name something the day's lines
    /// never say; without `day_lines`, nothing, as before.
    #[test]
    fn a_day_asked_with_only_common_words_and_also_gives_its_lines() {
        let (_scratch, mut store, crab) = seeded("a18-common-also");
        let mut ask = spanned(true);
        ask["query"] = json!("what did I tell you");
        ask["also"] = json!(["what you told me", "tell me"]);
        assert_eq!(ids(&send(&mut store, ask.clone())), [crab], "common also");
        ask["also"] = json!(["porridge"]);
        assert_eq!(ids(&send(&mut store, ask.clone())), [crab], "missing also");
        ask.as_object_mut().unwrap().remove("day_lines");
        assert_eq!(ids(&send(&mut store, ask)), Vec::<u64>::new());
    }

    /// Without the field, today's behaviour: the words miss, nothing.
    #[test]
    fn without_day_lines_a_missed_day_gives_nothing() {
        let (_scratch, mut store, _) = seeded("a18-off");
        let answer = send(&mut store, spanned(false));
        assert_eq!(ids(&answer), Vec::<u64>::new(), "{answer}");
    }
}

/// #9959: on lamp-52e6 on 18 Dec, "what did I ask you yesterday?" read the
/// day before with no words: the owner had no line that day and the room
/// had 402, and the room's newest 10 (its last 40 minutes, a test run's
/// lines) were all the lamp was told. With `spread` the day's no-word lines
/// are spread over the whole day. Synthetic words only.
mod spread_day {
    use super::*;

    const OWNER: &str = "p-0000000000000ea1";

    /// 40 room lines one minute apart on the day before; their ids.
    fn seeded(name: &str) -> (Scratch, Days, Vec<u64>) {
        let scratch = Scratch::new(name);
        let mut store = scratch.open();
        let room = (0..40)
            .map(|at| {
                store
                    .append(
                        &everyone(),
                        NOW - DAY + at * 60_000,
                        &format!("room line number {at}"),
                        "Okay.",
                        &[],
                    )
                    .unwrap()
            })
            .collect();
        (scratch, store, room)
    }

    fn day_read(person: &str, spread: bool) -> Value {
        let mut ask =
            json!({"op":"recall","person":person,"day":day(1),"limit":6,"recall_v2":true});
        if spread {
            ask["spread"] = json!(true);
        }
        ask
    }

    #[test]
    fn a_days_no_word_read_is_spread_over_the_whole_day() {
        let (_scratch, mut store, room) = seeded("spread-room");
        let answer = send(&mut store, day_read("everyone", true));
        let picked = ids(&answer);
        assert_eq!(picked.len(), 6, "{answer}");
        assert_eq!(picked.first(), room.first(), "{answer}");
        assert_eq!(picked.last(), room.last(), "{answer}");
        assert!(picked.windows(2).all(|two| two[0] < two[1]), "{answer}");
        // Without the field, as before: the day's newest six.
        let answer = send(&mut store, day_read("everyone", false));
        assert_eq!(ids(&answer), room[34..], "{answer}");
    }

    /// The owner's own scope that day is empty: theirs gives nothing, and
    /// never a room line; the room's read is the voice's second ask.
    #[test]
    fn an_owner_with_no_line_that_day_gets_none_of_the_rooms() {
        let (_scratch, mut store, _) = seeded("spread-owner");
        let owner = Person::new(OWNER).unwrap();
        store
            .append(
                &owner,
                NOW - 3 * DAY,
                "an older line of theirs",
                "Okay.",
                &[],
            )
            .unwrap();
        let answer = send(&mut store, day_read(OWNER, true));
        assert_eq!(ids(&answer), Vec::<u64>::new(), "{answer}");
    }

    /// The day's kept fact stays in a spread read, and a long line does not
    /// cut the older lines after it (the pre-review's P2s).
    #[test]
    fn a_kept_fact_and_the_days_first_line_stay_in_a_spread_read() {
        let (_scratch, mut store, room) = seeded("spread-kept");
        let mut ask = day_read("everyone", true);
        ask["max_bytes"] = json!(300);
        let long = store
            .append(
                &everyone(),
                NOW - DAY + 39 * 60_000 + 1,
                &"word ".repeat(500),
                "Okay.",
                &[],
            )
            .unwrap();
        let kept = send(
            &mut store,
            json!({"op":"remember","at_unix_ms":NOW - DAY + 10 * 60_000 + 1,"text":"the spare key is under the mat"}),
        )["id"]
            .as_u64()
            .unwrap();
        let picked = ids(&send(&mut store, ask));
        assert!(picked.contains(&kept), "{picked:?}");
        assert!(!picked.contains(&long), "{picked:?}");
        assert_eq!(picked.first(), room.first(), "{picked:?}");
    }

    /// r200 and r139, given the model's day: "what did I talk to you about
    /// on Wednesday?" as days_ago 2 reads the owner's lines of that day
    /// alone, never a line of another day that says "Wednesday" (the word
    /// search told lines of 19 Nov and 10 Dec); "last Monday" as days_ago
    /// 4 the same for its day.
    #[test]
    fn the_days_asked_give_their_own_lines_only() {
        let (_scratch, mut store, _) = seeded("spread-replay");
        let owner = Person::new(OWNER).unwrap();
        let line = |store: &mut Days, back: u64, minute: u64, heard: &str| {
            store
                .append(
                    &owner,
                    NOW - back * DAY + minute * 60_000,
                    heard,
                    "Okay.",
                    &[],
                )
                .unwrap()
        };
        // More lines that day than a recall gives, so the read spreads.
        let wednesday: Vec<u64> = (0..10)
            .map(|at| line(&mut store, 2, at, &format!("owner line {at} of the day")))
            .collect();
        let monday = line(&mut store, 4, 0, "the bike shop opens late");
        line(&mut store, 9, 0, "see you on Wednesday then");
        line(&mut store, 20, 0, "every Wednesday I swim");
        let day_ago = |back: u64| json!({"op":"recall","person":OWNER,"day":day(back),"limit":6,"recall_v2":true,"day_lines":true,"spread":true});
        let answer = send(&mut store, day_ago(2));
        let picked = ids(&answer);
        assert_eq!(picked.len(), 6, "{answer}");
        assert!(picked.iter().all(|id| wednesday.contains(id)), "{answer}");
        assert_eq!(picked.first(), wednesday.first(), "{answer}");
        assert_eq!(picked.last(), wednesday.last(), "{answer}");
        assert_eq!(ids(&send(&mut store, day_ago(4))), [monday]);
    }

    /// A span of three days with many more lines than the recall gives:
    /// its oldest and newest line kept, the rest evenly spread (every gap
    /// the same, or one more), all in time order (RL's P2-1/P3-5).
    #[test]
    fn a_span_with_many_more_lines_than_its_limit_is_spread_evenly() {
        let (_scratch, mut store, room) = seeded("spread-span");
        let older: Vec<u64> = (0..50)
            .map(|at| {
                store
                    .append(
                        &everyone(),
                        NOW - 3 * DAY + at * 60_000,
                        &format!("older line {at}"),
                        "Okay.",
                        &[],
                    )
                    .unwrap()
            })
            .collect();
        let ask = json!({"op":"recall","person":"everyone","day_from":day(3),"day_to":day(1),"limit":7,"recall_v2":true,"spread":true});
        let answer = send(&mut store, ask);
        let picked = ids(&answer);
        assert_eq!(picked.len(), 7, "{answer}");
        assert_eq!(picked.first(), older.first(), "{answer}");
        assert_eq!(picked.last(), room.last(), "{answer}");
        // The span's lines oldest first, and where each picked one sits.
        let all: Vec<u64> = older.iter().chain(room.iter()).copied().collect();
        let at: Vec<usize> = picked
            .iter()
            .map(|id| all.iter().position(|line| line == id).unwrap())
            .collect();
        let gaps: Vec<usize> = at.windows(2).map(|two| two[1] - two[0]).collect();
        let (least, most) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
        assert!(most - least <= 1, "{gaps:?}");
    }

    /// RL's P3-5: a known person's fused search whose words miss on the
    /// day falls to the day's lines, spread; with as many kept facts that
    /// day as the limit, only they are given.
    #[test]
    fn a_fused_search_that_misses_gives_the_days_kept_facts_first() {
        let (_scratch, mut store, _) = seeded("spread-fused");
        store.enable_recall_fused();
        let owner = Person::new(OWNER).unwrap();
        for at in 0..30 {
            store
                .append(
                    &owner,
                    NOW - DAY + at * 60_000,
                    &format!("owner line {at}"),
                    "Okay.",
                    &[],
                )
                .unwrap();
        }
        let kept: Vec<u64> = (0..4)
            .map(|at| {
                send(
                    &mut store,
                    json!({"op":"remember","person":OWNER,"at_unix_ms":NOW - DAY + at * 60_000 + 7,"text":format!("kept fact {at}")}),
                )["id"]
                    .as_u64()
                    .unwrap()
            })
            .collect();
        let ask = |limit: u64| json!({"op":"search","person":OWNER,"query":"zebra","day":day(1),"limit":limit,"recall_v2":true,"day_lines":true,"spread":true,"fused":true});
        // Fewer kept facts than the limit: all of them, then spread lines.
        let answer = send(&mut store, ask(6));
        let picked = ids(&answer);
        assert_eq!(picked.len(), 6, "{answer}");
        assert!(kept.iter().all(|id| picked.contains(id)), "{answer}");
        // As many kept facts as the limit: only they.
        let answer = send(&mut store, ask(4));
        let mut picked = ids(&answer);
        picked.sort_unstable();
        assert_eq!(picked, kept, "{answer}");
    }

    /// Words that match still rank as before; a few lines are all given.
    #[test]
    fn words_found_and_a_short_day_are_as_before() {
        let (_scratch, mut store, room) = seeded("spread-words");
        let kite = store
            .append(
                &everyone(),
                NOW - DAY + 5 * 60_000 + 1,
                "a kite on the bench",
                "Okay.",
                &[],
            )
            .unwrap();
        let mut ask = day_read("everyone", true);
        ask["op"] = json!("search");
        ask["query"] = json!("kite");
        assert_eq!(ids(&send(&mut store, ask)), [kite]);
        let mut room = room;
        room.push(kite);
        room.sort_by_key(|id| {
            if *id == kite {
                5 * 60 + 1
            } else {
                (id - 1) * 60
            }
        });
        let mut ask = day_read("everyone", true);
        ask["limit"] = json!(50);
        assert_eq!(ids(&send(&mut store, ask)), room);
    }
}
