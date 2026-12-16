//! A long held trigger kept across a short restart of lamp-skills
//! (`docs/skills.md`, "A hold kept across a restart").
//!
//! A trigger's `for` is counted in memory from when it began to hold
//! (`since_us`, on the host's monotonic clock, which runs on through a
//! restart of the program and begins again only at a reboot). Each update
//! restarts lamp-skills, so without this a 50- or 90-minute sitting began
//! again at every update (a product lamp, build 11756: restarted at 11:03,
//! 11:03 and 11:39, and its water nudge rarely came).
//!
//! The holds are kept on the bus, the kept value of `skills/holds` (#10709;
//! before, a file in the runtime folder): the bus's root is tmpfs, gone at
//! a reboot and kept through a restart of the program. It says the
//! boot, when it was written, and each hold's skill, trigger, a fingerprint
//! of the trigger, when it began and was last seen holding. A hold is taken
//! back at the start only on the same boot, for the same skill and the same
//! trigger, written within that trigger's own `gap` of now; the engine then
//! wants the next message to hold, or drops it ([`crate::Engine`]).
//!
//! Beside them, the nudges' limits a restart would otherwise forget
//! ([`Limits`]): each skill's runs today, its last run, its `[rest]` and its
//! snooze, and each `[budget]` group's runs within the hour and its members
//! waiting for it, and each `apart` group's last line and when the person
//! last talked with the lamp (#9053). Taken back on the same boot only, so a hold kept for a
//! skill they hold back is still held back as long as on a lamp that never
//! restarted. Each time in the file is on the monotonic clock, so it means
//! the same after a restart; `daily.json` keeps only which daily chances
//! were claimed, none of these.
use crate::{Nudge, Trigger};
use lamp_bus::{Bus, Publisher};
use lamp_msgs::SkillHolds;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io};
/// Only a trigger whose `for` is at least this long is kept: a shorter one
/// loses little to a restart of a few seconds.
pub const KEPT_FROM_US: u64 = 60_000_000;
/// While a hold is kept, it is written again at most this often, so the
/// file says it was still held within this long; at once when a hold
/// begins, ends or changes otherwise.
pub const WRITE_EVERY_US: u64 = 30_000_000;
/// Version 2 added [`Limits`]. A version-1 file (holds only, none of a
/// skill its limits held back) is still read: without limits it takes back
/// nothing a limit would have held. A program before version 2 refuses this
/// one, so a hold kept for a held-back skill is never taken back without
/// the limit that holds it.
const VERSION: u32 = 2;
/// The most holds kept, and the largest file read; the most skills and
/// groups whose limits are kept, each.
const MOST_HOLDS: usize = 256;

/// One trigger's hold, as kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub skill: String,
    /// The trigger's place in the skill.
    pub trigger: usize,
    /// [`fingerprint`] of the trigger: an edited one does not inherit.
    pub fingerprint: String,
    pub since_us: u64,
    pub last_held_us: u64,
    /// This hold's chance was had (once a sitting).
    #[serde(default)]
    pub spent: bool,
    /// The trigger's last run, for its cooldown.
    #[serde(default)]
    pub ran_us: Option<u64>,
    /// Since when this hold's chance has waited for its `[[while]]`.
    #[serde(default)]
    pub waiting_us: Option<u64>,
}

impl Hold {
    /// The same but for when it was last seen holding, which moves at each
    /// message and is written only every [`WRITE_EVERY_US`].
    fn same_but_seen(&self, other: &Self) -> bool {
        Self {
            last_held_us: 0,
            ..self.clone()
        } == Self {
            last_held_us: 0,
            ..other.clone()
        }
    }
}

/// The nudges' limits that live in memory only, kept beside the holds:
/// by skill and by `[budget]` group, each time on the monotonic clock.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Limits {
    #[serde(default)]
    pub(crate) skills: BTreeMap<String, SkillLimits>,
    #[serde(default)]
    pub(crate) groups: BTreeMap<String, GroupLimits>,
    /// When the person last talked with the lamp, while a line still waits
    /// [`crate::AFTER_TALK_US`] after it (#9053).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) talked_us: Option<u64>,
}

