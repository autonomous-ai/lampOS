//! Nightly summaries (#9395) with the night's fakes: one call for a
//! person's summary only after a day of theirs was applied, the owner's
//! days and summary first and the night's last call held for it, and
//! nothing changed with the switch off.
use super::*;

/// The night's fake Days, with Days' summary answers in order (when none
/// are left, `"reason":"nothing"`); `accepting` off makes every day's apply
/// keep nothing.
#[derive(Clone)]
struct Summing {
    days: FakeMemory,
    answers: Arc<Mutex<VecDeque<Value>>>,
    lines: Arc<Mutex<Vec<Value>>>,
    accepting: bool,
}
impl Summing {
    fn with(days: FakeMemory, answers: Vec<Value>) -> Self {
        Self {
            days,
            answers: Arc::new(Mutex::new(answers.into())),
            lines: Arc::default(),
            accepting: true,
        }
    }
    fn lines(&self) -> Vec<Value> {
        self.lines.lock().unwrap().clone()
    }
}
impl Memory for Summing {
    fn prepare(&mut self, line: &Value) -> Option<Value> {
        self.days.prepare(line)
    }
    fn apply(&mut self, line: &Value) -> Option<Value> {
        let answer = self.days.apply(line);
        if self.accepting {
            answer
        } else {
            Some(json!({"ok":true,"accepted":{},"dropped":{"fact":1},"reasons":{"shape":1}}))
        }
    }
    fn summary(&mut self, line: &Value) -> Option<Value> {
        self.lines.lock().unwrap().push(line.clone());
        Some(
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| json!({"ok":true,"reason":"nothing"})),
        )
    }
}

/// The fake lamp with its owner's ids.
struct Owned(FakeLamp, Vec<String>);
impl Lamp for Owned {
    fn stirs(&self) -> u64 {
        self.0.stirs()
    }
    fn quiet_for(&self) -> Duration {
        self.0.quiet_for()
    }
    fn open(&self) -> bool {
        self.0.open()
    }
    fn at_lamp(&self) -> Option<String> {
        self.0.at_lamp()
    }
    fn owners(&self) -> Vec<String> {
        self.1.clone()
    }
}

const SUMMARY: &str = r#"{"summary":{"text":"Anna likes tea","cites":[1]}}"#;

type SummingNight = Night<Summing, Owned, FakeModel>;

/// The night at NIGHT_MS with summaries as `on`, `owner` the lamp's owner,
/// `heard` noted.
fn summing(
    memory: Summing,
    owner: Option<&str>,
    heard: &[(&str, u64)],
    on: bool,
) -> (SummingNight, Logged) {
    let owners = owner.map(str::to_owned).into_iter().collect();
    let mut night = Night::new(
        memory,
        Owned(FakeLamp::default(), owners),
        FakeModel::answering(SUMMARY),
        LocalTime::Offset(0),
    )
    .unwrap();
    night.summaries = on;
    for (person, at) in heard {
        night.note(person, *at);
    }
    night.clock = Box::new(|| NIGHT_MS);
    let logged = Arc::new(Mutex::new(Vec::new()));
    let into = logged.clone();
    night.log = Arc::new(move |line| into.lock().unwrap().push(line.to_owned()));
    (night, logged)
}

fn summary_input(person: &str, job: &str, most_bytes: u64) -> Value {
    json!({"ok":true,"input":{"job":job,"person":person,"most_bytes":most_bytes,
        "previous":null,"items":[{"id":1,"kind":"fact","day":"2026-10-13","text":SECRET}]}})
}

fn kept() -> Value {
    json!({"ok":true,"accepted":1,"reasons":{}})
}

/// Who each day's prepare was for, in order.
fn prepared_for(memory: &Summing) -> Vec<Value> {
    memory
        .days
        .prepared()
        .iter()
        .map(|line| line["person"].clone())
        .collect()
}

#[test]
fn a_day_applied_gets_one_summary_call_after_it_with_counts_only_logged() {
    let memory = Summing::with(
        FakeMemory::with(vec![input(ANNA, "n1", 1, 2, false)]),
        vec![summary_input(ANNA, "s5", 1_024), kept()],
    );
    let (mut night, logged) = summing(memory.clone(), None, &[(ANNA, YESTERDAY_MS)], true);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(
        night.step(),
        Step::Summary {
            kept: true,
            reasons: "none".into()
        }
    );
    assert_eq!(
        memory.lines(),
        vec![
            json!({"op":"summary_prepare","person":ANNA,"owner":false,"feelings":false}),
            json!({"op":"summary_apply","person":ANNA,"job":"s5",
                "proposal":serde_json::from_str::<Value>(SUMMARY).unwrap()}),
        ]
    );
    let asked = night.model.asked.lock().unwrap().clone();
    assert!(asked[1].0.contains("At most 1024 bytes"), "{}", asked[1].0);
    assert!(asked[1].1.contains("<data>") && asked[1].1.contains(SECRET));
    // One a night: nothing more.
    assert_eq!(night.step(), Step::NoWork);
    assert_eq!(memory.lines().len(), 2);
    let logged = logged.lock().unwrap();
    assert!(
        logged
            .iter()
            .any(|line| line.contains("a person's summary kept")),
        "{logged:?}"
    );
    for line in logged.iter() {
        for word in [SECRET, "Anna likes tea", ANNA, "s5"] {
            assert!(!line.contains(word), "{word} in {line}");
        }
    }
}

