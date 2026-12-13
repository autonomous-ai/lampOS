//! Five simulated STS3215 servos on one half-duplex bus (docs/hardware-contract.md,
//! "Five servos, one bus owner"): the packets the body speaks, a register file
//! for each servo, and a position that follows its goal at the servo's own
//! speed. Pure: bytes in, bytes out, and time given by the caller.

/// Where the five servos are now, in counts, for whoever looks (the camera).
pub type Pose = std::sync::Arc<[std::sync::atomic::AtomicU16; 5]>;

/// The servos on the bus, ids 1 to 5: base yaw, shoulder, elbow, head roll,
/// head pitch (the order of `lamp-body`'s servo ids).
pub const IDS: [u8; 5] = [1, 2, 3, 4, 5];

const BROADCAST: u8 = 0xfe;
const PING: u8 = 0x01;
const READ: u8 = 0x02;
const WRITE: u8 = 0x03;
const SYNC_READ: u8 = 0x82;
const SYNC_WRITE: u8 = 0x83;

/// Register addresses the body uses.
pub mod reg {
    pub const MODEL: usize = 3;
    pub const LIMITS: usize = 9;
    pub const HOMING_OFFSET: usize = 31;
    pub const TORQUE: usize = 40;
    pub const ACCELERATION: usize = 41;
    pub const GOAL: usize = 42;
    pub const GOAL_VELOCITY: usize = 46;
    pub const POSITION: usize = 56;
    pub const VELOCITY: usize = 58;
    pub const LOAD: usize = 60;
    pub const VOLTAGE: usize = 62;
    pub const TEMPERATURE: usize = 63;
    pub const STATUS: usize = 65;
    pub const MOVING: usize = 66;
}

/// The STS3215's model number.
const MODEL_NUMBER: u16 = 777;
/// Gravity load the arm holds when its link is level, in 0.1% of the drive, for the
/// shoulder and the elbow, and the load a joint shows for every 1,000 counts a
/// second squared it speeds up at and for every 1,000 counts a second it moves at.
/// Gravity is calibrated on lamp-75c9 (stable 11756, 11 Nov, 180 s at rest in its
/// standing pose, `body.state`, about 12 a second): the shoulder at 47.8 deg showed
/// 0.09 to 0.10 and the elbow at 43 deg 0.16, the base, roll and pitch 0; against the
/// model's turn from the folded pose there (51.9 and 54.8 deg, sine 0.79 and 0.82)
/// that is 120 and 196. Speed and acceleration are still guesses (no moves read).
const GRAVITY: [f64; 5] = [0.0, 120.0, 196.0, 0.0, 0.0];
const LOAD_PER_ACCEL: f64 = 5.0;
const LOAD_PER_SPEED: f64 = 30.0;
/// The temperature a servo rests at in the lamp's base, degrees (the unloaded base,
/// roll and pitch read 51, 43 and 42 at lamp-75c9 on 11 Nov), how fast it heats with
/// its load (degrees a second at a full load: the shoulder at 0.095 read 48 to 49 and
/// the elbow at 0.16 read 52 to 55) and how fast it cools (a fraction a second: not
/// measured, a guess).
const AMBIENT: f64 = 43.0;
const HEAT: f64 = 0.5;
const COOL: f64 = 1.0 / 120.0;
/// How far ahead of a world's joint the profile's target may run, counts.
const MOST_LEAD: f64 = 60.0;
/// The shortest span between two world answers a speed is read from, seconds.
const LEAST_BETWEEN: f64 = 0.005;
/// How far a torqued servo may be from its goal and still count as moving, counts.
const MOVING_GAP: f64 = 3.0;
/// The longest a single step moves and warms the servos, in seconds.
const MOST_STEP: f64 = 0.25;
/// The top acceleration when the register says none, counts a second squared.
const TOP_ACCEL: f64 = 20_000.0;

/// Counts a second when the goal velocity register says none (the servo's own
/// top speed, about 0.7 turn a second).
const TOP_SPEED: f64 = 3_000.0;

/// A push (`lamp-sim push DIR`): a hand turns the base this far over [`PUSH_MOVES`] seconds, holds it there until
/// [`PUSH_LASTS`], then lets go. The load is a hand's, over the body's bound.
const PUSH_COUNTS: f64 = 150.0;
const PUSH_MOVES: f64 = 0.6;
const PUSH_LASTS: f64 = 2.5;
const PUSH_LOAD: u16 = 400;
/// How often the bus looks for a push asked.
const PUSH_LOOK: f64 = 0.05;

/// One servo: its registers and where it is.
#[derive(Clone, Debug)]
pub struct Servo {
    pub id: u8,
    regs: [u8; 256],
    position: f64,
    last: f64,
    /// Counts a second now, signed.
    velocity: f64,
    /// Degrees Celsius, a float behind the temperature register.
    heat: f64,
    /// Where it is at rest folded, the zero of the arm's gravity angle.
    folded: f64,
    /// Where the MuJoCo world last said it was (`--mujoco`) and when its answer was taken, for its speed; none when no
    /// world answers.
    world: Option<(f64, std::time::Instant)>,
    /// The world's speed, counts a second, held between its answers (the bus steps every ~2 ms, the world answers every ~20).
    world_velocity: f64,
    /// While a world answers: where the profile (speed, acceleration, range) has taken the goal, ahead of the world's joint by
    /// at most [`MOST_LEAD`]. This is what the world is asked to reach; the model's own `position` is the world's.
    carrot: f64,
    /// A hand pushing it: from where, which way (counts), and for how long so far.
    push: Option<(f64, f64, f64)>,
}

impl Servo {
    /// A servo found at `position` counts, free to turn between `min` and `max`.
    pub fn new(id: u8, position: u16, min: u16, max: u16) -> Self {
        let mut servo = Servo {
            id,
            regs: [0; 256],
            position: f64::from(position),
            last: f64::from(position),
            velocity: 0.0,
            heat: AMBIENT,
            folded: f64::from(position),
            world: None,
            world_velocity: 0.0,
            carrot: f64::from(position),
            push: None,
        };
        servo.put(reg::MODEL, &MODEL_NUMBER.to_le_bytes());
        servo.put(reg::LIMITS, &min.to_le_bytes());
        servo.put(reg::LIMITS + 2, &max.to_le_bytes());
        servo.put(reg::GOAL, &position.to_le_bytes());
        servo.put(reg::POSITION, &position.to_le_bytes());
        servo.regs[reg::VOLTAGE] = 120;
        servo.regs[reg::TEMPERATURE] = AMBIENT as u8;
        servo
    }

