//! The app's Check for update (#4153): lamp-cloud says one `update/check`
//! (`pai_msgs::UpdateCheck`) when the owner taps it, and `lamp-update
//! serve` starts its next round then instead of after `--every-s`.
//!
//! Only the wait between rounds is cut short. The round is the same round:
//! the same lock, a quiet moment before any switch, `--apply` as set. A
//! check that came while a round ran is dropped, never queued for after it,
//! and at most one a minute starts a round. Only a `serve` with `--apply on`
//! subscribes; with nobody saying a check, it waits as before.
//!
//! For the lamp's agents (#6240, [`crate::engines`]) the same wait
//! also hears the app's tap to install a missing agent: one taken ends the
//! wait as a check does, and the next round's Hermes step takes it up.
//! One said while a round ran is kept as asked, without ending a wait.
use crate::world::Ears;
use pai_bus::{Bus, Subscriber};
use pai_msgs::UpdateCheck;
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// How often the wait between rounds looks for a check: a tap starts a
/// round within about this, plus the bus's own wake.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What ended [`AppCheck::wait_or`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    /// The whole wait.
    Waited,
    /// The app's check.
    Asked,
    /// The first update after setup is owed (#6284).
    Due,
}

/// `serve`'s side of the check: its subscription, and when a check last
/// started a round.
pub struct AppCheck {
    checks: Option<Subscriber>,
    last: Option<Instant>,
    /// [`LOOK_EVERY`] on a lamp; shorter only in tests, so none sleeps
    /// for whole seconds (#1806).
    look: Duration,
    /// The app's taps to install an agent (#6240), with its switch on.
    engines: Option<crate::engines::Asks>,
    /// The sequences of refused builds the owner asked to retry (#6266),
    /// heard with the checks that started the round and not yet taken.
    retries: Vec<u64>,
    /// What vouches for the owner's Update now (#7517, `LAMP_UPDATE_NOW=on`):
    /// none, a `now` is a plain check.
    marks: Option<crate::update_now::Marks>,
    /// An Update now heard and vouched for, not yet told to a round.
    now_heard: bool,
    /// Why each `now` heard was taken as a plain check, not yet said.
    now_plain: Vec<String>,
}

/// Whether the first update is due, saying what it does (#6284).
pub type Due<'a> = dyn FnMut(&mut dyn FnMut(&str)) -> bool + 'a;

impl AppCheck {
    /// Subscribed to `update/check` on the bus at `root`. A bus or topic
    /// that cannot be used is said once, and no check is ever heard: the
    /// wait is then exactly as before.
    pub fn new(root: &Path, say: &mut dyn FnMut(&str)) -> Self {
        let checks = Bus::new(root).and_then(|bus| {
            bus.subscribe_typed(UpdateCheck::TOPIC, crate::world::NAME, UpdateCheck::TYPE)
        });
        let checks = match checks {
            Ok(checks) => Some(checks),
            Err(error) => {
                say(&format!(
                    "{} cannot be subscribed to: {error}",
                    UpdateCheck::TOPIC
                ));
                None
            }
        };
        Self {
            checks,
            last: None,
            look: LOOK_EVERY,
            engines: None,
            retries: Vec::new(),
            marks: None,
            now_heard: false,
            now_plain: Vec::new(),
        }
    }

    /// The same check, hearing the app's taps to install an agent too
    /// (#6240).
    pub fn with_engines(mut self, asks: crate::engines::Asks) -> Self {
        self.engines = Some(asks);
        self
    }

    /// The same check, hearing the owner's Update now (#7517) as vouched
    /// for by `marks`.
    pub fn with_now(mut self, marks: crate::update_now::Marks) -> Self {
        self.marks = Some(marks);
        self
    }

    /// Whether the owner's Update now, vouched for, was heard since it was
    /// last told: told once. Each `now` taken as a plain check meanwhile is
    /// said, with why.
    pub fn take_now(&mut self, say: &mut dyn FnMut(&str)) -> bool {
        for why in self.now_plain.drain(..) {
            say(&format!("an Update now is taken as a plain check: {why}"));
        }
        std::mem::take(&mut self.now_heard)
    }

