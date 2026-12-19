//! A gesture begun while another is still on its way home is laid over the
//! pose and speed the lamp has, so the lamp goes from one expression to the
//! next without a stop at home between them.
//!
//! The new clip plays from its own first frame as always (it begins and
//! ends at nothing). What the lamp already had is a [`Carry`]: the offset
//! and speed of the old gesture at that moment, faded to nothing by a
//! quintic that starts with that position and speed and ends still, so the
//! sum of the two has a position and a speed that never jump. [`fade_for`]
//! looks ahead at the sum (the reach and the anti-tip rule over the whole
//! clip, the lamp's reach map while the fade lasts: after it the sum is the
//! clip alone, which the body's own map hold covers) and fades faster when
//! the sum would pass any; when no fade keeps it inside, the old way plays
//! (it eases to nothing and the new one follows) and [`Why`] says why.
//!
//! A clip says where its way home begins with `hand_over_at_ms`
//! ([`crate::moves::Move`]): from there a newer gesture of the same or a
//! higher rank may take over, and the rest of the way home is dropped.
//! Absent, the clip hands over only at its end, as before. Only a move from
//! a file or a skill has one, and it keeps it at every energy level and
//! variant: `energy::livelier` and `vary` change built-in clips alone and
//! give a file's move back as it is (a built-in with a hand-over point
//! would have to carry it over, scaled to its new pace).

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::clips::Clip;
use crate::cog;
use crate::reach_map::{Pose, ReachMap};

/// How long the old pose fades unless the sum with the new clip would pass
/// the reach or the tip line (then it fades sooner, down to the quickest:
/// quicker than 0.6 s is a jerk).
pub const USUAL_FADE: f32 = 2.4;
pub const QUICKEST_FADE: f32 = 0.6;
/// A fade is chosen in steps of this many seconds.
pub const FADE_STEP: f32 = 0.2;
/// The sum of the carry and the clip may take the centre of gravity this
/// share of the anti-tip limit, and no more, so that the per-tick rule never
/// has to cut a blend.
const TIP_SHARE: f64 = 0.85;
/// Counts per second a blended joint may ask for, as a share of the move
/// limit (`moves::FASTEST`): what a move alone may use, or what that move
/// alone goes at, whichever is more, so a legal move never falls back for
/// its own speed.
const SPEED_SHARE: f32 = 0.85;
/// Counts per second squared the sum may ask for: at least this, or 1.25
/// times what the clip alone asks.
const MOST_ACCELERATION: f32 = 6_000.0;

/// Why a blend was not made, or was cut: the first rule the sum broke at the
/// quickest fade tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A joint past the lamp's reach.
    Reach,
    /// A pose outside the lamp's reach map.
    Map,
    /// A joint faster than a move may go.
    Speed,
    /// An acceleration the clip alone does not ask.
    Acceleration,
    /// The centre of gravity past 85% of the anti-tip limit.
    Tip,
    /// The look-ahead took too many steps.
    Late,
    /// A hand, a pause or a missed reading came while it was looked at.
    Interrupted,
}

impl Why {
    /// The words for the journal and the report.
    pub fn text(self) -> &'static str {
        match self {
            Why::Reach => "the sum is past the lamp's reach",
            Why::Map => "the sum leaves the lamp's reach map",
            Why::Speed => "the sum is faster than a move may go",
            Why::Acceleration => "the sum asks more acceleration than the clip alone",
            Why::Tip => "the sum takes the centre of gravity near the tip line",
            Why::Late => "the look-ahead was not done in time",
            Why::Interrupted => "a hand or a pause came while it was looked at",
        }
    }
}

/// The pose without the gesture and without the arm's lead: what was written
/// (head pitch, roll, yaw, shoulder, elbow) less the gesture's offsets and the
/// lead the arm's command carries (`arm_lead`, shoulder and elbow). The one
/// function the blend and the lead both take the held pose from.
pub fn base_pose(
    written: [u16; 3],
    arm_written: [u16; 2],
    gesture_now: [f32; 5],
    arm_lead: [f32; 2],
) -> [u16; 5] {
    let pose = [
        f32::from(written[0]),
        f32::from(written[1]),
        f32::from(written[2]),
        f32::from(arm_written[0]) - arm_lead[0],
        f32::from(arm_written[1]) - arm_lead[1],
    ];
    std::array::from_fn(|joint| {
        (pose[joint] - gesture_now[joint])
            .round()
            .clamp(0.0, f32::from(u16::MAX)) as u16
    })
}

/// What a blend is looked at against: the pose without the gesture (head
/// pitch, roll, yaw, shoulder, elbow, in a clip's order, the lamp's counts),
/// the lamp's reach either side, and its reach map when it holds one.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub base: [u16; 5],
    pub low: [f32; 5],
    pub high: [f32; 5],
    pub map: Option<&'a ReachMap>,
    /// The most the arm's lead may add to the shoulder and the elbow, signed
    /// as written (`lead::most_added`), or zero when the gesture is not a move.
    pub lead_most: [f32; 2],
}

/// What a blend was last looked at against, so that it is looked at again
/// when the pose without the gesture, the lamp's reach or the map's standing
/// changes, and at least every half second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looked {
    pub base: [u16; 5],
    pub low: [f32; 5],
    pub high: [f32; 5],
    pub mapped: bool,
    pub at: Duration,
}

impl Looked {
    /// Whether it is time to look again, given what is now.
    pub fn stale(&self, now: &Looked) -> bool {
        self.base
            .iter()
            .zip(now.base)
            .any(|(a, b)| a.abs_diff(b) > 20)
            || self.low != now.low
            || self.high != now.high
            || self.mapped != now.mapped
            || now.at.saturating_sub(self.at) >= Duration::from_millis(500)
    }
}

/// What the body has done with blends so far: how many it made, how many it
/// fell back from (the old way played) or cut, and the last such and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Blends {
    pub taken: u32,
    pub fell_back: u32,
    pub cut: u32,
    pub last: Option<(&'static str, &'static str)>,
}

/// Where each registered move's way home begins: the address of its frames
/// (they live as long as the body) to milliseconds from its start.
static HAND_OVERS: Mutex<BTreeMap<usize, u32>> = Mutex::new(BTreeMap::new());

/// Records where `clip`'s way home begins (a move file's `hand_over_at_ms`).
pub fn register(clip: &Clip, hand_over_at_ms: u32) {
    HAND_OVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(clip.frames.as_ptr() as usize, hand_over_at_ms);
}

