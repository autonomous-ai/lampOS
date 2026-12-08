//! While the lamp has an answer in hand for someone, that person comes first
//! (`LAMP_ASKER_FIRST=on`, #829).
//!
//! Why: on lamp-4ace on 2026-10-16 at 14:21, in the busy office after
//! lunch, "Hey Lamp, I got the job today!" was answered by nothing for
//! 4.7 s, and then "¿Qué?" from across the room was taken as a new request
//! and replaced it (`user_interrupted`). The busy room's floor hold keeps
//! the turn for only 1.8 s after the asker stops. A person who has been
//! asked something goes on with whoever asked it, and leaves the talk
//! across the room alone.
//!
//! **The rule.** While an answer is awaited, the asker's speech has ended
//! and the lamp is not sounding, for at most [`KEEPS_FOR_US`] after the
//! asker stopped, new speech takes the turn only if it is about as loud at
//! the microphone as the asker was: no more than [`MARGIN`] under the
//! middle of the asker's own speech blocks. Quieter than that, it is
//! someone else's talk: it takes no turn, and the lamp keeps the answer.
//! The lamp's name heard (`name/rising`) still takes the turn. Over the
//! lamp's own voice nothing changes: talk from across the room is mostly
//! cancelled with the echo there, and the duplex rule judges what is left.
//!
//! - **The asker's level** is the middle of their own turn's speech blocks
//!   while they said it, none within [`ECHO_TAIL_US`] of the lamp's sound,
//!   so neither the lamp's echo nor talk before the turn counts (the
//!   reviewer on #1092: the median of every speech block in the last 8 s
//!   had both).
//! - **New speech is judged on its own blocks**, from its own start, never
//!   on talk just before it. Speech well under the asker waits as long as
//!   its candidate can (until its deadline, its oldest block's read
//!   history, or its end is near), kept as it is: nothing of it is thrown
//!   away, so if it then takes the turn (the name came, or louder speech)
//!   it begins at its start. On the reviewer's probe on #1092 an asker's follow-up
//!   that opened softly ("um, and…") lost 0.4 s of its start, and the asker
//!   just after someone across the room lost 0.22 s, because a judgement
//!   at 60 ms over the last half second cleared them. While the rule waits
//!   on speech, the answer's first block waits for its judgement, no later
//!   than its last chance, so it is judged in the clear: kept then, it is
//!   let go and the answer plays (left to the duplex rule, it was admitted
//!   a block into the answer and replaced it; judged over the answer's
//!   start, the asker's soft "um" was let go on that alone).
//! - **It ends** [`KEEPS_FOR_US`] after the asker stopped, played or not:
//!   an answer held back never plays, and a person who took their question
//!   back ("never mind") is heard again then. A line it kept is kept until
//!   it pauses ([`LINE_PAUSE_US`]), so it never takes the turn halfway,
//!   for at most [`LINE_MOST_US`] past the 5 s.
//! - **Off, record or on** ([`Mode`]): `record` judges and writes the same
//!   record but never keeps the turn, so the margin can be set from the
//!   lamp's own levels before the rule acts (the first builder at 21:35).
//!
//! Levels are on the face's scale (`ring_face::level_of`): 0 is -48 dBFS
//! or under, 255 is -14 dBFS or over, 7.5 to a decibel.

use std::collections::VecDeque;

/// Where the coordinator reads whether the rule is applied: `on`, or
/// `record` to judge without acting.
pub const ENVIRONMENT: &str = "LAMP_ASKER_FIRST";

/// How much quieter than the asker new speech may be and still take the
/// turn: 6 dB. Not yet measured on the voice's microphone: a start from
/// the room microphone's rises in `docs/ears.md`, 19.5 to 26.5 dB for
/// people at the desk and 9.8 to 15.1 dB for people farther off. Those
/// ranges overlap (desk talk to someone else, 14.7 to 23.5 dB), which is
/// why `record` comes first.
pub const MARGIN: u8 = 45;

/// The rule holds this long after the asker's speech ended, and no longer.
/// On lamp-4ace at 14:21 the sound from across the room came 4.7 s after
/// the asker, with the answer still not begun. The busy room's floor hold
/// stops at 1.8 s for the same reason this does: an answer that never
/// plays must not leave the lamp deaf to the people at it.
pub const KEEPS_FOR_US: u64 = 5_000_000;

/// A line the rule kept goes on being kept until it pauses this long, past
/// [`KEEPS_FOR_US`] too: someone who is ignoring a sentence doesn't start
/// listening halfway through it. On the reviewer's probe on #1092 a line
/// across the room begun 4.7 s after the asker was kept at its start, and
/// its next candidate took the turn at 5 s, 0.29 s into it.
pub const LINE_PAUSE_US: u64 = 300_000;

/// A kept line keeps the rule at most this long past [`KEEPS_FOR_US`], and
/// then it ends though the line goes on: steady talk across the room that
/// never pauses for 0.3 s would otherwise keep it with no end (the first
/// builder on #1092). A line begun near the 5 s has 2 s more to end; the
/// rule never holds past 7 s after the asker stopped.
pub const LINE_MOST_US: u64 = 2_000_000;

/// Fewer speech blocks than this say nothing of a level: as many as begin
/// an utterance.
pub const ENOUGH_BLOCKS: usize = 6;

/// A speech block this soon after the lamp's sound may be its echo, and is
/// not the asker's level.
pub const ECHO_TAIL_US: u64 = 300_000;

/// Speech blocks kept, at most: four seconds' worth for each of the two.
const MOST_BLOCKS: usize = 400;

/// What the environment asks of the rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    /// Judge and record, never keep the turn.
    Record,
    On,
}

impl Mode {
    pub fn from_environment() -> Self {
        Self::from(std::env::var(ENVIRONMENT).ok().as_deref())
    }

    fn from(value: Option<&str>) -> Self {
        match value {
            Some("on") => Self::On,
            Some("record") => Self::Record,
            _ => Self::Off,
        }
    }

    pub fn applies(self) -> bool {
        self != Self::Off
    }
}

/// The asker's level and what has been heard since their speech ended.
#[derive(Debug, Default)]
pub struct AskerFirst {
    /// The turn being said and its own speech levels, away from the lamp's
    /// sound.
    asking: Option<(u64, VecDeque<u8>)>,
    asker: Option<Asker>,
    /// Speech blocks heard since, with when each was read.
    since: VecDeque<(u64, u8)>,
    /// The lamp's name was heard beginning after the asker's speech ended.
    named: bool,
    /// The turn the rule last kept, so that it is said once.
    kept: Option<u64>,
    /// The newest speech block of a line the rule kept, while it goes on.
    line_us: Option<u64>,
    /// Allocated only when the record-mode caller enables observations.
    observer: Option<Box<ObserverState>>,
}

