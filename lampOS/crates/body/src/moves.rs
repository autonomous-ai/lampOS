//! Moves a skill brings, as files (#940, `docs/skills.md`): the same as the
//! body's own gestures ([`crate::clips`]), read at start from a folder
//! (`lamp-body --moves DIR`) instead of built in.
//!
//! One move a file, `NAME.json`:
//!
//! ```json
//! {"name": "wiggle", "step_ms": 750, "frames": [[0, 0, 0, 0, 0], [4, 0, 2, 6, 6], [0, 0, 0, 0, 0]]}
//! ```
//!
//! Each frame is offsets in encoder counts from the pose a standing lamp is
//! in, for head pitch, head roll, base yaw, shoulder and elbow, `step_ms`
//! apart. A move is held to what the built-in clips promise: it begins and
//! ends at nothing, lasts 1.5 to 10 s, takes no joint farther than
//! [`FARTHEST`] (the base's yaw: the lamp's own yaw reach, `--reach`'s last
//! number, [`check_within`]) and asks none to go faster than [`FASTEST`].
//! One that does not is refused with the reason, and the others are still
//! taken. It is
//! asked for by name as a gesture is (`{"gesture":"wiggle"}` on the mood
//! socket), and played as one, only while the lamp stands.
//!
//! A skill sends its own move whole on the mood socket instead
//! (`{"move":{"name":...,"step_ms":...,"frames":[...]}}`, [`Sent`]): held
//! here to the same [`check`] (`lamp-skills` checks it the same way when it
//! loads the skill), then played as a gesture is, through the same
//! smoothing, speed limits and anti-tip rule ([`crate::cog`]) as the body's
//! own, and only as a gesture may be: never paused, held or slumped.
use crate::clips::{self, Clip};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The farthest a move may take each joint from the pose, in counts, for any
/// lamp: head pitch, head roll, base yaw, shoulder, elbow. As the built-in
/// clips, but the base's yaw: the built-in clips keep to 150, a move to its
/// lamp's own yaw reach ([`farthest`]), at most the 250 any lamp may be given
/// (`Tuning::REACH_CAP`; 22 degrees), so that what does not know the lamp (a
/// skill's load, the door's pre-check, the SDKs) never refuses what the body
/// would take.
pub const FARTHEST: [i16; 5] = [200, 200, 250, 350, 350];
/// [`FARTHEST`]'s base yaw, as a reach.
pub const YAW_REACH_ANY: u16 = 250;
/// The base's yaw reach a body-side caller that was not given the lamp's own
/// is held to: what the built-in clips keep to, and what a move was held to
/// before the reach (the Reviewer-lead's P3 on ten/move-reach). Only the
/// door's pre-check and a skill's load, which cannot know the lamp, ask
/// [`YAW_REACH_ANY`], through [`check`].
pub const YAW_REACH_DEFAULT: u16 = 150;

/// [`FARTHEST`] for a lamp whose base reaches `yaw_reach` counts either way
/// (`--reach`'s last number): never past it, and never past the most a lamp
/// may be given.
pub fn farthest(yaw_reach: u16) -> [i16; 5] {
    let mut farthest = FARTHEST;
    farthest[2] = i16::try_from(yaw_reach.min(YAW_REACH_ANY)).unwrap_or(250);
    farthest
}
/// The most a move may take each joint from the pose on a lamp that is on
/// its hardware ranges (the person, 14:04 on 10 Nov: 90% of them): what a
/// check that does not know the lamp asks when the lamp may be one of those
/// ([`Reach::ANY`]: the door with `LAMP_BODY_APP_REACH` on, the SDKs), more
/// than any lamp's 90% of its own range, so that nothing refuses what the
/// body would take. The body judges the move against its own [`Reach`].
pub const CEILING: [u16; 5] = [1_300, 1_300, 1_300, 1_000, 1_000];

/// How far a move may take each joint from the pose on one lamp, in counts
/// on each side (pitch, roll, yaw, shoulder, elbow; `low` toward fewer
/// counts, `high` toward more: for the head's pitch, up is fewer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    pub low: [u16; 5],
    pub high: [u16; 5],
}

impl Reach {
    /// What a check that does not know the lamp asks when it may be on its
    /// hardware ranges: [`CEILING`] each side.
    pub const ANY: Self = Self {
        low: CEILING,
        high: CEILING,
    };

    /// Today's: [`FARTHEST`] each side with the base's yaw at `yaw_reach`
    /// ([`farthest`]).
    pub fn today(yaw_reach: u16) -> Self {
        let farthest = farthest(yaw_reach).map(i16::unsigned_abs);
        Self {
            low: farthest,
            high: farthest,
        }
    }

    /// 90% of a lamp's hardware range from its pose, each joint on each
    /// side, never rounded up: `low_room` and `high_room` are the counts
    /// from the pose to the joint's own limit toward fewer and toward more
    /// counts (the servos' stored ranges for the head and the base, the
    /// arm's window for the shoulder and the elbow).
    pub fn of_hardware(low_room: [u16; 5], high_room: [u16; 5]) -> Self {
        let share = |room: u16| u16::try_from(u32::from(room) * 90 / 100).unwrap_or(u16::MAX);
        Self {
            low: low_room.map(share),
            high: high_room.map(share),
        }
    }
}

/// `LAMP_BODY_APP_REACH=on` (the person, 14:04 on 10 Nov: "unblock all, or
/// cap at 90% of the hardware limit; we're building toys for dev"): what a
/// computer's move may take each joint is 90% of the joint's hardware range
/// from its pose (`moves::Reach::of_hardware`), on each side, read at start
/// (the servos' own stored ranges for the head and the base, the arm's window
/// for the shoulder and the elbow), instead of the caps every lamp has. On in
/// the product since #7513's switch-on, behind the lamp's reach map
/// ([`app_reach_enabled`]; the joints it holds only, `body::app_reach_mapped`); it
/// reads the servos' own ranges, so where it is taken it turns on [`OWN_RANGES`] too (`body::own_ranges_enabled`;
/// the switch alone, with no map, turns on nothing). The lamp's
/// own life (its moods, its eyes, its built-in clips), the tipping rule, the
/// heat stop and every speed and acceleration cap are as they were.
pub const APP_REACH: &str = "LAMP_BODY_APP_REACH";

/// Whether a value of [`APP_REACH`] turns the app's reach on.
pub fn app_reach_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the body takes the app's reach: [`APP_REACH`] on, and the lamp's own reach map read and
/// holding (`LAMP_BODY_REACH_MAP=on`, `map_guards`; #7513's switch-on, the first builder on #7814:
/// the wide reach only behind a guard). Without the map every joint keeps today's reach.
pub fn app_reach_enabled(value: Option<&str>, map_guards: bool) -> bool {
    app_reach_from(value) && map_guards
}