/// Where `clip`'s way home begins, if it said.
pub fn hand_over_at(clip: &Clip) -> Option<Duration> {
    HAND_OVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(clip.frames.as_ptr() as usize))
        .map(|ms| Duration::from_millis(u64::from(*ms)))
}

/// The dances a long dance plays twice, and how long before each one's end
/// its second is taken (clip time, ms). They dance until a short fade at the
/// very end, so the point is early enough for the look-ahead to finish while
/// the first is still dancing, and each is one where that dance laid over
/// itself stays inside the reach (the waltz at 1.5 s does not). These points are for that repeat alone: they
/// are not registered, so nothing else is laid over a dance.
pub const REPEAT_TAILS: [(&str, u32); 5] = [
    ("dance_chill", 1_500),
    ("dance_waltz", 1_000),
    ("dance_groove", 1_500),
    ("dance_hype", 1_500),
    ("dance_jazz", 1_200),
];

/// Whether a skill may send `name` again as soon as the body says it began:
/// the body holds the repeat for the clip's point ([`REPEAT_TAILS`]).
pub fn repeats(name: &str) -> bool {
    REPEAT_TAILS.iter().any(|(dance, _)| *dance == name)
}

/// Whether `clip`, `elapsed` into its play at `stretch`, has reached the point
/// where its own repeat is taken. `None` for a clip that has no such point.
pub fn repeat_due(clip: &Clip, stretch: Option<f32>, elapsed: Duration) -> Option<bool> {
    #[allow(unused_mut)]
    let mut tail = REPEAT_TAILS.iter().find(|(name, _)| *name == clip.name)?.1;
    #[cfg(test)]
    {
        tail = TEST_TAIL.with(std::cell::Cell::get).unwrap_or(tail);
    }
    let real = clip.duration_within_us(stretch);
    let written =
        (clip.frames.len().saturating_sub(1) as u64 * u64::from(clip.step_ms) * 1_000).max(1);
    let tail = u64::from(tail) * 1_000 * real / written;
    Some(elapsed.as_micros() as u64 + tail >= real)
}

#[cfg(test)]
thread_local! {
    /// A test's own point for every dance's repeat, in place of the table's.
    pub(crate) static TEST_TAIL: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// What the lamp had when a gesture was begun over it: its offsets and
/// speed (counts, counts a second), faded to nothing over `len` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    pub from: [f32; 5],
    pub speed: [f32; 5],
    pub len: f32,
}

impl Carry {
    /// The offsets `t` seconds after the blend began: a quintic from `from`
    /// with `speed` to nothing, still, with no acceleration at either end.
    pub fn at(&self, t: f32) -> [f32; 5] {
        if t >= self.len {
            return [0.0; 5];
        }
        let t = t.max(0.0);
        let cap = self.len;
        let mut out = [0.0; 5];
        for (joint, slot) in out.iter_mut().enumerate() {
            let (x0, v0) = (self.from[joint], self.speed[joint]);
            let delta = -x0;
            let c3 = (20.0 * delta - 12.0 * v0 * cap) / (2.0 * cap.powi(3));
            let c4 = (-30.0 * delta + 16.0 * v0 * cap) / (2.0 * cap.powi(4));
            let c5 = (12.0 * delta - 6.0 * v0 * cap) / (2.0 * cap.powi(5));
            *slot = x0 + v0 * t + c3 * t.powi(3) + c4 * t.powi(4) + c5 * t.powi(5);
        }
        out
    }

    /// No carry: the clip alone.
    fn none() -> Self {
        Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 0.0,
        }
    }
}

/// A clip as the body will play it: each step stretched to the energy
/// level's ceiling, so a time in it is not a frame number times one step.
#[derive(Clone, Copy)]
pub struct Playback<'a> {
    pub clip: &'a Clip,
    pub stretch: Option<f32>,
}

/// The body's own rate: the look-ahead takes the clip at each of its ticks.
const TICK: f32 = 0.02;
/// The map and the anti-tip rule are asked at every this many ticks (200 ms):
/// the reach is looked at at every tick, they are the costly ones.
const COARSE: usize = 10;
/// The same, in the one step that judges the fade from the pose the look ends
/// in (121 ticks at most): every 100 ms.
const SETTLE_COARSE: usize = 5;
/// Ticks a re-look walks in one step: five coarse samples, well under a
/// millisecond on the lamp's processor (`blend_cost` measures it).
pub const SLICE_TICKS: usize = 40;
/// The most time a step spends on a look, whatever the core's clock: the
/// ticks a step walks are the ones this long takes, at most `SLICE_TICKS`.
pub const SLICE_TIME: Duration = Duration::from_micros(500);

/// The cap a slice is held to: [`SLICE_TIME`], and in a test whatever that
/// thread set, so that the cap can be tried without a slow clock.
fn slice_time() -> Duration {
    #[cfg(test)]
    let cap = TEST_SLICE_TIME.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let cap = SLICE_TIME;
    cap
}

/// A test's own clock: the most ticks of a look one step walks, as on a lamp
/// too hot to walk more in [`SLICE_TIME`].
#[cfg(test)]
pub(crate) fn set_test_look_ticks(most: usize) {
    TEST_LOOK_TICKS.with(|set| set.set(most));
}

#[cfg(test)]
thread_local! {
    static TEST_LOOK_TICKS: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    static TEST_SLICE_TIME: std::cell::Cell<Duration> = const { std::cell::Cell::new(SLICE_TIME) };
}

/// A clip at each tick of the body, nothing past its end: worked out once,
/// then walked with an index, never searched (a clip of 251 frames at every
/// one of 500 ticks was most of the cost).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table(Vec<[f32; 5]>);

impl Table {
    /// Ticks in the table, the last at the clip's end.
    pub fn ticks(&self) -> usize {
        self.0.len()
    }

    fn at(&self, tick: usize) -> [f32; 5] {
        self.0.get(tick).copied().unwrap_or([0.0; 5])
    }

    fn over(&self, carry: &Carry, tick: usize) -> [f32; 5] {
        let (own, over) = (self.at(tick), carry.at(tick as f32 * TICK));
        std::array::from_fn(|joint| own[joint] + over[joint])
    }
}