    fn put(&mut self, at: usize, data: &[u8]) {
        for (k, byte) in data.iter().enumerate() {
            if let Some(slot) = self.regs.get_mut(at + k) {
                *slot = *byte;
            }
        }
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.regs[at], self.regs[at + 1]])
    }

    /// A hand takes hold of it and turns it, toward the side with more room.
    pub fn push(&mut self) {
        let (min, max) = (
            f64::from(self.word(reg::LIMITS)),
            f64::from(self.word(reg::LIMITS + 2)),
        );
        let way = if max - self.position >= self.position - min {
            1.0
        } else {
            -1.0
        };
        let to = (self.position + way * PUSH_COUNTS).clamp(min, max);
        self.push = Some((self.position, to - self.position, 0.0));
    }

    /// Where it is, in counts.
    pub fn position(&self) -> u16 {
        self.position.round().clamp(0.0, 4095.0) as u16
    }

    /// Where it was told to go, in counts.
    pub fn goal(&self) -> u16 {
        self.word(reg::GOAL)
    }

    fn torque(&self) -> bool {
        self.regs[reg::TORQUE] == 1
    }

    /// Whether its torque is on, as the body set it.
    pub fn torque_on(&self) -> bool {
        self.torque()
    }

    /// Where a MuJoCo world says it is (`--mujoco`), answered at `at`: its position and load in place of the model's, and
    /// the motion the world shows too. The speed is differentiated only when a NEW answer arrives (by its own time), and held
    /// between answers: the bus steps far more often than the world answers. MOVING while it moves or while the goal is
    /// still [`MOVING_GAP`] counts away with torque on.
    pub fn follow(&mut self, position: u16, load: u16, at: std::time::Instant) {
        let here = f64::from(position);
        match self.world {
            None => {
                self.carrot = here;
                self.velocity = 0.0;
                self.world_velocity = 0.0;
                self.world = Some((here, at));
            }
            Some((before, was)) if at > was => {
                let seconds = (at - was).as_secs_f64();
                // Two answers a hair apart say nothing about speed: wait for one that spans enough time.
                if seconds >= LEAST_BETWEEN {
                    self.world_velocity = (here - before) / seconds;
                    self.world = Some((here, at));
                }
            }
            Some(_) => {}
        }
        self.position = here;
        // The lead is held against THIS observation, so a joint just reacquired (or one the world moved) is not asked for a target
        // from before it: the first export after a fresh answer already respects the lead.
        self.carrot = self.carrot.clamp(here - MOST_LEAD, here + MOST_LEAD);
        let velocity = self.world_velocity;
        let gap = if self.torque() {
            (f64::from(self.goal_in_range()) - here).abs()
        } else {
            0.0
        };
        self.put(reg::POSITION, &position.to_le_bytes());
        self.put(reg::LOAD, &load.to_le_bytes());
        let magnitude = velocity.abs().round().min(32_767.0) as u16;
        let signed = if velocity < 0.0 {
            magnitude | 0x8000
        } else {
            magnitude
        };
        self.put(reg::VELOCITY, &signed.to_le_bytes());
        self.regs[reg::MOVING] = u8::from(velocity.abs() >= 1.0 || gap >= MOVING_GAP);
    }

    /// No world answers: the model's own steps again.
    pub fn unfollow(&mut self) {
        if self.world.is_some() {
            // The model starts from the world's measured motion (a joint at rest in the world starts at rest), not from the
            // profile's own run-up toward a goal the world never let it reach.
            self.velocity = self.world_velocity;
        }
        self.world = None;
        self.world_velocity = 0.0;
    }

    /// What a MuJoCo world is asked to reach: while it answers, the profile's step ahead of its joint; else where the model is.
    pub fn target(&self) -> u16 {
        let at = if self.world.is_some() {
            self.carrot
        } else {
            self.position
        };
        at.round().clamp(0.0, 4095.0) as u16
    }

    /// The goal register held inside the servo's stored range.
    fn goal_in_range(&self) -> u16 {
        let (min, max) = (self.word(reg::LIMITS), self.word(reg::LIMITS + 2));
        self.goal().clamp(min.min(max), max.max(min))
    }

    /// The speed cap, counts a second: the goal velocity register, none meaning the top.
    fn speed(&self) -> f64 {
        match self.word(reg::GOAL_VELOCITY) & 0x7fff {
            0 => TOP_SPEED,
            v => f64::from(v).min(TOP_SPEED),
        }
    }

    /// The acceleration it may use, counts a second squared: the register's
    /// 100 counts a second squared a step, none meaning the top.
    fn accel(&self) -> f64 {
        match self.regs[reg::ACCELERATION] {
            0 => TOP_ACCEL,
            a => f64::from(a) * 100.0,
        }
    }

    /// The gravity load the joint holds at `position`, in 0.1% of the drive:
    /// the arm holds most when its link is level, nothing when it hangs down.
    fn gravity(&self, index: usize) -> f64 {
        let turned = (self.position - self.folded) * std::f64::consts::TAU / 4096.0;
        GRAVITY[index] * turned.sin().abs().max(0.15)
    }

    /// `dt` seconds pass: with torque on it speeds up toward its goal at its
    /// acceleration and speed cap, and slows to arrive at it, and its load and
    /// heat follow what it did.
    fn step(&mut self, dt: f64) {
        if self.world.is_none() {
            return self.step_model(dt);
        }
        // Following a world: the profile runs on its own (the carrot, with the model's speed and acceleration), never starting
        // over from the world's joint each tick, and is held within [`MOST_LEAD`] of that joint so a held one is not run away from.
        let shown = self.position;
        if !self.torque() {
            // No torque: the profile is idle, rebased on the joint, so a re-enable starts from where it is, not from a lead it built.
            self.carrot = shown;
            self.velocity = 0.0;
        }
        self.position = self.carrot;
        self.step_model(dt);
        self.carrot = self.position.clamp(shown - MOST_LEAD, shown + MOST_LEAD);
        self.position = shown;
    }

    fn step_model(&mut self, dt: f64) {
        let by_hand = self.push.is_some();
        if let Some((from, by, held)) = self.push {
            let held = held + dt;
            self.position = from + by * (held / PUSH_MOVES).min(1.0);
            self.velocity = 0.0;
            self.push = (held < PUSH_LASTS).then_some((from, by, held));
        }
        let before = self.position;
        let before_velocity = self.velocity;
        if self.torque() && dt > 0.0 && !by_hand {
            let (min, max) = (
                f64::from(self.word(reg::LIMITS)),
                f64::from(self.word(reg::LIMITS + 2)),
            );
            let goal = f64::from(self.goal()).clamp(min.min(max), max.max(min));
            let gap = goal - self.position;
            let accel = self.accel();
            // The speed it may have and still stop at the goal.
            let wanted = gap.signum() * self.speed().min((2.0 * accel * gap.abs()).sqrt());
            self.velocity += (wanted - self.velocity).clamp(-accel * dt, accel * dt);
            let reach = self.velocity * dt;
            // Never past the goal.
            self.position += if reach.abs() >= gap.abs() && reach.signum() == gap.signum() {
                self.velocity = 0.0;
                gap
            } else {
                reach
            };
        } else {
            self.velocity = 0.0;
        }
        let velocity = if dt > 0.0 {
            (self.position - before) / dt
        } else {
            0.0
        };
        let moving = velocity.abs() >= 1.0;
        let accelerating = if dt > 0.0 {
            (self.velocity - before_velocity) / dt
        } else {
            0.0
        };
        let position = self.position();
        self.put(reg::POSITION, &position.to_le_bytes());
        let magnitude = velocity.abs().round().min(32_767.0) as u16;
        let signed = if velocity < 0.0 {
            magnitude | 0x8000
        } else {
            magnitude
        };
        self.put(reg::VELOCITY, &signed.to_le_bytes());
        self.regs[reg::MOVING] = u8::from(moving);
        // What a servo shows: gravity on the arm, the push of speeding up and a
        // little for moving (0.1% units); a joint held at rest with no arm to hold
        // shows none (the base, roll and pitch of lamp-75c9 read 0).
        let index = usize::from(self.id.saturating_sub(1)).min(4);
        let load: u16 = if self.torque() && by_hand {
            PUSH_LOAD
        } else if self.torque() {
            (self.gravity(index)
                + accelerating.abs() / 1_000.0 * LOAD_PER_ACCEL
                + velocity.abs() / 1_000.0 * LOAD_PER_SPEED)
                .min(1_000.0) as u16
        } else {
            0
        };
        // It warms with its load and cools toward the room.
        // Toward where this load settles, exactly (not a step of `COOL * dt`, which
        // overshoots for a `dt` of 120 s or more).
        let settles = AMBIENT + f64::from(load) / 1_000.0 * HEAT * 120.0;
        self.heat += (settles - self.heat) * (1.0 - (-COOL * dt).exp());
        self.regs[reg::TEMPERATURE] = self.heat.round().clamp(0.0, 255.0) as u8;
        self.put(reg::LOAD, &load.to_le_bytes());
        self.last = before;
    }
}

