//! Whether visits are counted (#1670, docs/eyes.md, "How familiar a
//! remembered person is"): the owner's opt-in to seen activity as
//! `pai-seen` holds it, on `seen/opt_in` (`pai_msgs::SeenOptIn`, #6543),
//! followed while the eyes run.
//!
//! - **Off until a yes is heard**, and a no turns it off at once. A yes
//!   lasts [`SeenOptIn::LASTS`] from when `pai-seen` said it, by its stamp
//!   ([`crate::permit::given_at`], as the camera's grant): one that waited in
//!   a queue has aged all that while, and a `pai-seen` that stopped or
//!   failed lets visits go within 3 s. A yes queued behind a newer no never
//!   undoes it.
//! - **Only `pai-seen.service` as `pai` says it** ([`SeenOptIn::WRITERS`],
//!   `pai_bus::Bus::subscribe_from`): each datagram's sender is named by the
//!   kernel, and one from anyone else is passed over before it is parsed,
//!   counted ([`Visits::refused`]) and said once by unit and uid. The
//!   topic's kept file is never read, so after the eyes start visits come on
//!   with `pai-seen`'s next yes, within a second.
//! - **The look loop never waits on the bus**: a thread of its own waits on
//!   the topic, and the loop reads [`Visits::on`], one lock no one holds for
//!   longer than a comparison.
//!
//! Until #10152's topic rule moved it here, the eyes took it as
//! `--visits on` from a file `pai-seen` kept for their unit as it started
//! (`eyes-visits.env`), read once: a no waited for the eyes' next start.
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pai_bus::{Bus, Header, Now, StampClock, Subscriber};
use pai_msgs::SeenOptIn;

/// The eyes' subscriber's name on `seen/opt_in`.
pub const SUBSCRIBER: &str = "eyes_visits";

/// How long the thread waits on the topic at a time: only how often it
/// brings [`Visits::refused`] up to date while nothing comes.
const WAIT: Duration = Duration::from_millis(500);

/// The eyes' subscription to the opt-in, from `pai-seen`'s service alone
/// ([`SeenOptIn::WRITERS`]), made as the eyes start so that its publisher
/// finds it at once: [`Visits::hear`] reads it.
pub fn subscribe(bus: &Bus) -> io::Result<Subscriber> {
    bus.subscribe_from(
        SeenOptIn::TOPIC,
        SUBSCRIBER,
        SeenOptIn::TYPE,
        SeenOptIn::WRITERS,
    )
}

#[derive(Debug, Default)]
struct Heard {
    /// The newest stamp taken, so an older yes can't undo a newer no.
    last_us: Option<u64>,
    /// When the yes that stands was said; none after a no.
    yes_at: Option<Instant>,
}

/// Whether visits are counted now: the newest opt-in heard, if it is a yes
/// that has not run out. [`Visits::default`] hears nothing and is never on.
#[derive(Debug, Default, Clone)]
pub struct Visits {
    heard: Arc<Mutex<Heard>>,
    /// Datagrams refused for their sender, as the subscriber counted them.
    refused: Arc<AtomicU64>,
}

impl Visits {
    /// Hears the opt-in on `subscriber` from now on, on a thread of its own,
    /// from whoever it takes it from: [`subscribe`]'s, `pai-seen`'s service
    /// alone, on a lamp; a test's own. If the topic fails, nothing renews a
    /// yes and visits stop once it runs out.
    pub fn hear(mut subscriber: Subscriber) -> io::Result<Self> {
        let visits = Visits::default();
        let reader = visits.clone();
        std::thread::Builder::new()
            .name("visits".into())
            .spawn(move || {
                loop {
                    let message = match subscriber.recv(WAIT) {
                        Ok(message) => message,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => {
                            eprintln!(
                                "pai-eyes: {} can't be read any more ({error}): visits stop once its last yes runs out",
                                SeenOptIn::TOPIC
                            );
                            break;
                        }
                    };
                    let arrived = Instant::now();
                    reader.refused.store(subscriber.refused(), Ordering::Relaxed);
                    // Anything but an opt-in (an expired one, another type,
                    // a payload that does not read as one) says nothing.
                    let Some(message) = message else {
                        continue;
                    };
                    let Ok(said) = message.parse::<SeenOptIn>() else {
                        continue;
                    };
                    reader.apply(said, &message.header, &subscriber.now(), arrived);
                }
            })?;
        Ok(visits)
    }