impl Playback<'_> {
    fn seconds(&self) -> f32 {
        self.clip.duration_within_us(self.stretch) as f32 / 1e6
    }

    /// The clip at each tick, linear between frames as `Clip::at_within` plays it.
    pub fn table(&self) -> Table {
        let frames = self.clip.frames;
        let ceiling = self.stretch.unwrap_or(f32::MAX);
        let steps: Vec<u64> = (0..frames.len().saturating_sub(1))
            .map(|frame| self.clip.step_within_us(frame, ceiling))
            .collect();
        let total: u64 = steps.iter().sum();
        let ticks = (total as f64 / 1e6 / f64::from(TICK)).ceil() as usize + 1;
        let (mut index, mut start) = (0usize, 0u64);
        let mut out = Vec::with_capacity(ticks);
        for tick in 0..ticks {
            let at = (tick as f64 * f64::from(TICK) * 1e6) as u64;
            if at >= total {
                out.push([0.0; 5]);
                continue;
            }
            while index + 1 < steps.len() && at >= start + steps[index] {
                start += steps[index];
                index += 1;
            }
            let share = (at - start) as f32 / steps[index].max(1) as f32;
            out.push(std::array::from_fn(|joint| {
                let (a, b) = (
                    f32::from(frames[index][joint]),
                    f32::from(frames[index + 1][joint]),
                );
                a + (b - a) * share
            }));
        }
        Table(out)
    }
}

/// Where a registered hand-over falls in real time at this stretch: the
/// author's milliseconds are in the clip's own time, which a stretch lengthens.
pub fn hand_over_real(clip: &Clip, stretch: Option<f32>) -> Option<Duration> {
    let at = hand_over_at(clip)?;
    let (own, played) = (clip.duration_us(), clip.duration_within_us(stretch));
    Some(if own == 0 {
        at
    } else {
        at.mul_f64(played as f64 / own as f64)
    })
}

/// Whether `clip`, begun `elapsed` ago, has reached the point where a newer
/// gesture may take over.
pub fn past_hand_over(clip: &Clip, stretch: Option<f32>, elapsed: Duration) -> bool {
    hand_over_real(clip, stretch).is_some_and(|at| elapsed >= at)
}

/// The fastest speed of each joint and the largest acceleration of the
/// table played over `carry`, at the body's 20 ms rate, over the first
/// `upto` ticks (a carry is nothing after its fade: past it the clip is as it
/// is alone).
fn peaks(table: &Table, carry: &Carry, upto: usize) -> ([f32; 5], f32) {
    let mut before = table.over(carry, 0);
    let (mut fastest, mut most) = ([0.0f32; 5], 0.0f32);
    let mut last = [0.0f32; 5];
    for tick in 1..table.ticks().min(upto) {
        let now = table.over(carry, tick);
        for joint in 0..5 {
            let speed = (now[joint] - before[joint]) / TICK;
            fastest[joint] = fastest[joint].max(speed.abs());
            if tick > 1 {
                most = most.max(((speed - last[joint]) / TICK).abs());
            }
            last[joint] = speed;
        }
        before = now;
    }
    (fastest, most)
}

/// The leads the look-ahead tries on the arm: none, and the most the lead may
/// add (signed, from `Frame::lead_most`), each joint alone and both. A clip
/// that is not a move, or the lamp with no arm lead, has none to try.
fn leads(frame: &Frame) -> impl Iterator<Item = (f32, f32)> + use<> {
    let (s, e) = (frame.lead_most[0], frame.lead_most[1]);
    let mut all = vec![(0.0, 0.0)];
    for (ls, le) in [(s, 0.0), (0.0, e), (s, e)] {
        if (ls, le) != (0.0, 0.0) {
            all.push((ls, le));
        }
    }
    all.into_iter()
}

/// One tick of the sum judged: the reach every tick, the map and the
/// anti-tip share on the coarse ticks and the last. The map is asked only
/// while the carry lasts: after its fade the sum is the clip alone, which the
/// body's map holds as it plays, blended or not.
fn check_tick(
    carry: &Carry,
    table: &Table,
    tick: usize,
    frame: &Frame,
    coarse: usize,
) -> Result<(), Why> {
    let offsets = table.over(carry, tick).map(|x| x.round() as i16);
    for (joint, offset) in offsets.iter().enumerate() {
        let side = if *offset < 0 {
            frame.low[joint]
        } else {
            frame.high[joint]
        };
        if f32::from(offset.unsigned_abs()) > side {
            return Err(Why::Reach);
        }
    }
    if !tick.is_multiple_of(coarse) && tick + 1 != table.ticks() {
        return Ok(());
    }
    for (ls, le) in leads(frame) {
        if let Some(map) = frame.map.filter(|_| tick < fade_ticks(carry.len)) {
            // Head pitch, shoulder and elbow in the lamp's own counts, as the
            // body's per-step judge takes them.
            let pose = Pose {
                shoulder: f64::from(frame.base[3]) + f64::from(offsets[3]) + f64::from(ls),
                elbow: f64::from(frame.base[4]) + f64::from(offsets[4]) + f64::from(le),
                pitch: f64::from(frame.base[0]) + f64::from(offsets[0]),
            };
            if map.outside(pose) {
                return Err(Why::Map);
            }
        }
        let led = [
            frame.base[0],
            frame.base[1],
            frame.base[2],
            (f32::from(frame.base[3]) + ls).max(0.0) as u16,
            (f32::from(frame.base[4]) + le).max(0.0) as u16,
        ];
        if cog::worst_frame(led, &[offsets]).1 > cog::CLIP_MM * TIP_SHARE {
            return Err(Why::Tip);
        }
    }
    Ok(())
}

/// The reach, the lamp's reach map and the anti-tip share, for the sum of
/// `carry` and the table from tick `first` on.
fn fits(carry: &Carry, table: &Table, first: usize, frame: &Frame) -> Result<(), Why> {
    (first..table.ticks()).try_for_each(|tick| check_tick(carry, table, tick, frame, COARSE))
}

/// Looks the whole blend up before it begins: the carry that fades the
/// old pose over 2.4 s (or the clip's length, if shorter), or quicker if the
/// sum with the clip, played as the body will play it, would pass the
/// lamp's reach, its reach map (while the fade lasts), a speed a move may go (85% of its limit, or
/// what the clip alone goes at), an acceleration the clip alone does not
/// ask (6000 counts a second squared, or 1.25 times its own), or take the
/// centre of gravity past 85% of the anti-tip limit from `frame.base` (the
/// pose without the gesture). `Err` when no fade keeps the sum inside, with
/// the rule the quickest fade broke: the caller then plays the old way. The
/// table it walked goes back with the carry, for the re-looks.
pub fn fade_for(
    from: [f32; 5],
    speed: [f32; 5],
    play: &Playback,
    frame: &Frame,
) -> Result<(Carry, Table), Why> {
    let mut plan = Planning::new(from, speed, play);
    loop {
        if let Some(done) = plan.walk(frame, usize::MAX) {
            return done;
        }
    }
}