#[test]
fn the_owners_days_and_summary_come_first_with_the_owners_cap() {
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(BINH, "n1", 1, 2, false),
            input(ANNA, "n2", 3, 4, false),
        ]),
        vec![
            summary_input(BINH, "s1", 4_096),
            kept(),
            summary_input(ANNA, "s2", 1_024),
            json!({"ok":true,"accepted":0,"reasons":{"grounded":1,"made_up_reason":3}}),
        ],
    );
    // Anna sorts first; Binh is the owner.
    let (mut night, _) = summing(
        memory.clone(),
        Some(BINH),
        &[(ANNA, YESTERDAY_MS), (BINH, YESTERDAY_MS)],
        true,
    );
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(prepared_for(&memory), vec![json!(BINH)]);
    assert!(matches!(night.step(), Step::Summary { kept: true, .. }));
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(
        night.step(),
        Step::Summary {
            kept: false,
            reasons: "grounded 1".into()
        }
    );
    let lines = memory.lines();
    assert_eq!(
        lines[0],
        json!({"op":"summary_prepare","person":BINH,"owner":true,"feelings":false})
    );
    assert_eq!(
        lines[2],
        json!({"op":"summary_prepare","person":ANNA,"owner":false,"feelings":false})
    );
    assert!(
        night.model.asked.lock().unwrap()[1]
            .0
            .contains("At most 4096 bytes")
    );
    assert_eq!(night.step(), Step::NoWork);
}

#[test]
fn the_nights_last_call_is_held_for_the_owners_summary() {
    // The owner's day in two batches, two calls: the second is the
    // summary's, the batch waits.
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(BINH, "n1", 1, 2, true),
            input(BINH, "n2", 3, 4, false),
        ]),
        vec![summary_input(BINH, "s1", 4_096), kept()],
    );
    let (mut night, _) = summing(
        memory.clone(),
        Some(BINH),
        &[(ANNA, YESTERDAY_MS), (BINH, YESTERDAY_MS)],
        true,
    );
    night.bounds.calls = 2;
    assert!(matches!(night.step(), Step::Applied(_)));
    assert!(matches!(night.step(), Step::Summary { kept: true, .. }));
    assert_eq!(night.step(), Step::Spent);
    assert_eq!(prepared_for(&memory), vec![json!(BINH)]);
    // Another's day heard first: the owner's, noted later, still goes
    // ahead of what is left of it, and its summary has its call.
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(ANNA, "n1", 1, 2, true),
            input(BINH, "n2", 3, 4, false),
        ]),
        vec![summary_input(BINH, "s1", 4_096), kept()],
    );
    let (mut night, _) = summing(memory.clone(), Some(BINH), &[(ANNA, YESTERDAY_MS)], true);
    night.bounds.calls = 3;
    assert!(matches!(night.step(), Step::Applied(_)));
    night.note(BINH, YESTERDAY_MS);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert!(matches!(night.step(), Step::Summary { kept: true, .. }));
    assert_eq!(night.step(), Step::Spent);
    assert_eq!(prepared_for(&memory), vec![json!(ANNA), json!(BINH)]);
    assert_eq!(memory.lines()[0]["person"], BINH);
}