/// The bus: bytes the body wrote go in with [`Bus::feed`], the replies come out.
#[derive(Clone, Debug)]
pub struct Bus {
    servos: Vec<Servo>,
    buffer: Vec<u8>,
    pose: Pose,
    /// A MuJoCo world the servos follow (`--mujoco`).
    world: Option<crate::mujoco::Link>,
    /// Set by the watcher of the file `lamp-sim push` writes ([`Bus::pushed_by`]) when it found the file and took it.
    pushed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// What every servo stores unless told otherwise: the full 0..=4095, which `lamp-body` takes
/// as "no range stored" and keeps its own guard for.
pub const FULL: (u16, u16) = (0, 4095);

/// lamp-75c9's stored angle limits, read by the lamp's own `lamp-body` (a unit test comment at
/// #6184's head, `a_lamps_reach_is_90_percent_of_its_hardware_from_the_pose_on_each_side`: "75c9's
/// own ranges, read on 10 Nov: yaw 820-3268 from 2012, roll 897-3153 from 2059, pitch 1457-3029
/// from 1791"). Only those three are known: the shoulder and the elbow stay at [`FULL`] (their
/// reach comes from the arm's window, not stored ranges).
pub const RANGES_75C9: [(u16, u16); 5] = [(820, 3268), FULL, FULL, (897, 3153), (1457, 3029)];

/// The stored ranges asked of lamp-sim (`LAMP_SIM_SERVO_RANGES`): none or `full`, every servo at
/// [`FULL`]; `75c9`, [`RANGES_75C9`]; or a list `joint=LOW-HIGH,...` (joints `yaw`, `shoulder`,
/// `elbow`, `roll`, `pitch`), the rest at [`FULL`].
pub fn ranges_from(spec: Option<&str>) -> Result<[(u16, u16); 5], String> {
    let spec = spec.map(str::trim).unwrap_or("");
    match spec {
        "" | "full" => return Ok([FULL; 5]),
        "75c9" => return Ok(RANGES_75C9),
        _ => {}
    }
    let mut ranges = [FULL; 5];
    for part in spec.split(',') {
        let bad = || format!("LAMP_SIM_SERVO_RANGES: {part:?} is not joint=LOW-HIGH");
        let (joint, range) = part.trim().split_once('=').ok_or_else(bad)?;
        let k = ["yaw", "shoulder", "elbow", "roll", "pitch"]
            .iter()
            .position(|name| *name == joint.trim())
            .ok_or_else(|| format!("LAMP_SIM_SERVO_RANGES: no joint {joint:?}"))?;
        let (low, high) = range.split_once('-').ok_or_else(bad)?;
        let (low, high) = (
            low.trim().parse::<u16>().map_err(|_| bad())?,
            high.trim().parse::<u16>().map_err(|_| bad())?,
        );
        if low >= high || high > 4095 {
            return Err(format!(
                "LAMP_SIM_SERVO_RANGES: {part:?}: LOW below HIGH, HIGH at most 4095"
            ));
        }
        ranges[k] = (low, high);
    }
    Ok(ranges)
}

/// What the virtual lamp's servos store when `LAMP_SIM_SERVO_RANGES` is unset: a real lamp's spans, lamp-75c9's
/// ([`RANGES_75C9`], read from its servos), each moved by how far this body's home is from 75c9's ([`L75C9`]), so the base's
/// yaw, the head's roll and its pitch may go exactly as far each side of home as on that lamp, never farther. The shoulder and
/// the elbow stay at [`FULL`], as on 75c9 (their reach is the arm's window and the reach map).
pub fn real_ranges(counts: &Counts) -> [(u16, u16); 5] {
    let shift = |(low, high): (u16, u16), from: u16, to: u16| -> (u16, u16) {
        let by = i32::from(to) - i32::from(from);
        let moved = |value: u16| (i32::from(value) + by).clamp(0, 4095) as u16;
        (moved(low), moved(high))
    };
    let mut ranges = RANGES_75C9;
    // `home` is pitch, roll, yaw; the servos are yaw, shoulder, elbow, roll, pitch.
    ranges[0] = shift(RANGES_75C9[0], L75C9.home[2], counts.home[2]);
    ranges[3] = shift(RANGES_75C9[3], L75C9.home[1], counts.home[1]);
    ranges[4] = shift(RANGES_75C9[4], L75C9.home[0], counts.home[0]);
    ranges
}

/// The stored ranges for `LAMP_SIM_SERVO_RANGES` on a body with these counts: unset or empty, a real lamp's
/// ([`real_ranges`]); otherwise [`ranges_from`] (`full` for none stored, `75c9`, or a list).
pub fn stored_ranges_from(spec: Option<&str>, counts: &Counts) -> Result<[(u16, u16); 5], String> {
    match spec.map(str::trim) {
        None | Some("") => Ok(real_ranges(counts)),
        Some(spec) => ranges_from(Some(spec)),
    }
}

/// The counts of one lamp's body: where its servos are found folded, and what `lamp-body` is
/// told of its home, folded arm and stand (`--home`, `--folded-arm`, `--stand`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// Found folded, in the servos' order: base yaw, shoulder, elbow, head roll, head pitch.
    pub found: [u16; 5],
    /// The head's home: pitch, roll, yaw.
    pub home: [u16; 3],
    /// The folded arm: shoulder, elbow.
    pub folded_arm: [u16; 2],
    /// The stand: pitch, roll, yaw, shoulder, elbow.
    pub stand: [u16; 5],
}