impl Limits {
    /// The same limits but for when each waiting member was last held back:
    /// that changes at every message a member waits, and only says the wait
    /// is still live ([`crate::BUDGET_WAIT_LIVE_US`]); who waits, and since
    /// when, decide first come, first served.
    fn same_but_waits_seen(&self, other: &Limits) -> bool {
        self.skills == other.skills
            && self.talked_us == other.talked_us
            && self.groups.len() == other.groups.len()
            && self.groups.iter().zip(&other.groups).all(|(a, b)| {
                a.0 == b.0
                    && a.1.began_us == b.1.began_us
                    && a.1.day == b.1.day
                    && a.1.apart == b.1.apart
                    && a.1.waits.len() == b.1.waits.len()
                    && a.1
                        .waits
                        .iter()
                        .zip(&b.1.waits)
                        .all(|(a, b)| a.0 == b.0 && a.1.0 == b.1.0)
            })
    }

    fn truncate(&mut self) {
        while self.skills.len() > MOST_HOLDS {
            self.skills.pop_last();
        }
        while self.groups.len() > MOST_HOLDS {
            self.groups.pop_last();
        }
    }
}

/// One skill's limits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SkillLimits {
    /// Its runs counted for `most_a_day`: the local day they are of, and
    /// how many. Kept only on that day.
    pub(crate) day: Option<(i64, u32)>,
    /// When it last started as a member of its group: what a stop without
    /// `all` stops.
    pub(crate) ran_us: Option<u64>,
    /// Snoozed until then.
    pub(crate) snoozed_until_us: Option<u64>,
    /// That snooze is a `[stop.done]`'s rest, which keeps a chance that
    /// comes (#7753).
    pub(crate) done_until_us: Option<u64>,
    /// Its `[rest]`: its last nudge, whether that is still being judged,
    /// the runs nobody noticed in a row, and until when it rests.
    pub(crate) rest: Option<Nudge>,
}

/// One `[budget]` group's limits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct GroupLimits {
    /// When its runs within the last hour began, oldest first.
    pub(crate) began_us: Vec<u64>,
    /// Each member waiting for its hour: since when, and when it was last
    /// held back for it.
    pub(crate) waits: BTreeMap<String, (u64, u64)>,
    /// Its runs counted for `[budget] per_day` (#6543): the local day they
    /// are of, and how many. Kept only on that day.
    pub(crate) day: Option<(i64, u32)>,
    /// By an `apart` group (#9053): the member whose line last started, and
    /// when, while it still holds another member back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) apart: Option<(String, u64)>,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    boot: String,
    written_us: u64,
    /// The holds could not be kept (too big for the bus, or not
    /// published): what was kept before is no longer so, and nothing is
    /// taken back ([`SkillHolds`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unknown: bool,
    #[serde(default)]
    holds: Vec<Hold>,
    #[serde(default)]
    limits: Limits,
}

/// The holds read at the start: when the file was written, and what.
#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    pub read_us: u64,
    pub written_us: u64,
    pub holds: Vec<Hold>,
    /// The nudges' limits kept with them.
    pub(crate) limits: Limits,
}

