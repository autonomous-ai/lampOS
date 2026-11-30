//! One camera explanation per device lifetime (#9114). A reservation consumes
//! the attempt BEFORE dispatch. Playback is separate evidence, never a retry
//! condition. This sibling is deliberately outside redoable `Progress` so an
//! older Voice rewriting progress cannot erase it on rollback.
use super::storage::{self, Submit, Tag};
use lamp_turn_owner::{BootId, MonoTime, Snapshot, TurnOwner};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Proposed canonical wording. Owner approval is required before merge.
pub(crate) const WORDS: &str = "I use my camera and send pictures to the cloud to notice when you have been sitting a while. Say stop looking any time.";
pub(crate) const FILE: &str = "camera-disclosure.json";
const MAX_BYTES: u64 = 2048;
const PROBE_EVERY_US: u64 = 250_000;
const EVIDENCE_US: u64 = 500_000;
const ATTEMPT_US: u64 = 60_000_000;
pub(crate) const SETUP_QUIET_US: u64 = 3_000_000;
pub(crate) const UPGRADE_QUIET_US: u64 = 15_000_000;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    Setup,
    Upgrade,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Reserved,
    Bound,
    Whole,
    Gapped,
    Cut,
    Unsaid,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub boot: BootId,
    pub turn: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    version: u8,
    line: u8,
    source: Source,
    boot: BootId,
    reserved_at_us: u64,
    binding: Option<Binding>,
    outcome: Outcome,
}

impl Record {
    fn reserved(source: Source, boot: BootId, at_us: u64) -> Self {
        Self {
            version: 1,
            line: 1,
            source,
            boot,
            reserved_at_us: at_us,
            binding: None,
            outcome: Outcome::Reserved,
        }
    }

    fn check(&self) -> io::Result<()> {
        let bound = self
            .binding
            .is_some_and(|b| b.boot == self.boot && b.turn != 0);
        if self.version != 1
            || self.line != 1
            || self.reserved_at_us == 0
            || self.binding.is_some() != bound
            || (self.outcome == Outcome::Reserved && bound)
            || (matches!(
                self.outcome,
                Outcome::Bound | Outcome::Whole | Outcome::Gapped | Outcome::Cut
            ) && !bound)
        {
            return Err(io::Error::other("unknown camera disclosure record"));
        }
        Ok(())
    }

    fn same_attempt(&self, other: &Self) -> bool {
        self.boot == other.boot
            && self.reserved_at_us == other.reserved_at_us
            && self.source == other.source
    }

    fn terminal(&self) -> bool {
        !matches!(self.outcome, Outcome::Reserved | Outcome::Bound)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Stored {
    #[default]
    Pending,
    Available,
    Taken(Record),
    Blocked,
}

pub(crate) fn path(progress: &Path) -> PathBuf {
    progress.with_file_name(FILE)
}

fn read_record(path: &Path) -> io::Result<Option<Record>> {
    // No symlink, FIFO, directory, oversized or future-schema record can be
    // mistaken for absence. A partial create is intentionally never removed.
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::File::open(path.parent().ok_or_else(|| io::Error::other("no parent"))?)?;
            match fs::symlink_metadata(path.with_extension("next")) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                _ => return Err(io::Error::other("unresolved camera disclosure write")),
            }
        }
        Err(error) => return Err(error),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("camera disclosure is not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("camera disclosure exceeds bound"));
    }
    let record: Record = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    record.check()?;
    Ok(Some(record))
}

pub(crate) fn load(progress: &Path) -> Stored {
    match read_record(&path(progress)) {
        Ok(None) => Stored::Available,
        Ok(Some(record)) => Stored::Taken(record),
        Err(_) => Stored::Blocked,
    }
}