/// lamp-fc4b's, the default (its measured home).
pub const FC4B: Counts = Counts {
    found: [2028, 2048, 1946, 2085, 1817],
    home: [1817, 2085, 2028],
    folded_arm: [2048, 1946],
    stand: [1772, 2085, 2028, 2621, 2558],
};

/// lamp-75c9's. Sources: the arm (shoulder 2076, elbow 2045 folded; 2639 and 2570 at the stand) and the head's folded pitch
/// 1791 are `get body` read on 10 Nov (the same numbers are in `docs/lamp.model.json`, "measured"). The head's roll, yaw and
/// stand pose are the real lamp-body's own journal reads of lamp-75c9 on 11 Nov, as [pitch, roll, yaw]: standing at 17:35
/// [1780, 2057, 2026]; folded at 17:42 [1756-1760, 2057, 2000] (pitch read mid-move, not used); folded at 18:05
/// [1785, 2057, 1999]. So roll is 2057 and yaw 2000 folded (1999-2000 in both folded reads), the stand's head pose is the 17:35
/// read, and the folded pitch stays the 10 Nov `get body` 1791 (the 18:05 journal read is 1785, 6 counts or half a degree under it).
pub const L75C9: Counts = Counts {
    found: [2000, 2076, 2045, 2057, 1791],
    home: [1791, 2057, 2000],
    folded_arm: [2076, 2045],
    stand: [1780, 2057, 2026, 2639, 2570],
};

/// The body counts asked of lamp-sim (`LAMP_SIM_ARM`): none or `fc4b`, [`FC4B`]; `75c9`, [`L75C9`].
pub fn counts_from(spec: Option<&str>) -> Result<Counts, String> {
    match spec.map(str::trim).unwrap_or("") {
        "" | "fc4b" => Ok(FC4B),
        "75c9" => Ok(L75C9),
        other => Err(format!("LAMP_SIM_ARM: {other:?} is fc4b or 75c9")),
    }
}

/// [`counts_from`] for a run: in a MuJoCo world (`--mujoco`) with none asked, 75c9's, the lamp it is compared with.
pub fn counts_for(spec: Option<&str>, mujoco: bool) -> Result<Counts, String> {
    let asked = spec.map(str::trim).filter(|spec| !spec.is_empty());
    counts_from(asked.or(mujoco.then_some("75c9")))
}

impl Bus {
    /// A bus of servos 1 to 5, found at `found` counts, free inside `limits`.
    pub fn new(found: [u16; 5], limits: [(u16, u16); 5]) -> Self {
        Bus {
            servos: IDS
                .iter()
                .enumerate()
                .map(|(k, id)| Servo::new(*id, found[k], limits[k].0, limits[k].1))
                .collect(),
            buffer: Vec::new(),
            pose: Pose::default(),
            world: None,
            pushed: Default::default(),
        }
    }

    /// A push is asked by writing `file` ([`Servo::push`], on the base). Nothing in a MuJoCo world, which owns the joints.
    ///
    /// The file is looked for by a thread of its own, every [`PUSH_LOOK`] seconds: a file-system call in the thread that
    /// serves the servo port held it past the body's wait for a reply (an unlink on a busy disk), the body's reads went
    /// unanswered meanwhile, and 5 missed in a row end a gesture ("the body dropped nod: the body gave no reason").
    pub fn pushed_by(self, file: std::path::PathBuf) -> Self {
        let flag = std::sync::Arc::downgrade(&self.pushed);
        std::thread::spawn(move || {
            while let Some(pushed) = flag.upgrade() {
                if std::fs::remove_file(&file).is_ok() {
                    pushed.store(true, std::sync::atomic::Ordering::Release);
                }
                drop(pushed);
                std::thread::sleep(std::time::Duration::from_secs_f64(PUSH_LOOK));
            }
        });
        self
    }

    /// The servos follow `world` while it answers (`--mujoco`).
    pub fn following(mut self, world: crate::mujoco::Link) -> Self {
        self.world = Some(world);
        self
    }

    /// Where the servos are, kept up to date by [`Bus::step`].
    pub fn pose(&self) -> Pose {
        std::sync::Arc::clone(&self.pose)
    }

    pub fn servos(&self) -> &[Servo] {
        &self.servos
    }