    /// During a round (#7517): every check said since the last look is
    /// taken, a plain one dropped as between rounds, and whether an Update
    /// now was among them, or started the round, is told once.
    pub fn hear_now(&mut self, say: &mut dyn FnMut(&str)) -> bool {
        self.waiting();
        self.retries.clear();
        self.take_now(say)
    }

    /// The same check, looking every `look` instead of [`LOOK_EVERY`].
    #[cfg(test)]
    fn looking_every(mut self, look: Duration) -> Self {
        self.look = look;
        self
    }

    /// Drops every check that came while a round ran: a round never starts
    /// another, and the app reads the round it asked for on `update/status`.
    /// A tap to install an agent said meanwhile is kept as asked (#6240):
    /// the install waits for a round anyway.
    pub fn forget(&mut self, say: &mut dyn FnMut(&str)) {
        self.waiting();
        self.retries.clear();
        // An Update now said after the round's last look: dropped with it,
        // as a check is; the app sees the round's end and may tap again.
        if self.take_now(say) {
            say("an Update now came as the round ended: dropped, as a check is");
        }
        if let Some(engines) = &mut self.engines {
            engines.take(Instant::now(), say);
        }
    }

    /// Whether a check came since the last look and may start a round at
    /// `now`: every one waiting is taken, and one within
    /// [`UpdateCheck::AGAIN_AFTER`] of the last that started a round is
    /// dropped.
    pub fn asked(&mut self, now: Instant) -> bool {
        if !self.waiting() {
            return false;
        }
        // The owner's Update now (#7517), vouched for once per tap by
        // lamp-cloud's mark, is not held to the minute: a round that ran out
        // of quiet a moment ago is the one it is for.
        if self.now_heard {
            self.last = Some(now);
            return true;
        }
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < UpdateCheck::AGAIN_AFTER)
        {
            // Dropped with the check, as the check is.
            self.retries.clear();
            return false;
        }
        self.last = Some(now);
        true
    }

    /// The refused builds the owner asked to retry (#6266) with the checks
    /// that started this round: taken once, for the caller to drop their
    /// refusals before the round.
    pub fn take_retries(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.retries)
    }

    /// A wait ended by the app's check: the owner's retries it carried
    /// ([`Self::take_retries`]) drop their refusals before the round, with
    /// either wait. The wait with the first update after setup on
    /// ([`Self::wait_or`]) once dropped them, so a refused build was never
    /// retried on a product lamp (#6800).
    pub fn retry_asked(&mut self, records: &crate::records::Records, say: &mut dyn FnMut(&str)) {
        let retries = self.take_retries();
        drop_refusals(records, &retries, say);
    }

    /// Takes every check waiting; whether there was one that reads.
    fn waiting(&mut self) -> bool {
        let Some(checks) = &mut self.checks else {
            return false;
        };
        let mut any = false;
        while let Ok(Some(message)) = checks.recv(Duration::ZERO) {
            if let Ok(check) = message.parse::<UpdateCheck>() {
                any = true;
                self.retries.extend(check.retry);
                if check.now == Some(true) {
                    match &mut self.marks {
                        Some(marks) => match marks.vouched(crate::records::unix_ms()) {
                            Ok(_) => self.now_heard = true,
                            Err(why) => self.now_plain.push(why),
                        },
                        None => self
                            .now_plain
                            .push(format!("{} is not on", crate::update_now::SWITCH)),
                    }
                }
            }
        }
        any
    }

    /// The wait between rounds with the first update after setup on
    /// (#6284, crate::first_update): as [`AppCheck::wait`], and `due`
    /// looked at first and then after each look, every [`LOOK_EVERY`] even
    /// without a subscription. A check or a tap to install an agent taken
    /// ends it as [`Woken::Asked`], `due` as [`Woken::Due`].
    pub fn wait_or(
        &mut self,
        ears: &mut dyn Ears,
        every: Duration,
        say: &mut dyn FnMut(&str),
        due: &mut Due<'_>,
    ) -> Woken {
        if due(say) {
            return Woken::Due;
        }
        let until = Instant::now() + every;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Woken::Waited;
            }
            let _ = ears.listen(left.min(self.look));
            let now = Instant::now();
            let installs = self
                .engines
                .as_mut()
                .is_some_and(|engines| engines.take(now, say));
            if self.asked(now) || installs {
                return Woken::Asked;
            }
            if due(say) {
                return Woken::Due;
            }
        }
    }

    /// The wait between rounds: `ears` listen for `every`, as before, and
    /// a check or a tap to install an agent taken ends it early, true.
    /// Without a subscription it is one listen of `every`.
    pub fn wait(
        &mut self,
        ears: &mut dyn Ears,
        every: Duration,
        say: &mut dyn FnMut(&str),
    ) -> bool {
        let engines = self
            .engines
            .as_ref()
            .is_some_and(crate::engines::Asks::listens);
        if self.checks.is_none() && !engines {
            let _ = ears.listen(every);
            return false;
        }
        let until = Instant::now() + every;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let _ = ears.listen(left.min(self.look));
            let now = Instant::now();
            let installs = self
                .engines
                .as_mut()
                .is_some_and(|engines| engines.take(now, say));
            if self.asked(now) || installs {
                return true;
            }
        }
    }
}