/// A trigger's fingerprint: the SHA-256 of what the program read of it,
/// so any edit to it, or to how it is read, begins its hold again.
pub fn fingerprint(trigger: &Trigger) -> String {
    Sha256::digest(format!("{trigger:?}").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Where the holds are kept, on which boot, and what was last written.
pub struct Keeper {
    bus: Bus,
    out: Publisher,
    boot: String,
    written: Option<(u64, Vec<Hold>, Limits)>,
    faulted: bool,
}

impl Keeper {
    /// Keeping on `bus`'s `skills/holds`, declared now.
    pub fn new(bus: &Bus, boot: String) -> io::Result<Self> {
        Ok(Self {
            out: bus.publisher_declared(SkillHolds::TOPIC, &SkillHolds::declaration(), "skills")?,
            bus: bus.clone(),
            boot,
            written: None,
            faulted: false,
        })
    }

    /// The holds kept on this boot, if the bus keeps any, of this boot, not
    /// said unknown, and not written after `now_us` (a test's skipped clock
    /// is not carried into a new process). Another boot's, or unknown, is
    /// none; a value that can't be read is why.
    pub fn read(&self, now_us: u64) -> io::Result<Option<Restored>> {
        let Some(message) = self.bus.latest(SkillHolds::TOPIC)? else {
            return Ok(None);
        };
        let kept: Kept = message.parse()?;
        if kept.unknown
            || !(1..=VERSION).contains(&kept.version)
            || kept.boot != self.boot
            || kept.written_us > now_us
            || kept.holds.len() > MOST_HOLDS
            || kept.limits.skills.len() > MOST_HOLDS
            || kept.limits.groups.len() > MOST_HOLDS
        {
            return Ok(None);
        }
        Ok(Some(Restored {
            read_us: now_us,
            written_us: kept.written_us,
            holds: kept.holds,
            limits: kept.limits,
        }))
    }

    /// `holds` and `limits` written at `now_us` when they differ from the
    /// last written but for when each hold was last seen holding and each
    /// waiting member last held back, or, while any hold is kept,
    /// [`WRITE_EVERY_US`] after the last write. A value too big for the bus,
    /// or one not published, is said unknown in its place, so a hold dropped
    /// since, or a limit older than now, is never taken back; the first
    /// failure is said.
    pub(crate) fn keep(&mut self, mut holds: Vec<Hold>, mut limits: Limits, now_us: u64) {
        holds.truncate(MOST_HOLDS);
        limits.truncate();
        let due = match &self.written {
            None => true,
            Some((at, before, kept_limits)) => {
                !kept_limits.same_but_waits_seen(&limits)
                    || before.len() != holds.len()
                    || before
                        .iter()
                        .zip(&holds)
                        .any(|(before, now)| !before.same_but_seen(now))
                    || (!holds.is_empty() && now_us.saturating_sub(*at) >= WRITE_EVERY_US)
            }
        };
        if !due {
            return;
        }
        let kept = Kept {
            version: VERSION,
            boot: self.boot.clone(),
            written_us: now_us,
            unknown: false,
            holds,
            limits,
        };
        match self.publish(&kept) {
            Ok(()) => self.faulted = false,
            Err(error) => {
                // What was kept is older than what holds now (a hold
                // dropped since, or its chance had): said unknown, best
                // effort, so a restart takes back nothing rather than that.
                let unknown = Kept {
                    version: VERSION,
                    boot: self.boot.clone(),
                    written_us: now_us,
                    unknown: true,
                    holds: Vec::new(),
                    limits: Limits::default(),
                };
                let said = match self.publish(&unknown) {
                    Ok(()) => "said unknown".to_owned(),
                    Err(why) => format!("not said unknown: {why}"),
                };
                if !self.faulted {
                    self.faulted = true;
                    eprintln!(
                        "lamp-skills: the holds not kept on {}: {error}; {said}",
                        SkillHolds::TOPIC
                    );
                }
            }
        }
        // Tried again at the next change or the next cadence, not at once.
        self.written = Some((now_us, kept.holds, kept.limits));
    }

    /// `kept` published whole, or refused when over [`SkillHolds::PAYLOAD_MOST`].
    fn publish(&mut self, kept: &Kept) -> io::Result<()> {
        let bytes = serde_json::to_vec(kept).map_err(io::Error::other)?;
        if bytes.len() > SkillHolds::PAYLOAD_MOST {
            return Err(io::Error::other(format!(
                "{} bytes, over the bus's {}",
                bytes.len(),
                SkillHolds::PAYLOAD_MOST
            )));
        }
        self.out
            .publish_json(lamp_ipc::monotonic_us(), kept)
            .map(drop)
    }
}

/// The kept value of `skills/holds` on `bus`, as JSON, for a test or a
/// tool; none when nothing is kept.
pub fn kept_on(bus: &Bus) -> Option<serde_json::Value> {
    bus.latest(SkillHolds::TOPIC).ok()??.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold(since_us: u64, last_held_us: u64) -> Hold {
        Hold {
            skill: "sip".into(),
            trigger: 0,
            fingerprint: "f".into(),
            since_us,
            last_held_us,
            spent: false,
            ran_us: None,
            waiting_us: None,
        }
    }

    /// A bus of the test's own, and a value put on it as kept.
    fn bus() -> (tempfile::TempDir, Bus) {
        let dir = tempfile::tempdir().unwrap();
        let bus = Bus::new(dir.path().join("bus")).unwrap();
        (dir, bus)
    }

    fn put(bus: &Bus, text: &str) {
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        bus.publisher_declared(SkillHolds::TOPIC, &SkillHolds::declaration(), "test")
            .unwrap()
            .publish_json(1, &value)
            .unwrap();
    }

    /// Written at a change at once, and only every 30 s while it only goes
    /// on holding; read back on its boot only, never one written later.
    #[test]
    fn written_at_a_change_and_on_a_cadence_and_read_on_its_boot() {
        let (_dir, bus) = bus();
        let mut keeper = Keeper::new(&bus, "boot-a".into()).unwrap();
        keeper.keep(vec![hold(10, 10)], Limits::default(), 10);
        let first = kept_on(&bus).unwrap();
        keeper.keep(vec![hold(10, 20_000_000)], Limits::default(), 20_000_000);
        assert_eq!(kept_on(&bus).unwrap(), first, "only seen again: not due");
        keeper.keep(vec![hold(10, 31_000_000)], Limits::default(), 31_000_000);
        let read = keeper.read(32_000_000).unwrap().unwrap();
        assert_eq!(read.written_us, 31_000_000);
        assert_eq!(read.holds, vec![hold(10, 31_000_000)]);
        keeper.keep(
            vec![hold(40_000_000, 40_000_000)],
            Limits::default(),
            40_000_000,
        );
        assert_eq!(
            keeper.read(41_000_000).unwrap().unwrap().written_us,
            40_000_000
        );
        assert!(keeper.read(39_000_000).unwrap().is_none(), "written later");
        let other = Keeper::new(&bus, "boot-b".into()).unwrap();
        assert!(other.read(50_000_000).unwrap().is_none(), "another boot");
        keeper.keep(Vec::new(), Limits::default(), 41_000_000);
        assert!(keeper.read(42_000_000).unwrap().unwrap().holds.is_empty());
        put(&bus, "\"not holds\"");
        assert!(keeper.read(42_000_000).is_err());
    }

    /// #10709: holds too big for the bus are said unknown in their place,
    /// so nothing kept before is taken back; the next that fits is kept.
    #[test]
    fn holds_too_big_for_the_bus_are_said_unknown_and_none_taken_back() {
        let (_dir, bus) = bus();
        let mut keeper = Keeper::new(&bus, "boot-a".into()).unwrap();
        keeper.keep(vec![hold(10, 10)], Limits::default(), 10);
        assert_eq!(keeper.read(11).unwrap().unwrap().holds.len(), 1);
        let mut big = hold(10, 10);
        big.fingerprint = "f".repeat(300);
        keeper.keep(vec![big; MOST_HOLDS], Limits::default(), 20);
        let said = kept_on(&bus).unwrap();
        assert_eq!(said["unknown"], true, "{said}");
        assert_eq!(said["holds"], serde_json::json!([]));
        assert!(keeper.read(21).unwrap().is_none());
        keeper.keep(Vec::new(), Limits::default(), 30);
        assert!(keeper.read(31).unwrap().unwrap().holds.is_empty());
    }

    /// The limits are written at once when they change, with no hold kept,
    /// and read back; a version-1 value (holds only) is read with none, and
    /// a later version is refused.
    #[test]
    fn limits_written_at_a_change_and_an_older_file_read_without_them() {
        let (_dir, bus) = bus();
        let mut keeper = Keeper::new(&bus, "boot-a".into()).unwrap();
        keeper.keep(Vec::new(), Limits::default(), 10);
        let mut limits = Limits::default();
        limits
            .skills
            .entry("sip".into())
            .or_default()
            .snoozed_until_us = Some(99);
        limits
            .groups
            .entry("wellbeing".into())
            .or_default()
            .began_us = vec![5];
        keeper.keep(Vec::new(), limits.clone(), 11);
        let read = keeper.read(12).unwrap().unwrap();
        assert_eq!((read.written_us, read.limits), (11, limits));
        put(
            &bus,
            r#"{"version":1,"boot":"boot-a","written_us":3,"holds":[]}"#,
        );
        assert_eq!(keeper.read(4).unwrap().unwrap().limits, Limits::default());
        put(
            &bus,
            r#"{"version":3,"boot":"boot-a","written_us":3,"holds":[]}"#,
        );
        assert!(keeper.read(4).unwrap().is_none());
    }
}