    /// `dt` seconds pass.
    pub fn step(&mut self, dt: f64) {
        // A process that was stopped (a laptop asleep) hands the whole gap over:
        // the servos move and warm for at most this long, as one tick of a lamp would.
        let dt = dt.min(MOST_STEP);
        if self
            .pushed
            .swap(false, std::sync::atomic::Ordering::Acquire)
            && self.world.is_none()
            && let Some(base) = self.servos.first_mut()
        {
            base.push();
        }
        let answer = self.world.as_ref().and_then(|world| world.answer_at());
        let mut targets = [0u16; 5];
        for (k, (servo, slot)) in self.servos.iter_mut().zip(self.pose.iter()).enumerate() {
            if answer.is_none() {
                servo.unfollow(); // the model's own steps from this tick on, from where the world left it
            }
            servo.step(dt);
            if let Some((positions, loads, at)) = answer {
                servo.follow(positions[k], loads[k], at);
            }
            targets[k] = servo.target(); // after the observation is taken in
            slot.store(servo.position(), std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(world) = &self.world {
            let torque: Vec<bool> = self.servos.iter().map(Servo::torque_on).collect();
            if let Ok(torque) = torque.try_into() {
                world.asked(targets, torque);
            }
        }
    }

    fn servo(&mut self, id: u8) -> Option<&mut Servo> {
        self.servos.iter_mut().find(|servo| servo.id == id)
    }

    /// Bytes from the body; what the servos answer, in order. A packet cut
    /// short waits for the rest; bytes that start no packet are dropped.
    ///
    /// Of several requests fed at once only the last is answered. lamp-body sends one request and waits 12 ms for its
    /// reply, then sends the next: when the thread serving the port was held off from the CPU (the lamp's other programs
    /// starting together on a busy machine), the requests of that wait are all in the port, every one but the last given
    /// up by the body, and answering them all leaves a pile of replies it ends on ("64 unexpected bytes before a
    /// request"). The requests are all carried out; only the replies of the abandoned ones are left out.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        // Where the last request's answer starts in `out`.
        let mut last = 0;
        loop {
            let Some(start) = self.buffer.windows(2).position(|w| w == [0xff, 0xff]) else {
                // Keep a lone 0xff, which may be a packet's first byte.
                let keep = usize::from(self.buffer.last() == Some(&0xff));
                let cut = self.buffer.len() - keep;
                self.buffer.drain(..cut);
                out.drain(..last);
                return out;
            };
            self.buffer.drain(..start);
            if self.buffer.len() < 4 {
                out.drain(..last);
                return out;
            }
            let length = usize::from(self.buffer[3]);
            let total = length + 4;
            if length < 2 || total > 250 {
                self.buffer.drain(..2);
                continue;
            }
            if self.buffer.len() < total {
                out.drain(..last);
                return out;
            }
            let packet: Vec<u8> = self.buffer.drain(..total).collect();
            let sum = packet[2..total - 1]
                .iter()
                .fold(0u8, |s, b| s.wrapping_add(*b));
            if !sum != packet[total - 1] {
                continue;
            }
            last = out.len();
            self.packet(packet[2], packet[4], &packet[5..total - 1], &mut out);
        }
    }

    fn packet(&mut self, id: u8, instruction: u8, data: &[u8], out: &mut Vec<u8>) {
        match instruction {
            PING => {
                if let Some(servo) = self.servo(id) {
                    status(servo.id, &[], out);
                }
            }
            READ if data.len() == 2 => {
                if let Some(servo) = self.servo(id) {
                    let (at, count) = (usize::from(data[0]), usize::from(data[1]));
                    let end = (at + count).min(256);
                    let bytes = servo.regs[at.min(256)..end].to_vec();
                    status(servo.id, &bytes, out);
                }
            }
            WRITE if !data.is_empty() => {
                let at = usize::from(data[0]);
                let targets: Vec<u8> = if id == BROADCAST {
                    IDS.to_vec()
                } else {
                    vec![id]
                };
                for target in targets {
                    if let Some(servo) = self.servo(target) {
                        servo.put(at, &data[1..]);
                        if id != BROADCAST {
                            status(servo.id, &[], out);
                        }
                    }
                }
            }
            SYNC_READ if data.len() >= 2 => {
                let (at, count) = (usize::from(data[0]), usize::from(data[1]));
                for wanted in &data[2..] {
                    if let Some(servo) = self.servo(*wanted) {
                        let end = (at + count).min(256);
                        let bytes = servo.regs[at.min(256)..end].to_vec();
                        status(servo.id, &bytes, out);
                    }
                }
            }
            SYNC_WRITE if data.len() >= 2 => {
                let (at, count) = (usize::from(data[0]), usize::from(data[1]));
                for entry in data[2..].chunks_exact(count + 1) {
                    if let Some(servo) = self.servo(entry[0]) {
                        servo.put(at, &entry[1..]);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A status packet from servo `id`, no error, with `parameters`.
fn status(id: u8, parameters: &[u8], out: &mut Vec<u8>) {
    let mut packet = vec![0xff, 0xff, id, parameters.len() as u8 + 2, 0];
    packet.extend_from_slice(parameters);
    let sum = packet[2..].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    packet.push(!sum);
    out.extend(packet);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: u8, instruction: u8, parameters: &[u8]) -> Vec<u8> {
        let mut packet = vec![0xff, 0xff, id, parameters.len() as u8 + 2, instruction];
        packet.extend_from_slice(parameters);
        let sum = packet[2..].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        packet.push(!sum);
        packet
    }

    fn bus() -> Bus {
        Bus::new([2000, 2100, 2200, 2048, 2048], [(0, 4095); 5])
    }

    /// Two reads in one feed (the body gave up on the first while the serving thread was held off): the answer is the
    /// second's alone, and a write fed with them is still carried out.
    #[test]
    fn of_several_requests_fed_at_once_only_the_last_is_answered() {
        let mut bus = bus();
        let one = bus.feed(&request(1, READ, &[reg::LOAD as u8, 2]));
        let two = bus.feed(&request(2, READ, &[reg::LOAD as u8, 2]));
        assert!(!one.is_empty() && !two.is_empty());
        let mut both = request(1, READ, &[reg::LOAD as u8, 2]);
        both.extend(request(2, READ, &[reg::LOAD as u8, 2]));
        assert_eq!(bus.feed(&both), two, "only the second's answer");
        // A write after a read: nothing of the read's answer is left (the body gave up on it).
        let mut mixed = request(1, READ, &[reg::LOAD as u8, 2]);
        mixed.extend(request(2, WRITE, &[reg::TORQUE as u8, 1]));
        assert_eq!(
            bus.feed(&mixed),
            bus.feed(&request(2, WRITE, &[reg::TORQUE as u8, 1]))
        );
        assert!(bus.servos()[1].torque_on());
    }

    /// `--mujoco`: the body's goal and torque reach the world, and the world's
    /// position and load are what the body reads back (its own model's are
    /// not); with the world gone quiet, the servo follows its own model again.
    #[test]
    fn with_a_mujoco_world_the_body_reads_the_worlds_position_and_load() {
        use std::io::{BufRead as _, BufReader, Write as _};
        let dir = std::env::temp_dir().join(format!("lamp-sim-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("world.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let mut bus = bus().following(crate::mujoco::Link::start(socket));
        bus.feed(&request(2, WRITE, &[reg::TORQUE as u8, 1]));
        // Shoulder (id 2) to 2400.
        bus.feed(&request(2, WRITE, &[reg::GOAL as u8, 0x60, 0x09]));
        bus.step(0.01);
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        // The first line may be from before the goal: read until it asks for a step toward 2400.
        let by = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            let reached = serde_json::from_str::<serde_json::Value>(&line)
                .is_ok_and(|asked| asked["goals"][1].as_u64().is_some_and(|goal| goal > 2100));
            if reached || std::time::Instant::now() > by {
                break;
            }
            writeln!(
                &stream,
                r#"{{"positions":[2000,2100,2200,2048,2048],"loads":[0,0,0,0,0]}}"#
            )
            .unwrap();
            bus.step(0.01);
        }
        let asked: serde_json::Value = serde_json::from_str(&line).unwrap();
        // What the world is asked is the model's own step toward the goal (the profile's), not the goal itself.
        let step = asked["goals"][1].as_u64().unwrap();
        assert!(step > 2100 && step < 2400, "{line}");
        assert_eq!(asked["torque"][1], true);
        // The world holds the shoulder short of its goal, under load.
        writeln!(
            &stream,
            r#"{{"positions":[2000,2150,2200,2048,2048],"loads":[0,640,0,0,0]}}"#
        )
        .unwrap();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while bus.servos()[1].position() != 2150 && std::time::Instant::now() < by {
            std::thread::sleep(std::time::Duration::from_millis(5));
            bus.step(0.001);
        }
        assert_eq!(
            bus.servos()[1].position(),
            2150,
            "the world's, not the model's"
        );
        let out = bus.feed(&request(2, READ, &[reg::LOAD as u8, 2]));
        assert_eq!(u16::from_le_bytes([out[5], out[6]]), 640, "{out:?}");
        // Quiet past FRESH: the model moves it on toward its goal again.
        std::thread::sleep(crate::mujoco::FRESH + std::time::Duration::from_millis(50));
        bus.step(0.05);
        assert!(bus.servos()[1].position() > 2150);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A world holding a joint short of its goal: its motion, not the model's run-on, is what the body reads, and the bus steps far
    /// more often than the world answers (2 ms against 20 ms), so the speed holds between answers.
    #[test]
    fn a_joint_the_world_holds_reads_no_speed_and_moves_only_when_the_world_moves_it() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut servo = Servo::new(1, 2000, 0, 4095);
        servo.put(reg::TORQUE, &[1]);
        servo.put(reg::GOAL, &3000u16.to_le_bytes());
        let speed = |servo: &Servo| servo.word(reg::VELOCITY);
        // The model alone would be speeding toward 3000 now.
        servo.step(0.1);
        assert!(speed(&servo) > 0);
        // The world holds it at 2000, in two answers 20 ms apart: no speed. Torque on and the goal 1000 away: still trying, MOVING.
        servo.follow(2000, 0, t0);
        servo.follow(2000, 0, t0 + Duration::from_millis(20));
        assert_eq!(speed(&servo), 0, "the world's speed, not the model's");
        assert_eq!(servo.regs[reg::MOVING], 1);
        // Held AT its goal with torque on: not moving.
        servo.put(reg::GOAL, &2000u16.to_le_bytes());
        servo.follow(2000, 0, t0 + Duration::from_millis(40));
        assert_eq!(servo.regs[reg::MOVING], 0);
        // The world moves it 20 counts in 20 ms: 1000 a second, and it stays 1000 on every 2 ms look before the next answer.
        servo.follow(2020, 0, t0 + Duration::from_millis(60));
        for _ in 0..10 {
            servo.follow(2020, 0, t0 + Duration::from_millis(60)); // the cached answer again
            assert_eq!(speed(&servo), 1000, "steady between answers");
            assert_eq!(servo.regs[reg::MOVING], 1);
        }
        // Torque off, goal anywhere, at rest in the world: not moving.
        servo.put(reg::TORQUE, &[0]);
        servo.put(reg::GOAL, &3500u16.to_le_bytes());
        servo.follow(2020, 0, t0 + Duration::from_millis(80));
        assert_eq!(speed(&servo), 0);
        assert_eq!(servo.regs[reg::MOVING], 0);
        // Downward is signed, as the servo reports it.
        servo.follow(2000, 0, t0 + Duration::from_millis(100));
        assert_eq!(speed(&servo), 1000 | 0x8000);
    }

    /// The real tick: the bus steps every 2 ms and the world answers every 20 ms (the same answer repeated between).
    /// From rest, the world is asked for targets that MOVE toward the goal (not "hold"), within the lead, and a joint it holds
    /// reads no speed on any tick.
    #[test]
    fn at_the_real_2_ms_tick_the_world_is_asked_to_move_from_rest_and_its_speed_is_steady() {
        use std::time::Instant;
        let dir = std::env::temp_dir().join(format!("lamp-sim-tick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link = crate::mujoco::Link::start(dir.join("no-world.sock"));
        let mut bus = bus().following(link.clone());
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xb8, 0x0b])); // 3000, from 2000
        let mut last_target = 2000;
        let mut moved_every_answer = true;
        for k in 0..100 {
            // A new answer every 10 ticks (20 ms), the cached one between; the world holds the joint at 2000.
            if k % 10 == 0 {
                link.answered([2000, 2100, 2200, 2048, 2048], [0; 5], Instant::now());
            }
            bus.step(0.002);
            let (asked, _) = link.last_asked();
            if k % 10 == 9 {
                moved_every_answer &= asked[0] > last_target || asked[0] >= 2000 + 59;
                last_target = asked[0];
            }
            let speed = bus.servos()[0].word(reg::VELOCITY);
            assert_eq!(speed, 0, "tick {k}: a held joint reads no speed");
        }
        let (asked, _) = link.last_asked();
        assert!(asked[0] > 2000, "the world is asked to move: {}", asked[0]);
        assert!(
            asked[0] <= 2060,
            "within the lead of the world's joint: {}",
            asked[0]
        );
        assert!(moved_every_answer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The servo's profile reaches the world: it is asked for the model's profile-limited step, so a speed cap, a stored range and
    /// the acceleration are the world's too.
    #[test]
    fn the_world_is_asked_for_the_profile_limited_step_not_the_bare_goal() {
        let dir = std::env::temp_dir().join(format!("lamp-sim-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link = crate::mujoco::Link::start(dir.join("no-world.sock"));
        let mut bus = Bus::new(
            [2000, 2100, 2200, 2048, 2048],
            [(0, 4095), (0, 4095), (0, 4095), (0, 4095), (0, 2300)],
        )
        .following(link.clone());
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::GOAL_VELOCITY as u8, 100, 0])); // 100 counts a second
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xb8, 0x0b])); // 3000
        bus.feed(&request(5, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(5, WRITE, &[reg::GOAL as u8, 0x10, 0x27])); // 10000: past its stored 2300
        for _ in 0..10 {
            bus.step(0.02);
        }
        let (asked, torque) = link.last_asked();
        assert!(torque[0] && torque[4] && !torque[1]);
        // 0.2 s at 100 counts a second from 2000: at most 20 counts on, nowhere near 3000.
        assert!(
            asked[0] > 2000 && asked[0] <= 2025,
            "yaw asked for {}",
            asked[0]
        );
        // The stored range holds: never past 2300.
        assert!(asked[4] <= 2300, "pitch asked for {}", asked[4]);
        // A joint with torque off is asked for where it is.
        assert_eq!(asked[1], 2100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The transitions (Reviewer, 1 Dec): a bus with a link whose answers the test places, at the real 2 ms tick.
    fn held_at_2000_with_a_lead() -> (Bus, crate::mujoco::Link) {
        let dir = std::env::temp_dir().join(format!(
            "lamp-sim-trans-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("t").len()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let link = crate::mujoco::Link::start(dir.join("no-world.sock"));
        let mut bus = bus().following(link.clone());
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xb8, 0x0b])); // 3000
        for k in 0..150 {
            if k % 10 == 0 {
                link.answered(
                    [2000, 2100, 2200, 2048, 2048],
                    [0; 5],
                    std::time::Instant::now(),
                );
            }
            bus.step(0.002);
        }
        assert_eq!(link.last_asked().0[0], 2060, "the lead is built");
        (bus, link)
    }

    #[test]
    fn a_world_that_goes_quiet_hands_over_from_rest_not_from_the_profile_s_run_up() {
        let (mut bus, link) = held_at_2000_with_a_lead();
        link.answered(
            [2000, 2100, 2200, 2048, 2048],
            [0; 5],
            std::time::Instant::now() - crate::mujoco::FRESH - std::time::Duration::from_millis(50),
        );
        bus.step(0.002);
        // A joint at rest in the world: the model's first step is a 40 counts a second step, not 3000.
        assert_eq!(
            bus.servos()[0].position(),
            2000,
            "the first fallback step stays at rest"
        );
        assert!(
            bus.servos()[0].word(reg::VELOCITY) <= 100,
            "speed {}",
            bus.servos()[0].word(reg::VELOCITY)
        );
    }

    #[test]
    fn torque_off_and_on_again_starts_from_the_joint_not_from_the_lead_it_built() {
        let (mut bus, link) = held_at_2000_with_a_lead();
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 0]));
        link.answered(
            [2000, 2100, 2200, 2048, 2048],
            [0; 5],
            std::time::Instant::now(),
        );
        bus.step(0.002);
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xd0, 0x07])); // goal = actual = 2000
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.step(0.002);
        assert_eq!(
            link.last_asked().0[0],
            2000,
            "re-enabled at its goal: asked to stay"
        );
    }

