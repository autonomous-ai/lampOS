//! Draft projection. Reads only kept values on the world side. The turn-side
//! filter takes an in-memory snapshot and a current privacy decision, never I/O.
use crate::{World, read::Clock};
use lamp_bus::{Bus, Kind, Message};
use lamp_msgs::*;
use std::collections::BTreeMap;

/// The executable cannot select Include. Both paths use the same cadence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonalState {
    Omit,
    Include,
}

#[derive(Clone, Copy)]
struct Time {
    at: u64,
    until: u64,
}

impl Time {
    fn fact<T>(self, value: T) -> Option<Fact<T>> {
        (self.at < self.until).then_some(Fact {
            observed_us: self.at,
            valid_until_us: self.until,
            value,
        })
    }

    fn both(self, other: Self) -> Self {
        Self {
            at: self.at.min(other.at),
            until: self.until.min(other.until),
        }
    }
}

// Unstamped headers may count from the publisher's launch. Their bus
// publication time is Unix ms. Use a fixed pair of local clock readings
// so a later read of the same message cannot renew its deadline.
#[derive(Clone, Copy)]
struct Anchor {
    mono: u64,
    wall: u64,
}

impl Anchor {
    fn agrees(self, c: Clock<'_>) -> bool {
        let Some(elapsed) = c.now_us.checked_sub(self.mono) else {
            return false;
        };
        let Some(wall) = c.now_unix_ms.checked_sub(self.wall) else {
            return false;
        };
        elapsed.abs_diff(wall.saturating_mul(1000)) <= 2000
    }

    fn publication(self, unix_ms: u64) -> Option<u64> {
        // The wall stamp is truncated. Use the early edge, refusing
        // anything in or before the anchor's own millisecond.
        let elapsed = unix_ms.checked_sub(self.wall)?.checked_sub(1)?;
        self.mono.checked_add(elapsed.checked_mul(1000)?)
    }
}

// One entry per fixed input topic. A clock change invalidates the
// conversion, but only a new publication may replace that decision.
#[derive(Default)]
struct Legacy {
    needs_baseline: bool,
    publisher: String,
    sequence: u64,
    observed: Option<u64>,
}

impl Legacy {
    // Called before any cadence return. The latest file may have been
    // replaced since our last read. Never parse its payload here.
    fn reset(&mut self, bus: &Bus, topic: &str) {
        self.observed = None;
        self.needs_baseline = true;
        if let Ok(Some(message)) = bus.latest(topic) {
            self.fence(&message);
        }
    }

    fn fence(&mut self, message: &Message) {
        let h = &message.header;
        if h.boot.is_empty() || h.seq == 0 {
            return;
        }
        if self.publisher != h.boot || h.seq > self.sequence {
            self.publisher.clone_from(&h.boot);
            self.sequence = h.seq;
        }
        self.needs_baseline = false;
        self.observed = None;
    }
}

struct Sample<'a> {
    after_reset: bool,
    legacy: &'a mut BTreeMap<&'static str, Legacy>,
    bus: &'a Bus,
    clock: Clock<'a>,
    anchor: Anchor,
}

impl Sample<'_> {
    fn get(
        &mut self,
        topic: &'static str,
        ty: &str,
        source: &str,
        ms: u64,
    ) -> Option<(Time, Message)> {
        // Register even absent inputs. Conditional inputs first encountered
        // after a reset must establish their own baseline before admission.
        let entry = self.legacy.entry(topic).or_insert_with(|| Legacy {
            needs_baseline: self.after_reset,
            ..Legacy::default()
        });
        let m = self.bus.latest(topic).ok()??;
        let h = &m.header;
        let boot = self.clock.boot?;
        // Legacy publishers have no kernel clock stamp. Only admit new
        // samples on this live bus, with both age checks, after startup.
        let lifetime = h.expires_ms.unwrap_or(ms).min(ms);
        if h.kind != Kind::Latest
            || h.enc != lamp_bus::JSON
            || h.topic != topic
            || h.type_name.as_deref() != Some(ty)
            || h.source != source
            || h.seq == 0
            || h.boot.is_empty()
        {
            return None;
        }
        // A retained file can outlive its publisher or belong to the
        // previous process before its replacement sends a first sample.
        if !self
            .bus
            .publishers(topic)
            .ok()?
            .iter()
            .any(|p| p.name == source && p.boot == h.boot)
        {
            return None;
        }
        let at = match h.clock.as_deref() {
            Some(id) if id == boot => h.at_us,
            Some(_) => return None,
            None => {
                if entry.needs_baseline {
                    entry.fence(&m);
                    return None;
                }
                if entry.publisher != h.boot || entry.sequence < h.seq {
                    entry.publisher.clone_from(&h.boot);
                    entry.sequence = h.seq;
                    entry.observed = self.anchor.publication(h.at_unix_ms);
                }
                if entry.sequence != h.seq {
                    return None;
                }
                if m.expired
                    || self
                        .clock
                        .now_unix_ms
                        .checked_sub(h.at_unix_ms)
                        .is_none_or(|age| age >= lifetime)
                {
                    entry.observed = None;
                }
                entry.observed?
            }
        };
        let until = at.checked_add(lifetime * 1000)?;
        if m.expired || at > self.clock.now_us || self.clock.now_us >= until {
            return None;
        }
        Some((Time { at, until }, m))
    }

    fn stamped(&self, t: Time, stamp: &ClockStamp, ms: u64) -> Option<Time> {
        if stamp.clock_id != self.clock.boot? || stamp.at_us > self.clock.now_us {
            return None;
        }
        Some(t.both(Time {
            at: stamp.at_us,
            until: stamp.at_us.saturating_add(ms * 1000),
        }))
    }
}