    /// One order for every message: a no is always taken; a yes only when
    /// it is newer than anything taken and has not run out. Whether it was
    /// taken.
    pub(crate) fn apply(
        &self,
        said: SeenOptIn,
        header: &Header,
        now: &Now<'_>,
        arrived: Instant,
    ) -> bool {
        let stamp = if header.stamp_clock(now) == StampClock::Monotonic {
            header.at_us
        } else {
            now.monotonic_us
        };
        let given = crate::permit::given_at(header, now, arrived);
        let mut heard = self.heard.lock().unwrap_or_else(|p| p.into_inner());
        if said.on
            && (heard.last_us.is_some_and(|last| stamp <= last)
                || given.is_none_or(|at| at.elapsed() >= SeenOptIn::LASTS))
        {
            return false;
        }
        heard.last_us = Some(heard.last_us.map_or(stamp, |last| last.max(stamp)));
        heard.yes_at = if said.on { given } else { None };
        true
    }

    /// Whether visits are counted now.
    pub fn on(&self) -> bool {
        self.heard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .yes_at
            .is_some_and(|at| at.elapsed() < SeenOptIn::LASTS)
    }

    /// Datagrams refused so far for their sender (not `pai-seen`'s service).
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }
}

/// A change the look loop acts on: visits counted from this turn, or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Counted from this turn: the journal says so.
    Counted,
    /// Not counted from this turn: nothing is counted, written or said, and
    /// `humans/familiar` says nobody once, at once.
    Stopped,
}

/// Whether the look loop counts visits, as it last read [`Visits::on`]:
/// off as the eyes start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counting {
    counted: bool,
}

impl Counting {
    /// At the top of each turn of the look loop, with [`Visits::on`] now:
    /// the change, if it is one.
    pub fn turn(&mut self, on: bool) -> Option<Turn> {
        if on == self.counted {
            return None;
        }
        self.counted = on;
        Some(if on { Turn::Counted } else { Turn::Stopped })
    }