#[derive(Clone, Copy, Debug)]
struct Asker {
    turn: u64,
    level: u8,
    ended_at_us: u64,
}

/// What the rule kept the turn for: the asker's level, the new speech's
/// middle and upper tenth, and how many of its blocks were judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub asker: u8,
    pub heard: u8,
    pub upper: u8,
    pub blocks: usize,
}

/// How loud new speech has been against the asker: the asker's level, the
/// speech's middle and upper tenth, and how many of its blocks were heard
/// (`motion_voice`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub asker: u8,
    pub heard: u8,
    pub upper: u8,
    pub blocks: usize,
}

/// What becomes of new speech while an answer is awaited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judgement {
    /// It takes the turn, as without the rule.
    Take,
    /// Too little of it yet: it waits, kept as it is.
    Wait,
    /// Well under the asker: it takes no turn.
    Keep(Kept),
}

/// The exact branch selected by the original rule, in its original order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    MissingBaseline,
    WrongTurn,
    Named,
    HoldExpired,
    InsufficientBlocksLastChance,
    InsufficientBlocksWait,
    WithinMargin,
    QuieterWait,
    QuieterKeep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservedResult {
    Take,
    Wait,
    Keep,
}

/// Diagnostic validity is separate from the decision branch. In particular,
/// an invalid baseline still retains the statistics that were available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BaselineStatus {
    Missing,
    Untracked,
    WrongTurn,
    MissingAsking,
    AskingTurnMismatch,
    InsufficientBlocks,
    Valid,
}

/// Exact u8 order statistics of retained blocks, including saturated endpoints.
/// An empty, observed collection has count zero and null quantiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LevelStatistics {
    pub count: usize,
    pub median: Option<u8>,
    pub p90: Option<u8>,
    pub capacity: usize,
    pub at_capacity: bool,
    pub saturated_low: usize,
    pub saturated_high: usize,
}

impl LevelStatistics {
    fn of(levels: impl Iterator<Item = u8>) -> Self {
        // Both callers scan rings bounded by MOST_BLOCKS. No sorting vector
        // or extra heap allocation is needed for the observer.
        let mut bins = [0usize; 256];
        let mut count = 0;
        for level in levels {
            bins[usize::from(level)] += 1;
            count += 1;
        }
        let mut seen = 0;
        let mut median = None;
        let mut p90 = None;
        for (level, n) in bins.iter().enumerate() {
            seen += n;
            if median.is_none() && seen > count / 2 {
                median = Some(level as u8);
            }
            if p90.is_none() && seen > count * 9 / 10 {
                p90 = Some(level as u8);
            }
        }
        Self {
            count,
            median,
            p90,
            capacity: MOST_BLOCKS,
            at_capacity: count == MOST_BLOCKS,
            saturated_low: bins[0],
            saturated_high: bins[255],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct FrameIdentity {
    pub frame_sequence: u64,
    pub read_us: u64,
}

/// Snapshot at asked(), including wrong-turn or insufficient asking data.
/// Bounds describe the first and last retained entries, not capture continuity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BaselineObservation {
    pub turn: u64,
    pub asking_turn: Option<u64>,
    pub ended_at_us: u64,
    pub statistics: Option<LevelStatistics>,
    pub asking_evictions: Option<u64>,
    pub first: Option<FrameIdentity>,
    pub last: Option<FrameIdentity>,
    pub identities_complete: bool,
}

/// Numeric snapshot of this evaluation, not a counterfactual replay of On.
/// Only Record callers should request it. Available early-exit statistics are
/// descriptive; level_evaluated says whether the level comparison was reached.
/// Missing data stays None (JSON null), including untracked eviction history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Observation {
    pub reason: Reason,
    pub result: ObservedResult,
    pub baseline_status: BaselineStatus,
    pub baseline: Option<BaselineObservation>,
    pub baseline_turn: Option<u64>,
    pub baseline_level: Option<u8>,
    pub candidate: Option<LevelStatistics>,
    pub since_retained: usize,
    pub since_evictions: Option<u64>,
    /// Conservative overlap with evicted read-time bounds; not proof of a gap.
    pub candidate_may_be_truncated: Option<bool>,
    pub turn: u64,
    pub from_us: u64,
    pub now_us: u64,
    pub ended_at_us: Option<u64>,
    pub elapsed_us: Option<u64>,
    pub last_chance: bool,
    pub named: bool,
    pub line_us: Option<u64>,
    pub in_line: Option<bool>,
    pub margin: u8,
    pub threshold: Option<u8>,
    pub level_evaluated: bool,
}

#[derive(Debug)]
struct ObserverState {
    asking_turn: Option<u64>,
    // Record-only storage; exact retained identity bounds after ring eviction.
    identities: [Option<FrameIdentity>; MOST_BLOCKS],
    next_identity: usize,
    identity_count: usize,
    asking_evictions: Option<u64>,
    baseline: Option<BaselineObservation>,
    since_evictions: Option<u64>,
    evicted_bounds: Option<(u64, u64)>,
}

impl Default for ObserverState {
    fn default() -> Self {
        Self {
            asking_turn: None,
            identities: [None; MOST_BLOCKS],
            next_identity: 0,
            identity_count: 0,
            asking_evictions: Some(0),
            baseline: None,
            since_evictions: Some(0),
            evicted_bounds: None,
        }
    }
}

impl ObserverState {
    fn asking(&mut self, turn: u64, identity: Option<FrameIdentity>) {
        if self.asking_turn != Some(turn) {
            self.asking_turn = Some(turn);
            self.next_identity = 0;
            self.identity_count = 0;
            self.asking_evictions = Some(0);
            self.identities.fill(None);
        }
        if self.identity_count == MOST_BLOCKS {
            self.asking_evictions = self.asking_evictions.map(|n| n.saturating_add(1));
        } else {
            self.identity_count += 1;
        }
        self.identities[self.next_identity] = identity;
        self.next_identity = (self.next_identity + 1) % MOST_BLOCKS;
    }