macro_rules! read {
    ($s:expr, $ty:ident, $source:expr, $ms:expr) => {
        $s.get($ty::TOPIC, $ty::TYPE, $source, $ms)
            .and_then(|(t, m)| Some((t, m.parse::<$ty>().ok()?)))
    };
}

const JOINTS: [&str; 5] = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"];

fn angles(j: &JointState) -> Option<([i16; 5], [i32; 5])> {
    j.check().ok()?;
    if j.name.len() != 5 {
        return None;
    }
    let mut degrees = [0; 5];
    let mut counts = [0; 5];
    for (i, name) in JOINTS.iter().enumerate() {
        let r = *j.position.get(j.name.iter().position(|n| n == name)?)?;
        let c = (2048.0 + r * 4096.0 / std::f64::consts::TAU).round();
        if !(0.0..=4095.0).contains(&c) {
            return None;
        }
        degrees[i] = r.to_degrees().round() as i16;
        counts[i] = c as i32;
    }
    Some((degrees, counts))
}

// No device tolerance assumed. Require both measured axes to agree exactly
// at an endpoint, or both strictly inside the calibrated travel.
fn posture(counts: [i32; 5], limits: &BodyLimits) -> Option<LampPosture> {
    limits.check().ok()?;
    if !limits.stands {
        return None;
    }
    let classify = |i: usize| {
        let mut entries = limits.joints.iter().filter(|j| j.name == JOINTS[i]);
        let j = entries.next()?;
        let (a, b) = (i32::from(j.folded?), i32::from(j.stand?));
        if entries.next().is_some() || a == b || a.max(b) > 4095 {
            return None;
        }
        match counts[i] {
            c if c == a => Some(LampPosture::Folded),
            c if c == b => Some(LampPosture::Standing),
            c if c > a.min(b) && c < a.max(b) => Some(LampPosture::Between),
            _ => None,
        }
    };
    let pose = classify(1)?;
    (classify(2)? == pose).then_some(pose)
}

fn colour(c: &str) -> Option<MindColour> {
    use MindColour::*;
    Some(match c {
        "yellow" => Yellow,
        "red" => Red,
        "green" => Green,
        "blue" => Blue,
        "cyan" => Cyan,
        "purple" => Purple,
        "orange" => Orange,
        "pink" => Pink,
        "white" => White,
        "warm" => Warm,
        _ => return None,
    })
}