    #[test]
    fn a_world_that_answers_again_is_asked_from_its_own_position_at_once() {
        let (mut bus, link) = held_at_2000_with_a_lead();
        let stale =
            std::time::Instant::now() - crate::mujoco::FRESH - std::time::Duration::from_millis(50);
        link.answered([2000, 2100, 2200, 2048, 2048], [0; 5], stale);
        for _ in 0..200 {
            bus.step(0.002); // the model's own steps carry it well away from 2000
        }
        assert!(
            bus.servos()[0].position() > 2100,
            "{}",
            bus.servos()[0].position()
        );
        link.answered(
            [2000, 2100, 2200, 2048, 2048],
            [0; 5],
            std::time::Instant::now(),
        );
        bus.step(0.002);
        let asked = link.last_asked().0[0];
        assert!(
            asked <= 2000 + 60,
            "the first target after the world is back is {asked}, from before it"
        );
    }

    /// A bus whose servos were found at `found` (lamp-sim's own `found_bus`).
    fn bus_from(found: [u16; 5]) -> Bus {
        Bus::new(found, [(0, 4095); 5])
    }

    #[test]
    fn a_sync_read_answers_one_status_packet_for_each_servo() {
        let mut bus = bus();
        let out = bus.feed(&request(
            BROADCAST,
            SYNC_READ,
            &[reg::POSITION as u8, 2, 1, 2, 3, 4, 5],
        ));
        assert_eq!(out.len(), 5 * 8);
        assert_eq!(
            &out[..8],
            &[0xff, 0xff, 1, 4, 0, 0xd0, 0x07, !(1u8 + 4 + 0xd0 + 7)]
        );
    }