    fn snapshot(
        &self,
        turn: u64,
        ended_at_us: u64,
        asking: Option<&(u64, VecDeque<u8>)>,
    ) -> BaselineObservation {
        let first_index = if self.identity_count == MOST_BLOCKS {
            self.next_identity
        } else {
            0
        };
        let last_index = (self.next_identity + MOST_BLOCKS - 1) % MOST_BLOCKS;
        BaselineObservation {
            turn,
            asking_turn: asking.map(|(of, _)| *of),
            ended_at_us,
            statistics: asking.map(|(_, levels)| LevelStatistics::of(levels.iter().copied())),
            asking_evictions: asking.and(self.asking_evictions),
            first: (self.identity_count > 0)
                .then(|| self.identities[first_index])
                .flatten(),
            last: (self.identity_count > 0)
                .then(|| self.identities[last_index])
                .flatten(),
            identities_complete: self.identity_count > 0
                && self.identities.iter().filter(|id| id.is_some()).count() == self.identity_count,
        }
    }
}

/// A level on the face's scale in dBFS: 0 is -48 dBFS, 7.5 to a decibel.
pub fn level_db(level: u8) -> f32 {
    -48.0 + f32::from(level) / 7.5
}

fn median(mut levels: Vec<u8>) -> u8 {
    levels.sort_unstable();
    levels[levels.len() / 2]
}

/// The middle and the upper tenth of nonempty `levels`.
fn middle_and_upper(mut levels: Vec<u8>) -> (u8, u8) {
    levels.sort_unstable();
    (levels[levels.len() / 2], levels[levels.len() * 9 / 10])
}

impl AskerFirst {
    /// Enable diagnostic retention before Record starts collecting a baseline.
    /// Late enabling preserves unknown history as None. Off/On callers need
    /// neither this method nor asking_at/judge_observed.
    pub fn enable_observation(&mut self) {
        if self.observer.is_some() {
            return;
        }
        let mut observer = Box::<ObserverState>::default();
        if let Some((turn, levels)) = &self.asking {
            observer.asking_turn = Some(*turn);
            observer.identity_count = levels.len();
            observer.next_identity = levels.len() % MOST_BLOCKS;
            observer.asking_evictions = (levels.len() < MOST_BLOCKS).then_some(0);
        }
        // There may already have been evictions, even if since is empty after
        // an unobserved asked(). The next asked() establishes a known epoch.
        observer.since_evictions = None;
        self.observer = Some(observer);
    }

    /// Record a block's original frame sequence/read clock as well as its level.
    pub fn asking_at(&mut self, turn: u64, level: u8, frame_sequence: u64, read_us: u64) {
        self.enable_observation();
        self.asking(turn, level);
        if let Some(observer) = &mut self.observer {
            let index = (observer.next_identity + MOST_BLOCKS - 1) % MOST_BLOCKS;
            observer.identities[index] = Some(FrameIdentity {
                frame_sequence,
                read_us,
            });
        }
    }

    /// A speech block of `turn` at `level`, heard while it is being said,
    /// away from the lamp's sound.
    pub fn asking(&mut self, turn: u64, level: u8) {
        if let Some(observer) = &mut self.observer {
            observer.asking(turn, None);
        }
        match &mut self.asking {
            Some((of, levels)) if *of == turn => {
                if levels.len() == MOST_BLOCKS {
                    levels.pop_front();
                }
                levels.push_back(level);
            }
            _ => self.asking = Some((turn, VecDeque::from([level]))),
        }
    }

    /// `turn`'s speech ended at `ended_at_us`. Its level, the middle of its
    /// own speech blocks, if enough were heard; with too few, nothing is
    /// judged against it.
    pub fn asked(&mut self, turn: u64, ended_at_us: u64) -> Option<u8> {
        if let Some(observer) = &mut self.observer {
            observer.baseline = Some(observer.snapshot(turn, ended_at_us, self.asking.as_ref()));
            observer.asking_turn = None;
            observer.identity_count = 0;
            observer.next_identity = 0;
            observer.identities.fill(None);
            observer.asking_evictions = Some(0);
            observer.since_evictions = Some(0);
            observer.evicted_bounds = None;
        }
        let level = match self.asking.take() {
            Some((of, levels)) if of == turn && levels.len() >= ENOUGH_BLOCKS => {
                Some(median(levels.into_iter().collect()))
            }
            _ => None,
        };
        self.asker = level.map(|level| Asker {
            turn,
            level,
            ended_at_us,
        });
        self.since.clear();
        self.named = false;
        self.line_us = None;
        level
    }

    /// The level of `turn`'s asker, the middle of their own speech blocks,
    /// when it was measured for that turn ([`Self::asked`]); `None` for
    /// another turn's or none.
    pub fn level_of(&self, turn: u64) -> Option<u8> {
        self.asker
            .filter(|asker| asker.turn == turn)
            .map(|asker| asker.level)
    }

    /// A speech block heard, at `level`, while an answer is awaited with
    /// the lamp silent.
    pub fn heard(&mut self, at_us: u64, level: u8) {
        if self.asker.is_none_or(|asker| at_us <= asker.ended_at_us) {
            return;
        }
        if self.since.len() == MOST_BLOCKS {
            if let (Some(observer), Some((at, _))) = (&mut self.observer, self.since.front()) {
                observer.since_evictions = observer.since_evictions.map(|n| n.saturating_add(1));
                observer.evicted_bounds = Some(match observer.evicted_bounds {
                    Some((first, last)) => (first.min(*at), last.max(*at)),
                    None => (*at, *at),
                });
            }
            self.since.pop_front();
        }
        self.since.push_back((at_us, level));
        if self
            .line_us
            .is_some_and(|last| at_us.saturating_sub(last) <= LINE_PAUSE_US)
        {
            self.line_us = Some(at_us);
        }
    }

    /// The rule kept new speech at `now_us`: what follows it without a
    /// pause is the same line, and is kept too ([`LINE_PAUSE_US`]).
    pub fn kept_line(&mut self, now_us: u64) {
        self.line_us = Some(now_us);
    }

    /// The lamp's name was heard beginning at `began_us`.
    pub fn named(&mut self, began_us: u64) {
        if self.asker.is_some_and(|asker| began_us > asker.ended_at_us) {
            self.named = true;
        }
    }

