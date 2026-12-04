//! The reach map (#7513): which shoulder, elbow and pitch poses are safe, as a per-lamp file the body only READS.
//!
//! `tools/reach` makes the map (the CAD's parts not touching each other or the table, and V1's anti-tip rule; masses are
//! V1's estimates until a lamp's own are measured). A per-lamp file is the same map with the lamp's `unit` and `frame`:
//! the lamp's counts minus `frame.offset` are the map's counts. This module is the pure part: [`ReachMap::parse`],
//! [`ReachMap::is_safe`], [`ReachMap::limits`] and [`ReachMap::restrict`] answer exactly what `tools/reach/pose-table.json`
//! says (the page guard, the Python port and this module must all give those answers); [`read_trusted`] is the one place
//! that touches the file (read only, `O_NOFOLLOW`, a regular file owned by the trusted uid and writable by no one else).
//! REFUSE-ONLY: the map can hold a goal at the edge of the safe run or not send it; it never widens what the body allows.
//! Nothing here is wired into the body yet (the switch is `LAMP_BODY_REACH_MAP`, off).

use std::path::Path;

/// The joints the map holds, in the order of its axes.
pub const MAPPED: [&str; 3] = ["shoulder", "elbow", "pitch"];

/// A pose in the map's counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub shoulder: f64,
    pub elbow: f64,
    pub pitch: f64,
}

/// What `restrict` says of one goal (degrees, the page's unit: shoulder and elbow from folded, pitch up positive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Restricted {
    /// Sent as asked.
    Sent(f64),
    /// Past the safe run: held at its inside edge (rounded inward to 0.1 deg).
    HeldAtEdge(f64),
    /// From a pose the map calls unsafe, a goal no nearer to safe: not sent, the joint stays where it is.
    RefusedFurther(f64),
}

/// The map's lamp: lamp-4ace's folded arm and head home (counts), from which a pose's degrees are laid out (the page guard's).
const FOLDED_SHOULDER: f64 = 2048.0;
const FOLDED_ELBOW: f64 = 2047.0;
const HEAD_HOME: f64 = 1772.0;
const DEG_A_COUNT: f64 = 360.0 / 4096.0;
/// A map file is a few hundred kilobytes at most; one over this is not one.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug)]
pub struct ReachMap {
    shoulder: Vec<f64>,
    elbow: Vec<f64>,
    pitch: Vec<f64>,
    /// `runs[i][j]`: the safe head pitch runs (counts) at shoulder `i`, elbow `j`.
    runs: Vec<Vec<Vec<(f64, f64)>>>,
    unit: Option<String>,
    offset: Pose,
    /// A version 2 file's `turn` block: the base's yaw and the head's roll per pose (PR 2 of #7513). `None` for a version 1 file.
    turn: Option<TurnTables>,
}

/// Runs of safe counts for one joint at each cell of a turn block's grid: `[shoulder][elbow][pitch]` -> `[(low, high), ...]`.
type TurnRuns = Vec<Vec<Vec<Vec<(f64, f64)>>>>;

/// The base's yaw and the head's roll (counts) of a pose, the two joints the three-joint map does not hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub yaw: f64,
    pub roll: f64,
}

/// A version 2 map's `turn` block (`tools/reach/query5.py --export`): on its own coarser grid of shoulder, elbow and pitch, the safe
/// runs of the base's yaw with the roll at its home, and of the head's roll with the yaw at its home. The two are given apart: the
/// yaw and roll coupling is not in the map (the file's `note` says so).
#[derive(Debug)]
pub struct TurnTables {
    shoulder: Vec<f64>,
    elbow: Vec<f64>,
    pitch: Vec<f64>,
    yaw: Vec<f64>,
    roll: Vec<f64>,
    /// `yaw_runs[i][j][k]`: the safe yaw runs at shoulder `i`, elbow `j`, pitch `k` (the roll at home).
    yaw_runs: TurnRuns,
    /// `roll_runs[i][j][k]`: the safe roll runs there (the yaw at home).
    roll_runs: TurnRuns,
    home: Turn,
}

fn axis_of(value: &serde_json::Value, name: &str) -> Result<Vec<f64>, String> {
    let axis: Vec<f64> = value["axes"][name]
        .as_array()
        .ok_or_else(|| format!("not a reach map: no {name} axis"))?
        .iter()
        .map(|v| {
            v.as_f64()
                .ok_or_else(|| format!("not a reach map: a {name} axis value is not a number"))
        })
        .collect::<Result<_, _>>()?;
    if axis.len() < 2 {
        return Err(format!("not a reach map: the {name} axis is too short"));
    }
    Ok(axis)
}

/// The index of the axis value nearest `value` (the first of equals, as the page guard).
fn nearest(axis: &[f64], value: f64) -> usize {
    let mut at = 0;
    for (i, v) in axis.iter().enumerate().skip(1) {
        if (v - value).abs() < (axis[at] - value).abs() {
            at = i;
        }
    }
    at
}

fn get(pose: Pose, joint: &str) -> f64 {
    match joint {
        "shoulder" => pose.shoulder,
        "elbow" => pose.elbow,
        _ => pose.pitch,
    }
}

fn with(pose: Pose, joint: &str, value: f64) -> Pose {
    match joint {
        "shoulder" => Pose {
            shoulder: value,
            ..pose
        },
        "elbow" => Pose {
            elbow: value,
            ..pose
        },
        _ => Pose {
            pitch: value,
            ..pose
        },
    }
}

/// The map's counts for the joints' degrees (shoulder and elbow from folded, pitch up positive).
fn counts_of(deg: [f64; 3]) -> Pose {
    Pose {
        shoulder: FOLDED_SHOULDER + deg[0] / DEG_A_COUNT,
        elbow: FOLDED_ELBOW + deg[1] / DEG_A_COUNT,
        pitch: HEAD_HOME - deg[2] / DEG_A_COUNT,
    }
}