/// What a sent move is held to as it is taken (`Sent::reach_besides`): [`Reach::ANY`] only where the body takes the app's reach
/// ([`app_reach_enabled`]: the switch with the map read and holding), the body then judging the move against its own hardware and
/// map as it begins; else today's, the base's yaw at `yaw_reach`. With the switch on and no map: today's, as with it off.
pub fn admission_reach(value: Option<&str>, map_guards: bool, yaw_reach: u16) -> Reach {
    if app_reach_enabled(value, map_guards) {
        Reach::ANY
    } else {
        Reach::today(yaw_reach)
    }
}

/// What the door's pre-check (lamp-control) holds a computer's move to: the SAME gate as the body's ([`app_reach_enabled`]), so a
/// lamp whose body keeps today's reach refuses a far move at the door with the reach in the words, as before, never answers
/// `{"to":"body"}` for one the body will not play (Twelve's P1 on #8983). [`Reach::ANY`] only with the switch and the map in place
/// for this lamp (`map_guards`), else today's, the yaw at 250, the most any lamp had.
pub fn door_reach_of(value: Option<&str>, map_guards: bool) -> Reach {
    admission_reach(value, map_guards, YAW_REACH_ANY)
}

/// [`door_reach_of`] from lamp-control's own environment: `LAMP_BODY_APP_REACH`, and the map as the body would find it
/// ([`crate::reach_map::door_map_guards`]: `LAMP_BODY_REACH_MAP=on` and the lamp's own trusted map file naming this lamp). The body's
/// own start checks (the stand inside the map) the door cannot make: a lamp whose body refused its map keeps today's reach as the
/// move is taken ([`admission_reach`]) and refuses a far one there, in words. Read once.
pub fn door_reach() -> Reach {
    static DOOR: std::sync::OnceLock<Reach> = std::sync::OnceLock::new();
    *DOOR.get_or_init(|| {
        door_reach_of(
            std::env::var(APP_REACH).ok().as_deref(),
            crate::reach_map::door_map_guards(),
        )
    })
}

/// The fastest a move may ask each joint to go, counts a second, with a
/// count of rounding either way at each end of a step. As the built-in
/// clips.
pub const FASTEST: [f32; 5] = [900.0, 1_300.0, 1_000.0, 800.0, 800.0];
/// At most this many moves are read from a folder; a folder with more is
/// refused whole.
pub const MOST_MOVES: usize = 64;
/// At most this many entries of the folder are looked at, moves or not; a
/// folder with more is refused whole.
pub const MOST_ENTRIES: usize = 1_024;
/// A move's file is at most this long.
const MOST_BYTES: u64 = 256 * 1024;
/// The mood socket reads a datagram of at most this many bytes: more than
/// any move [`check`] takes, as `serde_json` writes it (251 frames of at
/// most 27 bytes).
pub const MOST_DATAGRAM: usize = 16 * 1024;
const SHORTEST_US: u64 = 1_500_000;
const LONGEST_US: u64 = 10_000_000;

/// What a folder of moves gave: the moves taken, in the order of their
/// file names, and each file refused with why.
#[derive(Debug, Default)]
pub struct Loaded {
    pub moves: Vec<&'static Clip>,
    pub refused: Vec<(PathBuf, String)>,
}

impl Loaded {
    /// The move of this name, if one was taken.
    pub fn named(&self, name: &str) -> Option<&'static Clip> {
        self.moves.iter().copied().find(|clip| clip.name == name)
    }
}

/// A move as its file holds it and a skill sends it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub name: String,
    pub step_ms: u16,
    pub frames: Vec<[i16; 5]>,
}

/// Who asks for a gesture on the mood socket (#940, `docs/skills.md`): the
/// one order every part that owns an actuator gives way in, a person over
/// safety, over the conversation, over a skill, over idle life.
pub use lamp_msgs::Priority;

/// Why a gesture asked while one of this priority holds the body is
/// dropped, naming who holds it.
pub fn busy(holder: Priority) -> &'static str {
    match holder {
        Priority::Idle => "dropped: busy, idle",
        Priority::Skill => "dropped: busy, skill",
        Priority::Conversation => "dropped: busy, conversation",
        Priority::Safety => "dropped: busy, safety",
        Priority::Person => "dropped: busy, person",
    }
}

/// Why a `replace` gesture (a paired computer's, through lamp-control) is
/// refused: what plays is the conversation's or the person's, and the
/// person always wins.
pub const PERSON_USING: &str = "dropped: the person is using the lamp";

/// Whether an asker's name is lamp-control's, for a paired computer:
/// `control:<client>` as it sends it, or `lamp-control/control:<client>`
/// as `--caller-caps` names it after the unit that sent it. Only such an
/// ask's `replace` is honoured.
pub fn from_control(source: &str) -> bool {
    source.starts_with("control:") || source.starts_with("lamp-control/control:")
}

/// `LAMP_BODY_MOVE_QUEUE`: `on` lets a paired computer's move wait for its
/// own move playing and start on the step it ends (`"queue": true`,
/// [`crate::body::Limits::move_queue`]); anything else, or unset, is off.
pub const MOVE_QUEUE: &str = "LAMP_BODY_MOVE_QUEUE";

/// Whether a value of [`MOVE_QUEUE`] turns the queue on.
pub fn move_queue_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Why a queued move was dropped: the move it waited for ended before it
/// played out (a hand, a stop, a higher ask, the lease, a sit-down), or
/// was not the one playing when its turn came.
pub const QUEUED_FIRST_ENDED: &str = "dropped: the move it waited for did not play out";

/// Why a gesture playing was ended for a `replace` one: it eases out from
/// where it is, and the new one plays after.
pub const REPLACED: &str = "ended: replaced by a newer motion";

/// Why a gesture playing was ended for one asked at this priority.
pub fn ended(by: Priority) -> &'static str {
    match by {
        Priority::Idle => "ended: by idle",
        Priority::Skill => "ended: by skill",
        Priority::Conversation => "ended: by conversation",
        Priority::Safety => "ended: by safety",
        Priority::Person => "ended: by person",
    }
}

/// Why a skill's or idle gesture playing was ended for a hand that came
/// on the lamp as it played: an unprompted gesture gives way to a hand.
pub const ENDED_BY_HAND: &str = "ended: by a hand";

/// An asker's name as its datagram gave it (`skill:dance`), kept in place
/// so the motor loop never allocates for it, to say who lost the body and
/// to whom on `body/gesture` (#940). At most [`Source::MOST`] bytes and
/// printable: a longer or empty one is not kept (the fifth on #940), since
/// it comes off a socket anyone on the lamp may write to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Source {
    bytes: [u8; Source::MOST],
    len: u8,
}