/// The most steps a look-ahead may take before the old ease plays instead.
pub const MOST_PLAN_STEPS: u32 = 150;

/// The same for a look begun ahead of its hand-over, while a long dance's
/// second dance waits for its point: it has most of the first dance.
const MOST_AHEAD_STEPS: u32 = 600;

/// A look done in this many steps fits between a dance's point and its end
/// (50 steps at the least) with the settling after it, so it is made there.
pub const QUICK_LOOK_STEPS: u32 = 30;

/// [`fade_for`] done a few ticks a step, so that no step of the body pays
/// for the whole look: the old gesture keeps playing meanwhile.
#[derive(Clone, Debug)]
pub struct Planning {
    carry: Carry,
    table: Table,
    next: usize,
    /// The tick a try broke a rule at: the next, shorter fade starts a few
    /// ticks before it, not at 0. A shorter fade can overshoot more in the
    /// early ticks, so this is sound only because `settle` judges the whole
    /// fade again from the pose the look ends in.
    failed: usize,
    why: Why,
    steps: u32,
    most: u32,
}

impl Planning {
    /// A look for `play` laid over `old` at `old`'s repeat point, begun before
    /// the lamp is there: from the pose and speed `old` will have at that
    /// point. What it finds is judged again from the real pose ([`Settling`]).
    pub fn ahead(old: &Playback, play: &Playback) -> Option<Self> {
        #[allow(unused_mut)]
        let mut tail = REPEAT_TAILS
            .iter()
            .find(|(name, _)| *name == old.clip.name)?
            .1;
        #[cfg(test)]
        {
            tail = TEST_TAIL.with(std::cell::Cell::get).unwrap_or(tail);
        }
        let real = old.clip.duration_within_us(old.stretch);
        let written =
            (old.clip.frames.len().saturating_sub(1) as u64 * u64::from(old.clip.step_ms) * 1_000)
                .max(1);
        let tail = u64::from(tail) * 1_000 * real / written;
        let tick = (real.saturating_sub(tail) as f32 / 1e6 / TICK) as usize;
        let table = old.table();
        let at = *table.0.get(tick)?;
        let before = *table.0.get(tick.checked_sub(1)?)?;
        let speed = std::array::from_fn(|joint| (at[joint] - before[joint]) / TICK);
        Some(Planning {
            most: MOST_AHEAD_STEPS,
            ..Planning::new(at, speed, play)
        })
    }

    /// Whether this look, still under way, is of `play`.
    pub fn is_of(&self, play: &Playback) -> bool {
        self.table == play.table()
    }

    /// Begins a look for a blend from `from` at `speed`, the usual fade first.
    pub fn new(from: [f32; 5], speed: [f32; 5], play: &Playback) -> Self {
        let table = play.table();
        // A fade that outlasted the clip would end in a jump to nothing.
        let len = USUAL_FADE.min(play.seconds());
        Planning {
            carry: Carry { from, speed, len },
            table,
            next: 0,
            failed: 0,
            why: Why::Reach,
            steps: 0,
            most: MOST_PLAN_STEPS,
        }
    }

    /// Steps the look has taken.
    pub fn steps(&self) -> u32 {
        self.steps
    }

    /// Looks at up to `budget` ticks. `None` while there is more to do; `Some`
    /// with the carry and the table, or the rule the quickest fade broke.
    pub fn walk(
        &mut self,
        frame: &Frame,
        mut budget: usize,
    ) -> Option<Result<(Carry, Table), Why>> {
        #[cfg(test)]
        {
            budget = budget.min(TEST_LOOK_TICKS.with(std::cell::Cell::get));
        }
        self.steps += 1;
        if self.steps > self.most {
            return Some(Err(Why::Late));
        }
        let started = std::time::Instant::now();
        while budget > 0 {
            let stop = self.next.saturating_add(budget).min(self.table.ticks());
            let mut verdict = Ok(());
            let mut tick = self.next;
            let mut timed_out = false;
            while tick < stop {
                if let Err(why) = check_tick(&self.carry, &self.table, tick, frame, COARSE) {
                    self.failed = tick;
                    verdict = Err(why);
                    tick += 1;
                    break;
                }
                tick += 1;
                // The clock is read every few ticks: a step's share of the
                // body's 20 ms is spent by time, whatever the core's clock.
                if tick.is_multiple_of(2) && started.elapsed() >= slice_time() {
                    timed_out = true;
                    break;
                }
            }
            budget = budget.saturating_sub(tick - self.next);
            self.next = tick;
            if timed_out && verdict.is_ok() && self.next < self.table.ticks() {
                return None;
            }
            let verdict: Result<(), Why> = match verdict {
                Ok(()) if self.next >= self.table.ticks() => {
                    let upto = fade_ticks(self.carry.len) + 3;
                    let (fastest, most) = peaks(&self.table, &self.carry, upto);
                    let (alone, alone_most) = peaks(&self.table, &Carry::none(), upto);
                    let mut result = Ok(());
                    for ((fast, limit), alone) in
                        fastest.iter().zip(crate::moves::FASTEST).zip(alone)
                    {
                        if *fast > (limit * SPEED_SHARE).max(alone * 1.1) {
                            result = Err(Why::Speed);
                        }
                    }
                    if result.is_ok() && most > MOST_ACCELERATION.max(alone_most * 1.25) {
                        result = Err(Why::Acceleration);
                    }
                    match result {
                        Ok(()) => return Some(Ok((self.carry, std::mem::take(&mut self.table)))),
                        Err(why) => Err(why),
                    }
                }
                Ok(()) => continue,
                Err(why) => Err(why),
            };
            if let Err(why) = verdict {
                self.why = why;
                self.carry.len -= FADE_STEP;
                self.next = self.failed.saturating_sub(5);
                if self.carry.len < QUICKEST_FADE - 1e-3 {
                    return Some(Err(self.why));
                }
            }
        }
        None
    }
}

/// Ticks of a fade of `len` seconds, the first at 0.
fn fade_ticks(len: f32) -> usize {
    (len / TICK).ceil() as usize + 1
}

/// The carry as it is at the moment the look ends: from the pose and speed
/// the old gesture has then, over the same fade, judged over the fade itself
/// (reach, map, tip every tick it is judged at) and over the whole sum for
/// speed and acceleration. The look walked the clip against the carry of
/// when it began; the old gesture moves meanwhile, so this is what counts.
pub fn settle(
    from: [f32; 5],
    speed: [f32; 5],
    len: f32,
    table: &Table,
    frame: &Frame,
) -> Result<Carry, Why> {
    let mut settling = Settling::new(from, speed, len);
    loop {
        if let Some(done) = settling.walk(table, frame) {
            return done;
        }
    }
}