fn deg_of(joint: &str, counts: f64) -> f64 {
    match joint {
        "pitch" => (HEAD_HOME - counts) * DEG_A_COUNT,
        "shoulder" => (counts - FOLDED_SHOULDER) * DEG_A_COUNT,
        _ => (counts - FOLDED_ELBOW) * DEG_A_COUNT,
    }
}

fn index_of(joint: &str) -> usize {
    MAPPED.iter().position(|name| *name == joint).unwrap_or(2)
}

/// JavaScript's `Math.round` (halves go up), which the page guard's tenths use.
fn round_tenths(value: f64) -> f64 {
    (value * 10.0 + 0.5).floor() / 10.0
}

/// One cell's runs, `[[low, high], ...]`.
fn runs_of(cell: &serde_json::Value) -> Result<Vec<(f64, f64)>, String> {
    let mut out = Vec::new();
    for run in cell.as_array().ok_or("the runs do not fit the axes")? {
        let pair = run
            .as_array()
            .filter(|pair| pair.len() == 2)
            .ok_or("a run is not [low, high]")?;
        match (pair[0].as_f64(), pair[1].as_f64()) {
            (Some(low), Some(high)) => out.push((low, high)),
            _ => return Err("a run is not [low, high]".to_owned()),
        }
    }
    Ok(out)
}

impl TurnTables {
    fn parse(value: &serde_json::Value) -> Result<Self, String> {
        let (shoulder, elbow, pitch, yaw, roll) = (
            axis_of(value, "shoulder")?,
            axis_of(value, "elbow")?,
            axis_of(value, "pitch")?,
            axis_of(value, "yaw")?,
            axis_of(value, "roll")?,
        );
        let table = |name: &str| -> Result<TurnRuns, String> {
            let rows = value[name]
                .as_array()
                .filter(|rows| rows.len() == shoulder.len())
                .ok_or_else(|| format!("the turn's {name} do not fit its axes"))?;
            rows.iter()
                .map(|row| {
                    row.as_array()
                        .filter(|row| row.len() == elbow.len())
                        .ok_or_else(|| format!("the turn's {name} do not fit its axes"))?
                        .iter()
                        .map(|cells| {
                            cells
                                .as_array()
                                .filter(|cells| cells.len() == pitch.len())
                                .ok_or_else(|| format!("the turn's {name} do not fit its axes"))?
                                .iter()
                                .map(runs_of)
                                .collect()
                        })
                        .collect()
                })
                .collect()
        };
        let yaw_runs = table("safe_yaw_runs")?;
        let roll_runs = table("safe_roll_runs")?;
        let home = Turn {
            yaw: value["home"]["yaw"]
                .as_f64()
                .ok_or("the turn has no home yaw")?,
            roll: value["home"]["roll"]
                .as_f64()
                .ok_or("the turn has no home roll")?,
        };
        Ok(Self {
            shoulder,
            elbow,
            pitch,
            yaw,
            roll,
            yaw_runs,
            roll_runs,
            home,
        })
    }

    /// The runs of `joint` at the pose's nearest cell (map counts).
    fn runs(&self, pose: Pose, joint: &str) -> &[(f64, f64)] {
        let (i, j, k) = (
            nearest(&self.shoulder, pose.shoulder),
            nearest(&self.elbow, pose.elbow),
            nearest(&self.pitch, pose.pitch),
        );
        if joint == "yaw" {
            &self.yaw_runs[i][j][k]
        } else {
            &self.roll_runs[i][j][k]
        }
    }

    /// The home the other joint sits at while this one's runs were judged.
    pub fn home(&self) -> Turn {
        self.home
    }

    /// The grid the runs are on, as the axes' first and last values, for a reader that wants to know its coarseness.
    pub fn axes(&self) -> [(&[f64], &str); 5] {
        [
            (&self.shoulder, "shoulder"),
            (&self.elbow, "elbow"),
            (&self.pitch, "pitch"),
            (&self.yaw, "yaw"),
            (&self.roll, "roll"),
        ]
    }
}