    /// What becomes of new speech that began at `from_us`, heard by
    /// `now_us`, while `turn`'s answer is awaited. `last_chance`: its
    /// candidate cannot wait longer, so it is judged on what there is.
    /// Speech whose upper tenth is about as loud as the asker takes the
    /// turn as soon as enough is heard to say so: the asker going on waits
    /// no longer than that, and a soft first word ("um, and…") before their
    /// usual voice does not keep them out. Speech nearly all well under the
    /// asker waits as long as its candidate can, so that the lamp's name
    /// may still come (announced 78 to 639 ms after it begins,
    /// `docs/name.md`), and is kept from the turn only at its last chance.
    pub fn judge(&self, turn: u64, from_us: u64, now_us: u64, last_chance: bool) -> Judgement {
        let Some(asker) = self.asker.filter(|asker| asker.turn == turn) else {
            return Judgement::Take;
        };
        let since_us = now_us.saturating_sub(asker.ended_at_us);
        let in_line = self
            .line_us
            .is_some_and(|last| now_us.saturating_sub(last) <= LINE_PAUSE_US)
            && since_us <= KEEPS_FOR_US + LINE_MOST_US;
        if self.named || (since_us > KEEPS_FOR_US && !in_line) {
            return Judgement::Take;
        }
        let levels: Vec<u8> = self
            .since
            .iter()
            .filter(|(at, _)| *at >= from_us && *at <= now_us)
            .map(|(_, level)| *level)
            .collect();
        let blocks = levels.len();
        if blocks < ENOUGH_BLOCKS {
            return if last_chance {
                Judgement::Take
            } else {
                Judgement::Wait
            };
        }
        let (heard, upper) = middle_and_upper(levels);
        if upper >= asker.level.saturating_sub(MARGIN) {
            Judgement::Take
        } else if !last_chance {
            Judgement::Wait
        } else {
            Judgement::Keep(Kept {
                asker: asker.level,
                heard,
                upper,
                blocks,
            })
        }
    }

    /// Record-only evaluation with the original rule's exact branch precedence.
    /// The bounded candidate scan also runs on early exits, but its statistics
    /// never cause a branch the original judge would not have reached.
    pub fn judge_observed(
        &self,
        turn: u64,
        from_us: u64,
        now_us: u64,
        last_chance: bool,
    ) -> (Judgement, Observation) {
        let baseline = self.observer.as_ref().and_then(|o| o.baseline);
        let matching = self.asker.filter(|asker| asker.turn == turn);
        let baseline_turn = self.asker.map(|a| a.turn).or(baseline.map(|b| b.turn));
        let ended_at_us = self
            .asker
            .map(|a| a.ended_at_us)
            .or(baseline.map(|b| b.ended_at_us));
        let elapsed_us = ended_at_us.map(|end| now_us.saturating_sub(end));
        let in_line = self.asker.map(|asker| {
            self.line_us
                .is_some_and(|last| now_us.saturating_sub(last) <= LINE_PAUSE_US)
                && now_us.saturating_sub(asker.ended_at_us) <= KEEPS_FOR_US + LINE_MOST_US
        });
        let candidate = self.asker.map(|_| {
            LevelStatistics::of(
                self.since
                    .iter()
                    .filter(|(at, _)| *at >= from_us && *at <= now_us)
                    .map(|(_, level)| *level),
            )
        });
        let baseline_status = if baseline_turn.is_some_and(|of| of != turn) {
            BaselineStatus::WrongTurn
        } else if let Some(b) = baseline {
            match (b.asking_turn, b.statistics) {
                (None, _) => BaselineStatus::MissingAsking,
                (Some(of), _) if of != b.turn => BaselineStatus::AskingTurnMismatch,
                (_, Some(stats)) if stats.count < ENOUGH_BLOCKS => {
                    BaselineStatus::InsufficientBlocks
                }
                _ => BaselineStatus::Valid,
            }
        } else if self.asker.is_some() {
            BaselineStatus::Untracked
        } else {
            BaselineStatus::Missing
        };
        let threshold = matching.map(|a| a.level.saturating_sub(MARGIN));
        let (judgement, reason) = match matching {
            None => (
                Judgement::Take,
                if self.asker.is_some() {
                    Reason::WrongTurn
                } else {
                    Reason::MissingBaseline
                },
            ),
            Some(_) if self.named => (Judgement::Take, Reason::Named),
            Some(a)
                if now_us.saturating_sub(a.ended_at_us) > KEEPS_FOR_US && in_line != Some(true) =>
            {
                (Judgement::Take, Reason::HoldExpired)
            }
            Some(a) => {
                // A matching asker always has a candidate collection, even empty.
                let stats = candidate.expect("matching asker has retained statistics");
                if stats.count < ENOUGH_BLOCKS {
                    if last_chance {
                        (Judgement::Take, Reason::InsufficientBlocksLastChance)
                    } else {
                        (Judgement::Wait, Reason::InsufficientBlocksWait)
                    }
                } else {
                    let heard = stats.median.expect("nonempty median");
                    let upper = stats.p90.expect("nonempty p90");
                    if upper >= a.level.saturating_sub(MARGIN) {
                        (Judgement::Take, Reason::WithinMargin)
                    } else if !last_chance {
                        (Judgement::Wait, Reason::QuieterWait)
                    } else {
                        (
                            Judgement::Keep(Kept {
                                asker: a.level,
                                heard,
                                upper,
                                blocks: stats.count,
                            }),
                            Reason::QuieterKeep,
                        )
                    }
                }
            }
        };
        let since_evictions = self.observer.as_ref().and_then(|o| o.since_evictions);
        let candidate_may_be_truncated = since_evictions.map(|_| {
            self.observer
                .as_ref()
                .and_then(|o| o.evicted_bounds)
                .is_some_and(|(first, last)| {
                    from_us <= now_us && first <= now_us && last >= from_us
                })
        });
        let result = match judgement {
            Judgement::Take => ObservedResult::Take,
            Judgement::Wait => ObservedResult::Wait,
            Judgement::Keep(_) => ObservedResult::Keep,
        };
        (
            // The observation never becomes the rule's authority. Preserve
            // the legacy judge even if a future diagnostic reason drifts.
            self.judge(turn, from_us, now_us, last_chance),
            Observation {
                reason,
                result,
                baseline_status,
                baseline,
                baseline_turn,
                baseline_level: self.asker.map(|a| a.level),
                candidate,
                since_retained: self.since.len(),
                since_evictions,
                candidate_may_be_truncated,
                turn,
                from_us,
                now_us,
                ended_at_us,
                elapsed_us,
                last_chance,
                named: self.named,
                line_us: self.line_us,
                in_line,
                margin: MARGIN,
                threshold,
                level_evaluated: matches!(
                    reason,
                    Reason::WithinMargin | Reason::QuieterWait | Reason::QuieterKeep
                ),
            },
        )
    }