impl Source {
    pub const MOST: usize = 64;

    pub fn new(text: &str) -> Option<Self> {
        if text.is_empty() || text.len() > Self::MOST || text.chars().any(char::is_control) {
            return None;
        }
        let mut bytes = [0; Self::MOST];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(Self {
            bytes,
            len: text.len() as u8,
        })
    }

    pub fn as_str(&self) -> &str {
        // Whole UTF-8 by `new`, which copied a `str` whole.
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }
}

impl std::fmt::Debug for Source {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), formatter)
    }
}

/// Who asked for a gesture or a move on the mood socket, as its datagram
/// says, under `lamp-body --arbitration on`: neither, for every caller
/// before #940.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asker {
    /// Free text naming the asker, for the journal (`skill:dance`, `voice`).
    pub source: Option<String>,
    pub priority: Option<Priority>,
    /// `"replace": true`: ends the motion playing, if it is `skill` or
    /// lower ([`crate::body::Asked::replace`]). Absent, false.
    pub replace: bool,
    /// `"queue": true`: waits for the motion playing, if it is this asker's,
    /// and starts on the step it ends ([`crate::body::Asked::queue`], under
    /// [`MOVE_QUEUE`]). Absent, false.
    pub queue: bool,
    /// `"lively": true`: started of itself only above energy level 1,
    /// dropped while lamp-control holds the body
    /// ([`crate::body::Asked::lively`]). Absent, false.
    pub lively: bool,
}

impl Asker {
    pub fn is_none(&self) -> bool {
        self.source.is_none() && self.priority.is_none()
    }

    pub fn priority(&self) -> Priority {
        self.priority.unwrap_or(Priority::Conversation)
    }
}

/// A `{"move":{...}}` datagram's move and who asks for it; `None` for a
/// datagram that is not a move, or says anything else.
fn asked(datagram: &[u8]) -> Option<(serde_json::Value, Asker)> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Message {
        #[serde(rename = "move")]
        sent: serde_json::Value,
        source: Option<String>,
        priority: Option<Priority>,
        #[serde(default)]
        replace: bool,
        #[serde(default)]
        queue: bool,
        #[serde(default)]
        lively: bool,
    }
    let message: Message = serde_json::from_slice(datagram).ok()?;
    let asker = Asker {
        source: message.source,
        priority: message.priority,
        replace: message.replace,
        queue: message.queue,
        lively: message.lively,
    };
    Some((message.sent, asker))
}

/// At most this many bytes a run the sent moves replaced by changed ones of
/// the same name leave in memory ([`left`]; #8999: about 1,650 changes of
/// the largest move, 251 frames); past it, a changed move is refused until
/// the body restarts.
pub const MOST_REPLACED_BYTES: usize = 4 * 1024 * 1024;

/// How lamp-body begins the journal line and the `body/gesture` why of a
/// move it refused as it read it (#8999): lamp-control knows the refusal
/// by it, the newest of that name sent.
pub const REFUSED: &str = "a move this body cannot play";

/// A datagram's mark, told with its refusal on `body/gesture` (`mark`) so
/// its sender knows which of its sends of that name was refused, not only
/// the name (Reviewer-three's P2 on #9044): FNV-1a over its bytes, as hex.
pub fn mark(datagram: &[u8]) -> String {
    let hash = datagram
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// Moves a skill sent whole on the mood socket, one a name: the same move
/// sent again plays what was kept, and a changed one of the same name (a
/// skill edited and reloaded) takes its place, while the replaced ones hold
/// at most [`MOST_REPLACED_BYTES`] a run (a replaced move stays in memory, as
/// it may still be playing). A name a `--moves` file holds is refused
/// ([`Sent::besides`]).
#[derive(Debug, Default)]
pub struct Sent {
    kept: Vec<&'static Clip>,
    replaced_bytes: usize,
    files: Vec<&'static str>,
    /// The base's yaw reach a move is held to; none is [`YAW_REACH_DEFAULT`].
    yaw_reach: Option<u16>,
    /// Each joint's reach, when the lamp has been given one (the person,
    /// 14:04 on 10 Nov): in place of `yaw_reach`.
    reach: Option<Reach>,
}

impl Sent {
    /// None sent yet, beside the moves read from `--moves`, whose names a
    /// sent move may not take.
    pub fn besides(files: &Loaded) -> Self {
        Self {
            files: files.moves.iter().map(|clip| clip.name).collect(),
            ..Self::default()
        }
    }

    /// Held to this lamp's own reach of every joint.
    #[must_use]
    pub fn reach(reach: Reach) -> Self {
        Self {
            reach: Some(reach),
            ..Self::default()
        }
    }

    /// The same, for a body that also read moves from `--moves`.
    #[must_use]
    pub fn reach_besides(reach: Reach, files: &Loaded) -> Self {
        Self {
            reach: Some(reach),
            ..Self::besides(files)
        }
    }

    /// Held to this lamp's own yaw reach, not the most any lamp may have.
    #[must_use]
    pub fn within(yaw_reach: u16) -> Self {
        Self {
            yaw_reach: Some(yaw_reach),
            ..Self::default()
        }
    }

    /// The same, for a body that also read moves from `--moves`.
    #[must_use]
    pub fn within_besides(yaw_reach: u16, files: &Loaded) -> Self {
        Self {
            yaw_reach: Some(yaw_reach),
            ..Self::besides(files)
        }
    }

    /// The clip of a `{"move":{...}}` datagram, or why the body cannot play
    /// it; `None` for a datagram that is not a move.
    pub fn take(&mut self, datagram: &[u8]) -> Option<Result<&'static Clip, String>> {
        self.take_asked(datagram).map(|(taken, _)| taken)
    }

    /// The same, for a datagram that may also say who asks (`source`,
    /// `priority`), under `lamp-body --arbitration on` (#940).
    pub fn take_asked(
        &mut self,
        datagram: &[u8],
    ) -> Option<(Result<&'static Clip, String>, Asker)> {
        let (sent, asker) = asked(datagram)?;
        Some((self.keep(sent), asker))
    }

    fn keep(&mut self, sent: serde_json::Value) -> Result<&'static Clip, String> {
        let sent: Move =
            serde_json::from_value(sent).map_err(|error| format!("not a move: {error}"))?;
        let reach = self
            .reach
            .unwrap_or_else(|| Reach::today(self.yaw_reach.unwrap_or(YAW_REACH_DEFAULT)));
        check_reach(&sent, &reach).map_err(|why| format!("move {:?}: {why}", sent.name))?;
        if self.files.contains(&sent.name.as_str()) {
            return Err(format!(
                "move {:?}: a --moves file's move has the name",
                sent.name
            ));
        }
        let same_name = self.kept.iter().position(|clip| clip.name == sent.name);
        if let Some(kept) = same_name.map(|at| self.kept[at])
            && kept.step_ms == sent.step_ms
            && kept.frames == sent.frames
        {
            return Ok(kept);
        }
        if same_name.is_none() && self.kept.len() >= MOST_MOVES {
            return Err(format!(
                "move {:?}: {MOST_MOVES} moves of other names were sent already, none of a new name until the body restarts",
                sent.name
            ));
        }
        if let Some(at) = same_name
            && self.replaced_bytes + left(self.kept[at]) > MOST_REPLACED_BYTES
        {
            return Err(format!(
                "move {:?}: sent moves changed already hold {} KB, none changed again until the body restarts",
                sent.name,
                MOST_REPLACED_BYTES / 1024
            ));
        }
        // ponytail: a replaced move stays in memory (it may still be
        // playing; at most about 2.5 KB each, 251 frames, and 4 MiB of
        // replaced moves a run); own the frames (`Arc<Clip>`) if skills
        // must be edited more than that in one run.
        let clip = keep(sent);
        match same_name {
            Some(at) => {
                self.replaced_bytes += left(self.kept[at]);
                self.kept[at] = clip;
            }
            None => self.kept.push(clip),
        }
        Ok(clip)
    }
}