impl ReachMap {
    /// Parse a map file's text (the page's JSON). The unit is `None` for the page's own lamp-4ace map.
    pub fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|error| format!("not a reach map: {error}"))?;
        let (shoulder, elbow, pitch) = (
            axis_of(&value, "shoulder")?,
            axis_of(&value, "elbow")?,
            axis_of(&value, "pitch")?,
        );
        let rows = value["safe_pitch_runs"]
            .as_array()
            .ok_or("not a reach map: no safe_pitch_runs")?;
        if rows.len() != shoulder.len() {
            return Err("the runs do not fit the axes".to_owned());
        }
        let mut runs = Vec::with_capacity(rows.len());
        for row in rows {
            let row = row
                .as_array()
                .filter(|row| row.len() == elbow.len())
                .ok_or("the runs do not fit the axes")?;
            let out = row.iter().map(runs_of).collect::<Result<Vec<_>, _>>()?;
            runs.push(out);
        }
        let unit = value["unit"].as_str().map(str::to_owned);
        let off = &value["frame"]["offset"];
        let offset = Pose {
            shoulder: off["shoulder"].as_f64().unwrap_or(0.0),
            elbow: off["elbow"].as_f64().unwrap_or(0.0),
            pitch: off["pitch"].as_f64().unwrap_or(0.0),
        };
        let turn = if value["turn"].is_object() {
            Some(TurnTables::parse(&value["turn"])?)
        } else {
            None
        };
        Ok(Self {
            shoulder,
            elbow,
            pitch,
            runs,
            unit,
            offset,
            turn,
        })
    }

    /// Whether the file holds the base's yaw and the head's roll too (a version 2 file).
    pub fn has_turn(&self) -> bool {
        self.turn.is_some()
    }

    /// Whether the yaw or the roll (lamp counts) is outside the map's safe runs at this pose (lamp counts), `shrink` counts in;
    /// `false` on a version 1 file (the map does not hold them) and `true` on a pose outside the three-joint map itself.
    pub fn turn_outside(&self, lamp: Pose, turn: Turn, shrink: f64) -> bool {
        let Some(tables) = &self.turn else {
            return false;
        };
        let pose = self.to_map_counts(lamp);
        if !self.is_safe(pose, 0.0) {
            return true;
        }
        let inside = |joint: &str, at: f64| {
            tables
                .runs(pose, joint)
                .iter()
                .any(|(low, high)| at >= low + shrink && at <= high - shrink)
        };
        !(inside("yaw", turn.yaw) && inside("roll", turn.roll))
    }

    /// The counts `joint` (`"yaw"` or `"roll"`) may go to at the pose (map counts), `shrink` counts in from each end of the run that holds
    /// it and never past it; `None` on a version 1 file, on a pose the map calls unsafe, or when the joint is outside every run.
    pub fn turn_limits(
        &self,
        pose: Pose,
        turn: Turn,
        joint: &str,
        shrink: f64,
    ) -> Option<(f64, f64)> {
        let tables = self.turn.as_ref()?;
        if !self.is_safe(pose, 0.0) {
            return None;
        }
        let at = if joint == "yaw" { turn.yaw } else { turn.roll };
        let (low, high) = *tables
            .runs(pose, joint)
            .iter()
            .find(|(low, high)| at >= *low && at <= *high)?;
        Some((at.min(low + shrink), at.max(high - shrink)))
    }

    /// The lamp this file is for, if it names one.
    pub fn unit(&self) -> Option<&str> {
        self.unit.as_deref()
    }

    /// Whether this file may be used on `unit`: only the lamp it names (a file with no unit is the page's lamp-4ace map).
    pub fn for_unit(&self, unit: &str) -> bool {
        self.unit.as_deref() == Some(unit)
    }

    /// A lamp's pose (its own counts) in the map's counts: the frame's offset taken off.
    /// The shoulder, elbow and pitch only: a [`Turn`]'s roll and yaw are passed in lamp counts, right while the frame's offset
    /// has no roll or yaw part, as every map's has today (the Reviewer-lead's P3 on #9299).
    pub fn to_map_counts(&self, lamp: Pose) -> Pose {
        Pose {
            shoulder: lamp.shoulder - self.offset.shoulder,
            elbow: lamp.elbow - self.offset.elbow,
            pitch: lamp.pitch - self.offset.pitch,
        }
    }

    fn cell(&self, pose: Pose) -> &[(f64, f64)] {
        &self.runs[nearest(&self.shoulder, pose.shoulder)][nearest(&self.elbow, pose.elbow)]
    }

    fn safe_at(&self, pose: Pose) -> bool {
        pose.pitch >= self.pitch[0]
            && pose.pitch <= self.pitch[self.pitch.len() - 1]
            && self
                .cell(pose)
                .iter()
                .any(|(low, high)| pose.pitch >= *low && pose.pitch <= *high)
    }

    /// Whether the pose (map counts) is a safe grid pose, and still is `shrink` counts away on every mapped axis.
    pub fn is_safe(&self, pose: Pose, shrink: f64) -> bool {
        if !self.safe_at(pose) {
            return false;
        }
        if shrink > 0.0 {
            for joint in MAPPED {
                for sign in [-1.0, 1.0] {
                    if !self.safe_at(with(pose, joint, get(pose, joint) + sign * shrink)) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// The counts `joint` may go to with the others held at `pose`, `shrink` counts in from each end of its run and never past the pose;
    /// `None` when the pose is not safe.
    pub fn limits(&self, pose: Pose, joint: &str, shrink: f64) -> Option<(f64, f64)> {
        if !self.is_safe(pose, 0.0) {
            return None;
        }
        let at = get(pose, joint);
        let (low, high) = if joint == "pitch" {
            // The run of safe pitches at this shoulder and elbow that holds the pitch: the same ends wherever in it the head is.
            *self.cell(pose).iter().find(|(a, b)| at >= *a && at <= *b)?
        } else {
            let axis = if joint == "shoulder" {
                &self.shoulder
            } else {
                &self.elbow
            };
            let safe = |value: f64| self.safe_at(with(pose, joint, value));
            let i = nearest(axis, at);
            if !safe(axis[i]) {
                return Some((at, at));
            }
            let (mut lo, mut hi) = (i, i);
            while lo > 0 && safe(axis[lo - 1]) {
                lo -= 1;
            }
            while hi < axis.len() - 1 && safe(axis[hi + 1]) {
                hi += 1;
            }
            (axis[lo].min(at), axis[hi].max(at))
        };
        Some((at.min(low + shrink), at.max(high - shrink)))
    }

    /// How many counts (the most on any axis) the pose is from a safe grid pose: 0 on a safe one.
    fn distance(&self, pose: Pose) -> f64 {
        if self.is_safe(pose, 0.0) {
            return 0.0;
        }
        let mut best = f64::INFINITY;
        for (i, sh) in self.shoulder.iter().enumerate() {
            for (j, el) in self.elbow.iter().enumerate() {
                let base = (sh - pose.shoulder).abs().max((el - pose.elbow).abs());
                if base >= best {
                    continue;
                }
                for (low, high) in &self.runs[i][j] {
                    let off = if pose.pitch < *low {
                        low - pose.pitch
                    } else if pose.pitch > *high {
                        pose.pitch - high
                    } else {
                        0.0
                    };
                    best = best.min(base.max(off));
                }
            }
        }
        best
    }

    /// How many counts `joint` alone must move, the others held, to reach a safe pose: 0 on a safe one, infinity when no value of it is safe here.
    fn line_distance(&self, pose: Pose, joint: &str) -> f64 {
        if self.is_safe(pose, 0.0) {
            return 0.0;
        }
        if joint == "pitch" {
            return self
                .cell(pose)
                .iter()
                .map(|(low, high)| {
                    if pose.pitch < *low {
                        low - pose.pitch
                    } else {
                        pose.pitch - high
                    }
                })
                .fold(f64::INFINITY, f64::min);
        }
        let axis = if joint == "shoulder" {
            &self.shoulder
        } else {
            &self.elbow
        };
        axis.iter()
            .filter(|v| self.is_safe(with(pose, joint, **v), 0.0))
            .map(|v| (v - get(pose, joint)).abs())
            .fold(f64::INFINITY, f64::min)
    }

    /// The page guard's `restrict`: a goal in degrees for `joint`, the others at their `goals`, the lamp now at `here` (degrees,
    /// `[shoulder, elbow, pitch]`).
    pub fn restrict(
        &self,
        here: [f64; 3],
        goals: [f64; 3],
        joint: &str,
        deg: f64,
        shrink: f64,
    ) -> Restricted {
        if !MAPPED.contains(&joint) || !deg.is_finite() {
            return Restricted::Sent(deg);
        }
        let k = index_of(joint);
        let now = counts_of(here);
        let mut held_deg = goals;
        held_deg[k] = here[k];
        let held = counts_of(held_deg);
        let mut goal_deg = goals;
        goal_deg[k] = deg;
        let goal = counts_of(goal_deg);
        if self.is_safe(held, 0.0) {
            let Some((low, high)) = self.limits(held, joint, shrink) else {
                return Restricted::Sent(deg);
            };
            let (a, b) = {
                let (x, y) = (deg_of(joint, low), deg_of(joint, high));
                (x.min(y), x.max(y))
            };
            if deg >= a && deg <= b {
                return Restricted::Sent(deg);
            }
            // Rounded toward the inside, so the held value is itself inside the range.
            let clamped = if deg > b {
                (b * 10.0).floor() / 10.0
            } else {
                (a * 10.0).ceil() / 10.0
            };
            return Restricted::HeldAtEdge(clamped);
        }
        // The pose is not safe now: only a goal no further from safe than the lamp is. One joint's own way to a safe pose is
        // compared when it has one, else all the joints' together.
        let from_goal = self.line_distance(goal, joint);
        let from_here = self.line_distance(with(held, joint, get(now, joint)), joint);
        let closer = if from_goal.is_finite() && from_here.is_finite() {
            from_goal <= from_here
        } else {
            self.distance(goal) <= self.distance(now)
        };
        if closer {
            Restricted::Sent(deg)
        } else {
            Restricted::RefusedFurther(round_tenths(here[k]))
        }
    }
}

/// The text of the file at `path`, opened read only without following a link, and only when it is a regular file owned by
/// `trusted_uid` (root in the product) that no one else can write.
pub fn read_trusted(path: &Path, trusted_uid: u32) -> Result<String, String> {
    use rustix::fs::{FileType, Mode, OFlags};
    use std::io::Read;
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| {
        if error == rustix::io::Errno::NOENT {
            format!("no reach map {}", path.display())
        } else if error == rustix::io::Errno::LOOP {
            format!("the reach map {} is a link: not followed", path.display())
        } else {
            format!("the reach map is unreadable ({error})")
        }
    })?;
    let stat =
        rustix::fs::fstat(&fd).map_err(|error| format!("the reach map is unreadable ({error})"))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err("the reach map is not a regular file".to_owned());
    }
    if stat.st_uid != trusted_uid {
        return Err(format!(
            "the reach map is owned by uid {}, not by uid {trusted_uid}",
            stat.st_uid
        ));
    }
    if stat.st_mode & 0o022 != 0 {
        return Err("the reach map can be written by someone other than its owner".to_owned());
    }
    if u64::try_from(stat.st_size).map_or(true, |size| size > MAX_BYTES) {
        return Err("the reach map is too large to be one".to_owned());
    }
    let mut text = String::new();
    std::fs::File::from(fd)
        .take(MAX_BYTES)
        .read_to_string(&mut text)
        .map_err(|error| format!("the reach map is unreadable ({error})"))?;
    Ok(text)
}

/// `LAMP_BODY_REACH_MAP=shadow` (#7513): the body reads the lamp's own map and only SAYS, in its journal, when the pose it is about to
/// write is outside the map's safe poses: nothing is held, nothing changes. Off (anything else) is the body as before.
pub const REACH_MAP: &str = "LAMP_BODY_REACH_MAP";
/// The per-lamp file (root's, read only: [`read_trusted`]); `LAMP_BODY_REACH_MAP_FILE` names another.
pub const REACH_MAP_FILE: &str = "LAMP_BODY_REACH_MAP_FILE";
pub const REACH_MAP_PATH: &str = "/var/lib/lampos-body/reach-map.json";
/// Counts the shadow keeps off the map's edges (the page guard's margin).
pub const SHADOW_MARGIN: f64 = 48.0;
/// A pose that went outside is back inside only this many counts farther in, so one riding the edge is said once, not every step.
pub const HYSTERESIS: f64 = 8.0;

/// `LAMP_BODY_REACH_MAP_VIRTUAL=UNIT`, in lamp-control's environment on the virtual lamp only (lamp-sim sets it; no unit does,
/// pinned by lamp-body's `nothing_deployed_passes_a_test_flag`): the door looks for the map as the virtual lamp's body does, naming
/// UNIT (the body's `--unit-id`) in place of the host's name and taking a map owned by its own user (the body's
/// `--reach-map-owner-self on`), still never one anyone else may write. Unset or empty: the host's name and root's file.
pub const REACH_MAP_VIRTUAL: &str = "LAMP_BODY_REACH_MAP_VIRTUAL";

/// Whether the door (lamp-control, which cannot ask the body) finds the map as the body would: [`REACH_MAP`] `on` in its own
/// environment and the lamp's own map file ([`REACH_MAP_FILE`] or [`REACH_MAP_PATH`], root's and read only, [`read_trusted`]) parsing
/// and naming this lamp (its host name, the body's `--unit-id %H`); on the virtual lamp, [`REACH_MAP_VIRTUAL`]'s unit and its own
/// user's file. The body's stand check it cannot make; the body's own gate covers it.
pub fn door_map_guards() -> bool {
    if mode_from(std::env::var(REACH_MAP).ok().as_deref()) != Mode::On {
        return false;
    }
    let path = std::env::var(REACH_MAP_FILE).unwrap_or_else(|_| REACH_MAP_PATH.to_owned());
    let (unit, owner) = match std::env::var(REACH_MAP_VIRTUAL)
        .ok()
        .filter(|unit| !unit.is_empty())
    {
        Some(unit) => (unit, rustix::process::geteuid().as_raw()),
        // The host name as systemd's %H gives it to the body; no /proc (not Linux): no lamp, no map.
        None => match std::fs::read_to_string("/proc/sys/kernel/hostname") {
            Ok(unit) => (unit.trim().to_owned(), 0),
            Err(_) => return false,
        },
    };
    map_names(Path::new(&path), &unit, owner)
}

/// Whether the map at `path`, owned by `owner` and no one else may write, parses and names `unit`.
pub fn map_names(path: &Path, unit: &str, owner: u32) -> bool {
    read_trusted(path, owner)
        .and_then(|text| ReachMap::parse(&text))
        .is_ok_and(|map| map.for_unit(unit))
}

/// What a value of [`REACH_MAP`] asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    /// Says in the journal when the pose to write is outside the map; holds nothing.
    Shadow,
    /// Holds a goal that would put the pose outside it ([`ReachMap::refused`]); says so in the journal as the shadow does.
    On,
}