impl Sample<'_> {
    fn lamp(&mut self, v: &mut MindState) {
        if let Some((t, j)) = read!(self, JointState, "body", 300)
            && let Some((deg, counts)) = angles(&j)
        {
            v.joint_deg = t.fact(deg);
            if let Some((lt, limits)) = read!(self, BodyLimits, "body", 30_000)
                && let Some(pose) = posture(counts, &limits)
            {
                v.posture = t.both(lt).fact(pose);
            }
        }
        if let Some((t, e)) = read!(self, ExpressionState, "expression", 500)
            && e.enabled
            && e.check().is_ok()
            && let Some(t) = self.stamped(t, &e.stamp, 500)
        {
            v.asleep = e.asleep.and_then(|a| t.fact(a));
            v.waking = t.fact(e.says_waking());
        }
        if let Some((t, m)) = self.get(Light::TOPICS[1], Light::TYPE, "ring", 3000)
            && let Ok(l) = m.parse::<Light>()
            && l.check().is_ok()
        {
            v.light_on = t.fact(l.on);
            v.colour = colour(&l.colour).and_then(|c| t.fact(c));
            v.level = t.fact(l.level);
        }
        if let Some((t, e)) = read!(self, Energy, "cloud", 15_000)
            && (1..=5).contains(&e.level)
        {
            v.energy = t.fact(e.level);
        }
        if let Some((t, b)) = read!(self, BoardState, "health", 15_000)
            && b.check().is_ok()
        {
            v.cpu_load = t.fact(b.cpu_load);
            v.memory_used = t.fact(b.memory_used);
            v.disk_free = t.fact(b.disk_free);
        }
        if let Some((t, h)) = read!(self, BoardHeat, "health", 15_000)
            && h.check().is_ok()
        {
            v.heat_level = t.fact(h.level);
            v.cpu_temperature_c = t.fact(h.c);
        }
        if let Some((t, h)) = read!(self, Health, "health", 15_000)
            && h.check().is_ok()
        {
            v.health_level = t.fact(h.level);
            v.missing_count = u16::try_from(h.missing.len()).ok().and_then(|n| t.fact(n));
        }
        if let Some((t, a)) = read!(self, AirState, "air", 15_000)
            && a.check().is_ok()
        {
            v.co2_ppm = a.co2_ppm.and_then(|n| t.fact(n));
            v.feel = a.co2_ppm.and_then(|_| t.fact(a.feel));
            v.base_temperature_c = a.temperature.and_then(|n| t.fact(n));
            v.base_humidity_pct = a.humidity.and_then(|n| t.fact(n));
            v.pm1_0 = a.pm1_0.and_then(|n| t.fact(n));
            v.pm2_5 = a.pm2_5.and_then(|n| t.fact(n));
            v.pm4_0 = a.pm4_0.and_then(|n| t.fact(n));
            v.pm10 = a.pm10.and_then(|n| t.fact(n));
        }
        if let Some((t, d)) = read!(self, ScheduleDue, "schedule", 3000)
            && d.check().is_ok()
            && d.enabled
            && d.ready
            && let Some(t) = self.stamped(t, &d.stamp, 3000)
        {
            v.pending_notices = t.fact(d.pending);
        }
        if let Some((t, tasks)) = read!(self, TaskStatus, "tasks", 3000)
            && tasks.check().is_ok()
            && tasks.unread.is_empty()
            && let Some(t) = tasks.tasks.iter().try_fold(t, |time, task| {
                let age = self.clock.now_unix_ms.checked_sub(task.read_unix_ms)?;
                if age >= 3000 || task.state == AgentState::Unknown {
                    return None;
                }
                let at = self.clock.now_us.checked_sub(age * 1000)?;
                Some(time.both(Time {
                    at,
                    until: at.saturating_add(3_000_000),
                }))
            })
        {
            let mut work = World::new();
            work.tasks(&tasks);
            v.tasks_running = t.fact(work.tasks_running);
        }
    }

    fn controls(&mut self, v: &mut MindState, boot: &str) {
        if let Some((t, c)) = read!(self, ControlsState, "controls", 300)
            && c.check().is_ok()
            && let Some(t) = self.stamped(t, &c.stamp, 300)
        {
            v.controls_ready = t.fact(c.enabled && c.ready);
        }
        if let Some((t, c)) = read!(self, TouchState, "controls", 300)
            && c.enabled
            && c.check().is_ok()
            && let Some(t) = self.stamped(t, &c.stamp, 300)
            && let Some(oldest) = c.sources.iter().filter_map(|s| s.observed_us).min()
            && c.sources.iter().all(|s| s.ready && s.active.is_some())
        {
            v.touch_active = t
                .both(Time {
                    at: oldest,
                    until: oldest.saturating_add(TOUCH_INPUT_TTL_US),
                })
                .fact(c.sources.iter().any(|s| s.active == Some(true)));
        }
        if let Some((t, m)) = self.get(
            SpeakerState::TOPIC,
            SpeakerState::TYPE,
            SpeakerState::SOURCE,
            3000,
        ) && let Ok(s) =
            SpeakerState::from_message(&m, boot, self.clock.now_us, self.clock.now_unix_ms)
        {
            v.speaker_muted = t.fact(s.muted);
            v.volume_raw = s.volume_raw.and_then(|n| t.fact(n));
        }
        if let Some((t, l)) = read!(self, VoiceLink, "voice", 3000)
            && l.check().is_ok()
        {
            v.link_state = t.fact(l.state);
        }
    }
}

mod room;

/// Only the projector owns input access. Fixed sampling avoids signalling
/// changes in omitted fields through the output schedule.
pub struct Projection {
    anchor: Option<Anchor>,
    after_reset: bool,
    legacy: BTreeMap<&'static str, Legacy>,
    covered_until: u64,
    next: u64,
    generation: Option<room::Generation>,
    admitted_since: u64,
    personal: PersonalState,
}