/// Read every `*.json` in `folder`. A folder that cannot be read is an
/// error; a file that is not a move this body can play is refused and the
/// rest are taken. A folder of more than [`MOST_MOVES`] moves or
/// [`MOST_ENTRIES`] entries is refused whole, in one line and without
/// reading on, so the start's work stays bounded and which moves play never
/// depends on how many were left there. The moves live as long as the body:
/// they are read once, at start.
pub fn load(folder: &Path) -> io::Result<Loaded> {
    load_within(folder, YAW_REACH_DEFAULT)
}

/// [`load`], each move held to this lamp's own yaw reach ([`check_within`]).
pub fn load_within(folder: &Path, yaw_reach: u16) -> io::Result<Loaded> {
    load_reach(folder, &Reach::today(yaw_reach))
}

/// [`load`], each move held to this lamp's own reach of every joint
/// ([`check_reach`]).
pub fn load_reach(folder: &Path, reach: &Reach) -> io::Result<Loaded> {
    let mut files = Vec::new();
    for (looked, entry) in fs::read_dir(folder)?.enumerate() {
        let too_many = if looked >= MOST_ENTRIES {
            Some(format!("more than {MOST_ENTRIES} entries"))
        } else if files.len() > MOST_MOVES {
            Some(format!("more than {MOST_MOVES} moves"))
        } else {
            None
        };
        if let Some(why) = too_many {
            return Ok(Loaded {
                moves: Vec::new(),
                refused: vec![(
                    folder.to_owned(),
                    format!("{why} in the folder: none taken"),
                )],
            });
        }
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        // A Mac's `._` files and anything hidden are not moves.
        if name.starts_with('.') || path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        files.push(path);
    }
    if files.len() > MOST_MOVES {
        return Ok(Loaded {
            moves: Vec::new(),
            refused: vec![(
                folder.to_owned(),
                format!("more than {MOST_MOVES} moves in the folder: none taken"),
            )],
        });
    }
    files.sort();
    let mut loaded = Loaded::default();
    for path in files {
        let taken = read(&path).and_then(|file| {
            check_reach(&file, reach)?;
            // The first file in name order keeps the name.
            if loaded.named(&file.name).is_some() {
                return Err(format!("{:?} is already another file's move", file.name));
            }
            Ok(keep(file))
        });
        match taken {
            Ok(clip) => loaded.moves.push(clip),
            Err(why) => loaded.refused.push((path, why)),
        }
    }
    Ok(loaded)
}

/// One move file: refused unless a regular file of at most 256 KiB, before
/// it is read, and then unless JSON of exactly a move's three fields. Not
/// [`check`]ed.
pub fn read(path: &Path) -> Result<Move, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("not a file".into());
    }
    if metadata.len() > MOST_BYTES {
        return Err(format!("longer than {MOST_BYTES} bytes"));
    }
    let text = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&text).map_err(|error| format!("not a move: {error}"))
}

/// Whether this body can play the move, or why not: the bounds the
/// built-in clips keep. Whether it may play now, from the pose it is in
/// (the anti-tip rule), is the body's to judge as it begins.
pub fn check(file: &Move) -> Result<(), String> {
    check_within(file, YAW_REACH_ANY)
}

/// [`check`] for a lamp whose base reaches `yaw_reach` counts either way:
/// the body's own (`--reach`), which holds a move past it to the same as
/// the lamp's look. A move at the reach is taken, one past it is refused
/// with the reach in its words; the other joints and every speed keep their
/// bounds, so a wider sway is only slower.
pub fn check_within(file: &Move, yaw_reach: u16) -> Result<(), String> {
    check_reach(file, &Reach::today(yaw_reach))
}

/// [`check`] for a lamp with its own reach of every joint on each side
/// ([`Reach`]): a move at a reach is taken, one past it is refused with the
/// reach in its words; every speed and the length keep their bounds, so a
/// wider move is only slower.
pub fn check_reach(file: &Move, reach: &Reach) -> Result<(), String> {
    let name = &file.name;
    if name.is_empty()
        || name.len() > 32
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
    {
        return Err(format!(
            "{name:?} is not a name: 1 to 32 of a-z, 0-9, - and _"
        ));
    }
    if clips::named(name).is_some() || name == clips::CALLED.name || crate::idle::is_move_name(name)
    {
        return Err(format!("{name:?} is one of the body's own gestures"));
    }
    if !(40..=1_000).contains(&file.step_ms) {
        return Err(format!("step_ms {} is not from 40 to 1000", file.step_ms));
    }
    let frames = &file.frames;
    let duration_us = (frames.len().saturating_sub(1) as u64) * u64::from(file.step_ms) * 1_000;
    if !(SHORTEST_US..=LONGEST_US).contains(&duration_us) {
        return Err(format!(
            "it lasts {} ms, not 1500 to 10000",
            duration_us / 1_000
        ));
    }
    if frames.first() != Some(&[0; 5]) || frames.last() != Some(&[0; 5]) {
        return Err("it does not begin and end at nothing".into());
    }
    let step = f32::from(file.step_ms) / 1_000.0;
    for (at, pair) in frames.windows(2).enumerate() {
        for joint in 0..5 {
            let offset = pair[1][joint];
            let side = if offset < 0 {
                reach.low[joint]
            } else {
                reach.high[joint]
            };
            if offset.unsigned_abs() > side {
                return Err(format!(
                    "frame {} takes joint {joint} {} counts, farther than {}{}",
                    at + 1,
                    pair[1][joint],
                    side,
                    if joint == 2 {
                        ", this lamp's yaw reach (--reach)"
                    } else {
                        ", this lamp's reach"
                    }
                ));
            }
            let speed = (f32::from(pair[1][joint]) - f32::from(pair[0][joint])).abs() / step;
            if speed > FASTEST[joint] + 2.0 / step {
                return Err(format!(
                    "frame {} asks joint {joint} for {speed:.0} counts a second, faster than {}",
                    at + 1,
                    FASTEST[joint]
                ));
            }
        }
    }
    Ok(())
}