pub fn mode_from(value: Option<&str>) -> Mode {
    match value {
        Some("shadow") => Mode::Shadow,
        Some("on") => Mode::On,
        _ => Mode::Off,
    }
}

impl ReachMap {
    /// Whether a lamp pose (its own counts) is outside the map's safe poses, [`SHADOW_MARGIN`] counts in.
    pub fn outside(&self, lamp: Pose) -> bool {
        !self.is_safe(self.to_map_counts(lamp), SHADOW_MARGIN)
    }

    /// The pose to write when the map refuses (`goal` and `held` in the lamp's counts): `goal` when it is inside; otherwise the WHOLE pose
    /// where it was last written (`held`), so no joint is frozen while the others go on and nothing jumps on release. When the pose last
    /// written is outside itself (the lamp is outside already: it is never trapped) a goal passes only if it is no farther from the
    /// map's safe poses than that pose is, else `held` (the page guard's rule, `reach-guard.js` `restrict`).
    pub fn refused(&self, goal: Pose, held: Pose) -> Pose {
        if !self.outside(goal) {
            return goal;
        }
        if !self.outside(held) {
            return held;
        }
        if self.distance(self.to_map_counts(goal)) <= self.distance(self.to_map_counts(held)) {
            goal
        } else {
            held
        }
    }