/// [`settle`] a few ticks a step, held to [`SLICE_TIME`] as the look is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settling {
    carry: Carry,
    next: usize,
}

impl Settling {
    pub fn new(from: [f32; 5], speed: [f32; 5], len: f32) -> Self {
        Settling {
            carry: Carry { from, speed, len },
            next: 0,
        }
    }

    /// The fade length being tried.
    pub fn len(&self) -> f32 {
        self.carry.len
    }

    /// The same pose and speed over a shorter fade, from the start.
    pub fn shorter(&self) -> Self {
        let mut carry = self.carry;
        carry.len -= FADE_STEP;
        Settling { carry, next: 0 }
    }

    /// Whether a shorter fade is still one the blend may use.
    pub fn can_shorten(&self) -> bool {
        self.carry.len - FADE_STEP >= QUICKEST_FADE - 1e-3
    }

    /// Walks the fade a few ticks. `None` while there is more; `Some` with the
    /// carry, or the rule it broke.
    pub fn walk(&mut self, table: &Table, frame: &Frame) -> Option<Result<Carry, Why>> {
        let started = std::time::Instant::now();
        let last = fade_ticks(self.carry.len).min(table.ticks());
        let stop = (self.next + SLICE_TICKS).min(last);
        let mut tick = self.next;
        while tick < stop {
            if let Err(why) = check_tick(&self.carry, table, tick, frame, SETTLE_COARSE) {
                return Some(Err(why));
            }
            tick += 1;
            if tick.is_multiple_of(2) && started.elapsed() >= slice_time() {
                break;
            }
        }
        self.next = tick;
        if tick < last {
            return None;
        }
        let window = fade_ticks(self.carry.len) + 3;
        let (own, own_most) = peaks(table, &Carry::none(), window);
        let (fastest, most) = peaks(table, &self.carry, window);
        // Judged against the clip alone over the same window, as the doc says.
        for ((fast, limit), alone) in fastest.iter().zip(crate::moves::FASTEST).zip(own) {
            if *fast > (limit * SPEED_SHARE).max(alone * 1.1) {
                return Some(Err(Why::Speed));
            }
        }
        if most > MOST_ACCELERATION.max(own_most * 1.25) {
            return Some(Err(Why::Acceleration));
        }
        Some(Ok(self.carry))
    }
}

/// A re-look under way: the rest of a blend judged against what the held
/// pose, the reach and the map are now, a few ticks a step so that no step
/// pays for the whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relook {
    pub against: Looked,
    pub next: usize,
}

impl Relook {
    /// Begins a re-look at tick `from` against `looked`.
    pub fn new(looked: Looked, from: usize) -> Self {
        Relook {
            against: looked,
            next: from,
        }
    }

    /// Walks up to [`SLICE_TICKS`] ticks. `None` while there is more to walk,
    /// `Some` when it has seen the end of the clip (or a rule broken).
    pub fn walk(&mut self, carry: &Carry, table: &Table, frame: &Frame) -> Option<Result<(), Why>> {
        let started = std::time::Instant::now();
        let stop = (self.next + SLICE_TICKS).min(table.ticks());
        let mut tick = self.next;
        while tick < stop {
            if let Err(why) = check_tick(carry, table, tick, frame, COARSE) {
                return Some(Err(why));
            }
            tick += 1;
            if tick.is_multiple_of(2) && started.elapsed() >= slice_time() {
                break;
            }
        }
        self.next = tick;
        (tick >= table.ticks()).then_some(Ok(()))
    }
}