/// The owner's retry of refused builds (#6266): each of `sequences` that is
/// refused is dropped from the state, under the records' lock, so the round
/// that follows takes that build again. A sequence that is not refused is
/// ignored, and the round is a plain check. A build that is really unwell is
/// refused again by the round itself, so a retry never loops. Said, one line
/// each.
pub fn drop_refusals(
    records: &crate::records::Records,
    sequences: &[u64],
    say: &mut dyn FnMut(&str),
) {
    if sequences.is_empty() {
        return;
    }
    // Not while another lamp-update holds the records: the retry is then a
    // plain check, and the app asks again (the round is not going to start).
    let Ok(_lock) = records.lock() else {
        say("a retry of a refused build: another lamp-update is at work, so it is a plain check");
        return;
    };
    let Ok(mut state) = records.state(say) else {
        return;
    };
    let mut dropped = false;
    for sequence in sequences {
        if state.forget_refusal(*sequence) {
            say(&format!(
                "the owner asked to retry build {sequence}: its refusal is dropped"
            ));
            dropped = true;
        } else if state.refusal(*sequence).is_some() {
            say(&format!(
                "build {sequence} keeps its startup refusal and attempt limit"
            ));
        } else {
            say(&format!(
                "the owner asked to retry build {sequence}: it is not refused, so a plain check"
            ));
        }
    }
    if dropped && let Err(error) = records.save_state(&state) {
        say(&format!("the refusals could not be saved: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quiet::Heard;
    use pai_bus::Publisher;
    use pai_msgs::Health;

    /// Ears that hear nothing and only take the time, counting the listens.
    #[derive(Default)]
    struct Waits(Vec<Duration>);

    impl Ears for Waits {
        fn listen(&mut self, wait: Duration) -> Vec<Heard> {
            std::thread::sleep(wait);
            self.0.push(wait);
            Vec::new()
        }
        fn health(&mut self) -> Option<Health> {
            None
        }
    }

    fn cloud(bus: &Bus) -> Publisher {
        let publisher = bus
            .publisher_declared(UpdateCheck::TOPIC, &UpdateCheck::declaration(), "cloud")
            .unwrap();
        // A publisher finds a new subscriber within 200 ms.
        std::thread::sleep(Duration::from_millis(250));
        publisher
    }

    /// How often the tests' waits look: short, so a test takes well under
    /// #1806's 3 s, with the same shape as [`LOOK_EVERY`] on a lamp.
    const LOOK: Duration = Duration::from_millis(50);

    #[test]
    fn a_check_between_rounds_starts_the_next_at_once_and_at_most_once_a_minute() {
        let root = tempfile::tempdir().unwrap();
        let mut said = Vec::new();
        let mut check =
            AppCheck::new(root.path(), &mut |line| said.push(line.to_owned())).looking_every(LOOK);
        assert!(said.is_empty(), "{said:?}");
        let mut cloud = cloud(&Bus::new(root.path()).unwrap());
        let mut ears = Waits::default();

        // Nothing asked: the whole wait, in looks of `LOOK`.
        let started = Instant::now();
        assert!(!check.wait(&mut ears, Duration::from_millis(120), &mut |_| {}));
        assert!(started.elapsed() >= Duration::from_millis(120));
        // How many looks depends on the runner's load (one late wake can
        // outlast the whole wait), so only their shape is asked: every look
        // but the last is a whole `LOOK`, none longer.
        let (last, whole) = ears.0.split_last().unwrap();
        assert!(whole.iter().all(|look| *look == LOOK), "{:?}", ears.0);
        assert!(*last <= LOOK, "{:?}", ears.0);

        // A check said during the wait ends it within about a look.
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            cloud.publish_json(0, &UpdateCheck::default()).unwrap();
            cloud
        });
        let started = Instant::now();
        assert!(check.wait(&mut ears, Duration::from_secs(60), &mut |_| {}));
        let took = started.elapsed();
        assert!(took < Duration::from_secs(1), "{took:?}");
        let mut cloud = sender.join().unwrap();

        // Asked again within the minute: dropped, and the wait goes on.
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        assert!(!check.wait(&mut ears, Duration::from_millis(120), &mut |_| {}));
        // A minute after the last that started a round, it may again.
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        assert!(check.asked(Instant::now() + UpdateCheck::AGAIN_AFTER));
    }

    #[test]
    fn the_old_products_update_now_is_heard_with_its_own_mark() {
        use std::os::unix::fs::PermissionsExt;
        // Audit R4: before the migration, the cloud is 21233's. It declares
        // `lamp_msgs/UpdateCheck` and marks the ask at its old path.
        let root = tempfile::tempdir().unwrap();
        let lamp = root.path().join("lamp");
        let mark = lamp.join(crate::update_now::LEGACY_MARK.trim_start_matches('/'));
        let folder = mark.parent().unwrap();
        std::fs::create_dir_all(folder).unwrap();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut check = AppCheck::new(root.path(), &mut |_| {})
            .with_now(crate::update_now::Marks::legacy_under(&lamp));
        let old = pai_bus::Declaration::new("lamp_msgs/UpdateCheck", 1, pai_bus::Kind::Event);
        let mut cloud = Bus::new(root.path())
            .unwrap()
            .publisher_declared(UpdateCheck::TOPIC, &old, "cloud")
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let tap = |cloud: &mut Publisher| {
            let at = crate::records::unix_ms();
            std::fs::write(&mark, format!("{{\"at_unix_ms\":{at}}}")).unwrap();
            std::fs::set_permissions(&mark, std::fs::Permissions::from_mode(0o600)).unwrap();
            let sent = cloud
                .publish_json(0, &serde_json::json!({"now": true}))
                .unwrap();
            assert_eq!(sent.delivered, 1, "the old cloud's ask reaches lamp-update");
        };
        tap(&mut cloud);
        assert!(check.asked(Instant::now()));
        assert!(
            check.take_now(&mut |_| {}),
            "vouched by the old cloud's mark"
        );
        assert!(!check.take_now(&mut |_| {}), "told once");
        // The same mark again is a plain check, never a second Update now.
        cloud
            .publish_json(0, &serde_json::json!({"now": true}))
            .unwrap();
        let mut said = Vec::new();
        assert!(
            !check.asked(Instant::now()),
            "a plain check within the minute"
        );
        assert!(!check.take_now(&mut |line| said.push(line.to_owned())));
        assert!(
            said.iter().any(|line| line.contains("taken already")),
            "{said:?}"
        );
        // A new tap is taken.
        std::thread::sleep(Duration::from_millis(5));
        tap(&mut cloud);
        assert!(check.asked(Instant::now()));
        assert!(check.take_now(&mut |_| {}));
    }

    #[test]
    fn a_check_said_while_a_round_ran_is_dropped_not_kept_for_after_it() {
        let root = tempfile::tempdir().unwrap();
        let mut check = AppCheck::new(root.path(), &mut |_| {});
        let mut cloud = cloud(&Bus::new(root.path()).unwrap());
        // Two taps while the round ran.
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        check.forget(&mut |_| {});
        assert!(!check.asked(Instant::now()));
        // The next is taken.
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        assert!(check.asked(Instant::now()));
    }

    #[test]
    fn a_lamp_update_that_starts_later_reads_no_old_check() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut cloud = bus
            .publisher_declared(UpdateCheck::TOPIC, &UpdateCheck::declaration(), "cloud")
            .unwrap();
        let said = cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        assert_eq!(said.delivered, 0, "nobody reads it yet");
        assert!(bus.latest(UpdateCheck::TOPIC).unwrap().is_none());
        let mut check = AppCheck::new(root.path(), &mut |_| {});
        std::thread::sleep(Duration::from_millis(250));
        assert!(!check.asked(Instant::now()));
    }

    /// #6284: an owed first update ends the wait at the next look, a bus
    /// or not; nothing owed, the whole wait.
    #[test]
    fn the_first_update_owed_ends_the_wait_at_its_next_look() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("not-a-folder");
        std::fs::write(&file, "").unwrap();
        let mut check = AppCheck::new(&file, &mut |_| {}).looking_every(LOOK);
        let mut ears = Waits::default();
        // Owed already: no listen at all.
        assert_eq!(
            check.wait_or(&mut ears, Duration::from_secs(60), &mut |_| {}, &mut |_| {
                true
            }),
            Woken::Due
        );
        assert!(ears.0.is_empty());
        // Owed from the third look on.
        let mut looks = 0;
        let started = Instant::now();
        let woken = check.wait_or(&mut ears, Duration::from_secs(60), &mut |_| {}, &mut |_| {
            looks += 1;
            looks > 3
        });
        assert_eq!(woken, Woken::Due);
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(ears.0.len(), 3);
        // Never owed: the whole wait.
        assert_eq!(
            check.wait_or(
                &mut ears,
                Duration::from_millis(120),
                &mut |_| {},
                &mut |_| false
            ),
            Woken::Waited
        );
    }

    #[test]
    fn without_a_bus_the_wait_is_one_listen_as_before() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("not-a-folder");
        std::fs::write(&file, "").unwrap();
        let mut said = Vec::new();
        let mut check = AppCheck::new(&file, &mut |line| said.push(line.to_owned()));
        assert_eq!(said.len(), 1, "{said:?}");
        let mut ears = Waits::default();
        assert!(!check.wait(&mut ears, Duration::from_millis(30), &mut |_| {}));
        assert_eq!(ears.0, [Duration::from_millis(30)]);
        check.forget(&mut |_| {});
        assert!(!check.asked(Instant::now()));
    }

    /// #6240: a tap to install a missing Hermes ends the wait as a check
    /// does and marks it asked; one said during a round is kept as asked.
    #[test]
    fn a_tap_to_install_an_agent_ends_the_wait_and_is_kept_from_a_round() {
        use crate::engines::{Asks, Engines};
        use pai_msgs::EngineInstallAsk;
        let tap = EngineInstallAsk {
            engine: "hermes".into(),
        };
        let lamp = || {
            let root = tempfile::tempdir().unwrap();
            let records = tempfile::tempdir().unwrap();
            let engines = Engines {
                hermes_on: true,
                ..Engines::default()
            };
            let asks = Asks::new(root.path(), records.path(), engines.clone(), &mut |_| {});
            let check = AppCheck::new(root.path(), &mut |_| {})
                .looking_every(LOOK)
                .with_engines(asks);
            let cloud = Bus::new(root.path())
                .unwrap()
                .publisher_declared(
                    EngineInstallAsk::TOPIC,
                    &EngineInstallAsk::declaration(),
                    "cloud",
                )
                .unwrap();
            std::thread::sleep(Duration::from_millis(250));
            (root, records, engines, check, cloud)
        };
        let mut ears = Waits::default();

        // Said during the wait: ends it within about a look.
        let (_root, _records, engines, mut check, mut cloud) = lamp();
        let said = tap.clone();
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            cloud.publish_json(0, &said).unwrap();
            cloud
        });
        let started = Instant::now();
        assert!(check.wait(&mut ears, Duration::from_secs(60), &mut |_| {}));
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(engines.pending());
        drop(sender.join().unwrap());

        // Said during a round: kept as asked, and no wait ended by it.
        let (_root, _records, engines, mut check, mut cloud) = lamp();
        cloud.publish_json(0, &tap).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        check.forget(&mut |_| {});
        assert!(engines.pending());
        assert!(!check.wait(&mut ears, Duration::from_millis(120), &mut |_| {}));
    }

    /// The owner's retry of a refused build (#6266) comes with the check that
    /// starts the round, once; one dropped with a too-soon check is dropped
    /// with it, and a plain check carries none.
    #[test]
    fn a_retry_in_the_check_is_heard_once_with_the_round_it_starts() {
        let root = tempfile::tempdir().unwrap();
        let mut check = AppCheck::new(root.path(), &mut |_| {}).looking_every(LOOK);
        let mut cloud = cloud(&Bus::new(root.path()).unwrap());
        let mut ears = Waits::default();
        cloud
            .publish_json(
                0,
                &UpdateCheck {
                    retry: Some(7),
                    now: None,
                },
            )
            .unwrap();
        assert!(check.wait(&mut ears, Duration::from_secs(2), &mut |_| {}));
        assert_eq!(check.take_retries(), vec![7]);
        assert!(check.take_retries().is_empty(), "taken once");
        // Within the minute: the check is dropped, and the retry with it.
        cloud
            .publish_json(
                0,
                &UpdateCheck {
                    retry: Some(8),
                    now: None,
                },
            )
            .unwrap();
        assert!(!check.asked(Instant::now()));
        assert!(check.take_retries().is_empty());
        // A plain check carries none.
        let later = Instant::now() + UpdateCheck::AGAIN_AFTER;
        cloud.publish_json(0, &UpdateCheck::default()).unwrap();
        assert!(check.asked(later));
        assert!(check.take_retries().is_empty());
    }

    /// #6800: with the first update after setup on, the owner's retry wakes
    /// the wait and drops the build's refusal before the round, as the plain
    /// wait does. Before, this wait printed the check and kept the refusal.
    #[test]
    fn a_retry_with_the_first_update_on_drops_the_refusal_before_the_round() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let records = crate::records::Records::new(folder.path().to_path_buf());
        let mut state = records.state(&mut |_| {}).unwrap();
        let build = crate::records::Build {
            sequence: 12587,
            commit: "3f603470845c".into(),
        };
        state.refuse(&build, "lamp-setup.service stopped");
        records.save_state(&state).unwrap();
        let mut check = AppCheck::new(root.path(), &mut |_| {}).looking_every(LOOK);
        let mut cloud = cloud(&Bus::new(root.path()).unwrap());
        let mut ears = Waits::default();
        cloud
            .publish_json(
                0,
                &UpdateCheck {
                    retry: Some(12587),
                    now: None,
                },
            )
            .unwrap();
        let mut due = |_: &mut dyn FnMut(&str)| false;
        let woken = check.wait_or(&mut ears, Duration::from_secs(2), &mut |_| {}, &mut due);
        assert!(matches!(woken, Woken::Asked));
        let mut told = Vec::new();
        check.retry_asked(&records, &mut |line| told.push(line.to_owned()));
        let state = records.state(&mut |_| {}).unwrap();
        assert!(state.refusal(12587).is_none(), "{told:?}");
        assert!(
            told.iter()
                .any(|line| line == "the owner asked to retry build 12587: its refusal is dropped"),
            "{told:?}"
        );
    }
}