    /// Whether visits are counted in this turn.
    pub fn counted(&self) -> bool {
        self.counted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::caller::Caller;
    use pai_bus::{Namer, Publisher, Writer};
    use pai_msgs::{FamiliarLevel, HumanFamiliar};

    /// A bus of the test's own, removed after.
    struct Root(std::path::PathBuf);

    impl Root {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "lev{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            Self(root)
        }

        fn bus(&self) -> Bus {
            Bus::new(&self.0).unwrap().rescan_every(Duration::ZERO)
        }

        /// A publisher of the opt-in, as `pai-seen`'s (`OptInOut`).
        fn seen(&self) -> Publisher {
            let mut seen = self
                .bus()
                .publisher_declared(SeenOptIn::TOPIC, &SeenOptIn::declaration(), "seen")
                .unwrap();
            seen.expires_after(Some(SeenOptIn::LASTS));
            seen.stamp_monotonic_clock();
            seen
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn say(seen: &mut Publisher, on: bool) {
        say_at(seen, on, pai_bus::monotonic_us());
    }

    fn say_at(seen: &mut Publisher, on: bool, at_us: u64) {
        seen.publish_json(at_us, &SeenOptIn { on }).unwrap();
    }

    /// The writers as the eyes take them, with root for `pai`: the host
    /// need not have a `pai` account (as body's targets test it), so the
    /// unit is what tells `pai-seen` from anyone else here.
    const TEST_WRITERS: &[Writer] = &[Writer::new("pai-seen.service", "root")];

    /// This process named as `unit` run as root, as the kernel names
    /// `pai-seen`'s process on a lamp: on Linux only a sender the kernel
    /// named as this very process; off Linux, where the kernel names nobody,
    /// the test stands in for it.
    fn named_as(unit: &'static str) -> Namer {
        Box::new(move |kernel: Option<&Caller>| {
            let this = if cfg!(target_os = "linux") {
                kernel.is_some_and(|kernel| kernel.pid == std::process::id())
            } else {
                kernel.is_none()
            };
            this.then(|| Caller {
                pid: std::process::id(),
                uid: 0,
                unit: Some(unit.to_owned()),
            })
        })
    }

    /// The eyes hearing the topic, this test's process named as `unit`.
    fn eyes_hearing(root: &Root, unit: &'static str) -> Visits {
        let subscriber = root
            .bus()
            .subscribe_from_naming(
                SeenOptIn::TOPIC,
                SUBSCRIBER,
                SeenOptIn::TYPE,
                TEST_WRITERS,
                named_as(unit),
            )
            .unwrap();
        Visits::hear(subscriber).unwrap()
    }

    /// Whether `done` comes true within `within`, and how long it took.
    fn until(within: Duration, done: impl Fn() -> bool) -> Option<Duration> {
        let waited = Instant::now();
        while !done() {
            if waited.elapsed() >= within {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Some(waited.elapsed())
    }

    /// The product's subscription is to `pai-seen.service` as `pai`
    /// alone, by its name on the topic.
    #[test]
    fn the_eyes_take_the_opt_in_from_lamp_seen_alone() {
        let root = Root::new();
        let subscriber = subscribe(&root.bus()).unwrap();
        assert_eq!(subscriber.topic(), SeenOptIn::TOPIC);
        assert_eq!(subscriber.expects(), Some(SeenOptIn::TYPE));
        assert_eq!(subscriber.writers(), Some(SeenOptIn::WRITERS));
    }

    /// Opting in and out while the eyes run: off before any yes; on within
    /// a moment of a yes; off at once on a no, though yeses were said every
    /// second before it; on again with the next yes; and off once the last
    /// yes runs out with nothing after it (`pai-seen` stopped).
    #[test]
    fn opting_in_and_out_while_running_turns_visits_on_and_off_at_once() {
        let root = Root::new();
        let visits = eyes_hearing(&root, "pai-seen.service");
        let mut seen = root.seen();
        assert!(!visits.on(), "off before any yes");
        std::thread::sleep(Duration::from_millis(50));
        assert!(!visits.on(), "still off with nothing said");
        for round in 0..3 {
            say(&mut seen, true);
            let on = until(Duration::from_secs(2), || visits.on());
            assert!(
                on.is_some_and(|took| took < Duration::from_millis(500)),
                "{round}: on {on:?}"
            );
            say(&mut seen, true);
            std::thread::sleep(Duration::from_millis(20));
            assert!(visits.on(), "{round}: a yes again keeps it");
            say(&mut seen, false);
            let off = until(Duration::from_secs(2), || !visits.on());
            assert!(
                off.is_some_and(|took| took < Duration::from_millis(500)),
                "{round}: off {off:?}"
            );
        }
        say(&mut seen, true);
        assert!(until(Duration::from_secs(2), || visits.on()).is_some());
        // Nothing more is said: the yes runs out 3 s after it was said.
        let off = until(SeenOptIn::LASTS + Duration::from_secs(1), || !visits.on());
        assert!(
            off.is_some_and(|took| took >= SeenOptIn::LASTS / 2),
            "{off:?}"
        );
        assert_eq!(visits.refused(), 0);
    }

    /// Anyone but `pai-seen`'s service is refused: its yes never turns
    /// visits on, and is counted.
    #[test]
    fn a_yes_from_anyone_else_is_refused() {
        let root = Root::new();
        let visits = eyes_hearing(&root, "pai-skills.service");
        let mut other = root.seen();
        say(&mut other, true);
        assert!(until(Duration::from_secs(2), || visits.refused() == 1).is_some());
        assert!(!visits.on());
    }

    /// A yes as old as its stamp: one said 2.9 s ago is taken and runs out
    /// 0.1 s later, never 3 s after it was read; a yes queued behind a newer
    /// no never undoes it; a no older than the yes still takes it back.
    #[test]
    fn a_yes_is_as_old_as_its_stamp_and_never_undoes_a_newer_no() {
        let root = Root::new();
        let visits = eyes_hearing(&root, "pai-seen.service");
        let mut seen = root.seen();
        if root.bus().this_boot().is_none() {
            return; // no boot id here: no stamp on this clock to age by.
        }
        let now = pai_bus::monotonic_us();
        say_at(&mut seen, true, now.saturating_sub(2_900_000));
        assert!(until(Duration::from_secs(2), || visits.on()).is_some());
        std::thread::sleep(Duration::from_millis(250));
        assert!(!visits.on(), "a yes said 3.15 s ago still counts");
        say(&mut seen, false);
        let no_at = pai_bus::monotonic_us();
        std::thread::sleep(Duration::from_millis(50));
        say_at(&mut seen, true, no_at.saturating_sub(10_000));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!visits.on(), "a yes older than the no undid it");
        say(&mut seen, true);
        assert!(until(Duration::from_secs(2), || visits.on()).is_some());
        say_at(&mut seen, false, no_at);
        assert!(
            until(Duration::from_secs(2), || !visits.on()).is_some(),
            "an older no is still a no"
        );
    }

    /// Never heard: never on.
    #[test]
    fn visits_that_hear_nothing_are_never_on() {
        assert!(!Visits::default().on());
    }

    /// A turn changes only on a change, and starts off.
    #[test]
    fn a_turn_is_a_change_only() {
        let mut counting = Counting::default();
        assert!(!counting.counted());
        assert_eq!(counting.turn(false), None);
        assert_eq!(counting.turn(true), Some(Turn::Counted));
        assert_eq!(counting.turn(true), None);
        assert!(counting.counted());
        assert_eq!(counting.turn(false), Some(Turn::Stopped));
        assert_eq!(counting.turn(false), None);
        assert!(!counting.counted());
    }

    /// Opting in and out while the eyes run, as their look loop does it
    /// (main.rs): a turn every 5 ms reads [`Visits::on`], a recognition every
    /// 50 ms says a level only while counted, and a stop says nobody at
    /// once. Nothing is said before the yes; levels come within 0.5 s of it;
    /// after the no, the first word on `humans/familiar` is nobody, within
    /// 0.5 s, and no level follows it. Twice, so it comes back on and goes
    /// off again in the same run.
    #[test]
    fn opting_in_and_out_while_the_loop_runs_says_levels_only_while_counted() {
        let root = Root::new();
        let visits = eyes_hearing(&root, "pai-seen.service");
        let mut seen = root.seen();
        let bus = root.bus();
        let mut hears = bus
            .subscribe_typed(HumanFamiliar::TOPIC, "test", HumanFamiliar::TYPE)
            .unwrap();
        let mut out = crate::bus_out::BusOut::on(&bus).unwrap();
        out.say_familiar(&bus).unwrap();
        let mut counting = Counting::default();
        let mut turns = Vec::new();
        let mut recognised = 0;
        let started = Instant::now();
        let mut said_yes = Vec::new();
        let mut said_no = Vec::new();
        let mut opted = false;
        for step in 0..400u32 {
            // The owner's opt-in: no for 0.25 s, then yes, no, yes, no, each
            // 0.5 s apart; pai-seen says a yes again every 0.1 s while it
            // stands, as it says it once a second.
            match step {
                50 | 250 => {
                    opted = true;
                    say(&mut seen, true);
                    said_yes.push(started.elapsed());
                }
                150 | 350 => {
                    opted = false;
                    say(&mut seen, false);
                    said_no.push(started.elapsed());
                }
                _ if opted && step % 20 == 0 => say(&mut seen, true),
                _ => {}
            }
            match counting.turn(visits.on()) {
                Some(Turn::Stopped) => {
                    out.familiar(None, pai_bus::monotonic_us());
                    turns.push((Turn::Stopped, started.elapsed()));
                }
                Some(Turn::Counted) => turns.push((Turn::Counted, started.elapsed())),
                None => {}
            }
            if counting.counted() && step % 10 == 0 {
                recognised += 1;
                out.familiar(Some(FamiliarLevel::Regular), pai_bus::monotonic_us());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // Each change once, in order, each within 0.5 s of what pai-seen said.
        let kinds: Vec<Turn> = turns.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(
            kinds,
            [Turn::Counted, Turn::Stopped, Turn::Counted, Turn::Stopped],
            "{turns:?}"
        );
        for (index, (_, at)) in turns.iter().enumerate() {
            let said = if index % 2 == 0 {
                said_yes[index / 2]
            } else {
                said_no[index / 2]
            };
            assert!(
                *at >= said && *at - said < Duration::from_millis(500),
                "{turns:?}"
            );
        }
        assert!(recognised >= 2, "{recognised}");
        // What humans/familiar said, in order: levels, then nobody, twice;
        // never a level after a nobody until the next yes.
        let mut said = Vec::new();
        while let Some(message) = hears.recv(Duration::from_millis(100)).unwrap() {
            said.push(message.parse::<HumanFamiliar>().unwrap().level);
        }
        let mut runs: Vec<(bool, usize)> = Vec::new();
        for level in &said {
            match runs.last_mut() {
                Some((was, count)) if *was == level.is_some() => *count += 1,
                _ => runs.push((level.is_some(), 1)),
            }
        }
        let shape: Vec<bool> = runs.iter().map(|(level, _)| *level).collect();
        assert_eq!(shape, [true, false, true, false], "{said:?}");
        assert!(
            runs.iter().all(|(level, count)| *level || *count == 1),
            "{said:?}"
        );
        assert_eq!(visits.refused(), 0);
    }
}