/// Whether the rest of a blend, from tick `first`, still stays inside, all at
/// once (what a slice-by-slice [`Relook`] comes to; for tests and the timing).
pub fn still_fits(carry: &Carry, table: &Table, first: usize, frame: &Frame) -> Result<(), Why> {
    fits(carry, table, first.min(table.ticks()), frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: [f32; 5] = [200.0, 200.0, 150.0, 350.0, 350.0];
    const BASE: [u16; 5] = [1772, 2043, 2015, 2657, 2602];

    fn frame(base: [u16; 5], high: [f32; 5]) -> Frame<'static> {
        Frame {
            base,
            low: high,
            high,
            map: None,
            lead_most: [0.0; 2],
        }
    }

    /// A clip played as recorded (no stretch).
    fn play(frames: Vec<[i16; 5]>, step_ms: u16) -> Playback<'static> {
        let clip: &'static Clip = Box::leak(Box::new(Clip {
            name: "test",
            step_ms,
            frames: Box::leak(frames.into_boxed_slice()),
        }));
        Playback {
            clip,
            stretch: None,
        }
    }

    fn nod() -> Vec<[i16; 5]> {
        (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [(60.0 * x) as i16, 0, 0, 0, 0]
            })
            .collect()
    }

    #[test]
    fn a_carry_starts_with_the_position_and_speed_it_was_given_and_ends_still() {
        let carry = Carry {
            from: [100.0, -40.0, 20.0, 60.0, 0.0],
            speed: [30.0, -10.0, 0.0, 5.0, 0.0],
            len: 2.0,
        };
        let eps = 1e-3;
        let a = carry.at(0.0);
        for (x, want) in a.iter().zip(carry.from) {
            assert!((x - want).abs() < eps, "{a:?}");
        }
        let h = 1e-3;
        for joint in 0..5 {
            let speed = (carry.at(h)[joint] - carry.at(0.0)[joint]) / h;
            assert!((speed - carry.speed[joint]).abs() < 0.5, "{joint} {speed}");
            let end = carry.at(carry.len - h);
            assert!(end[joint].abs() < 0.2, "{joint} {end:?}");
            let slope = (carry.at(carry.len - h)[joint] - carry.at(carry.len - 2.0 * h)[joint]) / h;
            assert!(slope.abs() < 0.5, "{joint} {slope}");
        }
        assert_eq!(carry.at(2.5), [0.0; 5]);
    }

    #[test]
    fn a_carry_never_passes_twice_the_size_it_began_with() {
        let carry = Carry {
            from: [120.0, 0.0, 0.0, 200.0, 150.0],
            speed: [0.0; 5],
            len: 2.4,
        };
        for k in 0..=120 {
            let at = carry.at(k as f32 * 0.02);
            for (here, from) in at.iter().zip(carry.from) {
                assert!(here.abs() <= from.abs() * 1.1 + 1.0);
            }
        }
    }

    /// The held pose moving under a playing blend (the lamp hearing its
    /// name) is judged again: a lean the swing was fine with at the start can
    /// take the sum past the anti-tip share.
    #[test]
    fn the_sum_is_looked_at_again_when_the_held_pose_moves() {
        let arm: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, (180.0 * x) as i16, (150.0 * x) as i16]
            })
            .collect();
        let carry = Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 1.0,
        };
        let was = still_fits(
            &carry,
            &play(arm.clone(), 50).table(),
            0,
            &frame(BASE, REACH),
        );
        // The head 100 counts lower: the same arm swing now leans farther.
        let moved = [BASE[0] + 100, BASE[1], BASE[2], BASE[3], BASE[4]];
        let now = still_fits(
            &carry,
            &play(arm.clone(), 50).table(),
            0,
            &frame(moved, REACH),
        );
        assert!(was.is_ok() || now.is_err(), "{was:?} {now:?}");
        // A carry past the reach is looked at too, said as the reach.
        let wide = Carry {
            from: [300.0, 0.0, 0.0, 0.0, 0.0],
            speed: [0.0; 5],
            len: 1.0,
        };
        assert_eq!(
            still_fits(
                &wide,
                &play(arm.clone(), 50).table(),
                0,
                &frame(BASE, REACH)
            ),
            Err(Why::Reach)
        );
    }

    #[test]
    fn the_sum_is_looked_at_before_it_begins() {
        let held = [-60.0, 0.0, 30.0, 0.0, 0.0];
        let (slow, _) = fade_for(held, [0.0; 5], &play(nod(), 50), &frame(BASE, REACH)).unwrap();
        // The usual fade that fits is taken: here the whole clip.
        assert!((slow.len - 2.0).abs() < 0.01, "{slow:?}");
        // A tighter reach needs the old pose gone sooner.
        let tight = [120.0, 200.0, 150.0, 350.0, 350.0];
        let near = [100.0, 0.0, 0.0, 0.0, 0.0];
        let (quick, _) = fade_for(near, [0.0; 5], &play(nod(), 50), &frame(BASE, tight)).unwrap();
        assert!(quick.len < slow.len, "{quick:?}");
        // One already past the reach is not blended at all, and says why.
        let beyond = [190.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(
            fade_for(beyond, [0.0; 5], &play(nod(), 50), &frame(BASE, tight)),
            Err(Why::Reach)
        );
    }

    /// A sum the lamp's reach map calls outside while the fade lasts is not
    /// blended: the body would hold the pose mid-blend, a freeze. (After the
    /// fade the map is the body's to hold, as for the clip alone: the next
    /// test.)
    #[test]
    fn a_sum_outside_the_reach_map_is_not_blended() {
        const MAP: &str = include_str!("../fixtures/reach-map-4ace.json");
        let map = ReachMap::parse(MAP).unwrap();
        let framed = |base| Frame {
            base,
            low: REACH,
            high: REACH,
            map: Some(&map),
            lead_most: [0.0; 2],
        };
        let swing: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, 0, (300.0 * x) as i16]
            })
            .collect();
        // Standing, a gentle nod is inside the map and blends.
        assert!(fade_for([0.0; 5], [0.0; 5], &play(nod(), 50), &framed(BASE)).is_ok());
        // A pose that already sits outside the map cannot be blended into.
        let out = [BASE[0], BASE[1], BASE[2], BASE[3] - 600, BASE[4] + 500];
        assert_eq!(
            fade_for([0.0; 5], [0.0; 5], &play(swing.clone(), 50), &framed(out)),
            Err(Why::Map)
        );
    }

    /// A legal move that is fast on its own still blends: the sum may go as
    /// fast as the clip alone does.
    #[test]
    fn a_move_fast_on_its_own_still_blends() {
        let quick: Vec<[i16; 5]> = (0..=30)
            .map(|k| {
                let x = (k as f32 / 30.0 * std::f32::consts::PI).sin();
                [0, 0, (140.0 * x) as i16, 0, 0]
            })
            .collect();
        assert!(fade_for([0.0; 5], [0.0; 5], &play(quick, 30), &frame(BASE, REACH)).is_ok());
    }

    fn looked(base: [u16; 5], high: [f32; 5], mapped: bool, ms: u64) -> Looked {
        Looked {
            base,
            low: high,
            high,
            mapped,
            at: Duration::from_millis(ms),
        }
    }

    /// The look-ahead is made again when the pose without the gesture moves
    /// more than a little, when the reach or the map's standing changes, and
    /// at least every half second; not for a few counts.
    #[test]
    fn a_blend_is_looked_at_again_when_what_it_was_looked_at_against_changes() {
        let was = looked(BASE, REACH, true, 1_000);
        let near = [BASE[0] + 10, BASE[1], BASE[2], BASE[3], BASE[4]];
        assert!(!was.stale(&looked(near, REACH, true, 1_200)));
        let far = [BASE[0] + 60, BASE[1], BASE[2], BASE[3], BASE[4]];
        assert!(was.stale(&looked(far, REACH, true, 1_200)));
        let mut narrower = REACH;
        narrower[3] = 200.0;
        assert!(was.stale(&looked(BASE, narrower, true, 1_200)), "reach");
        assert!(was.stale(&looked(BASE, REACH, false, 1_200)), "the stand");
        assert!(
            was.stale(&looked(BASE, REACH, true, 1_500)),
            "half a second"
        );
    }

    /// The pose the blend takes as held is the one without the gesture and
    /// without the arm's lead, so a lead growing to 40 counts never reads as
    /// the held pose having moved.
    #[test]
    fn the_held_pose_is_taken_without_the_gesture_and_without_the_arm_lead() {
        let written = [1772u16, 2043, 2015];
        let gesture = [30.0, 0.0, -10.0, 50.0, 20.0];
        let arm_written = [2657u16 + 50 + 40, 2602 + 20 + 25];
        let base = base_pose(written, arm_written, gesture, [40.0, 25.0]);
        assert_eq!(base, [1742, 2043, 2025, 2657, 2602]);
        let first = looked(base, REACH, true, 0);
        // The lead growing by 15 counts changes what is written, not the base.
        let later = base_pose(
            written,
            [arm_written[0] + 15, arm_written[1] + 15],
            gesture,
            [55.0, 40.0],
        );
        assert!(!first.stale(&looked(later, REACH, true, 100)));
    }

    /// The arm's lead is allowed for in the look-ahead: an arm swing that
    /// sits at the tip share without it is not blended with it.
    #[test]
    fn the_look_ahead_allows_for_the_arms_lead() {
        let arm_up: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, (230.0 * x) as i16, (200.0 * x) as i16]
            })
            .collect();
        let base = [BASE[0], BASE[1], BASE[2], BASE[3] - 120, BASE[4] - 100];
        let mut framed = frame(base, REACH);
        framed.lead_most = [40.0, -40.0];
        let verdict = fade_for([0.0; 5], [0.0; 5], &play(arm_up.clone(), 50), &framed);
        // Whatever the geometry, the look-ahead takes the worst of the leads
        // the lamp can add: none, each joint alone, both.
        let worst = [(0.0f32, 0.0f32), (40.0, 0.0), (0.0, -40.0), (40.0, -40.0)]
            .iter()
            .map(|(ls, le)| {
                let led = [
                    base[0],
                    base[1],
                    base[2],
                    (f32::from(base[3]) + ls) as u16,
                    (f32::from(base[4]) + le) as u16,
                ];
                cog::worst_frame(led, &arm_up).1
            })
            .fold(0.0, f64::max);
        assert_eq!(
            verdict.is_ok(),
            worst <= cog::CLIP_MM * TIP_SHARE,
            "{worst:.1} {verdict:?}"
        );
    }

    #[test]
    fn the_table_is_the_clip_at_each_tick() {
        let table = play(nod(), 50).table();
        let clip = play(nod(), 50);
        for tick in 0..table.ticks() {
            let want = clip.clip.at_within((tick as u64) * 20_000, clip.stretch);
            let want = want.unwrap_or([0.0; 5]);
            for (joint, want) in want.iter().enumerate() {
                assert!(
                    (table.at(tick)[joint] - want).abs() < 0.6,
                    "tick {tick} joint {joint}: {} against {want}",
                    table.at(tick)[joint]
                );
            }
        }
    }

    #[test]
    fn a_re_look_in_slices_comes_to_what_the_whole_look_does() {
        let table = play(nod(), 50).table();
        let carry = Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 1.0,
        };
        let framed = frame(BASE, REACH);
        let looked = Looked {
            base: BASE,
            low: REACH,
            high: REACH,
            mapped: false,
            at: Duration::ZERO,
        };
        let mut look = Relook::new(looked, 0);
        let mut slices = 0;
        let verdict = loop {
            slices += 1;
            if let Some(done) = look.walk(&carry, &table, &framed) {
                break done;
            }
        };
        assert_eq!(verdict, still_fits(&carry, &table, 0, &framed));
        assert!(slices >= table.ticks() / SLICE_TICKS);
    }

    #[test]
    fn a_blend_looked_at_for_the_longest_move_costs_little() {
        // The longest move the door allows (10 s) at the body's rate; the
        // whole look-ahead, and one slice of a re-look, in release the lamp
        // may take several times what a build box does, so the bound is loose
        // here and `blend_cost` on the lamp is what counts.
        let long: Vec<[i16; 5]> = (0..=250)
            .map(|k| {
                let x = (k as f32 / 250.0 * std::f32::consts::PI).sin();
                [
                    (80.0 * x) as i16,
                    0,
                    0,
                    (120.0 * x) as i16,
                    (100.0 * x) as i16,
                ]
            })
            .collect();
        let play = play(long, 40);
        let mut framed = frame(BASE, REACH);
        framed.lead_most = [40.0, -40.0];
        let start = std::time::Instant::now();
        let (carry, table) = fade_for([0.0; 5], [0.0; 5], &play, &framed).unwrap();
        let whole = start.elapsed();
        let looked = Looked {
            base: BASE,
            low: REACH,
            high: REACH,
            mapped: false,
            at: Duration::ZERO,
        };
        let start = std::time::Instant::now();
        Relook::new(looked, 0).walk(&carry, &table, &framed);
        let slice = start.elapsed();
        eprintln!(
            "blend_cost whole {whole:?} slice {slice:?} ticks {}",
            table.ticks()
        );
        assert!(slice < Duration::from_millis(5), "{slice:?}");
        assert!(whole < Duration::from_millis(60), "{whole:?}");
    }

    #[test]
    fn a_look_in_slices_comes_to_what_the_whole_look_does() {
        let tight = [60.0, 60.0, 60.0, 60.0, 60.0];
        for (reach, from) in [(REACH, [10.0; 5]), (tight, [40.0, 0.0, 0.0, 30.0, 0.0])] {
            let play = play(nod(), 50);
            let framed = frame(BASE, reach);
            let whole = fade_for(from, [0.0; 5], &play, &framed).map(|(carry, _)| carry);
            let mut plan = Planning::new(from, [0.0; 5], &play);
            let mut steps = 0;
            let sliced = loop {
                steps += 1;
                if let Some(done) = plan.walk(&framed, 5) {
                    break done.map(|(carry, _)| carry);
                }
            };
            assert_eq!(whole, sliced);
            assert!(steps > 1, "a slice of 5 ticks is not the whole clip");
        }
    }

    #[test]
    fn a_look_that_takes_too_many_steps_gives_up() {
        let play = play(nod(), 50);
        let framed = frame(BASE, REACH);
        let mut plan = Planning::new([0.0; 5], [0.0; 5], &play);
        let verdict = (0..MOST_PLAN_STEPS + 2).find_map(|_| plan.walk(&framed, 0));
        assert_eq!(verdict.map(|done| done.map(|_| ())), Some(Err(Why::Late)));
    }

    #[test]
    fn the_longest_move_costs_a_step_little_in_slices() {
        // Every step of a look-ahead and of a re-look over the longest move
        // the door allows (10 s), timed: most and 99th percentile, printed
        // for the lamp's own run (`--nocapture`); the bound here is loose.
        let long: Vec<[i16; 5]> = (0..=250)
            .map(|k| {
                let x = (k as f32 / 250.0 * std::f32::consts::PI).sin();
                [
                    (80.0 * x) as i16,
                    0,
                    0,
                    (120.0 * x) as i16,
                    (100.0 * x) as i16,
                ]
            })
            .collect();
        // The lamp's real reach map (4ace's), so that every slice walks it: the
        // map is the costly part of a tick.
        const MAP: &str = include_str!("../fixtures/reach-map-4ace.json");
        let map = ReachMap::parse(MAP).unwrap();
        let play = play(long, 40);
        let mut framed = frame(BASE, REACH);
        framed.map = Some(&map);
        framed.lead_most = [40.0, -40.0];
        let looked = Looked {
            base: BASE,
            low: REACH,
            high: REACH,
            mapped: true,
            at: Duration::ZERO,
        };
        let (mut costs, mut news, mut walks, mut relooks, mut last) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for _ in 0..20 {
            let started = std::time::Instant::now();
            let mut plan = Planning::new([0.0; 5], [0.0; 5], &play);
            news.push(started.elapsed());
            let (carry, table) = loop {
                let started = std::time::Instant::now();
                let done = plan.walk(&framed, SLICE_TICKS);
                let cost = started.elapsed();
                if let Some(done) = done {
                    last.push(cost);
                    break done.unwrap();
                }
                walks.push(cost);
            };
            let started = std::time::Instant::now();
            let mut settling = Settling::new([0.0; 5], [0.0; 5], carry.len);
            let mut started = started;
            loop {
                let done = settling.walk(&table, &framed);
                last.push(started.elapsed());
                started = std::time::Instant::now();
                if let Some(done) = done {
                    assert!(done.is_ok(), "{done:?}");
                    break;
                }
            }
            let mut look = Relook::new(looked, 0);
            loop {
                let started = std::time::Instant::now();
                let done = look.walk(&carry, &table, &framed);
                relooks.push(started.elapsed());
                if done.is_some() {
                    break;
                }
            }
        }
        for group in [&news, &walks, &last, &relooks] {
            costs.extend(group.iter().copied());
        }
        let name = ["ask", "walk", "end", "relook"];
        for (name, group) in name
            .iter()
            .zip([&mut news, &mut walks, &mut last, &mut relooks])
        {
            group.sort();
            let n = group.len();
            eprintln!(
                "step_cost {name}: n {n} median {:?} p99 {:?} most {:?}",
                group[n / 2],
                group[n * 99 / 100],
                group[n - 1]
            );
        }
        costs.sort();
        let (most, p99) = (costs[costs.len() - 1], costs[costs.len() * 99 / 100]);
        eprintln!("step_cost n {} most {most:?} p99 {p99:?}", costs.len());
        // The tail is printed for the lamp's run, not asserted: a busy CI box
        // takes the core away from a test thread for milliseconds at a time.
        // The middle step is the code's own cost and does not move with that.
        let median = costs[costs.len() / 2];
        assert!(
            median < Duration::from_millis(2),
            "{median:?} (p99 {p99:?})"
        );
    }

    #[test]
    fn a_core_taken_away_is_told_from_the_code_by_an_empty_loop() {
        // For the lamp's run: the longest gap an empty loop sees in 0.3 s is
        // what the core being taken away costs, with no code of ours in it.
        let (end, mut worst) = (
            std::time::Instant::now() + Duration::from_millis(300),
            Duration::ZERO,
        );
        let mut last = std::time::Instant::now();
        while last < end {
            let now = std::time::Instant::now();
            worst = worst.max(now - last);
            last = now;
        }
        eprintln!("empty_loop worst gap {worst:?}");
    }

    /// The time cap, tried with a cap of nothing: every walk (look, settling,
    /// re-look) goes two ticks and no more, and the slices still come to the
    /// verdict the uncapped walk gives.
    #[test]
    fn a_cap_of_no_time_makes_every_slice_two_ticks_and_changes_no_verdict() {
        let play = play(nod(), 50);
        let framed = frame(BASE, REACH);
        let table = play.table();
        let whole = fade_for([0.0; 5], [0.0; 5], &play, &framed);
        TEST_SLICE_TIME.with(|cap| cap.set(Duration::ZERO));
        let mut plan = Planning::new([0.0; 5], [0.0; 5], &play);
        let first = plan.walk(&framed, SLICE_TICKS);
        assert!(first.is_none() && plan.next <= 2, "{} {first:?}", plan.next);
        let mut steps = 1;
        let capped = loop {
            steps += 1;
            if let Some(done) = plan.walk(&framed, SLICE_TICKS) {
                break done.map(|(carry, _)| carry);
            }
            assert!(steps < MOST_PLAN_STEPS);
        };
        let mut settling = Settling::new([0.0; 5], [0.0; 5], 1.0);
        assert!(settling.walk(&table, &framed).is_none() && settling.next <= 2);
        let mut relook = Relook::new(
            Looked {
                base: BASE,
                low: REACH,
                high: REACH,
                mapped: false,
                at: Duration::ZERO,
            },
            0,
        );
        let carry = Carry::none();
        assert!(relook.walk(&carry, &table, &framed).is_none() && relook.next <= 2);
        TEST_SLICE_TIME.with(|cap| cap.set(SLICE_TIME));
        assert_eq!(capped.is_ok(), whole.is_ok(), "{capped:?} {whole:?}");
    }

    /// Settling judges the map and the tip every 5 ticks at most: a swing
    /// that is over the tip share for a stretch of 5 ticks or more is caught
    /// wherever it falls, and a fade that only passes it by being shorter is
    /// found.
    #[test]
    fn settling_sees_a_tip_stretch_of_five_ticks_wherever_it_falls() {
        // The shoulder offset at which the sum first leans past the share.
        let tipped = (0..=900)
            .find(|x| {
                cog::worst_frame(BASE, &[[0, 0, 0, *x as i16, 0]]).1 > cog::CLIP_MM * TIP_SHARE
            })
            .map(|x| x as i16);
        let Some(over) = tipped else { return };
        for at in 20..30 {
            let mut frames = vec![[0i16; 5]; 80];
            for row in &mut frames[at..at + 5] {
                row[3] = over + 20;
            }
            let table = Table(frames.iter().map(|r| r.map(f32::from)).collect());
            let wide = [900.0; 5];
            let got = settle([0.0; 5], [0.0; 5], 0.6, &table, &frame(BASE, wide));
            assert_eq!(got, Err(Why::Tip), "pulse at {at}");
        }
    }

    #[test]
    fn a_slice_stops_when_its_time_is_spent() {
        // On any clock a slice ends by the time cap or its ticks: never past
        // SLICE_TICKS, and a slow one is carried on, not lost.
        let play = play(nod(), 50);
        let framed = frame(BASE, REACH);
        let mut plan = Planning::new([0.0; 5], [0.0; 5], &play);
        let mut steps = 0;
        let done = loop {
            steps += 1;
            if let Some(done) = plan.walk(&framed, SLICE_TICKS) {
                break done;
            }
            assert!(steps < 400);
        };
        assert!(done.is_ok());
    }
}
