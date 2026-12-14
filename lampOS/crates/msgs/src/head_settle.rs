//! Whether the camera's head has settled, from what the body says of its
//! joints on `body/joint_states` ([`JointState`]): the rule a full look
//! (#836) waits on before its still is taken. The voice takes it for the
//! first `camera/image` frame it keeps for a look (`look_topic`, #10152).
//! First written for the still the eyes made when asked, which is gone
//! (#10152); its tests stay with the eyes (`lamp_eyes::full_look`, which
//! re-exports it), and the eyes' speaking read takes its speeds.
//!
//! The still waits only while the body says the head moves: a head joint
//! turning faster than [`STILL_RADIANS_A_SECOND`], or asked to a place more
//! than [`ASKED_RADIANS`] from where it stands. A head that has not moved
//! since the ask and was not asked to is taken at once, with no fixed wait
//! (#842). Once the head has moved since the ask, a reading slower than
//! [`STILL_RADIANS_A_SECOND`] may be a pause inside the move, so the still
//! waits [`STILL_FOR_US`] with every head joint within [`DRIFT_RADIANS`] of
//! where it stopped, as it also does when the body does not say how fast the
//! joints turn. A reading older than [`FRESH_MS`] is taken as moving. A head
//! that moves again before the frame comes is waited for again. No longer
//! than [`SETTLE_AT_MOST_US`] in all. With no body on the bus the still is
//! taken at once. With movement only ([`head_of`]'s `movement`; once the
//! eyes' `--full-look-movement on`) no joint's distance to its goal counts,
//! and what is waited for is the camera's aim turning ([`aim_speeds`]).
use crate::JointState;
use std::f64::consts::TAU;

/// The joints that move the camera.
pub const HEAD: [&str; 3] = ["base_yaw", "head_pitch", "head_roll"];
/// Six of a servo's 4096 counts a turn: how far a still head may drift.
pub const DRIFT_RADIANS: f64 = 6.0 * TAU / 4_096.0;
/// Two counts in the 80 ms over which the body works out how fast a joint
/// turns: more than a count of jitter, less than a head following a slow
/// move at 50 counts a second.
pub const STILL_RADIANS_A_SECOND: f64 = 25.0 * TAU / 4_096.0;
/// 64 counts: a head joint asked to a place this far from where it stands
/// is about to turn. A resting head stands short of its goal under its own
/// weight: head_roll 7 counts on lamp-4ace (2,051 against 2,044,
/// 2026-10-14), and head_pitch up to 36 counts on lamp-52e6 (30 for 1.4 s,
/// `look-at-name-lamp-52e6-20261014`); a margin under that would wait the
/// whole [`SETTLE_AT_MOST_US`] at rest again (#842). At a move's start the
/// goal leads by about 30 counts or less, so this seldom fires: the speed
/// and the wait after a movement are what catch a turn.
pub const ASKED_RADIANS: f64 = 64.0 * TAU / 4_096.0;
/// Two of the body's 80 ms publish periods: a reading older than this says
/// nothing of the head now and is taken as moving.
pub const FRESH_MS: u64 = 160;
/// How long a head whose speed the body does not say must stay put.
pub const STILL_FOR_US: u64 = 300_000;
pub const SETTLE_AT_MOST_US: u64 = 2_000_000;
/// No still this long after the ask: there is none for it.
pub const GIVE_UP_US: u64 = 2_500_000;

/// What the body says of the head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    /// No body says anything: nothing to wait for.
    Absent,
    Moving,
    /// Not turning as its speed says, and not asked to: taken at once.
    Stopped([f64; 3]),
    /// Speed not said: where each head joint is, to be watched for
    /// [`STILL_FOR_US`].
    Still([f64; 3]),
}

/// [`head_by`] of a reading published at `at_unix_ms`, moving when it is
/// older than [`FRESH_MS`] at `now_unix_ms`.
pub fn head_of(
    joints: &JointState,
    at_unix_ms: u64,
    now_unix_ms: u64,
    movement_only: bool,
) -> Head {
    if now_unix_ms.saturating_sub(at_unix_ms) > FRESH_MS {
        Head::Moving
    } else {
        head_by(joints, movement_only)
    }
}

/// The wall clock in milliseconds since 1970, as the bus stamps a message.
pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The head from what the body says: moving when a head joint turns faster
/// than [`STILL_RADIANS_A_SECOND`] or is asked more than [`ASKED_RADIANS`]
/// from where it stands; stopped when every speed is said and none is.
/// What the body does not say is not waited for, except that a head
/// without speeds is watched for drift ([`Wanted::body`]).
pub fn head(joints: &JointState) -> Head {
    head_by(joints, false)
}