    /// How loud the speech that began at `from_us`, heard by `now_us`, has
    /// been against `turn`'s asker: none without the asker's level for that
    /// turn, or with no speech block of its own yet. It judges nothing and
    /// keeps nothing (`motion_voice`, #1712's B).
    pub fn levels_since(&self, turn: u64, from_us: u64, now_us: u64) -> Option<Levels> {
        let asker = self.asker.filter(|asker| asker.turn == turn)?;
        let levels: Vec<u8> = self
            .since
            .iter()
            .filter(|(at, _)| *at >= from_us && *at <= now_us)
            .map(|(_, level)| *level)
            .collect();
        if levels.is_empty() {
            return None;
        }
        let blocks = levels.len();
        let (heard, upper) = middle_and_upper(levels);
        Some(Levels {
            asker: asker.level,
            heard,
            upper,
            blocks,
        })
    }

    /// Whether the rule has not yet said it kept `turn`; after this, it has.
    pub fn first_for(&mut self, turn: u64) -> bool {
        self.kept.replace(turn) != Some(turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000;

    /// Speech blocks every 10 ms from `from_ms`, at `level`.
    fn speech(rule: &mut AskerFirst, from_ms: u64, blocks: u64, level: u8) -> u64 {
        for block in 0..blocks {
            rule.heard((from_ms + block * 10) * MS, level);
        }
        (from_ms + blocks * 10) * MS
    }

    /// The asker said `turn` at `level` for a second, ending at `ended_ms`.
    fn asked(rule: &mut AskerFirst, turn: u64, level: u8, ended_ms: u64) {
        for _ in 0..100 {
            rule.asking(turn, level);
        }
        assert_eq!(rule.asked(turn, ended_ms * MS), Some(level));
    }

    /// `motion_voice`'s reading (#1712's B): the levels of speech begun at
    /// a time against the turn's asker, only its own blocks, judging
    /// nothing; none for another turn, before the asker's level, or with no
    /// block of its own yet.
    #[test]
    fn levels_since_reads_its_own_blocks_against_the_asker() {
        let mut rule = AskerFirst::default();
        assert_eq!(rule.levels_since(1, 0, 10_000 * MS), None);
        asked(&mut rule, 1, 150, 1_000);
        assert_eq!(rule.levels_since(1, 1_100 * MS, 2_000 * MS), None);
        // Room talk before it, then its own blocks.
        speech(&mut rule, 1_100, 10, 60);
        let end = speech(&mut rule, 1_300, 10, 140);
        let levels = rule.levels_since(1, 1_300 * MS, end).unwrap();
        assert_eq!(
            levels,
            Levels {
                asker: 150,
                heard: 140,
                upper: 140,
                blocks: 10
            }
        );
        assert_eq!(rule.levels_since(2, 1_300 * MS, end), None);
        // It judges nothing: the rule's own record is untouched.
        assert!(rule.first_for(1));
    }

    #[test]
    fn on_or_record_switches_it_on() {
        assert_eq!(Mode::from(Some("on")), Mode::On);
        assert_eq!(Mode::from(Some("record")), Mode::Record);
        for value in [None, Some(""), Some("off"), Some("1"), Some("ON")] {
            assert_eq!(Mode::from(value), Mode::Off, "{value:?}");
        }
        assert!(Mode::On.applies() && Mode::Record.applies() && !Mode::Off.applies());
    }

    /// 14:21 on lamp-4ace: the answer to the person at the desk is awaited,
    /// and someone across the room, well under them, says "¿Qué?". It waits
    /// until a quarter of a second of it is heard, then takes no turn. The
    /// asker, as loud as before, takes it as soon as six blocks are heard.
    #[test]
    fn quieter_talk_takes_no_turn_from_the_answer_and_the_asker_still_does() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 7, 180, 1_000);
        let quiet = 180 - MARGIN - 10;
        let now = speech(&mut rule, 2_000, 10, quiet);
        assert_eq!(rule.judge(7, 2_000 * MS, now, false), Judgement::Wait);
        // It waits as long as its candidate can: its name may still come.
        let now = speech(&mut rule, 2_100, 15, quiet);
        assert_eq!(rule.judge(7, 2_000 * MS, now, false), Judgement::Wait);
        // At its last chance, it takes no turn.
        assert_eq!(
            rule.judge(7, 2_000 * MS, now, true),
            Judgement::Keep(Kept {
                asker: 180,
                heard: quiet,
                upper: quiet,
                blocks: 25
            })
        );
        // Only for the turn it was asked in.
        assert_eq!(rule.judge(8, 2_000 * MS, now, false), Judgement::Take);
        // The asker again, a little quieter than before: within the margin,
        // and taken at once.
        let now = speech(&mut rule, 3_000, 6, 180 - MARGIN + 5);
        assert_eq!(rule.judge(7, 3_000 * MS, now, false), Judgement::Take);
    }