/// Runs on the existing storage worker only. A failed fsync never grants
/// dispatch; an existing file never grants a second reservation, even when
/// its bytes happen to describe this same attempt.
pub(crate) fn write(progress: &Path, record: &Record, reserve: bool) -> io::Result<bool> {
    write_with(progress, record, reserve, |_| Ok(()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WritePoint {
    BeforeCreate,
    Created,
    Written,
    FileSynced,
    Renamed,
    DirectorySynced,
}

fn write_with(
    progress: &Path,
    record: &Record,
    reserve: bool,
    mut reached: impl FnMut(WritePoint) -> io::Result<()>,
) -> io::Result<bool> {
    record.check()?;
    let path = path(progress);
    let before = read_record(&path)?;
    if reserve {
        if before.is_some() || record.outcome != Outcome::Reserved {
            return Ok(false);
        }
    } else {
        let Some(before) = before else {
            return Ok(false);
        };
        if !before.same_attempt(record)
            || before.terminal()
            || before.binding.is_some_and(|b| Some(b) != record.binding)
            || record.outcome == Outcome::Reserved
        {
            return Ok(false);
        }
    }
    let bytes = serde_json::to_vec(record).map_err(io::Error::other)?;
    let destination = if reserve {
        path.clone()
    } else {
        path.with_extension("next")
    };
    reached(WritePoint::BeforeCreate)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&destination)?;
    reached(WritePoint::Created)?;
    file.write_all(&bytes)?;
    reached(WritePoint::Written)?;
    file.sync_all()?;
    reached(WritePoint::FileSynced)?;
    if !reserve {
        fs::rename(&destination, &path)?;
        reached(WritePoint::Renamed)?;
    }
    fs::File::open(path.parent().unwrap())?.sync_all()?;
    reached(WritePoint::DirectorySynced)?;
    Ok(true)
}

/// Slow filesystem/bus/time preparation belongs to the same bounded worker.
/// No permission is changed here. Missing or unreadable evidence stays false.
pub(crate) struct Probe {
    enabled: bool,
    by_default: bool,
    consent: PathBuf,
    setup_done: PathBuf,
    new_setup: bool,
    presence: Option<crate::speak_up::Presence>,
    bus: Option<lamp_bus::Bus>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Observation {
    pub at_us: u64,
    pub enabled: bool,
    pub configured: bool,
    pub new_setup: bool,
    pub noticing: bool,
    pub present: bool,
    pub daytime: bool,
    pub quiet_room: bool,
}

impl Probe {
    pub(crate) fn from_environment(paths: &storage::Paths) -> Self {
        Self {
            enabled: std::env::var(crate::seen_yes::ENVIRONMENT).as_deref() == Ok("on")
                && paths.noticing_by_default,
            by_default: paths.noticing_by_default,
            consent: paths.room_sounds.parent().unwrap_or(Path::new("")).into(),
            setup_done: "/var/lib/lampos-setup/done".into(),
            // Positive fresh-provisioning evidence, retained through the first
            // update. Network recovery never writes this setup-owned marker.
            new_setup: lamp_msgs::FirstUpdate::read(Path::new(lamp_msgs::FIRST_UPDATE_FILE))
                .is_some_and(|first| first.owed(super::unix_ms())),
            presence: crate::speak_up::Presence::from_environment(),
            bus: lamp_bus::Bus::from_environment().ok(),
        }
    }

    pub(crate) fn observe(&mut self) -> Observation {
        // Timestamp BEFORE I/O: slow preparation is already stale when it
        // returns, rather than receiving a fresh lease for old observations.
        let at_us = lamp_ipc::monotonic_us();
        if !self.enabled {
            return Observation {
                at_us,
                ..Observation::default()
            };
        }
        if let Some(presence) = self.presence.as_mut() {
            presence.watch(at_us);
        }
        let yes = |key| {
            lamp_msgs::consent::file_in(&self.consent, key)
                .is_some_and(|path| lamp_msgs::consent::read_or(&path, key, self.by_default).yes)
        };
        let setup = fs::symlink_metadata(&self.setup_done);
        let absent = setup
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            && self
                .setup_done
                .parent()
                .is_some_and(|parent| parent.is_dir());
        Observation {
            at_us,
            enabled: true,
            configured: setup.is_ok_and(|m| m.is_file()),
            new_setup: self.new_setup || absent,
            noticing: yes(lamp_msgs::consent::SEEN_ACTIVITY)
                && yes(lamp_msgs::consent::FACE_EXPRESSIONS),
            present: self.presence.as_ref().is_some_and(|p| p.present(at_us)),
            daytime: !crate::run_write_yes::quiet_hours_now(),
            quiet_room: self
                .bus
                .as_ref()
                .is_some_and(|bus| crate::bus_out::room_now(bus) == crate::room_told::Room::Quiet),
        }
    }
}

impl Observation {
    fn allows(self, source: Source, now_us: u64) -> bool {
        self.enabled
            && self.noticing
            && self.present
            && now_us
                .checked_sub(self.at_us)
                .is_some_and(|age| age < EVIDENCE_US)
            && (source == Source::Setup || (self.configured && self.daytime && self.quiet_room))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Local {
    pub now_us: u64,
    pub allowed: bool,
    pub idle: bool,
    pub quiet_us: u64,
}

impl Local {
    fn begins(self, source: Source) -> bool {
        self.allowed
            && self.idle
            && self.quiet_us
                >= match source {
                    Source::Setup => SETUP_QUIET_US,
                    Source::Upgrade => UPGRADE_QUIET_US,
                }
    }
}

enum Phase {
    Waiting,
    Reserving(Tag, Record),
    Reserved(Record),
    Bound(Record),
    Spent,
}

/// Service lifetime, including mute/reopen cycles. All methods use try-lock /
/// try-send only; no files, time-zone initialization, TTS or waits on this path.
pub(crate) struct Runner {
    storage: storage::Client,
    phase: Phase,
    epoch: Option<u64>,
    fenced: bool,
    observation: Option<Observation>,
    available: bool,
    next_probe_us: u64,
    pending: Option<Record>,
    writing: Option<Tag>,
}

impl Runner {
    pub(crate) fn new(storage: storage::Client) -> Self {
        Self {
            storage,
            phase: Phase::Waiting,
            epoch: None,
            fenced: false,
            observation: None,
            available: false,
            next_probe_us: 0,
            pending: None,
            writing: None,
        }
    }

    pub(crate) fn poll(&mut self, now_us: u64) {
        let snapshot = match self.storage.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
            Err(_) => {
                self.fenced = true;
                return;
            }
        };
        if self.epoch.is_some_and(|epoch| epoch != snapshot.epoch) {
            // Before any reservation a redo can still give the explanation.
            // Once reserved, a fence can only consume the attempt.
            if matches!(self.phase, Phase::Waiting) {
                self.epoch = Some(snapshot.epoch);
            } else {
                self.fenced = true;
            }
        }
        if snapshot.failed.is_some() {
            self.fenced = true;
        }
        self.epoch.get_or_insert(snapshot.epoch);
        self.observation = snapshot.camera_observation;
        self.available = snapshot.ready && snapshot.camera_disclosure == Stored::Available;
        if matches!(self.phase, Phase::Waiting)
            && matches!(snapshot.camera_disclosure, Stored::Taken(_))
        {
            self.phase = Phase::Spent;
        }
        if snapshot.camera_disclosure == Stored::Blocked {
            self.fenced = true;
        }
        if let Phase::Reserving(tag, record) = &self.phase {
            if snapshot.camera_completion == Some((*tag, true))
                && snapshot.camera_disclosure == Stored::Taken(record.clone())
            {
                self.phase = Phase::Reserved(record.clone());
            } else if snapshot.camera_completion == Some((*tag, false)) {
                self.phase = Phase::Spent;
            }
        }
        if self.writing.is_some_and(|tag| {
            snapshot
                .camera_completion
                .is_some_and(|(done, _)| tag == done)
        }) {
            if snapshot.camera_completion.is_some_and(|(_, saved)| !saved) {
                self.fenced = true;
            }
            self.writing = None;
        }
        if self.writing.is_none()
            && let Some(record) = self.pending.as_ref()
        {
            match self.storage.camera_write(record.clone(), false) {
                Ok(Submit::Queued(tag)) => {
                    self.writing = Some(tag);
                    self.pending = None;
                }
                Ok(Submit::Busy) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                _ => {
                    self.fenced = true;
                    self.pending = None;
                }
            }
        }
        if !self.fenced
            && !matches!(self.phase, Phase::Spent)
            && self.observation.is_none_or(|o| o.enabled)
            && now_us >= self.next_probe_us
            && matches!(self.storage.camera_observe(), Ok(Submit::Queued(_)))
        {
            self.next_probe_us = now_us.saturating_add(PROBE_EVERY_US);
        }
    }

    pub(crate) fn wants_setup(&self) -> bool {
        !self.fenced
            // Onboarding can read storage's initial completion immediately
            // after our poll read the preceding snapshot. Until our first
            // observation, hold its first instruction across that ordering.
            && (((self.available || self.observation.is_none())
                && matches!(self.phase, Phase::Waiting))
                || matches!(self.phase, Phase::Reserving(..) | Phase::Reserved(_)))
            && self.observation.is_none_or(|o| o.enabled && o.noticing)
    }

    pub(crate) fn new_setup(&self) -> bool {
        self.observation.is_some_and(|o| o.new_setup)
    }

    pub(crate) fn eligible(&self, source: Source, local: Local) -> bool {
        !self.fenced
            && matches!(self.phase, Phase::Waiting)
            && self.available
            && local.begins(source)
            && self
                .observation
                .is_some_and(|o| o.allows(source, local.now_us))
    }

    pub(crate) fn reserve(&mut self, source: Source, boot: BootId, local: Local) {
        if !self.eligible(source, local) {
            return;
        }
        let record = Record::reserved(source, boot, local.now_us);
        if let Ok(Submit::Queued(tag)) = self.storage.camera_write(record.clone(), true) {
            self.phase = Phase::Reserving(tag, record);
            self.available = false;
        }
    }

    pub(crate) fn ready(
        &mut self,
        local: Local,
        setup_allowed: bool,
        upgrade_allowed: bool,
    ) -> Option<Source> {
        let Phase::Reserved(record) = &self.phase else {
            return None;
        };
        let source = record.source;
        let context = match source {
            Source::Setup => setup_allowed,
            Source::Upgrade => upgrade_allowed,
        };
        if !context || !local.begins(source) || !self.permits(record, local) {
            let mut record = record.clone();
            record.outcome = Outcome::Unsaid;
            self.pending = Some(record);
            self.phase = Phase::Spent;
            return None;
        }
        Some(source)
    }

    fn permits(&self, record: &Record, local: Local) -> bool {
        !self.fenced
            && local.allowed
            && local
                .now_us
                .checked_sub(record.reserved_at_us)
                .is_some_and(|age| age < ATTEMPT_US)
            && self
                .observation
                .is_some_and(|o| o.allows(record.source, local.now_us))
    }

    pub(crate) fn bind(&mut self, binding: Binding) -> bool {
        let Phase::Reserved(record) = &self.phase else {
            return false;
        };
        if binding.boot != record.boot || binding.turn == 0 {
            return false;
        }
        let mut record = record.clone();
        record.binding = Some(binding);
        record.outcome = Outcome::Bound;
        self.pending = Some(record.clone());
        self.phase = Phase::Bound(record);
        true
    }

    pub(crate) fn abandon(&mut self) {
        if let Phase::Reserved(record) = &self.phase {
            let mut record = record.clone();
            record.outcome = Outcome::Unsaid;
            self.pending = Some(record);
            self.phase = Phase::Spent;
        }
    }

    pub(crate) fn write_pending(&self) -> bool {
        self.pending.is_some() || self.writing.is_some()
    }

    #[cfg(test)]
    pub(crate) fn observe_for_test(&mut self, observation: Observation) {
        self.next_probe_us = u64::MAX;
        self.storage.camera_observation_for_test(observation);
        self.poll(observation.at_us);
    }

    pub(crate) fn permit(&self, binding: Binding, local: Local) -> Option<Permit> {
        let Phase::Bound(record) = &self.phase else {
            return None;
        };
        (record.binding == Some(binding) && self.permits(record, local)).then(|| Permit {
            binding,
            until_us: self
                .observation
                .unwrap()
                .at_us
                .saturating_add(EVIDENCE_US)
                .min(record.reserved_at_us.saturating_add(ATTEMPT_US)),
            exact: false,
        })
    }

    pub(crate) fn finish(&mut self, binding: Binding, delivery: super::Delivery) -> bool {
        let Phase::Bound(record) = &self.phase else {
            return false;
        };
        if record.binding != Some(binding) {
            return false;
        }
        let mut record = record.clone();
        record.outcome = match delivery {
            super::Delivery::Whole => Outcome::Whole,
            super::Delivery::Gapped => Outcome::Gapped,
            super::Delivery::Cut => Outcome::Cut,
            super::Delivery::Unsaid => Outcome::Unsaid,
        };
        self.pending = Some(record);
        self.phase = Phase::Spent;
        true
    }
}

/// Renewed from fresh worker evidence before each speaker handoff. A lease
/// checked here is never a camera/microphone permission: current controller
/// authority is checked again too, and an expired permit is never played.
#[derive(Clone, Copy)]
pub(crate) struct Permit {
    pub binding: Binding,
    until_us: u64,
    pub exact: bool,
}

impl Permit {
    pub(crate) fn allows(self, owner: TurnOwner, snapshot: Snapshot, now_us: u64) -> bool {
        self.binding
            == (Binding {
                boot: owner.boot(),
                turn: owner.turn(),
            })
            && now_us < self.until_us
            && self.exact
            && snapshot.owner() == Some(owner)
            && snapshot.camera_allowed(MonoTime::from_micros(now_us))
            && snapshot.listening_ready(MonoTime::from_micros(now_us))
    }
}

#[cfg(test)]
pub(crate) mod tests;