    /// The map for lamp `unit`, or why not: the file names this lamp, and the stand pose is inside it.
    pub fn for_lamp(text: &str, unit: &str, stand: Pose) -> Result<Self, String> {
        let map = Self::parse(text)?;
        if !map.for_unit(unit) {
            return Err(format!(
                "the map names {}, not this lamp ({unit})",
                map.unit().unwrap_or("no lamp")
            ));
        }
        if map.outside(stand) {
            return Err("the lamp's stand pose is not inside the map".to_owned());
        }
        Ok(map)
    }
}

/// The shadow's memory: it speaks on a change, never per step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shadow {
    outside: bool,
}

impl Shadow {
    /// Judges the pose about to be written; `Some(true)` when it has just gone outside the map, `Some(false)` when it is back
    /// inside, `None` when nothing changed.
    pub fn judge(&mut self, map: &ReachMap, pose: Pose) -> Option<bool> {
        // Out as soon as it is outside; back in only HYSTERESIS counts farther in.
        let outside = if self.outside {
            !map.is_safe(map.to_map_counts(pose), SHADOW_MARGIN + HYSTERESIS)
        } else {
            map.outside(pose)
        };
        (outside != self.outside).then(|| {
            self.outside = outside;
            outside
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The map the page uses and the table every reader must answer (`tools/reach`), read from the repository.
    const MAP: &str = include_str!("../../../sdk/js/examples/twin/reach-map-4ace.json");
    const TABLE: &str = include_str!("../../../tools/reach/pose-table.json");
    /// The same map as a version 2 file, with the base's yaw and the head's roll per pose (`query5.py --export`).
    const MAP_V2: &str = include_str!("../../../sdk/js/examples/twin/reach-map-4ace-v2.json");

    fn table() -> Value {
        serde_json::from_str(TABLE).expect("the pose table is JSON")
    }
    fn pose(v: &Value) -> Pose {
        Pose {
            shoulder: v["shoulder"].as_f64().unwrap(),
            elbow: v["elbow"].as_f64().unwrap(),
            pitch: v["pitch"].as_f64().unwrap(),
        }
    }
    fn round3(v: f64) -> f64 {
        (v * 1000.0).round() / 1000.0
    }

    #[test]
    fn the_map_the_page_uses_parses_and_names_no_lamp() {
        let map = ReachMap::parse(MAP).expect("the page's map parses");
        assert_eq!(map.unit(), None);
    }

    /// A small version 2 file: the page's map with a `turn` block over a 3-point grid of each mapped joint, the yaw safe on 1500..2500
    /// everywhere but at the highest pitch (two runs around a gap at 2000..2100), the roll safe on 1800..2300 everywhere.
    fn v2_text() -> String {
        let mut v: Value = serde_json::from_str(MAP).unwrap();
        let cells = |k: usize| -> Value {
            if k == 2 {
                serde_json::json!([[1500.0, 1980.0], [2120.0, 2500.0]])
            } else {
                serde_json::json!([[1500.0, 2500.0]])
            }
        };
        let yaw_runs: Vec<Vec<Vec<Value>>> = (0..3)
            .map(|_| (0..3).map(|_| (0..3).map(cells).collect()).collect())
            .collect();
        let roll_runs: Vec<Vec<Vec<Value>>> = (0..3)
            .map(|_| {
                (0..3)
                    .map(|_| {
                        (0..3)
                            .map(|_| serde_json::json!([[1800.0, 2300.0]]))
                            .collect()
                    })
                    .collect()
            })
            .collect();
        v["version"] = serde_json::json!(2);
        v["turn"] = serde_json::json!({
            "axes": {"shoulder": [2400.0, 2656.0, 2912.0], "elbow": [2400.0, 2592.0, 2784.0], "pitch": [1500.0, 1772.0, 2044.0],
                     "yaw": [1500.0, 1564.0, 1628.0], "roll": [1800.0, 1864.0, 1928.0]},
            "home": {"yaw": 2015.0, "roll": 2043.0},
            "safe_yaw_runs": yaw_runs,
            "safe_roll_runs": roll_runs,
            "note": "yaw with the roll at home, roll with the yaw at home: their coupling is not in the map"
        });
        v.to_string()
    }

    #[test]
    fn a_version_1_map_holds_no_turn_and_a_version_2_map_gives_the_yaw_and_the_roll_per_pose() {
        let one = ReachMap::parse(MAP).unwrap();
        let stand = Pose {
            shoulder: 2657.0,
            elbow: 2602.0,
            pitch: 1772.0,
        };
        let turn = Turn {
            yaw: 2015.0,
            roll: 2043.0,
        };
        assert!(!one.has_turn());
        assert_eq!(one.turn_limits(stand, turn, "yaw", 0.0), None);
        assert!(!one.turn_outside(stand, turn, SHADOW_MARGIN));

        let two = ReachMap::parse(&v2_text()).expect("a version 2 map parses");
        assert!(two.has_turn());
        // The stand's cell (shoulder 2656, elbow 2592, pitch 1772): one yaw run, one roll run; the margin taken off each end.
        assert_eq!(
            two.turn_limits(stand, turn, "yaw", 0.0),
            Some((1500.0, 2500.0))
        );
        assert_eq!(
            two.turn_limits(stand, turn, "yaw", 48.0),
            Some((1548.0, 2452.0))
        );
        assert_eq!(
            two.turn_limits(stand, turn, "roll", 48.0),
            Some((1848.0, 2252.0))
        );
        assert!(!two.turn_outside(stand, turn, SHADOW_MARGIN));
        // The yaw far round: outside, and no run holds it.
        let far = Turn {
            yaw: 2600.0,
            ..turn
        };
        assert!(two.turn_outside(stand, far, SHADOW_MARGIN));
        assert_eq!(two.turn_limits(stand, far, "yaw", 0.0), None);
        // The roll still has its run there (the two are given apart), the yaw's answer is the roll's business no more than before.
        assert_eq!(
            two.turn_limits(stand, far, "roll", 0.0),
            Some((1800.0, 2300.0))
        );
        // At the highest pitch the yaw has two runs: the one that holds the yaw answers, and the gap is outside.
        let high = Pose {
            pitch: 2044.0,
            ..stand
        };
        assert_eq!(
            two.turn_limits(high, turn, "yaw", 0.0),
            None,
            "2015 lies in the gap 1980..2120"
        );
        assert!(two.turn_outside(high, turn, 0.0));
        assert_eq!(
            two.turn_limits(
                high,
                Turn {
                    yaw: 2300.0,
                    ..turn
                },
                "yaw",
                0.0
            ),
            Some((2120.0, 2500.0))
        );
        assert_eq!(
            two.turn_limits(
                high,
                Turn {
                    yaw: 1700.0,
                    ..turn
                },
                "yaw",
                0.0
            ),
            Some((1500.0, 1980.0))
        );
        // Within the margin of a run's end: outside at the margin, inside at none.
        assert!(two.turn_outside(
            stand,
            Turn {
                yaw: 1520.0,
                ..turn
            },
            SHADOW_MARGIN
        ));
        assert!(!two.turn_outside(
            stand,
            Turn {
                yaw: 1520.0,
                ..turn
            },
            0.0
        ));
        // A pose outside the three-joint map has no turn answer and is outside.
        let folded = Pose {
            shoulder: 2048.0,
            elbow: 2047.0,
            pitch: 1950.0,
        };
        assert_eq!(two.turn_limits(folded, turn, "yaw", 0.0), None);
        assert!(two.turn_outside(folded, turn, 0.0));
        // A turn block whose runs do not fit its axes is refused whole.
        let mut v: Value = serde_json::from_str(&v2_text()).unwrap();
        v["turn"]["safe_yaw_runs"].as_array_mut().unwrap().pop();
        assert!(
            ReachMap::parse(&v.to_string()).is_err(),
            "the turn's runs must fit its axes"
        );
    }

    #[test]
    fn a_text_that_is_not_a_map_is_refused() {
        assert!(ReachMap::parse("{}").is_err());
        assert!(ReachMap::parse("not json").is_err());
        let mut v: Value = serde_json::from_str(MAP).unwrap();
        v["safe_pitch_runs"].as_array_mut().unwrap().pop();
        assert!(
            ReachMap::parse(&v.to_string()).is_err(),
            "the runs must fit the axes"
        );
    }

    #[test]
    fn every_turn_case_of_the_shared_table_is_answered_as_the_page_guard_does() {
        let map = ReachMap::parse(MAP_V2).unwrap();
        assert!(
            map.has_turn(),
            "reach-map-4ace-v2.json is a version 2 map (query5.py --export)"
        );
        let t = table();
        let cases = t["turn_cases"]
            .as_array()
            .expect("pose-table.json has its turn_cases (turn_table.py)");
        assert!(cases.len() >= 20);
        let pair = |v: &Value| {
            v.as_array()
                .map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap()))
        };
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let p = pose(&c["pose"]);
            let turn = Turn {
                yaw: c["turn"]["yaw"].as_f64().unwrap(),
                roll: c["turn"]["roll"].as_f64().unwrap(),
            };
            // The table's poses are the map's counts: the page's map has no frame, so lamp counts are map counts here.
            assert_eq!(
                map.turn_outside(p, turn, 0.0),
                c["outside_0"].as_bool().unwrap(),
                "{name}: outside at 0"
            );
            assert_eq!(
                map.turn_outside(p, turn, 48.0),
                c["outside_48"].as_bool().unwrap(),
                "{name}: outside at 48"
            );
            for joint in ["yaw", "roll"] {
                for shrink in [0.0, 48.0] {
                    let want = pair(&c[format!("{joint}_{}", shrink as u32)]);
                    assert_eq!(
                        map.turn_limits(p, turn, joint, shrink),
                        want,
                        "{name}: {joint} at {shrink}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_case_of_the_shared_table_is_answered_as_the_page_guard_does() {
        let map = ReachMap::parse(MAP).unwrap();
        let t = table();
        let cases = t["cases"].as_array().unwrap();
        assert!(cases.len() >= 12);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let p = pose(&c["pose"]);
            assert_eq!(
                map.is_safe(p, 0.0),
                c["safe"].as_bool().unwrap(),
                "{name}: safe"
            );
            assert_eq!(
                map.is_safe(p, 48.0),
                c["safe_with_margin_48"].as_bool().unwrap(),
                "{name}: safe with the margin"
            );
            for joint in MAPPED {
                for (shrink, key) in [(0.0, "ranges_shrink_0"), (48.0, "ranges_shrink_48")] {
                    let want = &c[key][joint];
                    let got = map
                        .limits(p, joint, shrink)
                        .map(|(a, b)| [round3(a), round3(b)]);
                    let want = want
                        .as_array()
                        .map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap()]);
                    assert_eq!(got, want, "{name}: {joint} range at {shrink}");
                }
            }
        }
    }

    #[test]
    fn every_restrict_case_of_the_table_is_answered_as_the_page_guard_does() {
        let map = ReachMap::parse(MAP).unwrap();
        let t = table();
        let cases = t["restrict_cases"].as_array().unwrap();
        assert!(cases.len() >= 8);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let d = &c["pose_deg"];
            let here = [
                d["shoulder"].as_f64().unwrap(),
                d["elbow"].as_f64().unwrap(),
                d["pitch"].as_f64().unwrap(),
            ];
            let got = map.restrict(
                here,
                here,
                c["joint"].as_str().unwrap(),
                c["goal_deg"].as_f64().unwrap(),
                48.0,
            );
            let want_deg = c["deg"].as_f64().unwrap();
            let (deg, kind) = match got {
                Restricted::Sent(d) => (d, None),
                Restricted::HeldAtEdge(d) => (d, Some("held_at_edge")),
                Restricted::RefusedFurther(d) => (d, Some("refused_further")),
            };
            assert!(
                (deg - want_deg).abs() < 1e-6,
                "{name}: sent {deg}, table {want_deg}"
            );
            assert_eq!(kind, c["kind"].as_str(), "{name}: kind");
        }
    }