/// [`head`], or with `movement_only` on movement alone: the camera's aim
/// ([`aim_speeds`]) turning faster than [`STILL_RADIANS_A_SECOND`] on any
/// axis, with no goal read.
// ponytail: the arm is judged by its speed only, not by drift, so the one
// reading before the body has a speed misses an arm already moving; watch
// its drift too if a still is ever taken in that first 80 ms.
pub fn head_by(joints: &JointState, movement_only: bool) -> Head {
    let given = |list: &[f64]| list.len() == joints.name.len();
    let (speed, placed) = (given(&joints.velocity), given(&joints.position));
    if movement_only
        && speed
        && aim_speeds(joints)
            .iter()
            .any(|turning| turning.abs() > STILL_RADIANS_A_SECOND)
    {
        return Head::Moving;
    }
    let mut at = [0.0; 3];
    for (index, name) in joints.name.iter().enumerate() {
        let Some(which) = HEAD.iter().position(|head| head == name) else {
            continue;
        };
        if !movement_only && speed && joints.velocity[index].abs() > STILL_RADIANS_A_SECOND {
            return Head::Moving;
        }
        if placed {
            at[which] = joints.position[index];
            if !movement_only
                && given(&joints.commanded)
                && (joints.commanded[index] - at[which]).abs() > ASKED_RADIANS
            {
                return Head::Moving;
            }
        }
    }
    if speed {
        Head::Stopped(at)
    } else {
        Head::Still(at)
    }
}

/// How fast the camera's aim turns, in radians a second: about the base's
/// yaw, the head's roll, and in the arm's plane, where the shoulder, the
/// elbow and head pitch turn about parallel axes, head pitch plus shoulder
/// less elbow. The elbow turns the other way to the shoulder
/// (`robots/lamp/urdf/lamp.urdf`: axes +y and -y), so an arm standing up,
/// both rising at 110 to 175 counts a second on lamp-52e6, carries the head
/// up with its aim turning by their difference: 551 and 474 counts of rise
/// leave head pitch's aim 77 counts off (`look-at-name-lamp-52e6-20261014`,
/// 3.1 to 8.1 s). A joint missing from the reading counts as not turning.
// ponytail: the camera's rise as the arm carries it is not counted. At 0.24 m
// of arm and 160 counts a second it is under a pixel a frame at 1 m and 1024
// across; count it if stills of near things blur while the arm stands up.
pub fn aim_speeds(joints: &JointState) -> [f64; 3] {
    let of = |name: &str| {
        joints
            .name
            .iter()
            .position(|joint| joint == name)
            .and_then(|index| joints.velocity.get(index))
            .copied()
            .unwrap_or(0.0)
    };
    [
        of("base_yaw"),
        of("head_roll"),
        of("head_pitch") + of("shoulder") - of("elbow"),
    ]
}

/// One full look asked for: when the head has settled, and the first frame
/// after that is the still.
#[derive(Debug)]
pub struct Wanted {
    asked_us: u64,
    /// Since when the head has been still, and where it was then.
    still_since: Option<(u64, [f64; 3])>,
    /// Whether the head has moved since the ask: then a stopped reading may
    /// be a pause inside the move, and is watched as still.
    turned: bool,
    /// When it settled, and how many frames there had been by then.
    settled: Option<(u64, u64)>,
}

impl Wanted {
    pub fn new(now_us: u64) -> Self {
        Self {
            asked_us: now_us,
            still_since: None,
            turned: false,
            settled: None,
        }
    }

    /// What the body says of the head now. `frames` is how many frames the
    /// camera has given so far. A head that moves again before the still is
    /// taken is waited for again, until [`SETTLE_AT_MOST_US`].
    pub fn body(&mut self, head: Head, now_us: u64, frames: u64) {
        let capped = now_us.saturating_sub(self.asked_us) >= SETTLE_AT_MOST_US;
        let head = match head {
            Head::Stopped(at) if self.turned => Head::Still(at),
            head => head,
        };
        let mut moved = false;
        let settled = match head {
            Head::Absent | Head::Stopped(_) => true,
            Head::Moving => {
                moved = true;
                false
            }
            Head::Still(at) => {
                // A head that drifts is a head still being turned slowly.
                moved = self.still_since.is_some_and(|(_, was)| {
                    was.iter()
                        .zip(at)
                        .any(|(was, now)| (was - now).abs() > DRIFT_RADIANS)
                });
                if moved {
                    self.still_since = None;
                }
                let (since, _) = *self.still_since.get_or_insert((now_us, at));
                now_us.saturating_sub(since) >= STILL_FOR_US
            }
        };
        if moved {
            self.turned = true;
            if matches!(head, Head::Moving) {
                self.still_since = None;
            }
            if !capped {
                self.settled = None;
            }
        }
        if self.settled.is_none() && (settled || capped) {
            self.settled = Some((now_us, frames));
        }
    }

    /// Whether the newest frame, the `frames`th, is the still: the first
    /// one to come after the head settled.
    pub fn take(&self, frames: u64) -> bool {
        self.settled.is_some_and(|(_, by)| frames > by)
    }

    /// How long the head was waited for, once it settled.
    pub fn waited_us(&self) -> Option<u64> {
        self.settled.map(|(at, _)| at.saturating_sub(self.asked_us))
    }

    pub fn given_up(&self, now_us: u64) -> bool {
        now_us.saturating_sub(self.asked_us) >= GIVE_UP_US
    }
}