    /// The reviewer's probe on #1092: speech is judged on its own blocks.
    /// Someone across the room for half a second, then the asker 0.1 s
    /// later: the asker's own blocks take the turn. And the asker's own
    /// follow-up that opens softly ("um, and…") waits, and is taken once
    /// it is at their level.
    #[test]
    fn new_speech_is_judged_on_its_own_blocks_and_a_soft_start_waits() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 2, 178, 1_000);
        speech(&mut rule, 1_500, 50, 54);
        let now = speech(&mut rule, 2_100, 6, 178);
        assert_eq!(rule.judge(2, 2_100 * MS, now, false), Judgement::Take);
        let mut rule = AskerFirst::default();
        asked(&mut rule, 2, 178, 1_000);
        let now = speech(&mut rule, 2_500, 20, 54);
        assert_eq!(rule.judge(2, 2_500 * MS, now, false), Judgement::Wait);
        // Five blocks at their level make the upper tenth theirs.
        let now = speech(&mut rule, 2_700, 5, 178);
        assert_eq!(rule.judge(2, 2_500 * MS, now, false), Judgement::Take);
    }

    /// The reviewer's P3 on #1092: the asker leaning back from 30 to 60 cm
    /// is about 6 dB down; 8 dB down, they take no turn. That is the rule's
    /// cost.
    #[test]
    fn the_asker_leaning_back_8_db_takes_no_turn() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 3, 178, 1_000);
        let now = speech(&mut rule, 2_000, 30, 178 - 60);
        assert!(matches!(
            rule.judge(3, 2_000 * MS, now, true),
            Judgement::Keep(_)
        ));
    }

    /// Too little heard to judge: it waits, and when its time is up it
    /// takes the turn, as without the rule. Nothing is judged at all past
    /// `KEEPS_FOR_US`, nor with too few of the asker's own blocks.
    #[test]
    fn too_little_heard_waits_and_the_rule_ends_after_its_time() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 3, 200, 1_000);
        // Heard before the asker's speech ended: the asker's own.
        speech(&mut rule, 900, 10, 20);
        assert_eq!(rule.judge(3, 900 * MS, 1_000 * MS, false), Judgement::Wait);
        let now = speech(&mut rule, 1_500, ENOUGH_BLOCKS as u64 - 1, 20);
        assert_eq!(rule.judge(3, 1_500 * MS, now, false), Judgement::Wait);
        assert_eq!(rule.judge(3, 1_500 * MS, now, true), Judgement::Take);
        // At its last chance, enough blocks well under: kept.
        let now = speech(&mut rule, 1_550, 5, 20);
        assert!(matches!(
            rule.judge(3, 1_500 * MS, now, true),
            Judgement::Keep(_)
        ));
        // Past the rule's time, whatever is heard takes the turn.
        let late = 1_000 * MS + KEEPS_FOR_US + MS;
        let now = speech(&mut rule, late / MS, 30, 20);
        assert_eq!(rule.judge(3, late, now, false), Judgement::Take);
        // An asker with too few blocks of their own: no rule.
        let mut rule = AskerFirst::default();
        rule.asking(4, 200);
        assert_eq!(rule.asked(4, 1_000 * MS), None);
        let now = speech(&mut rule, 1_500, 30, 20);
        assert_eq!(rule.judge(4, 1_500 * MS, now, false), Judgement::Take);
    }

    /// The asker's level is their own turn's: blocks of another turn are
    /// not counted.
    #[test]
    fn the_askers_level_is_their_own_turns() {
        let mut rule = AskerFirst::default();
        for _ in 0..50 {
            rule.asking(1, 250);
        }
        for _ in 0..20 {
            rule.asking(2, 120);
        }
        assert_eq!(rule.asked(2, 1_000 * MS), Some(120));
    }

    /// "Lamp, …" said quietly takes the turn: the name heard after the
    /// asker's speech ended. One heard before then counts for nothing.
    #[test]
    fn the_name_said_after_the_asker_takes_the_turn() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 4, 200, 1_000);
        rule.named(900 * MS);
        let now = speech(&mut rule, 1_500, 30, 60);
        assert!(matches!(
            rule.judge(4, 1_500 * MS, now, true),
            Judgement::Keep(_)
        ));
        rule.named(1_510 * MS);
        assert_eq!(rule.judge(4, 1_500 * MS, now, true), Judgement::Take);
        // A new request begins afresh.
        asked(&mut rule, 5, 200, 2_000);
        let now = speech(&mut rule, 2_500, 30, 60);
        assert!(matches!(
            rule.judge(5, 2_500 * MS, now, true),
            Judgement::Keep(_)
        ));
    }

    /// The first builder on #1092: the name is announced 78 to 639 ms after
    /// it begins. A quiet "Lamp, …" waits for it while its candidate can,
    /// and is taken when it comes.
    #[test]
    fn a_quiet_line_waits_for_its_name() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 6, 200, 1_000);
        let now = speech(&mut rule, 2_000, 30, 60);
        assert_eq!(rule.judge(6, 2_000 * MS, now, false), Judgement::Wait);
        rule.named(2_000 * MS + 50 * MS);
        let now = speech(&mut rule, 2_300, 15, 60);
        assert_eq!(rule.judge(6, 2_000 * MS, now, false), Judgement::Take);
    }

    /// The reviewer on #1092: a line kept near the end of the 5 s is kept
    /// until it pauses, and is never taken halfway through; after its
    /// pause, later speech is heard again.
    #[test]
    fn a_kept_line_is_kept_until_it_pauses_past_the_five_seconds() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 9, 178, 1_000);
        // Begun 4.7 s after the asker, kept at its last chance.
        let begin = 1_000 + 4_700;
        let now = speech(&mut rule, begin, 20, 54);
        assert!(matches!(
            rule.judge(9, begin * MS, now, true),
            Judgement::Keep(_)
        ));
        rule.kept_line(now);
        // Its next candidate, past the 5 s, in the same line: kept.
        let next = begin + 210;
        let now = speech(&mut rule, begin + 200, 30, 54);
        assert!(now > 1_000 * MS + KEEPS_FOR_US);
        assert!(matches!(
            rule.judge(9, next * MS, now, true),
            Judgement::Keep(_)
        ));
        // It pauses for half a second; what is said after is heard.
        let after = begin + 1_000;
        let now = speech(&mut rule, after, 20, 54);
        assert_eq!(rule.judge(9, after * MS, now, true), Judgement::Take);
    }

    /// The first builder on #1092: a kept line that never pauses keeps the
    /// rule 2 s past its time, and no longer.
    #[test]
    fn a_kept_line_that_never_pauses_keeps_the_rule_at_most_two_seconds_more() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 9, 178, 1_000);
        let begin = 1_000 + 4_700;
        let now = speech(&mut rule, begin, 20, 54);
        assert!(matches!(
            rule.judge(9, begin * MS, now, true),
            Judgement::Keep(_)
        ));
        rule.kept_line(now);
        // Talk across the room goes on with no pause until 8 s after the
        // asker: still kept at 6.9 s, heard again past 7 s.
        let at_6_9 = speech(&mut rule, begin + 200, 200, 54);
        assert_eq!(at_6_9, (1_000 + 6_900) * MS);
        assert!(matches!(
            rule.judge(9, (1_000 + 6_700) * MS, at_6_9, true),
            Judgement::Keep(_)
        ));
        let at_7_1 = speech(&mut rule, 1_000 + 6_900, 20, 54);
        assert_eq!(
            rule.judge(9, (1_000 + 6_900) * MS, at_7_1, true),
            Judgement::Take
        );
    }

    #[test]
    fn it_says_so_once_a_turn() {
        let mut rule = AskerFirst::default();
        assert!(rule.first_for(1));
        assert!(!rule.first_for(1));
        assert!(rule.first_for(2));
    }

    fn observe(
        rule: &AskerFirst,
        turn: u64,
        from: u64,
        now: u64,
        last: bool,
        reason: Reason,
    ) -> Observation {
        let (judgement, observation) = rule.judge_observed(turn, from, now, last);
        assert_eq!(judgement, rule.judge(turn, from, now, last));
        assert_eq!(observation.reason, reason);
        assert_eq!(
            observation.result,
            match judgement {
                Judgement::Take => ObservedResult::Take,
                Judgement::Wait => ObservedResult::Wait,
                Judgement::Keep(_) => ObservedResult::Keep,
            }
        );
        observation
    }

    #[test]
    fn observed_every_reason_and_early_exit_precedence() {
        let mut rule = AskerFirst::default();
        rule.enable_observation();
        let empty = observe(&rule, 1, 0, 0, false, Reason::MissingBaseline);
        assert_eq!(empty.baseline_status, BaselineStatus::Missing);
        assert_eq!(empty.candidate, None);
        assert_eq!(empty.ended_at_us, None);
        asked(&mut rule, 1, 180, 1_000);
        observe(&rule, 2, 0, 0, false, Reason::WrongTurn);
        let few = observe(
            &rule,
            1,
            2_000 * MS,
            2_000 * MS,
            false,
            Reason::InsufficientBlocksWait,
        );
        assert_eq!(few.candidate.unwrap().count, 0);
        assert_eq!(few.candidate.unwrap().median, None);
        assert!(!few.level_evaluated);
        observe(
            &rule,
            1,
            2_000 * MS,
            2_000 * MS,
            true,
            Reason::InsufficientBlocksLastChance,
        );
        let now = speech(&mut rule, 2_000, 6, 100);
        observe(&rule, 1, 2_000 * MS, now, false, Reason::QuieterWait);
        observe(&rule, 1, 2_000 * MS, now, true, Reason::QuieterKeep);
        let now = speech(&mut rule, 3_000, 6, 135);
        let equal = observe(&rule, 1, 3_000 * MS, now, false, Reason::WithinMargin);
        assert_eq!(equal.threshold, Some(135));
        assert!(equal.level_evaluated);
        let late = 1_000 * MS + KEEPS_FOR_US + 1;
        observe(&rule, 1, late, late, true, Reason::HoldExpired);
        rule.named(2_000 * MS);
        let named = observe(&rule, 1, 2_000 * MS, late, true, Reason::Named);
        assert_eq!(named.candidate.unwrap().count, 12);
        assert!(!named.level_evaluated);
        let wrong = observe(&rule, 2, 2_000 * MS, late, true, Reason::WrongTurn);
        assert_eq!(wrong.baseline_status, BaselineStatus::WrongTurn);
        assert_eq!(wrong.threshold, None);
    }

    #[test]
    fn observed_invalid_baselines_retain_diagnostics_and_nulls() {
        let mut rule = AskerFirst::default();
        rule.enable_observation();
        assert_eq!(rule.asked(1, 100), None);
        let missing = observe(&rule, 1, 100, 200, true, Reason::MissingBaseline);
        assert_eq!(missing.baseline_status, BaselineStatus::MissingAsking);
        assert_eq!(missing.baseline.unwrap().statistics, None);
        assert_eq!(missing.baseline.unwrap().asking_evictions, None);
        assert_eq!(missing.baseline_level, None);
        rule.asking_at(2, 0, 7, 150);
        rule.asking_at(2, 255, 8, 160);
        assert_eq!(rule.asked(2, 170), None);
        // heard() must still reject blocks when the baseline is invalid.
        rule.heard(180, 200);
        let few = observe(&rule, 2, 170, 200, true, Reason::MissingBaseline);
        assert_eq!(few.baseline_status, BaselineStatus::InsufficientBlocks);
        assert_eq!(few.candidate, None);
        let b = few.baseline.unwrap();
        let stats = b.statistics.unwrap();
        assert_eq!(
            (stats.count, stats.median, stats.p90),
            (2, Some(255), Some(255))
        );
        assert_eq!((stats.saturated_low, stats.saturated_high), (1, 1));
        assert_eq!(
            b.first,
            Some(FrameIdentity {
                frame_sequence: 7,
                read_us: 150
            })
        );
        assert_eq!(
            b.last,
            Some(FrameIdentity {
                frame_sequence: 8,
                read_us: 160
            })
        );
        assert!(b.identities_complete);
        for _ in 0..6 {
            rule.asking(3, 150);
        }
        assert_eq!(rule.asked(4, 300), None);
        let mismatch = observe(&rule, 4, 300, 400, false, Reason::MissingBaseline);
        assert_eq!(mismatch.baseline_status, BaselineStatus::AskingTurnMismatch);
        assert_eq!(mismatch.baseline.unwrap().asking_turn, Some(3));
        assert_eq!(
            mismatch.baseline.unwrap().statistics.unwrap().median,
            Some(150)
        );
        assert!(!mismatch.baseline.unwrap().identities_complete);
        // No invalid snapshot is ever used as a level or threshold.
        assert_eq!(mismatch.baseline_level, None);
        assert_eq!(mismatch.threshold, None);
        let json = serde_json::to_value(mismatch).unwrap();
        assert!(json["threshold"].is_null());
        assert!(json["candidate"].is_null());
        assert_eq!(json["reason"], "missing_baseline");
        assert_eq!(json["baseline_status"], "asking_turn_mismatch");
    }

    #[test]
    fn observed_histogram_matches_sorted_order_statistics_at_all_counts() {
        let levels: Vec<u8> = (0..MOST_BLOCKS).map(|i| ((i * 137) % 256) as u8).collect();
        for count in 0..=MOST_BLOCKS {
            let stats = LevelStatistics::of(levels[..count].iter().copied());
            assert_eq!(stats.count, count);
            assert_eq!(stats.capacity, MOST_BLOCKS);
            assert_eq!(stats.at_capacity, count == MOST_BLOCKS);
            assert_eq!(
                stats.saturated_low,
                levels[..count].iter().filter(|v| **v == 0).count()
            );
            assert_eq!(
                stats.saturated_high,
                levels[..count].iter().filter(|v| **v == 255).count()
            );
            if count == 0 {
                assert_eq!((stats.median, stats.p90), (None, None));
            } else {
                let (middle, upper) = middle_and_upper(levels[..count].to_vec());
                assert_eq!((stats.median, stats.p90), (Some(middle), Some(upper)));
            }
        }
    }

    #[test]
    fn observed_retained_bounds_evictions_and_epoch_reset() {
        let mut rule = AskerFirst::default();
        for i in 0..405 {
            rule.asking_at(1, if i % 2 == 0 { 0 } else { 255 }, i, i * 10);
        }
        rule.asked(1, 5_000);
        let (_, observation) = rule.judge_observed(1, 0, 6_000, false);
        let b = observation.baseline.unwrap();
        let stats = b.statistics.unwrap();
        assert_eq!(stats.count, MOST_BLOCKS);
        assert!(stats.at_capacity);
        assert_eq!((stats.saturated_low, stats.saturated_high), (200, 200));
        assert_eq!(b.asking_evictions, Some(5));
        assert_eq!(b.first.unwrap().frame_sequence, 5);
        assert_eq!(b.first.unwrap().read_us, 50);
        assert_eq!(b.last.unwrap().frame_sequence, 404);
        assert!(b.identities_complete);
        for i in 0..410 {
            rule.heard(6_000 + i, if i % 2 == 0 { 0 } else { 255 });
        }
        let (_, all) = rule.judge_observed(1, 6_000, 6_409, true);
        assert_eq!(all.since_retained, MOST_BLOCKS);
        assert_eq!(all.since_evictions, Some(10));
        assert_eq!(all.candidate_may_be_truncated, Some(true));
        let c = all.candidate.unwrap();
        assert_eq!(
            (c.count, c.at_capacity, c.saturated_low, c.saturated_high),
            (400, true, 200, 200)
        );
        let (_, own) = rule.judge_observed(1, 6_010, 6_010, true);
        assert_eq!(own.candidate.unwrap().count, 1);
        assert_eq!(own.candidate.unwrap().median, Some(0));
        assert_eq!(own.candidate_may_be_truncated, Some(false));
        let (_, reversed) = rule.judge_observed(1, 7_000, 6_000, true);
        assert_eq!(reversed.candidate.unwrap().count, 0);
        assert_eq!(reversed.candidate_may_be_truncated, Some(false));
        rule.named(5_001);
        rule.kept_line(6_409);
        rule.asking_at(2, 180, 900, 9_000);
        rule.asked(2, 10_000);
        let (_, reset) = rule.judge_observed(2, 0, 10_001, false);
        assert_eq!(reset.since_evictions, Some(0));
        assert_eq!(reset.since_retained, 0);
        assert_eq!(reset.baseline.unwrap().asking_evictions, Some(0));
        assert_eq!(reset.baseline.unwrap().first.unwrap().frame_sequence, 900);
        assert!(!reset.named);
        assert_eq!(reset.line_us, None);
    }

    #[test]
    fn observed_time_and_margin_boundaries_match_original() {
        let mut rule = AskerFirst::default();
        rule.enable_observation();
        asked(&mut rule, 1, 180, 1_000);
        let end = 1_000 * MS;
        let hold_end = end + KEEPS_FOR_US;
        speech(&mut rule, (hold_end - 60 * MS) / MS, 6, 134);
        observe(&rule, 1, 0, hold_end, true, Reason::QuieterKeep);
        observe(&rule, 1, 0, hold_end + 1, true, Reason::HoldExpired);
        rule.kept_line(hold_end);
        let on_pause = observe(
            &rule,
            1,
            0,
            hold_end + LINE_PAUSE_US,
            true,
            Reason::QuieterKeep,
        );
        assert_eq!(on_pause.in_line, Some(true));
        observe(
            &rule,
            1,
            0,
            hold_end + LINE_PAUSE_US + 1,
            true,
            Reason::HoldExpired,
        );
        let line_end = hold_end + LINE_MOST_US;
        rule.kept_line(line_end);
        observe(&rule, 1, 0, line_end, true, Reason::QuieterKeep);
        observe(&rule, 1, 0, line_end + 1, true, Reason::HoldExpired);
        for baseline in [0, 1, MARGIN - 1, MARGIN, MARGIN + 1, 255] {
            let mut rule = AskerFirst::default();
            asked(&mut rule, 1, baseline, 1_000);
            let now = speech(&mut rule, 2_000, 6, baseline.saturating_sub(MARGIN));
            observe(&rule, 1, 2_000 * MS, now, true, Reason::WithinMargin);
        }
    }

    #[test]
    fn observed_late_enable_marks_unknown_history_and_missing_identities() {
        let mut rule = AskerFirst::default();
        asked(&mut rule, 1, 180, 1_000);
        assert!(rule.observer.is_none());
        let (_, untracked) = rule.judge_observed(1, 0, 0, false);
        assert!(rule.observer.is_none());
        assert_eq!(untracked.baseline_status, BaselineStatus::Untracked);
        assert_eq!(untracked.baseline, None);
        assert_eq!(untracked.since_evictions, None);
        assert_eq!(untracked.candidate_may_be_truncated, None);
        for _ in 0..410 {
            rule.asking(2, 180);
        }
        rule.asking_at(2, 170, 500, 5_000);
        rule.asked(2, 6_000);
        let (_, late) = rule.judge_observed(2, 6_000, 7_000, false);
        let b = late.baseline.unwrap();
        assert_eq!(b.asking_evictions, None);
        assert_eq!(b.first, None);
        assert_eq!(b.last.unwrap().frame_sequence, 500);
        assert!(!b.identities_complete);
        assert_eq!(late.since_evictions, Some(0));
    }

    #[test]
    fn observed_and_legacy_state_transitions_have_exact_judgement_parity() {
        let mut legacy = AskerFirst::default();
        let mut record = AskerFirst::default();
        record.enable_observation();
        for turn in 1..=8 {
            for i in 0..(if turn == 2 { 5 } else { 420 }) {
                let level = ((i * 137 + turn * 31) % 256) as u8;
                legacy.asking(turn, level);
                record.asking_at(turn, level, i, i * 10);
            }
            let end = turn * 10_000_000;
            assert_eq!(legacy.asked(turn, end), record.asked(turn, end));
            for i in 0..430 {
                let at = end + i * 20_000;
                let level = ((i * 53 + turn * 23) % 256) as u8;
                legacy.heard(at, level);
                record.heard(at, level);
                if i == 210 {
                    legacy.kept_line(at);
                    record.kept_line(at);
                }
                if turn % 2 == 0 && i == 300 {
                    legacy.named(at);
                    record.named(at);
                }
                for from in [end, at.saturating_sub(100_000), at, at + 1] {
                    for judged_turn in [turn, turn + 1] {
                        for last in [false, true] {
                            let original = legacy.judge(judged_turn, from, at, last);
                            assert_eq!(record.judge(judged_turn, from, at, last), original);
                            assert_eq!(
                                record.judge_observed(judged_turn, from, at, last).0,
                                original
                            );
                        }
                    }
                }
                assert_eq!(
                    legacy.levels_since(turn, end, at),
                    record.levels_since(turn, end, at)
                );
                assert_eq!(legacy.level_of(turn), record.level_of(turn));
            }
            assert_eq!(legacy.first_for(turn), record.first_for(turn));
            assert_eq!(legacy.first_for(turn), record.first_for(turn));
            assert!(legacy.observer.is_none());
        }
        assert!(std::mem::size_of::<Observation>() <= 1024);
    }
}