    #[test]
    fn a_sync_write_sets_goals_and_the_position_follows_at_the_speed_cap() {
        let mut bus = bus();
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::GOAL_VELOCITY as u8, 100, 0]));
        let mut goals = vec![reg::GOAL as u8, 2];
        goals.extend([1, 0xe8, 0x07]);
        bus.feed(&request(BROADCAST, SYNC_WRITE, &goals));
        assert_eq!(bus.servos()[0].goal(), 2024);
        bus.step(0.1);
        assert_eq!(bus.servos()[0].position(), 2010);
        bus.step(10.0);
        assert_eq!(bus.servos()[0].position(), 2024);
    }

    #[test]
    fn without_torque_it_stays_where_it_is() {
        let mut bus = bus();
        bus.feed(&request(2, WRITE, &[reg::GOAL as u8, 0x00, 0x08]));
        bus.step(5.0);
        assert_eq!(bus.servos()[1].position(), 2100);
    }

    #[test]
    fn a_packet_in_two_pieces_is_answered_once_and_noise_is_skipped() {
        let mut bus = bus();
        let packet = request(3, PING, &[]);
        assert!(bus.feed(&[0x00, 0x12]).is_empty());
        assert!(bus.feed(&packet[..3]).is_empty());
        let out = bus.feed(&packet[3..]);
        assert_eq!(out, vec![0xff, 0xff, 3, 2, 0, !(3u8 + 2)]);
    }

    #[test]
    fn a_bad_checksum_gets_no_answer() {
        let mut bus = bus();
        let mut packet = request(3, PING, &[]);
        *packet.last_mut().unwrap() ^= 1;
        assert!(bus.feed(&packet).is_empty());
    }

    #[test]
    fn it_speeds_up_by_its_acceleration_and_stops_at_the_goal_without_overshooting() {
        let mut bus = bus();
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::ACCELERATION as u8, 10]));
        bus.feed(&request(1, WRITE, &[reg::GOAL_VELOCITY as u8, 0xe8, 0x03]));
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xd0, 0x08]));
        // 1,000 counts a second squared: after 0.1 s it has moved 5 counts, not 100.
        bus.step(0.1);
        let early = i32::from(bus.servos()[0].position()) - 2000;
        assert!((1..=10).contains(&early), "{early}");
        let mut last = bus.servos()[0].position();
        for _ in 0..400 {
            bus.step(0.05);
            let now = bus.servos()[0].position();
            assert!(now >= last && now <= 2256, "{now}");
            last = now;
        }
        assert_eq!(bus.servos()[0].position(), 2256);
    }

    #[test]
    fn the_arm_shows_a_gravity_load_the_base_does_not_and_it_warms_under_it() {
        let mut bus = bus();
        for id in [1u8, 2] {
            bus.feed(&request(id, WRITE, &[reg::TORQUE as u8, 1]));
        }
        // The shoulder raised a quarter turn from where it was found: level link.
        bus.feed(&request(2, WRITE, &[reg::GOAL as u8, 0x34, 0x0c]));
        for _ in 0..2_000 {
            bus.step(0.05);
        }
        let (yaw, shoulder) = (&bus.servos()[0], &bus.servos()[1]);
        let load = |s: &Servo| u16::from_le_bytes([s.regs[reg::LOAD], s.regs[reg::LOAD + 1]]);
        assert!(
            load(shoulder) > load(yaw) + 100,
            "{} {}",
            load(shoulder),
            load(yaw)
        );
        assert!(shoulder.regs[reg::TEMPERATURE] > yaw.regs[reg::TEMPERATURE]);
    }

    #[test]
    fn a_long_gap_neither_overshoots_the_heat_nor_throws_the_servo() {
        // One step of an hour (the exact update) settles at the load's own
        // temperature and never passes it, however long the gap.
        let mut servo = Servo::new(1, 2000, 0, 4095);
        servo.heat = 80.0;
        servo.step(3_600.0);
        assert!(
            servo.heat < AMBIENT + 1.0 && servo.heat >= AMBIENT,
            "{}",
            servo.heat
        );
    }

    #[test]
    fn a_long_gap_moves_a_servo_for_one_tick_not_the_whole_gap() {
        // Torque on, a far goal, a speed cap of 1,000 counts a second: an hour's gap
        // is handed over in steps no longer than MOST_STEP, so the servo moves at
        // most speed * MOST_STEP (+ a count), not the 2,000 counts to its goal.
        let mut bus = bus();
        bus.feed(&request(1, WRITE, &[reg::TORQUE as u8, 1]));
        bus.feed(&request(1, WRITE, &[reg::GOAL_VELOCITY as u8, 0xe8, 0x03]));
        bus.feed(&request(1, WRITE, &[reg::GOAL as u8, 0xa0, 0x0f]));
        assert_eq!(bus.servos()[0].goal(), 4000);
        let before = f64::from(bus.servos()[0].position());
        bus.step(3_600.0);
        let moved = f64::from(bus.servos()[0].position()) - before;
        assert!(moved > 0.0 && moved <= 1_000.0 * MOST_STEP + 1.0, "{moved}");
    }

    #[test]
    fn at_lamp_75c9s_standing_pose_the_arm_reads_what_the_lamp_read() {
        // Stand 2639 / 2570 counts for the shoulder and elbow, torque on, still:
        // lamp-75c9 (11756) read 0.09 to 0.10 and 0.16, the others 0.
        let mut bus = bus_from([2028, 2048, 1946, 2085, 1817]);
        for id in 1u8..=5 {
            bus.feed(&request(id, WRITE, &[reg::TORQUE as u8, 1]));
        }
        bus.feed(&request(2, WRITE, &[reg::GOAL as u8, 0x4f, 0x0a]));
        bus.feed(&request(3, WRITE, &[reg::GOAL as u8, 0x0a, 0x0a]));
        for _ in 0..400 {
            bus.step(0.05);
        }
        let load = |at: usize| {
            let servo = &bus.servos()[at];
            f64::from(u16::from_le_bytes([
                servo.regs[reg::LOAD],
                servo.regs[reg::LOAD + 1],
            ])) / 1_000.0
        };
        assert!((0.09..=0.10).contains(&load(1)), "shoulder {}", load(1));
        assert!((0.15..=0.17).contains(&load(2)), "elbow {}", load(2));
        assert_eq!((load(0), load(3), load(4)), (0.0, 0.0, 0.0));
        // And it has warmed to where the lamp read (shoulder 48 to 49, elbow 52 to 55).
        for _ in 0..4_000 {
            bus.step(0.25);
        }
        let heat = |at: usize| f64::from(bus.servos()[at].regs[reg::TEMPERATURE]);
        assert!((47.0..=50.0).contains(&heat(1)), "shoulder {}", heat(1));
        assert!((51.0..=55.0).contains(&heat(2)), "elbow {}", heat(2));
        assert_eq!(heat(0), AMBIENT);
    }

    #[test]
    fn stored_ranges_default_to_full_and_take_75c9s_or_a_list() {
        assert_eq!(ranges_from(None).unwrap(), [FULL; 5]);
        assert_eq!(ranges_from(Some("full")).unwrap(), [FULL; 5]);
        assert_eq!(ranges_from(Some("75c9")).unwrap(), RANGES_75C9);
        assert_eq!(
            ranges_from(Some("yaw=820-3268, pitch=1457-3029")).unwrap(),
            [(820, 3268), FULL, FULL, FULL, (1457, 3029)]
        );
        for bad in [
            "yaw",
            "yaw=5",
            "nose=1-2",
            "yaw=9-3",
            "yaw=1-5000",
            "yaw=a-b",
        ] {
            assert!(ranges_from(Some(bad)).is_err(), "{bad}");
        }
    }

    /// The virtual lamp's servos store a real lamp's spans unless told otherwise: 75c9's on 75c9's counts, the same widths
    /// around fc4b's home on fc4b's; `full` still stores none.
    #[test]
    fn stored_ranges_default_to_a_real_lamps_spans_around_this_bodys_home() {
        assert_eq!(stored_ranges_from(None, &L75C9).unwrap(), RANGES_75C9);
        assert_eq!(stored_ranges_from(Some(""), &L75C9).unwrap(), RANGES_75C9);
        let fc4b = stored_ranges_from(None, &FC4B).unwrap();
        assert_eq!(fc4b[0], (820 + 28, 3268 + 28));
        assert_eq!(fc4b[3], (897 + 28, 3153 + 28));
        assert_eq!(fc4b[4], (1457 + 26, 3029 + 26));
        assert_eq!((fc4b[1], fc4b[2]), (FULL, FULL));
        for (joint, home) in [(0, FC4B.home[2]), (3, FC4B.home[1]), (4, FC4B.home[0])] {
            let (low, high) = fc4b[joint];
            assert!(low < home && home < high, "joint {joint}");
        }
        assert_eq!(stored_ranges_from(Some("full"), &FC4B).unwrap(), [FULL; 5]);
        assert_eq!(
            stored_ranges_from(Some("75c9"), &FC4B).unwrap(),
            RANGES_75C9
        );
    }

    #[test]
    fn in_a_mujoco_world_the_counts_are_75c9s_unless_asked() {
        assert_eq!(counts_for(None, true).unwrap(), L75C9);
        assert_eq!(counts_for(Some(" "), true).unwrap(), L75C9);
        assert_eq!(counts_for(Some("fc4b"), true).unwrap(), FC4B);
        assert_eq!(counts_for(None, false).unwrap(), FC4B);
        assert!(counts_for(Some("fc4c"), true).is_err());
    }

    #[test]
    fn the_body_counts_default_to_fc4b_and_75c9_is_a_preset() {
        assert_eq!(counts_from(None).unwrap(), FC4B);
        assert_eq!(counts_from(Some("fc4b")).unwrap(), FC4B);
        assert_eq!(counts_from(Some("75c9")).unwrap(), L75C9);
        assert!(counts_from(Some("fc4c")).is_err());
        // Found folded at the folded arm and the head's home, in the servos' order.
        for lamp in [FC4B, L75C9] {
            assert_eq!(lamp.found[1..3], lamp.folded_arm);
            assert_eq!([lamp.found[4], lamp.found[3], lamp.found[0]], lamp.home);
        }
        assert_eq!(
            L75C9.stand,
            [1780, 2057, 2026, 2639, 2570],
            "the journal's standing read and get body's arm"
        );
        assert_eq!(L75C9.home, [1791, 2057, 2000]);
    }

    #[test]
    fn a_push_turns_the_base_holds_it_against_its_goal_and_lets_go() {
        let file = crate::test_root().join(format!("lsm-push-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let mut bus = Bus::new([2000; 5], [(1000, 3000); 5]).pushed_by(file.clone());
        bus.servos[0].put(reg::TORQUE, &[1]);
        // The file is taken, and the flag set, by the watcher thread within a look or two.
        let by = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !bus.pushed.load(std::sync::atomic::Ordering::Acquire)
            && std::time::Instant::now() < by
        {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for _ in 0..150 {
            bus.step(0.01); // 1.5 s: taken and held, the goal still 2000
        }
        let base = &bus.servos()[0];
        assert!(!file.exists());
        assert_eq!(base.position(), 2150);
        assert_eq!(base.word(reg::LOAD), PUSH_LOAD);
        assert_eq!(bus.servos()[1].position(), 2000);
        for _ in 0..300 {
            bus.step(0.01); // let go: back to its goal
        }
        assert_eq!(bus.servos()[0].position(), 2000);
        assert_eq!(bus.servos()[0].word(reg::LOAD), 0);
    }
}
