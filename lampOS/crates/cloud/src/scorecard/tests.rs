use super::*;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::os::unix::fs::MetadataExt;
use std::sync::mpsc;

/// The #9131 collector's own output (its `synthetic-scorecard` example at
/// 88fde7147), byte for byte.
const COLLECTED: &[u8] = include_bytes!("../../tests/fixtures/scorecard-9131-measurements.json");
/// 2026-11-30T03:30:00Z: in the window, in UTC.
const NOW_MS: u64 = 1_796_009_400_000;
const WINDOW: &str = "2026-11-30";

fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// A scorecard folder of the test's own, as the collector leaves it:
/// root and nights 0700, files 0600.
fn tree(name: &str, nights: &[&str]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("scorecard-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    fs::DirBuilder::new()
        .mode(0o700)
        .create(root.join(DAYS))
        .unwrap();
    fs::write(
        root.join("ledger.json"),
        b"{\"schema\":\"lamp-scorecard-ledger/1\"}",
    )
    .unwrap();
    for night in nights {
        put_night(&root, night, &night_bytes(night));
    }
    root
}

fn put_night(root: &Path, night: &str, bytes: &[u8]) {
    let folder = root.join(DAYS).join(night);
    fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
    let path = folder.join(MEASUREMENTS);
    fs::write(&path, bytes).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn night_bytes(night: &str) -> Vec<u8> {
    format!("{{\"schema\":\"lamp-scorecard-measurements/1\",\"night\":\"{night}\",\"canary\":\"PRIVATE-CANARY\"}}")
        .into_bytes()
}

/// A stand-in lamp: the gate, the choice and the backend's answers as the
/// test sets them, and what was sent.
struct Fake {
    now_ms: u64,
    zone: TimeZone,
    /// The gate admits for this many looks, then closes.
    admits_for: usize,
    looks: usize,
    share: bool,
    since: Option<String>,
    /// The choice reads off from this consent read on (1 is the first).
    off_from: Option<usize>,
    consents: usize,
    answers: VecDeque<Answer>,
    sent: Vec<(String, Vec<u8>)>,
    said: Vec<String>,
    paused: Vec<Duration>,
    http: Option<(reqwest::Client, String)>,
}

impl Fake {
    fn new() -> Self {
        Self {
            now_ms: NOW_MS,
            zone: TimeZone::UTC,
            admits_for: usize::MAX,
            looks: 0,
            share: true,
            since: None,
            off_from: None,
            consents: 0,
            answers: VecDeque::new(),
            sent: Vec::new(),
            said: Vec::new(),
            paused: Vec::new(),
            http: None,
        }
    }

    fn answering(mut self, answers: &[Answer]) -> Self {
        self.answers = answers.iter().copied().collect();
        self
    }

    fn nights_sent(&self) -> Vec<&str> {
        self.sent.iter().map(|(night, _)| night.as_str()).collect()
    }
}

impl Lamp for Fake {
    fn now_ms(&mut self) -> u64 {
        self.now_ms
    }
    fn admits(&mut self) -> bool {
        self.looks += 1;
        self.looks <= self.admits_for
    }
    fn consent(&mut self) -> Consent {
        self.consents += 1;
        let off = self.off_from.is_some_and(|from| self.consents >= from);
        Consent {
            share: self.share && !off,
            since: self.since.clone(),
            ..Consent::default()
        }
    }
    fn zone(&mut self) -> TimeZone {
        self.zone.clone()
    }
    async fn post(&mut self, night: &str, body: Vec<u8>) -> Answer {
        self.sent.push((night.to_owned(), body.clone()));
        if let Some((client, base)) = &self.http {
            let url = url(base, night).unwrap();
            return super::post(client, &url, "test-lamp-key", body).await;
        }
        self.answers.pop_front().unwrap_or(Answer::Stored)
    }
    async fn pause(&mut self, wait: Duration) {
        self.paused.push(wait);
    }
    fn say(&mut self, line: &str) {
        self.said.push(line.to_owned());
    }
}

fn state(root: &Path, night: &str) -> Option<State> {
    Uploader::new(root).state(night)
}

// ---- The answers -----------------------------------------------------

#[test]
fn the_answer_of_each_status() {
    assert_eq!(answer(200, None, br#"{"enabled":true}"#), Answer::Stored);
    assert_eq!(
        answer(200, None, br#"{"status":1,"data":{"enabled":true}}"#),
        Answer::Stored
    );
    assert_eq!(answer(200, None, br#"{"enabled":false}"#), Answer::NotOn);
    assert_eq!(answer(200, None, b"not json"), Answer::Keep(200));
    for code in [400, 413, 415] {
        assert_eq!(answer(code, None, b""), Answer::Refused(code));
    }
    assert_eq!(
        answer(401, None, br#"{"error":"no_account"}"#),
        Answer::Keep(401)
    );
    assert_eq!(answer(429, Some("120"), b""), Answer::Later(120));
    assert_eq!(
        answer(429, Some("Wed, 21 Oct 2026 07:28:00 GMT"), b""),
        Answer::Later(RETRY_AFTER_DEFAULT.as_secs())
    );
    assert_eq!(answer(429, None, b""), Answer::Later(3_600));
    for code in [500, 502, 503, 504] {
        assert_eq!(answer(code, None, b""), Answer::Keep(code));
    }
}

#[test]
fn a_200_with_enabled_true_is_stored_and_final() {
    let root = tree("stored", &["2026-11-29"]);
    let mut lamp = Fake::new().answering(&[Answer::Stored]);
    let uploader = Uploader::new(&root);
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Nothing);
    let kept = state(&root, "2026-11-29").unwrap();
    assert_eq!((kept.state.as_str(), kept.code), ("stored", 200));
    assert_eq!(kept.at, "2026-11-30T03:30:00Z");
    let raw: Value =
        serde_json::from_slice(&fs::read(root.join(UPLOADS).join("2026-11-29.json")).unwrap())
            .unwrap();
    let mut keys: Vec<&str> = raw
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["at", "code", "night", "state"]);
    // Final: never sent again, even in a new window.
    let mut again = Fake::new();
    assert_eq!(
        run(uploader.pass("2026-12-01", &mut again)),
        Outcome::Nothing
    );
    assert!(again.sent.is_empty());
}

#[test]
fn a_200_with_enabled_false_keeps_the_night_with_no_state_and_ends_the_window() {
    let root = tree("not-on", &["2026-11-28", "2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[Answer::NotOn]);
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Ended);
    assert_eq!(lamp.nights_sent(), ["2026-11-28"]);
    assert!(!uploader.finished("2026-11-28"));
    // The rest of this window sends nothing.
    let mut later = Fake::new();
    assert_eq!(run(uploader.pass(WINDOW, &mut later)), Outcome::Ended);
    assert!(later.sent.is_empty());
    // The next window tries it again.
    let mut next = Fake::new();
    run(uploader.pass("2026-12-01", &mut next));
    assert_eq!(next.nights_sent(), ["2026-11-28", "2026-11-29"]);
}

#[test]
fn a_400_413_or_415_is_refused_final_and_only_its_code_is_logged() {
    for code in [400, 413, 415] {
        let root = tree(&format!("refused-{code}"), &["2026-11-28", "2026-11-29"]);
        let uploader = Uploader::new(&root);
        let mut lamp = Fake::new().answering(&[Answer::Refused(code), Answer::Stored]);
        assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Nothing);
        let kept = state(&root, "2026-11-28").unwrap();
        assert_eq!((kept.state.as_str(), kept.code), ("refused", code));
        // The next night still goes in the same pass.
        assert_eq!(lamp.nights_sent(), ["2026-11-28", "2026-11-29"]);
        let said = lamp.said.join("\n");
        assert!(said.contains(&format!("night 2026-11-28 refused ({code})")));
        assert!(!said.contains("PRIVATE-CANARY"), "{said}");
        let mut again = Fake::new();
        run(uploader.pass("2026-12-01", &mut again));
        assert!(again.sent.is_empty(), "a refused night is never sent again");
    }
}

#[test]
fn a_401_including_no_account_keeps_the_night_until_the_next_window() {
    let root = tree("401", &["2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[answer(401, None, br#"{"error":"no_account"}"#)]);
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Ended);
    assert_eq!(
        lamp.sent.len(),
        1,
        "no second try in the window after a 401"
    );
    assert!(!uploader.finished("2026-11-29"));
    let mut next = Fake::new();
    run(uploader.pass("2026-12-01", &mut next));
    assert_eq!(next.nights_sent(), ["2026-11-29"]);
    assert!(uploader.finished("2026-11-29"));
}

#[test]
fn a_429_keeps_the_night_and_honours_retry_after() {
    let root = tree("429", &["2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[answer(429, Some("90000"), b"")]);
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Ended);
    assert!(!uploader.finished("2026-11-29"));
    // The next window is within the 25 hours: nothing goes.
    let mut early = Fake::new();
    early.now_ms = NOW_MS + 24 * 3_600_000;
    assert_eq!(run(uploader.pass("2026-12-01", &mut early)), Outcome::Ended);
    assert!(early.sent.is_empty());
    // The window after it does.
    let mut late = Fake::new();
    late.now_ms = NOW_MS + 48 * 3_600_000;
    run(uploader.pass("2026-12-02", &mut late));
    assert_eq!(late.nights_sent(), ["2026-11-29"]);
}

#[test]
fn a_5xx_or_no_network_keeps_the_night_with_two_tries_a_window() {
    for failed in [Answer::Keep(500), Answer::Keep(503), Answer::Keep(0)] {
        let root = tree(&format!("keep-{failed:?}"), &["2026-11-29"]);
        let uploader = Uploader::new(&root);
        let mut lamp = Fake::new().answering(&[failed, failed, failed, failed]);
        assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Ended);
        assert_eq!(lamp.sent.len(), 2, "{failed:?}");
        assert_eq!(lamp.paused, [RETRY_PAUSE]);
        assert!(!uploader.finished("2026-11-29"));
        assert!(
            fs::read_dir(root.join(UPLOADS))
                .unwrap()
                .all(|entry| { entry.unwrap().file_name() == WINDOW_FILE })
        );
        // A restart in the same window adds no try.
        let mut restarted = Fake::new().answering(&[failed]);
        assert_eq!(run(uploader.pass(WINDOW, &mut restarted)), Outcome::Ended);
        assert!(restarted.sent.is_empty());
        // The next window tries again.
        let mut next = Fake::new();
        run(uploader.pass("2026-12-01", &mut next));
        assert_eq!(next.nights_sent(), ["2026-11-29"]);
    }
}

#[test]
fn a_second_try_that_works_is_stored() {
    let root = tree("second-try", &["2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[Answer::Keep(502), Answer::Stored]);
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Nothing);
    assert_eq!(lamp.sent.len(), 2);
    assert_eq!(state(&root, "2026-11-29").unwrap().state, "stored");
}

// ---- Order, backlog and bounds ---------------------------------------

#[test]
fn nights_go_oldest_first() {
    let root = tree(
        "order",
        &["2026-11-29", "2026-11-26", "2026-11-28", "2026-11-27"],
    );
    let mut lamp = Fake::new();
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert_eq!(
        lamp.nights_sent(),
        ["2026-11-26", "2026-11-27", "2026-11-28", "2026-11-29"]
    );
}

#[test]
fn a_seven_night_backlog_goes_in_two_windows_within_the_six_a_window() {
    let nights = [
        "2026-11-23",
        "2026-11-24",
        "2026-11-25",
        "2026-11-26",
        "2026-11-27",
        "2026-11-28",
        "2026-11-29",
    ];
    let root = tree("backlog", &nights);
    let uploader = Uploader::new(&root);
    let mut first = Fake::new();
    assert_eq!(run(uploader.pass(WINDOW, &mut first)), Outcome::Ended);
    assert_eq!(first.nights_sent(), nights[..6]);
    let mut second = Fake::new();
    second.now_ms = NOW_MS + 24 * 3_600_000;
    assert_eq!(
        run(uploader.pass("2026-12-01", &mut second)),
        Outcome::Nothing
    );
    assert_eq!(second.nights_sent(), ["2026-11-29"]);
    for night in nights {
        assert_eq!(state(&root, night).unwrap().state, "stored", "{night}");
    }
}

#[test]
fn tries_are_bounded_in_a_window_whatever_the_answers() {
    let root = tree(
        "bounded",
        &[
            "2026-11-25",
            "2026-11-26",
            "2026-11-27",
            "2026-11-28",
            "2026-11-29",
        ],
    );
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[Answer::Keep(500); 32]);
    run(uploader.pass(WINDOW, &mut lamp));
    for _ in 0..5 {
        run(uploader.pass(WINDOW, &mut lamp));
    }
    assert_eq!(
        lamp.sent.len(),
        2,
        "one night's two tries, then the window ends"
    );
    assert!(lamp.sent.len() <= usize::from(MOST_SENDS_A_WINDOW));
}

// ---- The bytes -------------------------------------------------------

#[test]
fn the_bytes_sent_are_the_files_bytes() {
    let root = tree("bytes", &[]);
    let odd = b"{\"schema\":\"lamp-scorecard-measurements/1\",  \"records\":[]}\n\n";
    put_night(&root, "2026-11-29", odd);
    let mut lamp = Fake::new();
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert_eq!(lamp.sent, [("2026-11-29".to_owned(), odd.to_vec())]);
}

#[test]
fn the_file_is_read_only_at_send_time() {
    let root = tree("send-time", &["2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[Answer::NotOn]);
    run(uploader.pass(WINDOW, &mut lamp));
    assert_eq!(lamp.sent[0].1, night_bytes("2026-11-29"));
    // Rewritten (as a test does; the collector never rewrites a night).
    fs::write(
        root.join(DAYS).join("2026-11-29").join(MEASUREMENTS),
        b"{\"second\":true}",
    )
    .unwrap();
    let mut next = Fake::new();
    run(uploader.pass("2026-12-01", &mut next));
    assert_eq!(next.sent[0].1, b"{\"second\":true}");
}

#[test]
fn a_file_over_256_kib_or_a_link_is_not_read() {
    let root = tree("bounded-file", &[]);
    put_night(&root, "2026-11-28", &vec![b' '; MOST_BYTES as usize + 1]);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(root.join(DAYS).join("2026-11-29"))
        .unwrap();
    let elsewhere = root.join("elsewhere.json");
    fs::write(&elsewhere, b"{}").unwrap();
    std::os::unix::fs::symlink(
        &elsewhere,
        root.join(DAYS).join("2026-11-29").join(MEASUREMENTS),
    )
    .unwrap();
    let mut lamp = Fake::new();
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert!(lamp.sent.is_empty());
}

// ---- Consent ---------------------------------------------------------

#[test]
fn reports_off_sends_nothing_and_deletes_uploads() {
    let root = tree("off", &["2026-11-28", "2026-11-29"]);
    let uploader = Uploader::new(&root);
    let mut lamp = Fake::new().answering(&[Answer::Stored, Answer::NotOn]);
    run(uploader.pass(WINDOW, &mut lamp));
    assert!(root.join(UPLOADS).exists());
    let mut off = Fake::new();
    off.share = false;
    assert_eq!(run(uploader.pass("2026-12-01", &mut off)), Outcome::Off);
    assert!(off.sent.is_empty());
    assert!(!root.join(UPLOADS).exists());
    // The collector's nights are not touched.
    assert!(
        root.join(DAYS)
            .join("2026-11-28")
            .join(MEASUREMENTS)
            .exists()
    );
}

#[test]
fn reports_off_right_before_the_send_sends_nothing() {
    // Read 1 starts the pass, read 2 is before the file is read, read 3 is
    // right before the send: off there, after the file was read.
    for off_from in [2, 3] {
        let root = tree(&format!("off-before-{off_from}"), &["2026-11-29"]);
        let mut lamp = Fake::new();
        lamp.off_from = Some(off_from);
        assert_eq!(
            run(Uploader::new(&root).pass(WINDOW, &mut lamp)),
            Outcome::Off
        );
        assert!(lamp.sent.is_empty(), "off from read {off_from}");
        assert!(!root.join(UPLOADS).exists());
    }
}

#[test]
fn nothing_read_before_a_stop_is_sent_after_it() {
    // The file is read, then the choice goes off and on again before the
    // send: the bytes read under the first yes are dropped, not sent.
    let root = tree("buffer", &["2026-11-29"]);
    let uploader = Uploader::new(&root);
    struct Flip(Fake);
    impl Lamp for Flip {
        fn now_ms(&mut self) -> u64 {
            self.0.now_ms()
        }
        fn admits(&mut self) -> bool {
            self.0.admits()
        }
        fn consent(&mut self) -> Consent {
            let mut consent = self.0.consent();
            // A new "on" before the third read: its time moves.
            if self.0.consents >= 3 {
                consent.since = Some("2026-11-30T03:29:00Z".into());
            }
            consent
        }
        fn zone(&mut self) -> TimeZone {
            self.0.zone()
        }
        async fn post(&mut self, night: &str, body: Vec<u8>) -> Answer {
            self.0.post(night, body).await
        }
        async fn pause(&mut self, wait: Duration) {
            self.0.pause(wait).await;
        }
        fn say(&mut self, line: &str) {
            self.0.say(line);
        }
    }
    let mut lamp = Flip(Fake::new());
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Cancelled);
    assert!(lamp.0.sent.is_empty());
    // The next pass reads the new "on" and the night predates it.
    let mut next = Fake::new();
    next.since = Some("2026-11-30T03:29:00Z".into());
    assert_eq!(run(uploader.pass(WINDOW, &mut next)), Outcome::Nothing);
    assert!(next.sent.is_empty());
}

#[test]
fn a_night_that_started_before_the_latest_on_is_never_sent() {
    let root = tree(
        "pre-on",
        &["2026-11-26", "2026-11-27", "2026-11-28", "2026-11-29"],
    );
    let mut lamp = Fake::new();
    lamp.since = Some("2026-11-27T10:00:00Z".into());
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert_eq!(lamp.nights_sent(), ["2026-11-28", "2026-11-29"]);
}

#[test]
fn the_latest_on_is_placed_in_the_lamps_zone() {
    // 2026-11-27T20:00Z is already 28 November at UTC+7: the 28th started
    // before that "on".
    let root = tree("pre-on-zone", &["2026-11-28", "2026-11-29"]);
    let mut lamp = Fake::new();
    lamp.zone = TimeZone::fixed(jiff::tz::offset(7));
    lamp.since = Some("2026-11-27T20:00:00Z".into());
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert_eq!(lamp.nights_sent(), ["2026-11-29"]);
}

#[test]
fn an_on_time_that_cant_be_read_sends_nothing() {
    let root = tree("bad-on", &["2026-11-29"]);
    let mut lamp = Fake::new();
    lamp.since = Some("yesterday".into());
    run(Uploader::new(&root).pass(WINDOW, &mut lamp));
    assert!(lamp.sent.is_empty());
}

#[test]
fn the_gate_closing_stops_the_pass_before_its_next_send() {
    let root = tree("gate", &["2026-11-27", "2026-11-28", "2026-11-29"]);
    let mut lamp = Fake::new();
    // Two looks for the first night (before its read and before its send).
    lamp.admits_for = 3;
    assert_eq!(
        run(Uploader::new(&root).pass(WINDOW, &mut lamp)),
        Outcome::Cancelled
    );
    assert_eq!(lamp.nights_sent(), ["2026-11-27"]);
}

// ---- What the uploader writes ----------------------------------------

#[test]
fn a_state_whose_night_the_collector_let_go_is_deleted() {
    let root = tree("prune", &["2026-11-28", "2026-11-29"]);
    let uploader = Uploader::new(&root);
    run(uploader.pass(WINDOW, &mut Fake::new()));
    assert!(uploader.finished("2026-11-28"));
    // The collector's retention removes the 28th.
    fs::remove_dir_all(root.join(DAYS).join("2026-11-28")).unwrap();
    assert_eq!(uploader.prune().unwrap(), 1);
    assert!(!uploader.finished("2026-11-28"));
    assert!(uploader.finished("2026-11-29"));
}

#[test]
fn the_identity_file_has_its_two_keys_its_owner_and_0644() {
    let root = tree("identity", &[]);
    let uploader = Uploader::new(&root);
    uploader.write_identity("lamp-7f72").unwrap();
    let path = root.join(IDENTITY);
    assert_eq!(
        fs::read(&path).unwrap(),
        br#"{"schema":"lamp-scorecard-identity/1","lampId":"lamp-7f72"}"#
    );
    let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 2);
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file());
    assert_eq!(meta.mode() & 0o7777, 0o644);
    assert_eq!(meta.nlink(), 1);
    // lamp-cloud runs as lampos, so the file is lampos:lampos on the lamp.
    assert_eq!(meta.uid(), rustix::process::geteuid().as_raw());
    // Linux gives a new file the process's group, as the collector checks;
    // macOS gives it the folder's.
    if cfg!(target_os = "linux") {
        assert_eq!(meta.gid(), rustix::process::getegid().as_raw());
    } else {
        assert_eq!(meta.gid(), fs::metadata(&root).unwrap().gid());
    }
    assert!(!root.join(IDENTITY_TEMPORARY).exists());
}

#[test]
fn the_identity_file_is_replaced_whole_by_a_rename() {
    let root = tree("identity-atomic", &[]);
    let uploader = Uploader::new(&root);
    uploader.write_identity("lamp-7f72").unwrap();
    let path = root.join(IDENTITY);
    let first = fs::metadata(&path).unwrap().ino();
    // A temporary file left by a crash is replaced, never renamed in as is.
    fs::write(root.join(IDENTITY_TEMPORARY), b"half").unwrap();
    // A reader sees the old whole file or the new whole file, never part.
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let reading = path.clone();
    let reader = std::thread::spawn(move || {
        let mut reads = 0;
        while stop_rx.try_recv().is_err() {
            let bytes = fs::read(&reading).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert!(value["lampId"] == "lamp-7f72" || value["lampId"] == "lamp-0a0b");
            reads += 1;
        }
        reads
    });
    for i in 0..200 {
        uploader
            .write_identity(if i % 2 == 0 { "lamp-0a0b" } else { "lamp-7f72" })
            .unwrap();
    }
    stop_tx.send(()).unwrap();
    assert!(reader.join().unwrap() > 0);
    assert_ne!(
        fs::metadata(&path).unwrap().ino(),
        first,
        "renamed, not rewritten in place"
    );
    assert!(!root.join(IDENTITY_TEMPORARY).exists());
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, 0o644);
}

#[test]
fn only_a_lamps_own_name_is_an_identity() {
    assert_eq!(lamp_id("lamp-7f72\n"), Some("lamp-7f72"));
    for name in [
        "",
        "lamp-",
        "lamp-7F72",
        "lamp-7f72 x",
        "raspberrypi",
        "lamp-../x",
        "d-42",
    ] {
        assert_eq!(lamp_id(name), None, "{name:?}");
    }
    let root = tree("identity-refused", &[]);
    assert!(Uploader::new(&root).write_identity("not-a-lamp").is_err());
    assert!(!root.join(IDENTITY).exists());
    // No scorecard folder: nothing is made.
    let missing = root.join("missing");
    assert!(Uploader::new(&missing).write_identity("lamp-7f72").is_err());
    assert!(!missing.exists());
}

/// Everything under a folder: each path, its bytes, mode and modified
/// time (a write or a rename in a folder changes it).
type Seen = (PathBuf, Vec<u8>, u32, (i64, i64));

fn snapshot(dir: &Path) -> Vec<Seen> {
    let mut all = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let meta = fs::symlink_metadata(&folder).unwrap();
        all.push((
            folder.clone(),
            Vec::new(),
            meta.mode(),
            (meta.mtime(), meta.mtime_nsec()),
        ));
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                folders.push(path);
            } else {
                all.push((
                    path.clone(),
                    fs::read(&path).unwrap(),
                    meta.mode(),
                    (meta.mtime(), meta.mtime_nsec()),
                ));
            }
        }
    }
    all.sort();
    all
}

#[test]
fn the_uploader_never_writes_under_days_nor_the_ledger() {
    let root = tree("write-guard", &["2026-11-27", "2026-11-28", "2026-11-29"]);
    let uploader = Uploader::new(&root);
    // The guard every write goes through.
    for path in [
        root.join(DAYS),
        root.join(DAYS).join("2026-11-29"),
        root.join(DAYS).join("2026-11-29").join(MEASUREMENTS),
        root.join(DAYS).join(".pending"),
        root.join("ledger.json"),
        root.join("ledger.tmp"),
        root.join(UPLOADS).join("sub").join("x.json"),
        root.clone(),
    ] {
        assert!(!writable(&root, &path), "{}", path.display());
    }
    assert!(writable(&root, &root.join(IDENTITY)));
    assert!(writable(&root, &root.join(UPLOADS).join("2026-11-29.json")));
    // A whole round with every answer, with days/ made read-only as the
    // unit's ReadOnlyPaths= makes it: nothing there changes.
    let ledger = fs::read(root.join("ledger.json")).unwrap();
    let ledger_meta = fs::metadata(root.join("ledger.json")).unwrap();
    let before = snapshot(&root.join(DAYS));
    fs::set_permissions(root.join(DAYS), fs::Permissions::from_mode(0o500)).unwrap();
    uploader.write_identity("lamp-7f72").unwrap();
    let mut lamp = Fake::new().answering(&[
        Answer::Refused(400),
        Answer::Keep(503),
        Answer::Stored,
        Answer::Stored,
    ]);
    run(uploader.pass(WINDOW, &mut lamp));
    run(uploader.pass("2026-12-01", &mut Fake::new().answering(&[Answer::NotOn])));
    uploader.prune().unwrap();
    let mut off = Fake::new();
    off.share = false;
    run(uploader.pass("2026-12-02", &mut off));
    fs::set_permissions(root.join(DAYS), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(snapshot(&root.join(DAYS)), before);
    assert_eq!(fs::read(root.join("ledger.json")).unwrap(), ledger);
    assert_eq!(
        fs::metadata(root.join("ledger.json")).unwrap().mtime_nsec(),
        ledger_meta.mtime_nsec()
    );
    // What it may write is all that is there besides.
    let mut names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["days", "identity.json", "ledger.json"]);
}

#[test]
fn uploads_are_private_and_their_states_written_whole() {
    let root = tree("private", &["2026-11-29"]);
    run(Uploader::new(&root).pass(WINDOW, &mut Fake::new()));
    let uploads = root.join(UPLOADS);
    assert_eq!(fs::metadata(&uploads).unwrap().mode() & 0o7777, 0o700);
    for entry in fs::read_dir(&uploads).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        assert!(!name.starts_with('.'), "no temporary file left: {name}");
        assert_eq!(entry.metadata().unwrap().mode() & 0o7777, 0o600, "{name}");
    }
}

// ---- The collector's file to a backend -------------------------------

/// A local backend that answers each request in turn with `answers`
/// (status, headers, body), and hands back each request's head and body.
fn backend(
    answers: Vec<(u16, &'static str, &'static str)>,
) -> (String, mpsc::Receiver<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, headers, body) in answers {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).unwrap();
            tx.send((head, sent)).unwrap();
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    (format!("http://{address}/api/v1/ai"), rx)
}

