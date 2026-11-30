//! Missed repeat rounds, separate from evidence that speech actually played.
//! A bounded journal keeps unavailable intervals and exact mutation intents.
use super::*;
use crate::reminders::availability::Observation;
use lamp_schedule::protocol::Guard;
use serde::{Deserialize, Serialize};

const WINDOWS: usize = 64;
const INTENTS: usize = lamp_schedule::engine::MAX_ITEMS;
const BYTES: usize = 128 * 1024;
const KIND: &str = "lamp_voice_missed_rounds";
// Keep clock qualification local: at most five seconds, allowing 500 us/s
// of slew. These are conservative coverage bounds, not a clock-step detector.
const ANCHOR_GAP_US: u64 = 5_000_000;

/// An RPC brackets one trusted wall sample. Bounds include its millisecond
/// truncation. Compatible anchors qualify only the history between them; they
/// cannot detect a clock step that was reversed entirely between samples.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    clock: String,
    before_us: u64,
    after_us: u64,
    low_us: i64,
    high_us: i64,
}

impl Anchor {
    fn sample(clock: &str, unix_ms: u64, before_us: u64, after_us: u64) -> Option<Self> {
        let wall_us = i128::from(unix_ms) * 1_000;
        (before_us <= after_us).then_some(Self {
            clock: clock.into(),
            before_us,
            after_us,
            low_us: i64::try_from(wall_us - i128::from(after_us)).ok()?,
            high_us: i64::try_from(wall_us + 999 - i128::from(before_us)).ok()?,
        })
    }
    fn check(&self) -> bool {
        !self.clock.is_empty()
            && self.clock.len() <= 80
            && self.before_us <= self.after_us
            && self.low_us <= self.high_us
    }
    fn compatible(&self, later: &Self) -> bool {
        let drift = self.drift(later);
        self.clock == later.clock
            && self.after_us <= later.before_us
            && later.after_us.saturating_sub(self.before_us) <= ANCHOR_GAP_US
            && i128::from(self.low_us.max(later.low_us))
                <= i128::from(self.high_us.min(later.high_us)) + i128::from(drift)
    }
    fn drift(&self, later: &Self) -> u64 {
        later
            .after_us
            .saturating_sub(self.before_us)
            .div_ceil(2_000)
    }
    fn coverage(&self, later: &Self) -> Self {
        let drift = i64::try_from(self.drift(later)).expect("bounded anchor gap");
        Self {
            low_us: self.low_us.max(later.low_us).saturating_sub(drift),
            high_us: self.high_us.min(later.high_us).saturating_add(drift),
            ..self.clone()
        }
    }
    fn wall(&self, from_us: u64, through_us: u64) -> Option<(u64, u64)> {
        let from = (i128::from(from_us) + i128::from(self.high_us) + 999).div_euclid(1_000);
        let through = (i128::from(through_us) + i128::from(self.low_us)).div_euclid(1_000);
        let (from, through) = (u64::try_from(from).ok()?, u64::try_from(through).ok()?);
        (from <= through).then_some((from, through))
    }
    fn retirement(&self, wall_through: u64) -> Option<u64> {
        // The next compatible proof can have a wider upper bound than this
        // one. Retain enough raw history for every allowed right anchor, so
        // rounding that tail inward cannot lose the next wall millisecond.
        let high = i128::from(self.high_us) + i128::from(ANCHOR_GAP_US.div_ceil(2_000));
        u64::try_from((i128::from(wall_through) + 1) * 1_000 - high - 1).ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    Slide,
    Software,
    Away,
    Open,
}
fn reason(observation: &Observation) -> Option<Reason> {
    use crate::reminders::{Availability, Muted};
    match (observation.presence, observation.muted) {
        (_, Some(Muted::Software)) => Some(Reason::Software),
        (Availability::Away, _) => Some(Reason::Away),
        (_, Some(Muted::Slide)) => Some(Reason::Slide),
        (Availability::Available, None) => Some(Reason::Open),
        _ => None,
    }
}
fn explicit(item: &Value) -> bool {
    serde_json::from_value::<lamp_schedule::protocol::ExplicitRequest>(
        item["explicit_request"].clone(),
    )
    .is_ok_and(|origin| origin.valid())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    /// Missing in old journals: never guess that unavailable meant slide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<Reason>,
    id: u64,
    clock: String,
    from_us: u64,
    through_us: u64,
    wall: Option<(u64, u64)>,
    #[serde(default)]
    proven_through_us: Option<u64>,
    // Retirement keeps the RPC/rounding margin as a raw tail. Otherwise a
    // minute boundary just outside one inward proof could disappear forever.
    #[serde(default)]
    retire_through_us: Option<u64>,
    // Retained uncertainty may overlap scanned wall time. This is only a
    // lower exclusion bound, never authority to extend clock coverage.
    #[serde(default)]
    scanned_wall_through: Option<u64>,
    #[serde(default)]
    anchor: Option<Anchor>,
    // A sealed span survives a clock-basis break as history, but cannot be
    // used to plan a new mutation against a later-created reminder series.
    #[serde(default)]
    eligible: bool,
}

impl Window {
    fn unproven(&self) -> bool {
        self.from_us <= self.through_us
            && self
                .proven_through_us
                .is_none_or(|through| through < self.through_us)
    }
    fn prove(&mut self, sample: &Anchor, previous: Option<&Anchor>) -> bool {
        if !self.eligible || !self.unproven() || self.through_us > sample.before_us {
            return false;
        }
        let Some(anchor) = self
            .anchor
            .as_ref()
            .filter(|anchor| anchor.compatible(sample))
        else {
            return false;
        };
        let coverage = anchor.coverage(sample);
        let from_us = self.from_us.max(anchor.after_us);
        let Some((mut from, through)) = coverage.wall(from_us, self.through_us) else {
            return false;
        };
        if let Some(scanned) = self.scanned_wall_through {
            if through <= scanned {
                return false;
            }
            from = from.max(scanned + 1);
        }
        // A fresh basis must overlap the sealed prefix. Never bridge a gap
        // in wall evidence just because availability continued.
        if self
            .wall
            .is_some_and(|(_, end)| from > end.saturating_add(1))
        {
            return false;
        }
        self.wall = Some(match self.wall {
            Some((sealed_from, sealed_through)) => (sealed_from, sealed_through.max(through)),
            None => (from, through),
        });
        self.proven_through_us = Some(self.through_us);
        let wall_through = self.wall.expect("just proven").1;
        // Roll only through an already covered overlap. A long interval is
        // never tied to its first offset, and sealed boundaries never move.
        // The new left anchor must also precede the raw uncertainty margin.
        if let Some(previous) = previous
            && previous.after_us >= anchor.after_us
            && previous.after_us <= self.through_us
            && previous.compatible(sample)
            && previous
                .coverage(sample)
                .wall(previous.after_us.max(self.from_us), self.through_us)
                .is_some_and(|(from, _)| from <= wall_through)
            && previous
                .retirement(wall_through)
                .is_some_and(|through| through >= previous.after_us)
        {
            self.anchor = Some(previous.clone());
        }
        self.retire_through_us = self
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.retirement(wall_through))
            .map(|through| through.min(self.through_us))
            .filter(|through| *through >= self.from_us);
        true
    }
    fn seal(&mut self) -> bool {
        if let Some(through) = self.proven_through_us {
            self.through_us = through;
            self.anchor = None;
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    key: DeliveryKey,
    set_request: String,
    request: Request,
    // Schema 1 did not prove clock provenance. Its exact intents may be read
    // and reconciled after upgrade, but must never acquire send authority.
    #[serde(default)]
    authorized: bool,
    /// This exact fixed boundary was proven from Software/Away, not slide or
    /// reasonless history. Only such an intent may skip an explicit request.
    #[serde(default)]
    requested_safe: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    kind: String,
    schema: u32,
    next: u64,
    windows: Vec<Window>,
    intents: Vec<Intent>,
    #[serde(default)]
    anchor: Option<Anchor>,
    /// Irrecoverable uncertainty is deliberately not an expiring skip grant.
    /// One bounded marker holds repeats without growing on availability cycles.
    #[serde(default)]
    quarantined: bool,
    // One positive proof can release a later exact due occurrence from old
    // uncertainty. It never authorizes a skip or moves an old pending round.
    #[serde(default)]
    available: Option<Window>,
}

struct Scanned {
    id: u64,
    through_us: u64,
    wall_through: u64,
}

pub(super) struct Missed {
    disk: Box<dyn Persistence>,
    state: State,
    clock: String,
    observation: Option<Observation>,
    open: Option<u64>,
    anchor: Option<Anchor>,
    cursor: u64,
    scanning: Vec<Scanned>,
    retry_scan: bool,
    recovery: usize,
    failed: bool,
    #[cfg(test)]
    available_for_test: bool,
}

impl Missed {
    pub(super) fn open(disk: Box<dyn Persistence>, clock: String) -> io::Result<Self> {
        let mut state = match disk.load()? {
            Some(bytes) if bytes.len() <= BYTES => serde_json::from_slice::<State>(&bytes)?,
            Some(_) => return Err(invalid("missed-round journal too large")),
            None => State {
                kind: KIND.into(),
                schema: 3,
                next: 1,
                windows: Vec::new(),
                intents: Vec::new(),
                anchor: None,
                quarantined: false,
                available: None,
            },
        };
        Self::check(&state)?;
        let legacy = state.schema == 1;
        if legacy {
            state.schema = 2;
            state.quarantined |= !state.windows.is_empty() || !state.intents.is_empty();
            state.windows.clear();
            state.anchor = None;
            state.available = None;
            for intent in &mut state.intents {
                intent.authorized = false;
            }
        }
        let mut journal = Self {
            disk,
            anchor: state.anchor.clone().filter(|anchor| anchor.clock == clock),
            state,
            clock,
            observation: None,
            open: None,
            cursor: 0,
            scanning: Vec::new(),
            retry_scan: false,
            recovery: 0,
            failed: false,
            #[cfg(test)]
            available_for_test: false,
        };
        let mut next = journal.state.clone();
        let mut changed = Self::invalidate(&mut next, |window| {
            window.clock != journal.clock || !window.eligible
        });
        // A new boot cannot recover unanchored monotonic history. Keep its
        // sealed prefix, compact the uncertain tail, and persist that decision.
        changed |= Self::quarantine(&mut next, |window| {
            !window.eligible || window.clock != journal.clock || window.anchor.is_none()
        });
        if let Some(window) = &mut next.available
            && window.unproven()
            && (!window.eligible || window.clock != journal.clock || window.anchor.is_none())
        {
            changed = true;
            if !window.seal() {
                next.available = None;
            }
        }
        if legacy || changed {
            journal.save(next)?;
        }
        Ok(journal)
    }
    fn check(state: &State) -> io::Result<()> {
        if state.kind != KIND
            || !matches!(state.schema, 1..=3)
            || state.next == 0
            || state.windows.len() > WINDOWS
            || state.intents.len() > INTENTS
            || state.anchor.as_ref().is_some_and(|anchor| !anchor.check())
        {
            return Err(invalid("unsupported or invalid missed-round journal"));
        }
        let mut ids = BTreeSet::new();
        for (window, available) in state
            .windows
            .iter()
            .map(|window| (window, false))
            .chain(state.available.iter().map(|window| (window, true)))
        {
            if (window.id == 0) != available
                || window.id >= state.next
                || !ids.insert(window.id)
                || window.clock.is_empty()
                || window.clock.len() > 80
                || (window.from_us > window.through_us
                    && window.through_us.checked_add(1) != Some(window.from_us))
                || window.wall.is_some_and(|(from, through)| from > through)
                || window
                    .scanned_wall_through
                    .is_some_and(|scanned| window.wall.is_some_and(|(from, _)| from <= scanned))
                || window
                    .proven_through_us
                    .is_some_and(|through| through < window.from_us || through > window.through_us)
                || (state.schema >= 2
                    && window.wall.is_some() != window.proven_through_us.is_some())
                || window.retire_through_us.is_some_and(|through| {
                    through < window.from_us
                        || window
                            .proven_through_us
                            .is_none_or(|proven| through > proven)
                })
                || window.anchor.as_ref().is_some_and(|anchor| {
                    !anchor.check()
                        || anchor.clock != window.clock
                        || anchor.after_us
                            > window
                                .proven_through_us
                                .map_or(window.from_us, |through| through.max(window.from_us))
                })
            {
                return Err(invalid("invalid unavailable interval"));
            }
        }
        let mut keys = BTreeSet::new();
        for intent in &state.intents {
            intent.key.validate().map_err(invalid)?;
            let Request::SkipRepeat {
                guard,
                id,
                delivery,
                ..
            } = &intent.request
            else {
                return Err(invalid("missed-round intent is not a skip"));
            };
            if !keys.insert(&intent.key)
                || intent.set_request.is_empty()
                || intent.set_request.len() > 64
                || guard.store_id != intent.key.store_id
                || *id != intent.key.id
                || *delivery != intent.key.delivery
                || guard.request_id.is_empty()
                || guard.request_id.len() > 64
            {
                return Err(invalid("misbound missed-round intent"));
            }
        }
        Ok(())
    }
    /// Preserve every sealed span. Only uncertainty becomes the permanent
    /// marker; it is never erased by an empty scan, later clock, or reboot.
    fn quarantine(next: &mut State, affected: impl Fn(&Window) -> bool) -> bool {
        let mut changed = false;
        next.windows.retain_mut(|window| {
            if !window.unproven() || !affected(window) {
                return true;
            }
            next.quarantined = true;
            changed = true;
            window.seal()
        });
        changed
    }
    fn invalidate(next: &mut State, affected: impl Fn(&Window) -> bool) -> bool {
        let mut changed = false;
        for window in &mut next.windows {
            if affected(window) {
                changed |= window.eligible || !next.quarantined;
                window.eligible = false;
                next.quarantined = true;
            }
        }
        if let Some(window) = &mut next.available
            && affected(window)
        {
            changed |= window.eligible;
            window.eligible = false;
        }
        changed
    }
    fn save(&mut self, mut next: State) -> io::Result<()> {
        next.schema = 3;
        if self.failed {
            return Err(invalid("missed-round journal failed"));
        }
        Self::check(&next)?;
        let bytes = serde_json::to_vec(&next)?;
        if bytes.len() > BYTES {
            return Err(invalid("missed-round journal full"));
        }
        if let Err(error) = self.disk.commit(&bytes) {
            // A failed sync can follow a committed write. Never retry older state.
            self.failed = true;
            return Err(error);
        }
        self.state = next;
        Ok(())
    }
    pub(super) fn observe(&mut self, observation: Observation) -> io::Result<()> {
        #[cfg(test)]
        {
            self.available_for_test = false;
        }
        if observation.since_us > observation.at_us || observation.sequence == 0 {
            return Err(invalid("invalid availability interval"));
        }
        if let Some(last) = &self.observation {
            if observation.sequence == last.sequence && observation == *last {
                return Ok(());
            }
            if observation.sequence <= last.sequence || observation.at_us < last.at_us {
                return Err(invalid("missed-round availability regressed"));
            }
        }
        let mut next = self.state.clone();
        let mut open = self.open;
        if self
            .observation
            .as_ref()
            .is_some_and(|last| observation.since_us > last.at_us.saturating_add(LEASE_US))
        {
            // No heartbeat covered this gap. Do not turn a stalled observer
            // into evidence that the person stayed away for the whole gap.
            open = None;
        }
        let changed_reason = self
            .observation
            .as_ref()
            .is_some_and(|last| reason(last) != reason(&observation));
        if let Some(id) = open
            && let Some(window) = next.windows.iter_mut().find(|window| window.id == id)
        {
            // A return is an exclusive end. The last unavailable observation
            // remains covered even when two observations share a clock tick.
            let through = window.through_us.max(
                observation
                    .at_us
                    .saturating_sub(u64::from(!observation.unavailable() || changed_reason)),
            );
            // Renewals prove availability, not wall time. The already proven
            // wall prefix remains frozen until compatible anchors prove a tail.
            window.through_us = through;
        }
        if changed_reason {
            open = None;
        }
        if observation.unavailable() && open.is_none() {
            let anchor = self.anchor.clone().filter(|anchor| {
                anchor.clock == self.clock && anchor.after_us <= observation.at_us
            });
            let from_us = anchor.as_ref().map_or(observation.since_us, |anchor| {
                observation.since_us.max(anchor.after_us)
            });
            if anchor.is_none() || from_us > observation.since_us {
                // No earlier trusted anchor can be invented later. Capacity
                // pressure has the same conservative outcome, never a fatal
                // error that would also stop unrelated one-off delivery.
                next.quarantined = true;
            }
            if next.windows.len() == WINDOWS {
                Self::quarantine(&mut next, |_| true);
            }
            if next.windows.len() == WINDOWS {
                next.quarantined = true;
            } else if anchor.is_some() {
                let id = next.next;
                next.next = id
                    .checked_add(1)
                    .ok_or_else(|| invalid("missed-round ids exhausted"))?;
                next.windows.push(Window {
                    reason: reason(&observation),
                    id,
                    clock: self.clock.clone(),
                    from_us,
                    through_us: observation.at_us,
                    wall: None,
                    proven_through_us: None,
                    retire_through_us: None,
                    scanned_wall_through: None,
                    anchor,
                    eligible: true,
                });
                open = Some(id);
            }
        } else if !observation.unavailable() {
            open = None;
        }
        let mut available_changed = false;
        if observation.available() || observation.closed_available() {
            let continuous = self.observation.as_ref().is_some_and(|last| {
                (last.available() || last.closed_available())
                    && reason(last) == reason(&observation)
                    && observation.since_us <= last.at_us.saturating_add(LEASE_US)
            });
            if continuous
                && let Some(window) = next.available.as_mut().filter(|window| {
                    window.eligible && window.clock == self.clock && window.anchor.is_some()
                })
            {
                window.through_us = observation.at_us;
                available_changed = true;
            } else if let Some(anchor) = self
                .anchor
                .clone()
                .filter(|anchor| anchor.clock == self.clock && anchor.after_us <= observation.at_us)
            {
                next.available = Some(Window {
                    reason: reason(&observation),
                    id: 0,
                    clock: self.clock.clone(),
                    from_us: observation.since_us.max(anchor.after_us),
                    through_us: observation.at_us,
                    wall: None,
                    proven_through_us: None,
                    retire_through_us: None,
                    scanned_wall_through: None,
                    anchor: Some(anchor),
                    eligible: true,
                });
                available_changed = true;
            }
        }
        // Even an opening acknowledges only after its closed interval is kept.
        if self.open.is_some() || observation.unavailable() || available_changed {
            next.anchor = self.anchor.clone();
            self.save(next)?;
        }
        self.open = open;
        self.observation = Some(observation);
        Ok(())
    }
    pub(super) fn available(&self, now: u64) -> bool {
        #[cfg(test)]
        if self.available_for_test {
            return true;
        }
        !self.failed
            && self.observation.as_ref().is_some_and(|seen| {
                seen.available()
                    && now
                        .checked_sub(seen.at_us)
                        .is_some_and(|age| age < DUE_AGE_US)
            })
    }
    pub(super) fn closed_available(&self, now: u64) -> bool {
        !self.failed
            && self.observation.as_ref().is_some_and(|seen| {
                seen.closed_available()
                    && now
                        .checked_sub(seen.at_us)
                        .is_some_and(|age| age < DUE_AGE_US)
            })
    }
    pub(super) fn confirmed_unavailable(&self) -> bool {
        self.observation
            .as_ref()
            .is_some_and(Observation::unavailable)
    }
    pub(super) fn contains(&self, key: &DeliveryKey) -> bool {
        self.state.intents.iter().any(|intent| intent.key == *key)
    }
    fn forget(&mut self, key: &DeliveryKey) -> io::Result<()> {
        if !self.contains(key) {
            return Ok(());
        }
        let mut next = self.state.clone();
        next.intents.retain(|intent| intent.key != *key);
        self.save(next)
    }
    fn calibrate(&mut self, unix_ms: u64, before_us: u64, after_us: u64) -> io::Result<()> {
        let Some(sample) = Anchor::sample(&self.clock, unix_ms, before_us, after_us) else {
            return self.untrusted();
        };
        let mut next = self.state.clone();
        let mut changed = false;
        if let Some(previous) = &self.anchor
            && !previous.compatible(&sample)
        {
            // A wall timestamp can recur after a correction. Preserve sealed
            // data and exact intents, but do not apply it to a new series.
            changed |= Self::invalidate(&mut next, |_| true);
            changed |= Self::quarantine(&mut next, |_| true);
        }
        changed |= Self::quarantine(&mut next, |window| {
            !window.eligible
                || window.clock != self.clock
                || window
                    .anchor
                    .as_ref()
                    .is_none_or(|anchor| !anchor.compatible(&sample))
        });
        for window in &mut next.windows {
            changed |= window.prove(&sample, self.anchor.as_ref());
        }
        if let Some(window) = &mut next.available
            && window.unproven()
        {
            if !window.eligible
                || self
                    .anchor
                    .as_ref()
                    .is_some_and(|previous| !previous.compatible(&sample))
                || window
                    .anchor
                    .as_ref()
                    .is_none_or(|anchor| !anchor.compatible(&sample))
            {
                changed = true;
                if !window.seal() {
                    next.available = None;
                }
            } else {
                changed |= window.prove(&sample, self.anchor.as_ref());
            }
        }
        // A closed interval whose inward bounds cross cannot resolve after
        // its right anchor. Compact it instead of retrying it indefinitely.
        changed |= Self::quarantine(&mut next, |window| {
            self.open != Some(window.id) && window.through_us <= sample.before_us
        });
        if changed {
            next.anchor = Some(sample.clone());
            self.save(next)?;
        }
        // Idle baselines need no disk write. An observation keeps its chosen
        // left anchor durably before acknowledging the availability change.
        self.anchor = Some(sample);
        self.open = self.open.filter(|id| {
            self.state
                .windows
                .iter()
                .any(|window| window.id == *id && window.eligible && window.anchor.is_some())
        });
        Ok(())
    }
    fn untrusted(&mut self) -> io::Result<()> {
        let mut next = self.state.clone();
        let mut changed = Self::invalidate(&mut next, |_| true);
        changed |= Self::quarantine(&mut next, |_| true);
        if let Some(window) = &mut next.available {
            changed |= window.unproven() || window.anchor.is_some();
            if !window.seal() {
                next.available = None;
            }
        }
        if changed || next.anchor.is_some() {
            next.anchor = None;
            self.save(next)?;
        }
        self.anchor = None;
        // A proven open prefix can no longer be extended on the old basis.
        self.open = None;
        Ok(())
    }
    fn boundary(&self, item: &Value) -> io::Result<Option<u64>> {
        use lamp_schedule::time::{self, ClockSample, Deadline, Repeat};
        if item.get("repeat").is_none_or(Value::is_null) {
            return Ok(None);
        }
        let repeat: Repeat = serde_json::from_value(item["repeat"].clone()).map_err(invalid)?;
        let original = item["original_due_unix_ms"]
            .as_i64()
            .ok_or_else(|| invalid("repeat deadline missing"))?;
        let zone = match &repeat {
            Repeat::Daily { zone, .. }
            | Repeat::Weekly { zone, .. }
            | Repeat::Every { zone, .. } => zone,
        };
        let clock = ClockSample {
            unix_ms: original,
            boot_ms: 0,
            boot_id: self.clock.clone(),
            wall_trusted: true,
        };
        let local = time::set_at(original, &clock, zone).map_err(invalid)?.0;
        let original = Deadline {
            unix_ms: original,
            local,
            elapsed: None,
            repeat: Some(repeat),
        };
        original.check().map_err(invalid)?;
        let mut boundary = None;
        for (from, through) in self
            .state
            .windows
            .iter()
            .filter(|window| window.eligible)
            .filter(|window| {
                !explicit(item) || matches!(window.reason, Some(Reason::Software | Reason::Away))
            })
            .filter_map(|window| window.wall)
        {
            let clock = ClockSample {
                unix_ms: i64::try_from(through).map_err(invalid)?,
                ..clock.clone()
            };
            let newest = if item["snoozed"] == true {
                item["due_unix_ms"]
                    .as_i64()
                    .ok_or_else(|| invalid("snooze deadline missing"))?
            } else {
                let newest = time::newest_due(&original, &clock).map_err(invalid)?;
                if time::advance(&newest)
                    .map_err(invalid)?
                    .is_some_and(|next| next.unix_ms <= clock.unix_ms)
                {
                    return Err(invalid("missed repeat exceeds bounded calendar walk"));
                }
                newest.unix_ms
            };
            if u64::try_from(newest).is_ok_and(|due| due >= from && due <= through) {
                boundary = Some(boundary.map_or(through, |previous: u64| previous.max(through)));
            }
        }
        Ok(boundary)
    }
    pub(super) fn plan(
        &mut self,
        pending: &PendingEvidence,
        item: &Value,
        session: &str,
    ) -> io::Result<bool> {
        if pending.closed_claim().is_some() {
            return Ok(false);
        }
        if let Some(intent) = self
            .state
            .intents
            .iter()
            .find(|intent| intent.key == *pending.key())
        {
            if explicit(item)
                && intent.set_request == pending.request_id()
                && !intent.requested_safe
            {
                return Err(invalid(
                    "requested occurrence has a reason-unknown historical skip intent",
                ));
            }
            return Ok(intent.set_request == pending.request_id());
        }
        let Some(through_unix_ms) = self.boundary(item)? else {
            let due = if item["snoozed"] == true {
                item["due_unix_ms"].as_u64()
            } else {
                item["original_due_unix_ms"].as_u64()
            };
            let proved_available = self
                .state
                .available
                .as_ref()
                .filter(|window| window.eligible)
                .filter(|window| explicit(item) || window.reason != Some(Reason::Slide))
                .and_then(|window| window.wall)
                .is_some_and(|(from, through)| {
                    due.is_some_and(|due| from <= due && due <= through)
                });
            if !item["repeat"].is_null()
                && (self.state.quarantined
                    || self.state.windows.iter().any(|window| {
                        (!explicit(item) || window.reason != Some(Reason::Slide))
                            && (window.unproven() || (explicit(item) && window.reason.is_none()))
                    }))
                && !proved_available
            {
                return Err(invalid("missed repeat waits for a trusted interval clock"));
            }
            return Ok(false);
        };
        // A proven missed boundary resolves this exact occurrence even when
        // older history is quarantined. The marker itself grants no authority.
        if self.state.intents.len() == INTENTS {
            return Err(invalid("missed-round intents full"));
        }
        let mut next = self.state.clone();
        let sequence = next.next;
        next.next = sequence
            .checked_add(1)
            .ok_or_else(|| invalid("missed-round ids exhausted"))?;
        next.intents.push(Intent {
            key: pending.key().clone(),
            set_request: pending.request_id().to_owned(),
            authorized: true,
            requested_safe: explicit(item),
            request: Request::SkipRepeat {
                guard: Guard {
                    store_id: pending.key().store_id.clone(),
                    revision: pending.revision(),
                    request_id: format!("skip-{session}-{sequence}"),
                },
                id: pending.key().id,
                delivery: pending.key().delivery,
                through_unix_ms,
            },
        });
        self.save(next)?;
        Ok(true)
    }
    fn finish_scan(&mut self) -> io::Result<()> {
        if !self.retry_scan {
            let mut next = self.state.clone();
            next.windows.retain_mut(|window| {
                let Some(scanned) = self.scanning.iter().find(|span| span.id == window.id) else {
                    return true;
                };
                if self.open != Some(window.id) && window.through_us <= scanned.through_us {
                    return false;
                }
                if window.from_us <= scanned.through_us {
                    window.from_us = scanned.through_us.saturating_add(1);
                    window.scanned_wall_through = Some(
                        window
                            .scanned_wall_through
                            .map_or(scanned.wall_through, |through| {
                                through.max(scanned.wall_through)
                            }),
                    );
                    window.wall = window.wall.and_then(|(from, through)| {
                        let from = from.max(scanned.wall_through.saturating_add(1));
                        (from <= through).then_some((from, through))
                    });
                    if window.wall.is_none() {
                        window.proven_through_us = None;
                        window.retire_through_us = None;
                    } else {
                        window.retire_through_us = window
                            .retire_through_us
                            .filter(|through| *through >= window.from_us);
                    }
                }
                true
            });
            self.save(next)?;
        }
        self.scanning.clear();
        self.cursor = 0;
        self.retry_scan = false;
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn for_test() -> Self {
        #[derive(Default)]
        struct Memory(Option<Vec<u8>>);
        impl Persistence for Memory {
            fn load(&self) -> io::Result<Option<Vec<u8>>> {
                Ok(self.0.clone())
            }
            fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
                self.0 = Some(bytes.to_vec());
                Ok(())
            }
        }
        let mut journal = Self::open(Box::<Memory>::default(), "test-clock".into()).unwrap();
        journal.available_for_test = true;
        journal
    }
}

impl<P: Persistence> Consumer<P> {
    pub(super) fn missed_tick(
        &mut self,
        socket: &Path,
        now: u64,
        deadline: Instant,
    ) -> io::Result<()> {
        self.recover_skip(socket, deadline)?;
        // Sample even while available, so the next unavailable interval can
        // have a trusted left anchor. Status from an earlier RPC cannot vouch
        // for this page's clock: a correction may occur between the two calls.
        let request = Request::ListSet {
            after_id: self.missed.cursor,
            limit: 8,
            pending_only: true,
            asker: None,
        };
        let before_us = monotonic_us();
        let Ok(page) = exchange(socket, &request, deadline) else {
            return Ok(());
        };
        let after_us = monotonic_us();
        if page["ok"] != true {
            return Ok(());
        }
        if page["wall_trusted"] != true {
            return self.missed.untrusted();
        }
        let Some(unix_ms) = page["now_unix_ms"].as_u64() else {
            return self.missed.untrusted();
        };
        self.missed.calibrate(unix_ms, before_us, after_us)?;
        if self.missed.state.windows.is_empty() && !self.missed.confirmed_unavailable() {
            return Ok(());
        }
        if self.missed.cursor == 0 {
            self.missed.scanning = self
                .missed
                .state
                .windows
                .iter()
                .filter_map(|window| {
                    Some(Scanned {
                        id: window.id,
                        through_us: if self.missed.open == Some(window.id) {
                            window.retire_through_us?
                        } else {
                            window.proven_through_us?
                        },
                        wall_through: window.wall?.1,
                    })
                })
                .collect();
        }
        let Some(items) = page["items"].as_array().filter(|items| items.len() <= 8) else {
            return Ok(());
        };
        for item in items {
            let Some(id) = item["id"].as_u64().filter(|id| *id > self.missed.cursor) else {
                return Ok(());
            };
            // A failed row is retried on the next scan, but cannot starve the rest.
            self.missed.cursor = id;
            let request = Request::Get { id };
            let Ok(value) = exchange(socket, &request, deadline) else {
                self.missed.retry_scan = true;
                continue;
            };
            let Ok(pending) = PendingEvidence::from_get(&request, &value) else {
                self.missed.retry_scan = true;
                continue;
            };
            if value["store_id"] != page["store_id"] {
                self.missed.retry_scan = true;
                continue;
            }
            if self
                .ledger
                .view(pending.key())
                .map_err(invalid)?
                .is_some_and(|view| view.has_completion())
            {
                continue;
            }
            if value["item"]["repeat"].is_null() {
                if !self.missed.available(now) {
                    self.push(FromWorker::Owed {
                        key: pending.key().clone(),
                        observed_at_us: now,
                        expires_at_us: now.saturating_add(LEASE_US),
                    })?;
                }
                continue;
            }
            match self.missed.plan(&pending, &value["item"], &self.session) {
                Ok(true) => {
                    self.retry.remove(pending.key());
                }
                Ok(false) => {}
                Err(error) if !self.missed.failed => {
                    // Durable quarantine already holds this decision across
                    // restart. It must not pin every unrelated scanned span.
                    self.missed.retry_scan |= !self.missed.state.quarantined;
                    self.journal.item(pending.key(), error.to_string());
                }
                Err(error) => return Err(error),
            }
        }
        if page["next_after_id"].is_null() {
            self.missed.finish_scan()?;
        }
        Ok(())
    }

    fn recover_skip(&mut self, socket: &Path, deadline: Instant) -> io::Result<()> {
        let count = self.missed.state.intents.len();
        if count == 0 {
            return Ok(());
        }
        let mut intent = self.missed.state.intents[self.missed.recovery % count].clone();
        self.missed.recovery = self.missed.recovery.wrapping_add(1);
        if self
            .current
            .as_ref()
            .is_some_and(|offer| offer.token.key == intent.key)
        {
            return Ok(());
        }
        if self
            .ledger
            .view(&intent.key)
            .map_err(invalid)?
            .is_some_and(|view| view.has_completion())
        {
            return self.missed.forget(&intent.key);
        }
        // Read before every transmission. A lost reply or overwritten receipt
        // is resolved by advancement, never by rebasing onto the successor.
        let request = Request::Get { id: intent.key.id };
        let Ok(value) = exchange(socket, &request, deadline) else {
            return Ok(());
        };
        if let Ok(item) = ItemEvidence::from_get(&request, &value) {
            if item.key().store_id != intent.key.store_id {
                return Ok(());
            }
            let revision = intent.request.guard().expect("checked skip").revision;
            if item.revision() < revision {
                return Ok(());
            }
            if value["item"]["request_id"].as_str() != Some(intent.set_request.as_str()) {
                return self.missed.forget(&intent.key);
            }
            if item.key().delivery > intent.key.delivery {
                if self.ledger.view(&intent.key).map_err(invalid)?.is_some()
                    && self
                        .ledger
                        .reconcile(&intent.key, &Evidence::Item(item))
                        .is_err()
                {
                    return Ok(());
                }
                return self.missed.forget(&intent.key);
            }
            let Ok(pending) = item.pending() else {
                return Ok(());
            };
            if pending.key() != &intent.key
                || pending.request_id() != intent.set_request
                || value["item"]["repeat"].is_null()
                || !intent.authorized
                || pending.closed_claim().is_some()
                || (pending.explicit() && !intent.requested_safe)
            {
                return Ok(());
            }
            if pending.revision() != revision {
                let Request::SkipRepeat { guard, .. } = &mut intent.request else {
                    unreachable!()
                };
                guard.revision = pending.revision();
                let mut next = self.missed.state.clone();
                *next
                    .intents
                    .iter_mut()
                    .find(|entry| entry.key == intent.key)
                    .expect("intent kept") = intent.clone();
                self.missed.save(next)?;
            }
            if let Ok(reply) = exchange(socket, &intent.request, deadline)
                && reply["ok"] == false
                && reply["error"] == "bad_request"
            {
                self.journal.item(
                    &intent.key,
                    "missed repeat held: Schedule does not support skipping it",
                );
            }
            // Even success is reconciled by the next exact Get. No Ack,
            // played receipt, or changed delivery is manufactured here.
        } else if value["ok"] == false && value["error"] == "not_found" {
            let request = Request::List {
                after_id: intent.key.id - 1,
                limit: 1,
                pending_only: false,
            };
            if let Ok(page) = exchange(socket, &request, deadline)
                && let Ok(absent) = AbsentEvidence::from_list(&intent.key, &request, &page)
                && page["revision"].as_u64().is_some_and(|revision| {
                    revision > intent.request.guard().expect("checked skip").revision
                })
            {
                if self.ledger.view(&intent.key).map_err(invalid)?.is_some()
                    && self
                        .ledger
                        .reconcile(&intent.key, &Evidence::Absent(absent))
                        .is_err()
                {
                    return Ok(());
                }
                self.missed.forget(&intent.key)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod clock_tests;