#[test]
fn no_summary_without_a_day_applied_and_one_a_person_a_night() {
    // Nothing kept, or the reply unread: no summary.
    let mut memory = Summing::with(
        FakeMemory::with(vec![input(ANNA, "n1", 1, 2, false)]),
        vec![summary_input(ANNA, "s1", 1_024)],
    );
    memory.accepting = false;
    let (mut night, _) = summing(memory.clone(), None, &[(ANNA, YESTERDAY_MS)], true);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(night.step(), Step::NoWork);
    assert!(memory.lines().is_empty());
    let memory = Summing::with(
        FakeMemory::with(vec![input(ANNA, "n1", 1, 2, false)]),
        vec![summary_input(ANNA, "s1", 1_024)],
    );
    let (mut night, _) = summing(memory.clone(), None, &[(ANNA, YESTERDAY_MS)], true);
    night.model.text = "not json".into();
    assert_eq!(night.step(), Step::Emptied(Emptied::Unread));
    assert_eq!(night.step(), Step::NoWork);
    assert!(memory.lines().is_empty());
    // A second day of theirs applied after their summary: none again.
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(ANNA, "n1", 1, 2, false),
            input(ANNA, "n2", 3, 4, false),
        ]),
        vec![summary_input(ANNA, "s1", 1_024), kept()],
    );
    let (mut night, _) = summing(memory.clone(), None, &[(ANNA, YESTERDAY_MS)], true);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert!(matches!(night.step(), Step::Summary { .. }));
    night.note(ANNA, YESTERDAY_MS - 86_400_000);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(night.step(), Step::NoWork);
    assert_eq!(memory.lines().len(), 2);
    // Days had nothing, or refused: let go without a call.
    for answer in [
        json!({"ok":true,"reason":"nothing"}),
        json!({"ok":false,"error":"bad_person"}),
    ] {
        let memory = Summing::with(
            FakeMemory::with(vec![input(ANNA, "n1", 1, 2, false)]),
            vec![answer],
        );
        let (mut night, _) = summing(memory.clone(), None, &[(ANNA, YESTERDAY_MS)], true);
        assert!(matches!(night.step(), Step::Applied(_)));
        assert!(matches!(night.step(), Step::Nothing | Step::Refused));
        assert_eq!(night.step(), Step::NoWork);
        assert_eq!(night.model.calls.load(Ordering::SeqCst), 1);
    }
    // Never the room or a guest: their days are never passed.
    let memory = Summing::with(FakeMemory::default(), vec![]);
    let (mut night, _) = summing(
        memory.clone(),
        Some("everyone"),
        &[("everyone", YESTERDAY_MS), ("guest", YESTERDAY_MS)],
        true,
    );
    assert_eq!(night.step(), Step::NoWork);
    assert!(memory.lines().is_empty());
}

#[test]
fn with_the_switch_off_the_night_is_as_before() {
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(ANNA, "n1", 1, 2, false),
            input(BINH, "n2", 3, 4, false),
        ]),
        vec![summary_input(BINH, "s1", 4_096), kept()],
    );
    let (mut night, _) = summing(
        memory.clone(),
        Some(BINH),
        &[(ANNA, YESTERDAY_MS), (BINH, YESTERDAY_MS)],
        false,
    );
    night.bounds.calls = 2;
    assert!(matches!(night.step(), Step::Applied(_)));
    assert!(matches!(night.step(), Step::Applied(_)));
    assert_eq!(night.step(), Step::Spent);
    // The day order as ever, no summary op, no call held.
    assert_eq!(prepared_for(&memory), vec![json!(ANNA), json!(BINH)]);
    assert!(memory.lines().is_empty());
}

#[test]
fn a_part_done_day_preempted_by_the_owner_resumes_at_its_cursor() {
    // Anna's day has a second batch to come when the owner's day goes
    // ahead of it; Anna's next prepare still starts after her first batch.
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(ANNA, "n1", 1, 2, true),
            input(BINH, "n2", 3, 4, false),
            input(ANNA, "n3", 3, 4, false),
        ]),
        vec![summary_input(BINH, "s1", 4_096), kept()],
    );
    let (mut night, _) = summing(memory.clone(), Some(BINH), &[(ANNA, YESTERDAY_MS)], true);
    night.bounds.calls = 5;
    assert!(matches!(night.step(), Step::Applied(_)));
    night.note(BINH, YESTERDAY_MS);
    assert!(matches!(night.step(), Step::Applied(_)));
    assert!(matches!(night.step(), Step::Summary { kept: true, .. }));
    assert!(matches!(night.step(), Step::Applied(_)));
    let prepared = memory.days.prepared();
    assert_eq!(prepared[2]["person"], ANNA);
    assert_eq!(prepared[2]["after_id"], 2, "{prepared:?}");
}

#[test]
fn with_retry_once_a_job_is_asked_at_most_twice_when_the_owner_preempts() {
    // Anna's job fails once; the owner's job fails twice and closes empty;
    // Anna's job failing again is closed empty, never asked a third time.
    let memory = Summing::with(
        FakeMemory::with(vec![
            input(ANNA, "a1", 1, 2, false),
            input(BINH, "b1", 3, 4, false),
            input(BINH, "b1", 3, 4, false),
            input(ANNA, "a1", 1, 2, false),
        ]),
        vec![],
    );
    let (mut night, _) = summing(memory.clone(), Some(BINH), &[(ANNA, YESTERDAY_MS)], true);
    night.retry_once = true;
    *night.model.replies.lock().unwrap() = VecDeque::from(vec!["not json".to_owned(); 4]);
    assert!(matches!(night.step(), Step::Retrying(_)));
    night.note(BINH, YESTERDAY_MS);
    assert!(matches!(night.step(), Step::Retrying(_)));
    assert!(matches!(night.step(), Step::Emptied(_)));
    let step = night.step();
    assert!(matches!(step, Step::Emptied(_)), "{step:?}");
    assert_eq!(memory.days.prepared()[3]["person"], ANNA);
}