    #[test]
    fn a_per_lamp_map_is_for_its_lamp_only_and_lays_that_lamps_counts_on_the_maps() {
        let mut v: Value = serde_json::from_str(MAP).unwrap();
        v["unit"] = "lamp-75c9".into();
        v["frame"] = serde_json::json!({"unit":"lamp-75c9","map":{"shoulder":2048.0,"elbow":2047.0,"pitch":1772.0},
            "lamp":{"shoulder":2076.0,"elbow":2045.0,"pitch":1772.0},"offset":{"shoulder":28.0,"elbow":-2.0,"pitch":0.0}});
        let map = ReachMap::parse(&v.to_string()).unwrap();
        assert_eq!(map.unit(), Some("lamp-75c9"));
        assert!(map.for_unit("lamp-75c9"));
        assert!(!map.for_unit("lamp-4ace"));
        for f in table()["frame_cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["unit"] == "lamp-75c9")
        {
            assert_eq!(map.to_map_counts(pose(&f["lamp"])), pose(&f["map"]));
        }
    }

    /// The door's look for the map (`map_names`): a file that parses and names the unit, owned by the owner asked and writable by no
    /// one else. The virtual lamp's door asks for its body's unit and its own user; a lamp's, the host's name and root.
    #[test]
    fn the_door_finds_a_map_naming_its_unit_owned_as_asked() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("reach-map-door-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("map.json");
        let mut v: Value = serde_json::from_str(MAP).unwrap();
        v["unit"] = serde_json::json!("lamp-sim");
        std::fs::write(&file, v.to_string()).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let me = rustix::process::geteuid().as_raw();
        assert!(map_names(&file, "lamp-sim", me));
        assert!(!map_names(&file, "lamp-75c9", me), "another lamp's unit");
        assert!(!map_names(&file, "lamp-sim", me + 1), "another owner");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(!map_names(&file, "lamp-sim", me), "writable by others");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_trusted_file_is_read_and_a_link_or_a_writable_one_is_not() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = std::env::temp_dir().join(format!("reach-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("map.json");
        std::fs::write(&file, MAP).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let me = rustix::process::getuid().as_raw();
        assert_eq!(read_trusted(&file, me).unwrap(), MAP);
        assert!(read_trusted(&file, me + 1).is_err(), "another owner");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o664)).unwrap();
        assert!(read_trusted(&file, me).is_err(), "group-writable");
        let link = dir.join("link.json");
        symlink(&file, &link).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_trusted(&link, me).is_err(), "a link is not followed");
        assert!(read_trusted(&dir.join("none.json"), me).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_shadow_speaks_on_a_change_only_and_the_mode_is_off_unless_shadow() {
        assert_eq!(mode_from(Some("shadow")), Mode::Shadow);
        assert_eq!(mode_from(Some("on")), Mode::On);
        for other in [None, Some(""), Some("ON"), Some("Shadow"), Some("off")] {
            assert_eq!(mode_from(other), Mode::Off, "{other:?}");
        }
        let map = ReachMap::parse(MAP).unwrap();
        // lamp-4ace's own: the stand is inside, the folded pose (the head rests on its arm) is not.
        let stand = Pose {
            shoulder: 2_657.0,
            elbow: 2_602.0,
            pitch: 1_772.0,
        };
        let folded = Pose {
            shoulder: 2_048.0,
            elbow: 2_047.0,
            pitch: 1_950.0,
        };
        assert!(!map.outside(stand));
        assert!(map.outside(folded));
        let mut shadow = Shadow::default();
        assert_eq!(shadow.judge(&map, stand), None);
        assert_eq!(shadow.judge(&map, folded), Some(true));
        assert_eq!(shadow.judge(&map, folded), None);
        assert_eq!(shadow.judge(&map, stand), Some(false));
        assert_eq!(shadow.judge(&map, stand), None);
        // A file with no lamp named is the page's map, not this lamp's.
        assert!(
            ReachMap::for_lamp(MAP, "lamp-75c9", stand)
                .unwrap_err()
                .contains("not this lamp")
        );
    }

    #[test]
    fn a_refused_pose_goes_back_where_it_was_written_and_a_lamp_outside_is_never_trapped() {
        let map = ReachMap::parse(MAP).unwrap();
        let stand = Pose {
            shoulder: 2_657.0,
            elbow: 2_602.0,
            pitch: 1_772.0,
        };
        let folded = Pose {
            shoulder: 2_048.0,
            elbow: 2_047.0,
            pitch: 1_950.0,
        };
        assert!(!map.outside(stand) && map.outside(folded));
        // Inside: as asked, whatever was held.
        assert_eq!(map.refused(stand, folded), stand);
        // Outside: the whole pose where it was last written.
        let wild = Pose {
            pitch: 4_000.0,
            ..stand
        };
        assert!(map.outside(wild));
        assert_eq!(map.refused(wild, stand), stand);
        let arm_out = Pose {
            elbow: 2_047.0,
            ..stand
        };
        assert!(map.outside(arm_out));
        assert_eq!(map.refused(arm_out, stand), stand);
        // Written outside already (the lamp is outside): it is never trapped, a goal no farther out passes as asked.
        let wild_folded = Pose {
            pitch: 4_000.0,
            ..folded
        };
        assert_eq!(map.refused(wild_folded, wild_folded), wild_folded);
        // The hysteresis: out at the edge, back in only HYSTERESIS counts farther in.
        let mut shadow = Shadow::default();
        let (_, run) = map.limits(stand, "pitch", 0.0).unwrap();
        let at = |pitch: f64| Pose { pitch, ..stand };
        assert_eq!(
            shadow.judge(&map, at(run - SHADOW_MARGIN + 1.0)),
            Some(true)
        );
        assert_eq!(
            shadow.judge(&map, at(run - SHADOW_MARGIN - 1.0)),
            None,
            "inside by one count is not back inside"
        );
        assert_eq!(
            shadow.judge(&map, at(run - SHADOW_MARGIN - HYSTERESIS - 1.0)),
            Some(false)
        );
    }

    /// #8928's must-fix 2 and sim-2's P3 1: a refusal holds the WHOLE pose where it was last written (no joint frozen while the others go
    /// on, so no jump on release), and a lamp already outside lets only a goal that is no farther from the map's safe poses pass.
    #[test]
    fn a_refusal_holds_the_whole_pose_and_a_lamp_outside_passes_only_goals_no_farther_out() {
        let map = ReachMap::parse(MAP).unwrap();
        let stand = Pose {
            shoulder: 2_657.0,
            elbow: 2_602.0,
            pitch: 1_772.0,
        };
        let held = stand;
        // The pitch goes out AND the elbow moves on: the whole pose goes back, the elbow too.
        let goal = Pose {
            shoulder: 2_657.0,
            elbow: 2_560.0,
            pitch: 4_000.0,
        };
        assert!(map.outside(goal));
        assert_eq!(
            map.refused(goal, held),
            held,
            "the elbow went on while the pitch was held"
        );
        // Already outside (written outside): a goal farther out is held where it was written, one no farther passes.
        let out = Pose {
            pitch: 4_000.0,
            ..stand
        };
        assert!(map.outside(out));
        let deeper = Pose {
            pitch: 4_090.0,
            ..stand
        };
        assert_eq!(
            map.refused(deeper, out),
            out,
            "a goal deeper outside passed"
        );
        let nearer = Pose {
            pitch: 3_800.0,
            ..stand
        };
        assert_eq!(
            map.refused(nearer, out),
            nearer,
            "a goal coming back in was held"
        );
    }
}