#[test]
fn the_collectors_file_is_uploaded_to_a_backend_as_it_is() {
    let root = tree("fixture", &[]);
    put_night(&root, "2026-11-29", COLLECTED);
    let uploader = Uploader::new(&root);
    let (base, requests) = backend(vec![
        (200, "", r#"{"status":1,"data":{"enabled":false}}"#),
        (200, "", r#"{"status":1,"data":{"enabled":true}}"#),
    ]);
    let mut lamp = Fake::new();
    lamp.http = Some((crate::beat::client().unwrap(), base.clone()));
    assert_eq!(run(uploader.pass(WINDOW, &mut lamp)), Outcome::Ended);
    let (head, body) = requests.recv().unwrap();
    assert!(
        head.starts_with("POST /api/v1/ai/scorecard/measurements?night=2026-11-29 HTTP/1.1\r\n"),
        "{head}"
    );
    let lower = head.to_ascii_lowercase();
    assert!(lower.contains("authorization: bearer test-lamp-key\r\n"));
    assert!(lower.contains("content-type: application/json\r\n"));
    assert_eq!(body, COLLECTED);
    assert!(!uploader.finished("2026-11-29"), "enabled:false keeps it");
    let mut next = Fake::new();
    next.http = Some((crate::beat::client().unwrap(), base));
    run(uploader.pass("2026-12-01", &mut next));
    let (_, body) = requests.recv().unwrap();
    assert_eq!(body, COLLECTED);
    assert_eq!(state(&root, "2026-11-29").unwrap().state, "stored");
}

#[test]
fn a_backend_answer_of_each_kind_over_http() {
    let cases: [(u16, &'static str, &'static str, Answer); 6] = [
        (
            400,
            "",
            r#"{"error":"lamp_mismatch"}"#,
            Answer::Refused(400),
        ),
        (413, "", "", Answer::Refused(413)),
        (415, "", "", Answer::Refused(415)),
        (401, "", r#"{"error":"no_account"}"#, Answer::Keep(401)),
        (429, "retry-after: 600\r\n", "", Answer::Later(600)),
        (503, "", "", Answer::Keep(503)),
    ];
    for (status, headers, body, expected) in cases {
        let (base, _requests) = backend(vec![(status, headers, body)]);
        let client = crate::beat::client().unwrap();
        let url = url(&base, "2026-11-29").unwrap();
        assert_eq!(
            run(post(&client, &url, "test-lamp-key", COLLECTED.to_vec())),
            expected,
            "{status}"
        );
    }
    // No backend at all.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/api/v1/ai", closed.local_addr().unwrap());
    drop(closed);
    let client = crate::beat::client().unwrap();
    assert_eq!(
        run(post(
            &client,
            &url(&base, "2026-11-29").unwrap(),
            "k",
            Vec::new()
        )),
        Answer::Keep(0)
    );
}

#[test]
fn the_url_is_the_public_path_above_the_backends_origin() {
    assert_eq!(
        url("https://api.test/api/v1/ai/v1", "2026-11-29").as_deref(),
        Some("https://api.test/api/v1/ai/scorecard/measurements?night=2026-11-29")
    );
    assert_eq!(url("https://api.test/v1", "not-a-night"), None);
    assert_eq!(url("", "2026-11-29"), None);
}

// ---- The night gate --------------------------------------------------

#[test]
fn the_window_is_03_to_06_local() {
    let zone = TimeZone::fixed(jiff::tz::offset(7));
    // 2026-11-29T20:00Z is 03:00 on the 30th at UTC+7.
    let at = |iso: &str| {
        u64::try_from(iso.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
    };
    assert_eq!(
        night::window(at("2026-11-29T20:00:00Z"), &zone).as_deref(),
        Some("2026-11-30")
    );
    assert_eq!(
        night::window(at("2026-11-29T22:59:59Z"), &zone).as_deref(),
        Some("2026-11-30")
    );
    assert_eq!(night::window(at("2026-11-29T23:00:00Z"), &zone), None);
    assert_eq!(night::window(at("2026-11-29T19:59:59Z"), &zone), None);
}

#[test]
fn quiet_needs_twenty_unbroken_minutes() {
    let mut quiet = night::Quiet::default();
    let start = 1_000_000;
    let minutes = night::QUIET_FOR.as_millis() as u64;
    let mut at = start;
    while at < start + minutes {
        assert!(!quiet.look(true, at));
        at += 1_000;
    }
    assert!(quiet.look(true, at));
    // Activity starts it again.
    assert!(!quiet.look(false, at + 1_000));
    assert!(!quiet.look(true, at + 2_000));
    // A gap of more than 3 s in the looks starts it again.
    let mut quiet = night::Quiet::default();
    assert!(!quiet.look(true, start));
    assert!(!quiet.look(true, start + 5_000));
    assert!(!quiet.look(true, start + 5_000 + minutes - 1_000));
}