impl Projection {
    pub fn new(now: u64, personal: PersonalState) -> Self {
        Self {
            anchor: None,
            after_reset: false,
            legacy: BTreeMap::new(),
            covered_until: 0,
            next: now,
            generation: None,
            admitted_since: now,
            personal,
        }
    }

    /// Recheck privacy on each pass even between ordinary publications.
    pub fn sample(
        &mut self,
        bus: &Bus,
        w: &World,
        clock: Clock<'_>,
        quiet: bool,
    ) -> Option<MindState> {
        let now = clock.now_us;
        if self.anchor.is_some_and(|a| !a.agrees(clock)) {
            self.after_reset = true;
            for (topic, entry) in &mut self.legacy {
                entry.reset(bus, topic);
            }
            self.anchor = None;
        }
        let anchor = *self.anchor.get_or_insert(Anchor {
            mono: now,
            wall: clock.now_unix_ms,
        });
        let mut s = Sample {
            after_reset: self.after_reset,
            bus,
            clock,
            anchor,
            legacy: &mut self.legacy,
        };
        let mut v = MindState::default();
        let (generation, permit) = s.permission(&mut v).unzip();
        // A later lease cannot cover a gap, even within one generation.
        // Save coverage before the cadence check, including skipped passes.
        let changed =
            self.generation != generation || permit.is_some_and(|t| t.at > self.covered_until);
        self.covered_until = permit.map_or(0, |t| t.until);
        if changed {
            self.admitted_since = now;
            self.generation = generation;
        }
        if !changed && now < self.next {
            return None;
        }
        self.next = now.saturating_add(100_000);
        if let Some(boot) = clock.boot {
            s.lamp(&mut v);
            s.controls(&mut v, boot);
            v.quiet_hours = Time {
                at: now,
                until: now.saturating_add(1_000_000),
            }
            .fact(quiet);
            if let Some(t) = permit {
                s.room(&mut v, self.admitted_since, t, self.personal);
                s.conversation(&mut v, w, self.admitted_since, t);
            }
        }
        v.expire(now);
        Some(v)
    }
}

/// Supplied independently by the local permission owner on the current boot.
/// Advance the floor on every controller restart, mute, generation change or
/// gap in coverage, even if no turn was dispatched during the interruption.
#[derive(Clone, Copy)]
pub struct Admission {
    pub since_us: u64,
    pub valid_until_us: u64,
}

/// Host-side check immediately before handing over a turn. The caller must
/// supply a current local decision, independent of any field in this view.
/// A missing, expired or revoked view retracts the last delivered facts once.
#[derive(Default)]
pub struct Dispatch {
    previous: MindState,
    floor: u64,
}

impl Dispatch {
    pub fn take(
        &mut self,
        message: Option<&Message>,
        clock: Clock<'_>,
        admission: Option<Admission>,
    ) -> (MindState, Vec<&'static str>) {
        let current =
            admission.filter(|a| a.since_us <= clock.now_us && clock.now_us < a.valid_until_us);
        self.floor = self
            .floor
            .max(current.map_or_else(|| clock.now_us.saturating_add(1), |a| a.since_us));
        let next = message
            .filter(|_| current.is_some())
            .and_then(|m| {
                let h = &m.header;
                let age = clock.now_us.checked_sub(h.at_us)?;
                if m.expired
                    || h.seq == 0
                    || h.at_us < self.floor
                    || h.topic != MindState::TOPIC
                    || h.kind != Kind::Latest
                    || h.source != crate::PUBLISHER
                    || h.type_name.as_deref() != Some(MindState::TYPE)
                    || h.clock.as_deref()? != clock.boot?
                    || h.enc != lamp_bus::JSON
                    || h.expires_ms != Some(MindState::LASTS_US / 1000)
                    || age >= MindState::LASTS_US
                {
                    return None;
                }
                let mut v = m.parse::<MindState>().ok()?;
                v.discard_before(self.floor);
                v.expire(h.at_us);
                v.expire(clock.now_us);
                let ms = age / 1000;
                if let Some(left) = &mut v.window_left_ms {
                    left.value = left.value.saturating_sub(ms as u32);
                }
                if let Some(ago) = &mut v.lamp_last_spoke_ms_ago {
                    ago.value = ago.value.saturating_add(ms);
                }
                Some(v)
            })
            .unwrap_or_default();
        let lost = next.lost_since(&self.previous);
        self.previous = next.clone();
        (next, lost)
    }
}

#[cfg(test)]
mod tests;