/// What a replaced clip leaves in memory, counted against
/// [`MOST_REPLACED_BYTES`]: its frames and its name.
fn left(clip: &Clip) -> usize {
    clip.frames.len() * size_of::<[i16; 5]>() + clip.name.len()
}

/// A checked move as a clip that lasts as long as the body.
fn keep(file: Move) -> &'static Clip {
    Box::leak(Box::new(Clip {
        name: Box::leak(file.name.into_boxed_str()),
        step_ms: file.step_ms,
        frames: Box::leak(file.frames.into_boxed_slice()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refusal's mark is FNV-1a 64 of the datagram's bytes (#8999): the
    /// published vectors, so lamp-control and a kit's own hash agree.
    #[test]
    fn a_datagrams_mark_is_its_fnv_1a_hash() {
        assert_eq!(mark(b""), "cbf29ce484222325");
        assert_eq!(mark(b"a"), "af63dc4c8601ec8c");
        assert_eq!(mark(b"foobar"), "85944171f73967e8");
    }

    /// Twelve's P1 on #8983: with the switch on and no map (every product lamp until its file ships) an app's far move (a yaw
    /// sway of 600) is refused at the door and as it is taken, with the reach in the words, as before the switch; with the map
    /// in place it is let through to the body, which judges it against its hardware and map as it begins.
    #[test]
    fn with_the_switch_and_no_map_a_far_move_is_refused_at_the_door_and_as_it_is_taken() {
        let mut frames = vec![[0i16; 5]];
        for step in 1..=20 {
            frames.push([0, 0, step * 30, 0, 0]);
        }
        for step in (0..20).rev() {
            frames.push([0, 0, step * 30, 0, 0]);
        }
        let far = Move {
            name: "control".to_owned(),
            step_ms: 100,
            frames: frames.clone(),
        };
        let why = check_reach(&far, &door_reach_of(Some("on"), false)).unwrap_err();
        assert!(why.contains("farther than 250"), "{why}");
        assert!(check_reach(&far, &door_reach_of(Some("on"), true)).is_ok());
        assert!(check_reach(&far, &door_reach_of(None, true)).is_err());
        let text: Vec<String> = frames
            .iter()
            .map(|f| format!("{f:?}").replace(' ', ""))
            .collect();
        let datagram = format!(
            "{{\"move\":{{\"name\":\"control\",\"step_ms\":100,\"frames\":[{}]}}}}",
            text.join(",")
        );
        let mut no_map =
            Sent::reach_besides(admission_reach(Some("on"), false, 250), &Loaded::default());
        let why = no_map.take(datagram.as_bytes()).unwrap().unwrap_err();
        assert!(why.contains("farther than 250"), "{why}");
        let mut mapped =
            Sent::reach_besides(admission_reach(Some("on"), true, 250), &Loaded::default());
        assert!(mapped.take(datagram.as_bytes()).unwrap().is_ok());
    }

    /// A move's `"queue": true` is read as the asker's; absent, it is false; and the product unit never turns the queue on
    /// (off until its row, the first builder on #7814, 27 Nov).
    #[test]
    fn a_move_says_whether_it_waits_and_the_product_never_turns_the_queue_on() {
        let move_of = |extra: &str| {
            format!(
                r#"{{"move":{{"name":"wave","step_ms":50,"frames":[[0,0,0,0,0],[40,0,0,0,0],{}[0,0,0,0,0]]}},"source":"control:c_1","replace":true{extra}}}"#,
                "[40,0,0,0,0],".repeat(30)
            )
        };
        let mut sent = Sent::default();
        let (_, queued) = sent
            .take_asked(move_of(r#","queue":true"#).as_bytes())
            .unwrap();
        assert!(queued.queue && queued.replace);
        let (_, plain) = sent.take_asked(move_of("").as_bytes()).unwrap();
        assert!(!plain.queue);
        assert!(
            sent.take_asked(move_of(r#","queue":"yes""#).as_bytes())
                .is_none()
        );
        assert!(move_queue_from(Some("on")));
        for off in [None, Some("off"), Some("1"), Some("ON")] {
            assert!(!move_queue_from(off), "{off:?}");
        }
        let unit = include_str!("../../../deploy/product/lamp-body.service");
        assert!(
            !unit.contains(MOVE_QUEUE),
            "the product unit sets {MOVE_QUEUE}"
        );
    }

    /// The fifth on #940: an asker's name comes off a socket, so one longer
    /// than 64 bytes, empty or with a control character is not kept.
    #[test]
    fn a_source_is_kept_whole_up_to_64_printable_bytes_or_not_at_all() {
        let longest = format!("skill:{}", "a".repeat(58));
        assert_eq!(Source::new(&longest).unwrap().as_str(), longest);
        assert_eq!(Source::new("skill:café").unwrap().as_str(), "skill:café");
        for refused in [format!("{longest}b"), String::new(), "skill:\u{7}".into()] {
            assert_eq!(Source::new(&refused), None, "{refused:?}");
        }
        // Over 64 bytes in fewer characters: refused, never cut mid-letter.
        assert_eq!(Source::new(&format!("skill:{}", "é".repeat(30))), None);
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("lamp-moves-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
        fn write(&self, file: &str, text: &str) {
            fs::write(self.0.join(file), text).unwrap();
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A 2 s move: up to 40 counts of head pitch and back, 50 ms a step.
    fn good(name: &str) -> String {
        let mut frames = vec!["[0,0,0,0,0]".to_owned()];
        for step in 1..40 {
            let pitch = if step <= 20 {
                step * 2
            } else {
                (40 - step) * 2
            };
            frames.push(format!("[{pitch},0,0,0,0]"));
        }
        frames.push("[0,0,0,0,0]".into());
        format!(
            "{{\"name\":\"{name}\",\"step_ms\":50,\"frames\":[{}]}}",
            frames.join(",")
        )
    }

    /// The largest move a body takes, sent whole: 251 frames 40 ms apart
    /// (10 s), all at nothing but the middle one, 10 or 11 counts of head
    /// pitch by `n`, so that each `n` after another is a change.
    fn largest(name: &str, n: usize) -> String {
        let peak = format!("[{},0,0,0,0]", 10 + n % 2);
        let mut frames = vec!["[0,0,0,0,0]"; 251];
        frames[125] = &peak;
        format!(
            "{{\"move\":{{\"name\":\"{name}\",\"step_ms\":40,\"frames\":[{}]}}}}",
            frames.join(",")
        )
    }

    /// #8999's done-when: a skill's move edited and sent again 1,000 times
    /// in one run is taken each time, even the largest move a body takes.
    #[test]
    fn a_thousand_changes_of_the_largest_move_are_taken() {
        let mut sent = Sent::default();
        sent.take(largest("edited", 0).as_bytes()).unwrap().unwrap();
        for n in 1..=1_000 {
            let taken = sent.take(largest("edited", n).as_bytes()).unwrap();
            assert!(taken.is_ok(), "{n}: {taken:?}");
        }
        assert_eq!(sent.replaced_bytes, 1_000 * (251 * 10 + "edited".len()));
    }

    #[test]
    fn a_folder_of_moves_is_read_in_file_order_and_each_plays_as_a_gesture() {
        let folder = Folder::new("good");
        folder.write("b-wiggle.json", &good("wiggle"));
        folder.write("a-peek.json", &good("peek-left"));
        folder.write("._a-peek.json", "\0\0mac");
        folder.write("notes.txt", "not a move");
        let loaded = load(&folder.0).unwrap();
        assert!(loaded.refused.is_empty(), "{:?}", loaded.refused);
        let names: Vec<_> = loaded.moves.iter().map(|clip| clip.name).collect();
        assert_eq!(names, ["peek-left", "wiggle"]);
        let wiggle = loaded.named("wiggle").unwrap();
        assert_eq!(wiggle.duration_us(), 2_000_000);
        assert_eq!(wiggle.at(1_000_000), Some([40.0, 0.0, 0.0, 0.0, 0.0]));
        assert_eq!(wiggle.at(2_000_000), None);
        assert_eq!(loaded.named("nod"), None);
    }

    #[test]
    fn a_move_the_body_cannot_play_is_refused_with_why_and_the_rest_are_taken() {
        let folder = Folder::new("refused");
        folder.write("ok.json", &good("ok"));
        let cases = [
            ("bad-json.json", "{".to_owned(), "not a move"),
            (
                "extra.json",
                good("extra").replace("\"step_ms\"", "\"speed\":1,\"step_ms\""),
                "not a move",
            ),
            ("nod.json", good("nod"), "body's own gestures"),
            ("called.json", good("called"), "body's own gestures"),
            ("look-up.json", good("look_up"), "body's own gestures"),
            ("z-again.json", good("ok"), "already another file's move"),
            ("upper.json", good("Wiggle"), "is not a name"),
            (
                "slow-step.json",
                good("slow").replace("\"step_ms\":50", "\"step_ms\":20"),
                "not from 40 to 1000",
            ),
            (
                "short.json",
                "{\"name\":\"short\",\"step_ms\":50,\"frames\":[[0,0,0,0,0],[0,0,0,0,0]]}".into(),
                "not 1500 to 10000",
            ),
            (
                "long.json",
                good("long").replace("\"step_ms\":50", "\"step_ms\":300"),
                "not 1500 to 10000",
            ),
            (
                "ends.json",
                good("ends").replace("[2,0,0,0,0],[0,0,0,0,0]]", "[2,0,0,0,0],[2,0,0,0,0]]"),
                "begin and end at nothing",
            ),
            (
                "far.json",
                good("far").replace("[40,0,0,0,0]", "[201,0,0,0,0]"),
                "farther than 200",
            ),
            (
                "fast.json",
                good("fast").replace("[40,0,0,0,0]", "[40,0,0,0,90]"),
                "faster than 800",
            ),
        ];
        for (file, text, _) in &cases {
            folder.write(file, text);
        }
        let loaded = load(&folder.0).unwrap();
        let names: Vec<_> = loaded.moves.iter().map(|clip| clip.name).collect();
        assert_eq!(names, ["ok"]);
        assert_eq!(loaded.refused.len(), cases.len());
        for (file, _, why) in cases {
            let (_, said) = loaded
                .refused
                .iter()
                .find(|(path, _)| path.ends_with(file))
                .unwrap_or_else(|| panic!("{file} not refused"));
            assert!(said.contains(why), "{file}: {said}");
        }
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_an_error_and_an_oversized_one_is_refused_whole() {
        assert!(load(Path::new("/nonexistent/lamp-moves")).is_err());
        let folder = Folder::new("many");
        for n in 0..MOST_MOVES {
            folder.write(&format!("{n:03}.json"), &good(&format!("m{n}")));
        }
        assert_eq!(load(&folder.0).unwrap().moves.len(), MOST_MOVES);
        // One more: none taken, in one line naming the folder.
        folder.write("064.json", &good("m64"));
        let loaded = load(&folder.0).unwrap();
        assert!(loaded.moves.is_empty());
        assert_eq!(loaded.refused.len(), 1);
        assert_eq!(loaded.refused[0].0, folder.0);
        assert!(
            loaded.refused[0].1.contains("more than 64 moves"),
            "{:?}",
            loaded.refused
        );
        // A folder of many other files is not read through either.
        let crowded = Folder::new("crowded");
        for n in 0..=MOST_ENTRIES {
            crowded.write(&format!("{n:04}.txt"), "");
        }
        let loaded = load(&crowded.0).unwrap();
        assert!(loaded.moves.is_empty());
        assert_eq!(loaded.refused.len(), 1);
        assert!(
            loaded.refused[0].1.contains("more than 1024 entries"),
            "{:?}",
            loaded.refused
        );
    }

    #[test]
    fn the_documented_example_is_a_move_this_body_takes() {
        let folder = Folder::new("example");
        let module = include_str!("moves.rs");
        let example = module
            .lines()
            .find_map(|line| line.strip_prefix("//! {\"name\""))
            .map(|rest| format!("{{\"name\"{rest}"))
            .unwrap();
        folder.write("wiggle.json", &example);
        let loaded = load(&folder.0).unwrap();
        assert!(loaded.refused.is_empty(), "{:?}", loaded.refused);
        assert_eq!(loaded.named("wiggle").unwrap().duration_us(), 1_500_000);
    }

    /// A 2 s sway of the base, `reach` counts either way, 250 ms a step and no
    /// step over `reach / 2`: well inside the joint's speed.
    fn sway(name: &str, reach: i16) -> Move {
        let half = reach / 2;
        let yaw = [0, half, reach, half, 0, -half, -reach, -half, 0];
        Move {
            name: name.into(),
            step_ms: 250,
            frames: yaw.iter().map(|yaw| [0, 0, *yaw, 0, 0]).collect(),
        }
    }

    /// The person, 12:36 on 10 Nov: a move was held to 150 counts of yaw
    /// (13 degrees) whatever the lamp's own reach; the lamps are set to 250
    /// (`--reach`, 22 degrees). The base takes what its reach allows and no
    /// more, as slowly as the speed caps ask, and a refusal names the reach.
    #[test]
    fn a_sway_is_taken_to_the_lamps_yaw_reach_and_refused_past_it_with_the_reach() {
        for reach in [150u16, 200, 250] {
            let at = i16::try_from(reach).unwrap();
            assert_eq!(check_within(&sway("at", at), reach), Ok(()), "{reach}");
            let why = check_within(&sway("past", at + 2), reach).unwrap_err();
            assert!(
                why.contains(&format!("farther than {reach}")) && why.contains("reach"),
                "{why}"
            );
        }
        // The old 150 case is taken where the reach allows, and not where it doesn't.
        assert_eq!(check_within(&sway("old", 150), 250), Ok(()));
        assert_eq!(check_within(&sway("wide", 250), 250), Ok(()));
        assert!(check_within(&sway("wide", 250), 150).is_err());
        // Another joint keeps its own bound, whatever the reach: pitch 201.
        let mut pitch = sway("pitch", 100);
        pitch.frames[2][0] = 201;
        assert!(
            check_within(&pitch, 250)
                .unwrap_err()
                .contains("farther than 200")
        );
        // Never past the most a lamp can be given: 250 is the reach cap.
        assert_eq!(check_within(&sway("cap", 250), 400), Ok(()));
        assert!(check_within(&sway("capped", 252), 400).is_err());
        // What does not know the lamp (a skill's load, the door) asks no more than the cap.
        assert_eq!(check(&sway("any", 250)), Ok(()));
        assert!(check(&sway("any", 252)).is_err());
        // A faster sway is refused on speed, not on reach: the caps hold.
        let mut quick = sway("quick", 250);
        quick.step_ms = 100;
        quick.frames.extend([[0; 5]; 8]);
        assert!(
            check_within(&quick, 250)
                .unwrap_err()
                .contains("faster than 1000")
        );
    }

    /// An 8 s lean of one joint, `reach` counts to one side and back, a second a step and no
    /// step over `reach / 2`: `joint` is pitch, roll, yaw, shoulder, elbow; `sign` the side.
    fn lean(name: &str, joint: usize, reach: i16, sign: i16) -> Move {
        let half = sign * (reach / 2);
        let full = sign * reach;
        let at = [0, half, full, half, 0, half, full, half, 0];
        Move {
            name: name.into(),
            step_ms: 1_000,
            frames: at
                .iter()
                .map(|count| {
                    let mut frame = [0; 5];
                    frame[joint] = *count;
                    frame
                })
                .collect(),
        }
    }

    /// The person, 14:04 on 10 Nov: an app's cap per joint is 90% of that joint's hardware range
    /// from home, on each side as the hardware has it (75c9's own ranges, read on 10 Nov: yaw
    /// 820-3268 from 2012, roll 897-3153 from 2059, pitch 1457-3029 from 1791).
    #[test]
    fn a_lamps_reach_is_90_percent_of_its_hardware_from_the_pose_on_each_side() {
        let reach = Reach::of_hardware(
            [334, 1_162, 1_192, 983, 983],
            [1_238, 1_094, 1_256, 420, 420],
        );
        // Pitch (up is fewer counts), roll, yaw, shoulder, elbow; never rounded up.
        assert_eq!(reach.low, [300, 1_045, 1_072, 884, 884]);
        assert_eq!(reach.high, [1_114, 984, 1_130, 378, 378]);
    }

    #[test]
    fn a_move_is_held_to_each_joints_reach_on_each_side_and_the_speed_caps_still_hold() {
        let reach = Reach::of_hardware(
            [334, 1_162, 1_192, 983, 983],
            [1_238, 1_094, 1_256, 420, 420],
        );
        for joint in 0..5 {
            for (sign, side) in [(-1i16, reach.low), (1, reach.high)] {
                let most = i16::try_from(side[joint]).unwrap();
                assert_eq!(
                    check_reach(&lean("at", joint, most, sign), &reach),
                    Ok(()),
                    "joint {joint} side {sign}"
                );
                let why = check_reach(&lean("past", joint, most + 2, sign), &reach).unwrap_err();
                assert!(
                    why.contains(&format!(
                        "joint {joint} {} counts, farther than {most}",
                        sign * (most + 2)
                    )) && why.contains("reach"),
                    "{why}"
                );
            }
        }
        // The other side of the same joint is its own: yaw may go 1,130 up and only 1,072 down.
        assert!(check_reach(&lean("up", 2, 1_130, 1), &reach).is_ok());
        assert!(check_reach(&lean("down", 2, 1_130, -1), &reach).is_err());
        // A wider sway is only slower: a quick one is refused on speed, not reach.
        let mut quick = lean("quick", 2, 1_000, 1);
        quick.step_ms = 100;
        quick.frames.extend([[0; 5]; 8]);
        assert!(
            check_reach(&quick, &reach)
                .unwrap_err()
                .contains("faster than 1000")
        );
        // Not knowing the lamp (a door with the switch on): the ceiling, the same either side.
        assert!(
            check_reach(
                &lean("any", 2, i16::try_from(CEILING[2]).unwrap(), -1),
                &Reach::ANY
            )
            .is_ok()
        );
        assert!(
            check_reach(
                &lean("any", 2, i16::try_from(CEILING[2]).unwrap() + 2, 1),
                &Reach::ANY
            )
            .is_err()
        );
        // Today's reach is unchanged: 200, 200, the yaw reach, 350, 350.
        assert_eq!(Reach::today(250).high, [200, 200, 250, 350, 350]);
        assert_eq!(Reach::today(250).low, [200, 200, 250, 350, 350]);
        assert_eq!(Reach::today(150).high[2], 150);
        assert_eq!(Reach::today(400).high[2], 250);
    }

    #[test]
    fn a_sent_move_and_a_folder_are_held_to_a_reach_given_per_joint() {
        let reach = Reach::of_hardware(
            [334, 1_162, 1_192, 983, 983],
            [1_238, 1_094, 1_256, 420, 420],
        );
        let sent_text =
            |file: &Move| format!("{{\"move\":{}}}", serde_json::to_string(file).unwrap());
        let wide = sent_text(&lean("roll", 1, 900, -1));
        assert!(Sent::reach(reach).take(wide.as_bytes()).unwrap().is_ok());
        let why = Sent::default().take(wide.as_bytes()).unwrap().unwrap_err();
        assert!(why.contains("farther than 200"), "{why}");
        let folder = Folder::new("reach-each");
        folder.write(
            "roll.json",
            &serde_json::to_string(&lean("roll", 1, 900, -1)).unwrap(),
        );
        assert_eq!(load_reach(&folder.0, &reach).unwrap().moves.len(), 1);
        assert!(load_within(&folder.0, 250).unwrap().moves.is_empty());
    }

    #[test]
    fn a_sent_move_and_a_folder_are_held_to_the_reach_they_were_given() {
        let sent_text = |reach: i16| {
            let file = sway("sway", reach);
            format!("{{\"move\":{}}}", serde_json::to_string(&file).unwrap())
        };
        let wide = sent_text(220);
        // Not given the lamp's reach, a body-side caller stays at the old 150.
        let why = Sent::default().take(wide.as_bytes()).unwrap().unwrap_err();
        assert!(why.contains("farther than 150"), "{why}");
        assert!(
            Sent::default()
                .take(sent_text(150).as_bytes())
                .unwrap()
                .is_ok()
        );
        assert!(Sent::within(250).take(wide.as_bytes()).unwrap().is_ok());
        let why = Sent::within(150)
            .take(wide.as_bytes())
            .unwrap()
            .unwrap_err();
        assert!(
            why.contains("farther than 150") && why.contains("reach"),
            "{why}"
        );
        let folder = Folder::new("reach");
        folder.write(
            "sway.json",
            &serde_json::to_string(&sway("sway", 220)).unwrap(),
        );
        assert_eq!(load_within(&folder.0, 250).unwrap().moves.len(), 1);
        let narrow = load_within(&folder.0, 150).unwrap();
        assert!(narrow.moves.is_empty() && narrow.refused[0].1.contains("farther than 150"));
        assert!(load(&folder.0).unwrap().moves.is_empty());
    }

    #[test]
    fn a_move_sent_whole_is_checked_as_a_file_is_and_kept_once() {
        let mut sent = Sent::default();
        let datagram = format!("{{\"move\":{}}}", good("wiggle"));
        assert!(datagram.len() < MOST_DATAGRAM);
        let first = sent.take(datagram.as_bytes()).unwrap().unwrap();
        assert_eq!(first.name, "wiggle");
        assert_eq!(first.at(1_000_000), Some([40.0, 0.0, 0.0, 0.0, 0.0]));
        // The same move again plays what was kept.
        let again = sent.take(datagram.as_bytes()).unwrap().unwrap();
        assert!(std::ptr::eq(first, again));
        assert_eq!(sent.kept.len(), 1);
        // Edited, the same name takes the new frames' place.
        let edited = datagram.replace("[40,0,0,0,0]", "[38,0,0,0,0]");
        let edited = sent.take(edited.as_bytes()).unwrap().unwrap();
        assert_eq!(edited.at(1_000_000), Some([38.0, 0.0, 0.0, 0.0, 0.0]));
        assert_eq!(sent.kept.len(), 1);
        // Past 64 names a new name is refused; an old one still plays.
        for n in 1..MOST_MOVES {
            let other = format!("{{\"move\":{}}}", good(&format!("m{n}")));
            sent.take(other.as_bytes()).unwrap().unwrap();
        }
        let new = format!("{{\"move\":{}}}", good("one-more"));
        let why = sent.take(new.as_bytes()).unwrap().unwrap_err();
        assert!(why.contains("64 moves of other names"), "{why}");
        assert!(sent.take(datagram.as_bytes()).unwrap().is_ok());
        assert_eq!(sent.kept.len(), MOST_MOVES);
        // Changed again and again, a move is changed until the moves it
        // replaced would hold more than 4 MiB, then refused with why; what was
        // kept last still plays. The first change replaces the small wiggle
        // kept now, each after it the largest move.
        let held = sent.replaced_bytes;
        let small = left(sent.take(datagram.as_bytes()).unwrap().unwrap());
        let mut n = 0;
        let why = loop {
            match sent.take(largest("wiggle", n).as_bytes()).unwrap() {
                Ok(_) => n += 1,
                Err(why) => break why,
            }
        };
        assert!(why.contains("4096 KB"), "{why}");
        let big = 251 * 10 + "wiggle".len();
        assert_eq!(n, 1 + (MOST_REPLACED_BYTES - held - small) / big);
        assert!(sent.replaced_bytes <= MOST_REPLACED_BYTES);
        assert!(
            sent.take(largest("wiggle", n - 1).as_bytes())
                .unwrap()
                .is_ok()
        );
        // A name a --moves file holds is refused with why.
        const WIGGLE: Clip = Clip {
            name: "wiggle",
            step_ms: 100,
            frames: &[[0; 5], [20, 0, 0, 0, 0], [0; 5]],
        };
        let files = Loaded {
            moves: vec![&WIGGLE],
            refused: Vec::new(),
        };
        let why = Sent::besides(&files)
            .take(datagram.as_bytes())
            .unwrap()
            .unwrap_err();
        assert!(why.contains("a --moves file's move has the name"), "{why}");
        let mut sent = Sent::default();
        // One the body cannot play is refused with why.
        let far = datagram.replace("[40,0,0,0,0]", "[201,0,0,0,0]");
        let why = sent.take(far.as_bytes()).unwrap().unwrap_err();
        assert!(
            why.contains("\"wiggle\"") && why.contains("farther than 200"),
            "{why}"
        );
        let nod = format!("{{\"move\":{}}}", good("nod"));
        assert!(
            sent.take(nod.as_bytes())
                .unwrap()
                .unwrap_err()
                .contains("own gestures")
        );
        assert!(sent.take(br#"{"move":{"name":"x"}}"#).unwrap().is_err());
        // A gesture or a mood is not a move.
        assert!(sent.take(br#"{"gesture":"nod"}"#).is_none());
        assert!(sent.take(br#"{"mood":"listening","level":3}"#).is_none());
        // The widest move check could take (not one it takes) fits in a datagram.
        let largest = Move {
            name: "a".repeat(32),
            step_ms: 40,
            frames: (0..251)
                .map(|at| {
                    if at == 0 || at == 250 {
                        [0; 5]
                    } else {
                        [-200, -200, -150, -350, -350]
                    }
                })
                .collect(),
        };
        let text = serde_json::json!({ "move": largest }).to_string();
        assert!(text.len() < MOST_DATAGRAM, "{}", text.len());
    }

    #[test]
    fn the_promise_is_the_built_in_clips_own() {
        // Every built-in clip would be taken as a move file.
        for clip in clips::ALL.into_iter().chain([&clips::CALLED]) {
            if clip.duration_us() < SHORTEST_US {
                continue;
            }
            let file = Move {
                name: format!("{}-again", clip.name),
                step_ms: clip.step_ms,
                frames: clip.frames.to_vec(),
            };
            assert!(check(&file).is_ok(), "{}", clip.name);
        }
    }
}
