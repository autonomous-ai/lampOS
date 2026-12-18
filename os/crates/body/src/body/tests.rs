//! The body against five simulated servos: what it writes, where it stops.
use super::*;
use crate::HEAD_STALL_LOAD_MOST;
use std::{cell::Cell, collections::VecDeque, rc::Rc};

#[derive(Clone, Copy)]
struct Servo {
    position: f32,
    goal: u16,
    torque: u8,
    acceleration: u8,
    speed: u16,
    status: u8,
    load: u16,
    temperature: u8,
    answers: bool,
    /// Its force limit (register 48), and whether a write of it is kept.
    force: u16,
    keeps_force: bool,
    /// Its own lower and upper position limits (registers 9 and 11).
    range: (u16, u16),
    /// Its own maximum acceleration (register 85, EEPROM): a write of a
    /// higher acceleration reads back as this, as the STS3215s capped at 50
    /// do (#7946). 254 on most.
    max_acceleration: u8,
}

/// Something that happens to one servo at a given time.
#[derive(Clone, Copy)]
enum Event {
    Flag(u8),
    Push(f32),
    /// Moved this far at 1,500 counts a second, a fall under `READ_JUMP`
    /// (300 counts a step) so it is not a bad read. The real speed is not
    /// measured: the 16:45 journal has only before and after.
    Fall(f32),
    Heat(u8),
    /// One reading of this temperature, then back to what it was.
    HeatOnce(u8),
}

/// Five servos on one wire, moved by simulated time.
struct Lamp {
    time: Rc<Cell<Duration>>,
    servos: [Servo; 5],
    incoming: VecDeque<u8>,
    accepted: Vec<u8>,
    /// Every sync write of goals: (servo id, goal) as sent.
    goals: Vec<Vec<(u8, u16)>>,
    /// Every single-servo register write: (servo id, address, bytes).
    registers: Vec<(u8, u8, Vec<u8>)>,
    /// Where every servo read (within its turn) at each of `registers`.
    register_positions: Vec<[u16; 5]>,
    /// When each of `goals` and of `registers` was written.
    goal_times: Vec<Duration>,
    /// Where every servo read (within its turn) at each of `goals`.
    goal_positions: Vec<[u16; 5]>,
    register_times: Vec<Duration>,
    /// One servo cannot pass this position and presses on it instead.
    wall: Option<(usize, f32)>,
    /// One servo cannot go under this position, as an arm that meets its
    /// rest before its folded count (a factory lamp's elbow, 23 Nov, 61 counts up, its
    /// head askew under it): it stops there and reads this load while its
    /// goal is under it, 20 once the goal is where it rests. Servo,
    /// position, load.
    floor: Option<(usize, f32, u16)>,
    /// One servo stops this many counts short of any goal, as a real one
    /// does against its own friction.
    short: Option<(usize, f32)>,
    /// One servo lifting a drooped head: while above this position and
    /// asked to go lower it stops this many counts short of its goal, and
    /// reads this load while it does, as lamp-52e6's head pitch did after a
    /// power cut. Servo, above, counts, load.
    heavy: Option<(usize, f32, f32, u16)>,
    /// One servo lifts (toward fewer counts) no faster than this many
    /// counts a second, as a head rising slowly against its weight.
    climb: Option<(usize, f32)>,
    /// One servo lifts only in bursts: for this long, then still for this
    /// long, over and over, as lamp-52e6's head creeps back up.
    creep: Option<(usize, Duration, Duration)>,
    silent_from: Option<Duration>,
    silent_until: Option<Duration>,
    event: Option<(Duration, usize, Event)>,
    /// Loads one servo reads for a while whatever it is doing: from, until,
    /// servo, load. Afterwards it reads what it read before.
    strains: Vec<(Duration, Duration, usize, u16)>,
    unstrained: Option<[u16; 5]>,
    /// One servo that cannot turn its output, as lamp-4ace's elbow on 29
    /// Oct (#4390): it never moves, and reads this load while its goal is
    /// past where it is, 20 otherwise. Servo, load.
    pinned: Option<(usize, u16)>,
    /// A temperature to put back once it has been read once.
    blip: Option<(usize, u8)>,
    /// Temperatures one servo reads from a given time: when, servo, degrees.
    heats: Vec<(Duration, usize, u8)>,
    /// From this time, one servo's temperature reads, read by read: a
    /// glitch, or `None` for what it is. Past the end, what it is. From,
    /// servo, readings, reads so far.
    flicker: Option<(Duration, usize, Vec<Option<u8>>, usize)>,
    simulated_to: Duration,
    /// The shoulder and the elbow follow their goals like the other three.
    /// Off, they stay where they are whatever is written to them.
    arm_moves: bool,
    /// What takes a latched overload off a servo: 0 nothing, 1 a write of
    /// torque on, 2 only torque off and then on, 3 being told to stop
    /// pushing (a goal that is where it is), a few steps later.
    overload_clears: u8,
    /// Torque and a goal by itself may be written to any joint, as a body
    /// told to take hold does. Off, only to the shoulder or the elbow.
    may_take_hold: bool,
    /// A goal written to a servo whose torque is off turns it back on, as
    /// the real servos do (the Reviewer-lead's P1 on #5047). Off, a goal
    /// leaves the torque as it is.
    goal_turns_torque_on: bool,
    /// One servo acknowledges the next goal written to it by itself and
    /// keeps the goal it had.
    drops_goal: Option<usize>,
    /// Sync goal writes sent in this time (from, until) are lost on the
    /// wire whole: no servo takes them (#6836's P2, a confirming hold lost).
    lost_syncs: Option<(Duration, Duration)>,
    /// One servo neither takes nor answers this many register writes, as
    /// one just given power does.
    deaf: Option<(usize, u8)>,
    /// One servo takes this many register writes but its answer to each is
    /// lost on the wire.
    mute: Option<(usize, u8)>,
    /// A hand moves one servo toward a position at 100 counts a second,
    /// whatever its goal: from, until, servo, position. Its load is a
    /// strain of the same time.
    hand: Option<(Duration, Duration, usize, f32)>,
    /// More hands, one after another, each a quick turn of 1,000 counts a
    /// second: from, until, servo, position.
    hands: Vec<(Duration, Duration, usize, f32)>,
    /// Which servos a hand last moved against their torque (`hands`).
    handed: [bool; 5],
    /// A hand moving a held arm joint (`hands`) reads as load 400 on it.
    /// Off, the hand is not felt: the body sees only the joint moving.
    hand_is_load: bool,
    /// A servo whose force limit is under 300 moves slower in proportion.
    /// Off, it moves at full speed whatever its force.
    weak_is_slow: bool,
    /// Positions read that are not where a servo is: from this time, its
    /// next reads give this, this many times. From, servo, reading, reads.
    misreads: Vec<(Duration, usize, u16, u8)>,
    /// When each read of the positions was answered.
    read_times: Vec<Duration>,
    /// Each servo id asked for its position limits (registers 9..=12).
    limit_reads: Vec<u8>,
    /// Sync reads that go unanswered, as when a servo just started is slow
    /// on the wire (#6591): the register first read, and how many more reads
    /// of it are lost.
    lost_reads: Vec<(u8, u8)>,
    /// The first register of each sync read asked, in order.
    sync_reads: Vec<u8>,
}

struct Clock {
    time: Rc<Cell<Duration>>,
    cancel_at: Duration,
    inhibit_at: Option<Duration>,
    /// Each `EXTEND_TIMEOUT_USEC` the body would tell systemd (#5693): when,
    /// and by how much.
    extends: Rc<std::cell::RefCell<Vec<(Duration, Duration)>>>,
}
impl Runtime for Clock {
    fn now(&self) -> Duration {
        self.time.get()
    }
    fn cancelled(&mut self) -> io::Result<bool> {
        Ok(self.time.get() >= self.cancel_at)
    }
    fn recovery_inhibited(&self) -> bool {
        self.inhibit_at.is_some_and(|at| self.time.get() >= at)
    }
    fn extend_start(&mut self, by: Duration) {
        self.extends.borrow_mut().push((self.time.get(), by));
    }
}

/// The lamp as it should be after its head is backed off the base: folded,
/// torque on, the head on the slow profile, the elbow's old flag latched.
fn folded(cancel_at: Duration) -> (Lamp, Clock) {
    let servo = |position: f32, acceleration, speed, status, load| Servo {
        position,
        goal: position as u16,
        torque: 1,
        acceleration,
        speed,
        status,
        load,
        temperature: 45,
        answers: true,
        force: 1_000,
        keeps_force: true,
        range: (0, 4_095),
        max_acceleration: 254,
    };
    let time = Rc::new(Cell::new(Duration::ZERO));
    (
        Lamp {
            time: time.clone(),
            servos: [
                servo(2_015.0, 0, 0, 0, 0),
                servo(2_050.0, 0, 0, 0, 20),
                servo(2_047.0, 0, 0, 0x20, 30),
                servo(2_044.0, 0, 0, 0, 32),
                servo(2_000.0, 50, 150, 0, 25),
            ],
            incoming: VecDeque::new(),
            accepted: Vec::new(),
            goals: Vec::new(),
            registers: Vec::new(),
            register_positions: Vec::new(),
            goal_times: Vec::new(),
            goal_positions: Vec::new(),
            register_times: Vec::new(),
            wall: None,
            floor: None,
            short: None,
            heavy: None,
            climb: None,
            creep: None,
            silent_from: None,
            silent_until: None,
            event: None,
            strains: Vec::new(),
            unstrained: None,
            pinned: None,
            blip: None,
            heats: Vec::new(),
            flicker: None,
            simulated_to: Duration::ZERO,
            arm_moves: false,
            overload_clears: 0,
            may_take_hold: false,
            goal_turns_torque_on: false,
            drops_goal: None,
            lost_syncs: None,
            deaf: None,
            mute: None,
            hand: None,
            hands: Vec::new(),
            handed: [false; 5],
            hand_is_load: true,
            weak_is_slow: true,
            misreads: Vec::new(),
            read_times: Vec::new(),
            limit_reads: Vec::new(),
            lost_reads: Vec::new(),
            sync_reads: Vec::new(),
        },
        Clock {
            time,
            cancel_at,
            inhibit_at: None,
            extends: Rc::default(),
        },
    )
}

const PITCH: usize = 4;
const ROLL: usize = 3;
const YAW: usize = 0;
const HOME: [u16; 3] = [2_000, 2_044, 2_015];

impl Lamp {
    fn simulate(&mut self) {
        let now = self.time.get();
        let step = (now - self.simulated_to).as_secs_f32();
        self.simulated_to = now;
        if let Some((at, index, event)) = self.event
            && now >= at
        {
            self.event = None;
            match event {
                Event::Flag(status) => self.servos[index].status = status,
                Event::Push(by) => self.servos[index].position += by,
                Event::Fall(left) => {
                    let by = left.clamp(-1_500.0 * step, 1_500.0 * step);
                    self.servos[index].position += by;
                    if (left - by).abs() >= 1.0 {
                        self.event = Some((at, index, Event::Fall(left - by)));
                    }
                }
                Event::Heat(to) => self.servos[index].temperature = to,
                Event::HeatOnce(to) => {
                    self.blip = Some((index, self.servos[index].temperature));
                    self.servos[index].temperature = to;
                }
            }
        }
        for (at, index, to) in &self.heats {
            if now >= *at {
                self.servos[*index].temperature = *to;
            }
        }
        self.heats.retain(|(at, _, _)| now < *at);
        if !self.strains.is_empty() {
            let before = *self
                .unstrained
                .get_or_insert_with(|| self.servos.map(|servo| servo.load));
            for (index, servo) in self.servos.iter_mut().enumerate() {
                servo.load = self
                    .strains
                    .iter()
                    .find(|(from, until, strained, _)| {
                        *strained == index && (*from..*until).contains(&now)
                    })
                    .map_or(before[index], |strain| strain.3);
            }
        }
        for (index, servo) in self.servos.iter_mut().enumerate() {
            // An overload that goes once the servo is no longer pushing.
            if self.overload_clears == 3
                && servo.torque == 1
                && (f32::from(servo.goal) - servo.position).abs() < 1.0
            {
                servo.status &= !0x20;
            }
            if let Some((from, until, handled, to)) = self.hand
                && handled == index
                && (from..until).contains(&now)
            {
                servo.position += (to - servo.position).clamp(-100.0 * step, 100.0 * step);
                continue;
            }
            if let Some(&(_, _, _, to)) = self.hands.iter().find(|(from, until, handled, _)| {
                *handled == index && (*from..*until).contains(&now)
            }) {
                servo.position += (to - servo.position).clamp(-1_000.0 * step, 1_000.0 * step);
                // A hand moving a held servo is felt as load: the servo
                // pushes back toward its goal (#5693, the give-way).
                // (The shoulder and the elbow only: the head's and base's
                // hands are modelled by the give-way tests' own loads.)
                if self.hand_is_load
                    && servo.torque == 1
                    && (index == 1 || index == 2)
                    && (f32::from(servo.goal) - servo.position).abs() > 12.0
                {
                    servo.load = 400;
                    self.handed[index] = true;
                }
                continue;
            }
            if self.handed[index] {
                servo.load = 20;
                self.handed[index] = false;
            }
            if let Some((stuck, load)) = self.pinned
                && stuck == index
            {
                let pushing = servo.torque == 1 && f32::from(servo.goal) > servo.position + 4.0;
                servo.load = if pushing { load } else { 20 };
                continue;
            }
            if servo.torque != 1 || ((index == 1 || index == 2) && !self.arm_moves) {
                continue;
            }
            // The register's unit is not known; here it is counts a second.
            // A servo whose force limit is low (giving way, #5693) is slow:
            // under 300 its speed scales with its force.
            let fastest = if servo.speed == 0 {
                3_000.0
            } else {
                f32::from(servo.speed)
            };
            let fastest = if self.weak_is_slow && servo.force < 300 {
                fastest * f32::from(servo.force) / 1_000.0
            } else {
                fastest
            };
            // A goal is taken in the turn the servo is in: from a true
            // angle past 4,095 a goal under it is the long way round, as a
            // real servo in position mode goes (#5693).
            let turn = (servo.position / 4_096.0).floor() * 4_096.0;
            let mut wanted = turn + f32::from(servo.goal);
            if let Some((sticky, by)) = self.short
                && sticky == index
            {
                let gap = wanted - servo.position;
                wanted = if gap.abs() <= by {
                    servo.position
                } else {
                    wanted - by * gap.signum()
                };
            }
            if let Some((lifted, above, by, load)) = self.heavy
                && lifted == index
            {
                let lifting = wanted < servo.position && servo.position > above;
                // At rest it reads what the folded head reads here.
                servo.load = if lifting { load } else { 25 };
                if lifting {
                    wanted = (wanted + by).min(servo.position);
                }
            }
            let rising = match self.climb {
                Some((slow, most)) if slow == index => most.min(fastest),
                _ => fastest,
            };
            let rising = match self.creep {
                Some((slow, moving, still))
                    if slow == index
                        && now.as_micros() % (moving + still).as_micros() >= moving.as_micros() =>
                {
                    0.0
                }
                _ => rising,
            };
            let moved = (wanted - servo.position).clamp(-rising * step, fastest * step);
            servo.position += moved;
            if let Some((walled, at)) = self.wall
                && walled == index
                && servo.position > at
            {
                servo.position = at;
                servo.load = 300;
            }
            if let Some((rests, at, load)) = self.floor
                && rests == index
                && servo.position <= at
            {
                servo.position = at;
                servo.load = if f32::from(servo.goal) < at - 4.0 {
                    load
                } else {
                    20
                };
            }
        }
    }

    fn registers_of(&self, servo: &Servo, address: u8, count: u8) -> Vec<u8> {
        // The servo reads its position within one turn: a true angle past
        // 4,095 (a joint a hand pushed round past the end of its range,
        // #5693) reads from 0 again. A value past four turns is a test's
        // deliberate bad read (`misreads`, 37,639), sent as it is.
        let position = if servo.position.abs() > 4.0 * 4_096.0 {
            servo.position.round() as u16
        } else {
            servo.position.round().rem_euclid(4_096.0) as u16
        };
        (address..address + count)
            .map(|register| match register {
                9 => servo.range.0.to_le_bytes()[0],
                10 => servo.range.0.to_le_bytes()[1],
                11 => servo.range.1.to_le_bytes()[0],
                12 => servo.range.1.to_le_bytes()[1],
                40 => servo.torque,
                41 => servo.acceleration,
                85 => servo.max_acceleration,
                42 => servo.goal.to_le_bytes()[0],
                43 => servo.goal.to_le_bytes()[1],
                46 => servo.speed.to_le_bytes()[0],
                47 => servo.speed.to_le_bytes()[1],
                48 => servo.force.to_le_bytes()[0],
                49 => servo.force.to_le_bytes()[1],
                56 => position.to_le_bytes()[0],
                57 => position.to_le_bytes()[1],
                60 => servo.load.to_le_bytes()[0],
                61 => servo.load.to_le_bytes()[1],
                62 => 122,
                63 => servo.temperature,
                65 => servo.status,
                _ => 0,
            })
            .collect()
    }

    fn answer(&mut self, id: u8, data: &[u8]) {
        let servo = self.servos[usize::from(id) - 1];
        let silent = self.silent_from.is_some_and(|from| self.time.get() >= from)
            && self
                .silent_until
                .is_none_or(|until| self.time.get() < until);
        if !servo.answers || silent {
            return;
        }
        let mut body = vec![id, data.len() as u8 + 2, servo.status];
        body.extend(data);
        let sum = checksum(&body);
        self.incoming.extend([0xff, 0xff]);
        self.incoming.extend(body);
        self.incoming.push_back(sum);
    }

    fn receive(&mut self) {
        while self.accepted.len() >= 6 {
            let total = usize::from(self.accepted[3]) + 4;
            if self.accepted.len() < total {
                return;
            }
            let packet: Vec<u8> = self.accepted.drain(..total).collect();
            assert_eq!(&packet[..2], &[0xff, 0xff]);
            assert_eq!(checksum(&packet[2..total - 1]), packet[total - 1]);
            let (id, instruction, parameters) = (packet[2], packet[4], &packet[5..total - 1]);
            match instruction {
                0x82 => {
                    let (address, count) = (parameters[0], parameters[1]);
                    let now = self.time.get();
                    if address == 56 {
                        self.read_times.push(now);
                    }
                    if address == 9 {
                        self.limit_reads.extend(parameters[2..].iter().copied());
                    }
                    self.sync_reads.push(address);
                    if let Some(lost) = self
                        .lost_reads
                        .iter_mut()
                        .find(|(read, left)| *read == address && *left > 0)
                    {
                        lost.1 -= 1;
                        continue;
                    }
                    for asked in parameters[2..].iter().copied() {
                        let index = usize::from(asked) - 1;
                        let mut servo = self.servos[index];
                        if address == 56
                            && let Some(misread) = self.misreads.iter_mut().find(|misread| {
                                misread.1 == index && now >= misread.0 && misread.3 > 0
                            })
                        {
                            servo.position = f32::from(misread.2);
                            misread.3 -= 1;
                        }
                        if address == 56
                            && let Some((from, flickering, readings, reads)) = self.flicker.as_mut()
                            && *flickering == index
                            && now >= *from
                        {
                            if let Some(Some(glitch)) = readings.get(*reads) {
                                servo.temperature = *glitch;
                            }
                            *reads += 1;
                        }
                        let data = self.registers_of(&servo, address, count);
                        self.answer(asked, &data);
                    }
                    if address == 56
                        && let Some((index, before)) = self.blip.take()
                    {
                        self.servos[index].temperature = before;
                    }
                }
                0x83 => {
                    assert_eq!(id, 0xfe);
                    assert_eq!((parameters[0], parameters[1]), (42, 2));
                    if self
                        .lost_syncs
                        .is_some_and(|(from, until)| (from..until).contains(&self.time.get()))
                    {
                        continue;
                    }
                    let mut written = Vec::new();
                    for entry in parameters[2..].chunks(3) {
                        let goal = u16::from_le_bytes([entry[1], entry[2]]);
                        let servo = &mut self.servos[usize::from(entry[0]) - 1];
                        servo.goal = goal;
                        if self.goal_turns_torque_on {
                            servo.torque = 1;
                        }
                        written.push((entry[0], goal));
                    }
                    self.goals.push(written);
                    self.goal_times.push(self.time.get());
                    self.goal_positions.push(
                        self.servos
                            .map(|servo| servo.position.round().rem_euclid(4_096.0) as u16),
                    );
                }
                0x03 => {
                    if let Some((index, left)) = self.deaf
                        && usize::from(id) - 1 == index
                        && left > 0
                    {
                        self.deaf = Some((index, left - 1));
                        continue;
                    }
                    let (address, data) = (parameters[0], parameters[1..].to_vec());
                    let clears = self.overload_clears;
                    let arm_or_held = id == 2 || id == 3 || self.may_take_hold;
                    let dropped = address == 42 && self.drops_goal == Some(usize::from(id) - 1);
                    if dropped {
                        self.drops_goal = None;
                    }
                    let servo = &mut self.servos[usize::from(id) - 1];
                    match (address, data.as_slice()) {
                        (41, [value]) => servo.acceleration = (*value).min(servo.max_acceleration),
                        (46, [low, high]) => servo.speed = u16::from_le_bytes([*low, *high]),
                        // A goal by itself: only ever to the shoulder or the
                        // elbow, or to a joint the body takes hold of.
                        (42, [low, high]) if arm_or_held => {
                            if !dropped {
                                servo.goal = u16::from_le_bytes([*low, *high]);
                                if self.goal_turns_torque_on {
                                    servo.torque = 1;
                                }
                            }
                        }
                        // Torque: the same, except off, which lets the
                        // whole lamp go at the end of a run on a surprise.
                        (40, [value]) if arm_or_held || *value == 0 => {
                            let was = servo.torque;
                            servo.torque = *value;
                            if *value == 1 && (clears == 1 || (clears == 2 && was == 0)) {
                                servo.status &= !0x20;
                            }
                        }
                        // The force limit: only ever to the three joints
                        // that carry the lamp.
                        (48, [low, high]) if (1..=3).contains(&id) => {
                            if servo.keeps_force {
                                servo.force = u16::from_le_bytes([*low, *high]);
                            }
                        }
                        other => panic!("a write this body must never send: {other:?}"),
                    }
                    self.register_positions.push(
                        self.servos
                            .map(|servo| servo.position.round().rem_euclid(4_096.0) as u16),
                    );
                    self.registers.push((id, address, data));
                    self.register_times.push(self.time.get());
                    if let Some((index, left)) = self.mute
                        && usize::from(id) - 1 == index
                        && left > 0
                    {
                        self.mute = Some((index, left - 1));
                        continue;
                    }
                    self.answer(id, &[]);
                }
                other => panic!("an instruction this body must never send: {other:#04x}"),
            }
        }
    }

    fn pass(&mut self, by: Duration) {
        self.time.set(self.time.get() + by);
        self.simulate();
    }

    fn nothing_was_written(&self) -> bool {
        self.goals.is_empty() && self.registers.is_empty()
    }
}

impl PortIo for Lamp {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.pass(Duration::from_micros(40));
        if self.incoming.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let count = bytes.len().min(self.incoming.len());
        for slot in &mut bytes[..count] {
            *slot = self.incoming.pop_front().unwrap();
        }
        Ok(count)
    }
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pass(Duration::from_micros(40));
        self.accepted.extend(bytes);
        self.receive();
        Ok(bytes.len())
    }
    fn wait(&mut self, interest: Interest, maximum: Duration) -> io::Result<()> {
        if matches!(interest, Interest::Read) && !self.incoming.is_empty() {
            self.pass(Duration::from_micros(40));
        } else {
            self.pass(maximum);
        }
        Ok(())
    }
}

/// A mood for each moment, as the voice service would send it.
fn script(time: &Rc<Cell<Duration>>) -> impl FnMut() -> Option<(Mood, u8)> + use<> {
    let time = time.clone();
    move || {
        let at = time.get().as_millis() as u64;
        Some(match at {
            0..1_000 => (Mood::Resting, 0),
            1_000..3_000 => (Mood::Listening, 120),
            3_000..4_500 => (Mood::Thinking, 0),
            // Syllables: loud for 120 ms of every 300.
            4_500..7_000 => (Mood::Speaking, if at % 300 < 120 { 230 } else { 30 }),
            _ => (Mood::Resting, 0),
        })
    }
}

/// The last five register writes are torque off to each of the five, and
/// every servo has it off: the whole lamp let go, as V1.
fn let_go_of_the_whole_lamp(lamp: &Lamp) -> bool {
    let off: Vec<_> = (1..=5).map(|id| (id, 40, vec![0])).collect();
    lamp.registers.ends_with(&off) && lamp.servos.iter().all(|servo| servo.torque == 0)
}

fn goal_of(write: &[(u8, u16)], joint: Joint) -> u16 {
    write.iter().find(|(id, _)| *id == joint.id()).unwrap().1
}

#[test]
fn the_three_writes_are_exactly_these_bytes() {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(&goals_write(HOME)),
        "fffffe0d832a0205d00704fc0701df077b"
    );
    assert_eq!(
        hex(&speed_write(Joint::WristRoll, 150)),
        "ffff0405032e96002f"
    );
    assert_eq!(
        hex(&acceleration_write(Joint::BaseYaw, 50)),
        "ffff01040329329c"
    );
}

/// #7946: lamp-5ee8's base yaw (and many of the 200-lamp round's) holds a
/// maximum acceleration of 50 in its EEPROM, so the 50 asked by the folded
/// limits' own servo cap is no problem, and 60 asked reads back as 50 and
/// used to stop the start. Now each joint runs at the lower of what is
/// asked and its own cap: the write asked is the cap, and the start goes on.
#[test]
fn a_servo_capped_at_50_runs_at_its_cap_and_the_start_goes_on() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[0].max_acceleration = 50;
    let limits = Limits {
        servo_acceleration: 60,
        ..Limits::FOLDED
    };
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, limits, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.moved);
    // The capped base yaw is asked its cap; the wrist roll its 60.
    assert!(
        lamp.registers.contains(&(1, 41, vec![50])),
        "{:?}",
        lamp.registers
    );
    assert!(
        lamp.registers.contains(&(4, 41, vec![60])),
        "{:?}",
        lamp.registers
    );
    assert!(
        !lamp.registers.contains(&(1, 41, vec![60])),
        "{:?}",
        lamp.registers
    );
    assert_eq!(lamp.servos[0].acceleration, 50);
}

/// Without the fix the same lamp stopped before moving, the read back
/// naming the cap, as lamp-5ee8's did (`profile read back as …`): the test
/// above is the one that fails on pai-voice before #7946. Here, a servo with
/// the usual cap runs at the 60 asked, and nothing is said.
#[test]
fn a_servo_with_the_usual_cap_runs_at_what_is_asked() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let limits = Limits {
        servo_acceleration: 60,
        ..Limits::FOLDED
    };
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, limits, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        lamp.registers.contains(&(1, 41, vec![60])),
        "{:?}",
        lamp.registers
    );
}

/// The caps' rule by itself: the lower of asked and the cap, the known low
/// cap when nothing could be read, never higher, and only a lower one said.
#[test]
fn each_joint_runs_at_the_lower_of_asked_and_its_cap() {
    let joints = [Joint::BaseYaw, Joint::WristRoll];
    let mut said = Vec::new();
    let mut say = |line: String| said.push(line);
    let each = accelerations(60, &joints, Ok(vec![50, 254]), &mut say);
    assert_eq!(each[Joint::BaseYaw.index()], 50);
    assert_eq!(each[Joint::WristRoll.index()], 60);
    let each = accelerations(60, &joints, Err("no answer".into()), &mut say);
    assert_eq!(each[Joint::BaseYaw.index()], 50);
    assert_eq!(each[Joint::WristRoll.index()], 50);
    let each = accelerations(40, &joints, Err("no answer".into()), &mut say);
    assert_eq!(each[Joint::BaseYaw.index()], 40, "never higher than asked");
    let each = accelerations(60, &joints, Ok(vec![0, 254]), &mut say);
    assert_eq!(each[Joint::BaseYaw.index()], 50, "a cap of 0 is no reading");
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(
        said[0].contains("base yaw") || said[0].contains("BaseYaw") || said[0].contains("50"),
        "{said:?}"
    );
}

#[test]
fn a_folded_lamp_listens_thinks_speaks_and_comes_home() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.moved);
    assert_eq!(report.home, Some(HOME));
    assert_eq!(report.missed_reads, 0);

    // The servo's own speed bound: written to the two joints that lacked
    // it, not to the head, which had it, and to nothing else.
    assert_eq!(report.profile_writes, 4);
    let mut registers = lamp.registers.clone();
    registers.sort();
    assert_eq!(
        registers,
        vec![
            (1, 41, vec![50]),
            (1, 46, vec![150, 0]),
            (4, 41, vec![50]),
            (4, 46, vec![150, 0])
        ]
    );

    // Every goal write names the three commanded joints and no other.
    assert!(lamp.goals.len() > 100);
    for write in &lamp.goals {
        let ids: Vec<u8> = write.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec![5, 4, 1]);
    }
    // Within reach of where it was found, and the head short of the base.
    let limits = Limits::FOLDED;
    for write in &lamp.goals {
        let pitch = f32::from(goal_of(write, Joint::WristPitch));
        let roll = f32::from(goal_of(write, Joint::WristRoll));
        let yaw = f32::from(goal_of(write, Joint::BaseYaw));
        assert!(pitch >= 2_000.0 - limits.pitch_up && pitch <= 2_000.0 + limits.pitch_down);
        assert!(pitch <= f32::from(limits.pitch_window.1));
        assert!((roll - 2_044.0).abs() <= limits.roll);
        assert!((yaw - 2_015.0).abs() <= limits.yaw);
    }
    // Slowly: no joint's goal moves more than two counts in one write.
    let mut previous = HOME.map(i32::from);
    for write in &lamp.goals {
        for (index, joint) in COMMANDED.iter().enumerate() {
            let goal = i32::from(goal_of(write, *joint));
            assert!(
                (goal - previous[index]).abs() <= 2,
                "{joint} {previous:?} {write:?}"
            );
            previous[index] = goal;
        }
    }
    // It did tilt, look away and nod.
    let reach = |joint: Joint, home: u16| {
        lamp.goals
            .iter()
            .map(|write| goal_of(write, joint).abs_diff(home))
            .max()
            .unwrap()
    };
    assert!(reach(Joint::WristRoll, 2_044) >= 20);
    assert!(reach(Joint::BaseYaw, 2_015) >= 25);
    assert!(reach(Joint::WristPitch, 2_000) >= 20);
    // And it ends where it was found, with the shoulder and elbow untouched.
    assert_eq!(lamp.servos[PITCH].goal, 2_000);
    assert_eq!(lamp.servos[ROLL].goal, 2_044);
    assert_eq!(lamp.servos[YAW].goal, 2_015);
    assert!((lamp.servos[PITCH].position - 2_000.0).abs() <= 2.0);
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
    assert_eq!(report.held_at, None);
    serde_json::to_string(&report).unwrap();
}

#[test]
fn it_does_not_start_on_a_lamp_that_is_not_as_expected() {
    let refused = |change: &dyn Fn(&mut Lamp)| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(2));
        change(&mut lamp);
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
        assert!(
            matches!(report.stop, Stop::Refused { .. }),
            "{:?}",
            report.stop
        );
        assert!(!report.moved);
        assert!(lamp.goals.is_empty());
        let Stop::Refused { why } = report.stop else {
            unreachable!()
        };
        // Found hot or loaded, a joint is pushing at something: as V1, the
        // whole lamp is let go and nothing else is written. Any other
        // reason writes nothing.
        if why.contains("already") {
            assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
            assert_eq!(lamp.registers.len(), 5);
        } else {
            assert!(lamp.nothing_was_written(), "{why}");
        }
        why
    };
    // The head pressed on the base, as it was found on 2026-10-12.
    assert!(refused(&|lamp| lamp.servos[PITCH].position = 2_095.0).contains("2095"));
    assert!(refused(&|lamp| lamp.servos[ROLL].torque = 0).contains("torque"));
    assert!(refused(&|lamp| lamp.servos[PITCH].status = 0x20).contains("0x20"));
    assert!(refused(&|lamp| lamp.servos[YAW].temperature = 70).contains("70"));
    // Over 100 on every first read is unreadable, not heat: refused with
    // nothing written and nothing let go.
    assert!(refused(&|lamp| lamp.servos[YAW].temperature = 150).contains("unreadable at start"));
    assert!(refused(&|lamp| lamp.servos[PITCH].load = 200).contains("200"));
    // A joint that does not answer, commanded or not.
    assert!(refused(&|lamp| lamp.servos[1].answers = false).contains("first read"));
}

#[test]
fn a_load_that_rises_stops_it_where_it_is_and_lets_the_whole_lamp_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    // Something in the way of the head's tilt, ten counts from home.
    lamp.wall = Some((ROLL, 2_054.0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(
        report.stop,
        Stop::Load {
            joint: 4,
            load: 300
        },
        "{report:?}"
    );
    // It stopped within a few steps of meeting it, not at the end of the tilt.
    assert!(
        clock.time.get() < Duration::from_millis(1_700),
        "{:?}",
        clock.time.get()
    );
    let held = report.held_at.unwrap();
    assert_eq!(held[1], 2_054);
    // The last thing written is the hold: every goal is where its joint is.
    assert_eq!(
        lamp.goals.last().unwrap(),
        &vec![(5, held[0]), (4, held[1]), (1, held[2])]
    );
    assert_eq!(lamp.servos[ROLL].goal, 2_054);
    assert!(
        lamp.servos[PITCH]
            .goal
            .abs_diff(lamp.servos[PITCH].position.round() as u16)
            <= 1
    );
    // Then, as V1, torque off on all five: a stuck joint left held with
    // torque on keeps pushing and heats (lamp-52e6, 2026-10-16).
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
}

#[test]
fn a_joint_that_meets_resistance_stops_pushing_for_two_seconds_and_then_goes_on() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    // A fifth of a second into its tilt, a load like the one the head read on
    // lamp-4ace: 217 for a moment and nothing in its way.
    let ms = Duration::from_millis;
    lamp.strains = vec![(ms(1_200), ms(1_400), ROLL, 217)];
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.eased, report.peak_load[1]), ([0, 1, 0], 217));
    // It gave way on the sixth step over the bound, where it was. A step is
    // watched before it is judged, so the next one is the first to show it.
    let strained = seen
        .iter()
        .position(|glimpse| glimpse.loads[1] == 217)
        .unwrap();
    let gave = seen
        .iter()
        .position(|glimpse| glimpse.eased[1] == 1)
        .unwrap();
    assert_eq!(gave, strained + 6);
    let held = seen[gave].goals[1];
    assert!(
        held.abs_diff(seen[gave - 1].positions[1]) <= 1,
        "{:?}",
        seen[gave - 1]
    );
    assert_ne!(held, HOME[1], "it had begun to tilt");
    // For two seconds its goal does not change, while the other joints go
    // on with what the lamp is doing.
    let waiting = &seen[gave..gave + usize::from(EASE_STEPS) - 1];
    assert!(waiting.iter().all(|glimpse| glimpse.goals[1] == held));
    assert!(waiting.iter().any(|glimpse| glimpse.goals[2] != HOME[2]));
    // Then it moves again, from where it stopped.
    let after = &seen[gave + usize::from(EASE_STEPS)..];
    assert!(
        after
            .iter()
            .any(|glimpse| glimpse.goals[1].abs_diff(held) >= 10)
    );
    assert!(
        after
            .windows(2)
            .all(|pair| pair[1].goals[1].abs_diff(pair[0].goals[1]) <= 2),
        "it jumped"
    );
}

#[test]
fn resistance_for_the_fourth_time_in_a_minute_ends_the_run() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    let ms = Duration::from_millis;
    lamp.strains = [1_200, 6_000, 12_000, 18_000]
        .map(|at| (ms(at), ms(at + 200), YAW, 260))
        .to_vec();
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(
        report.stop,
        Stop::Load {
            joint: 1,
            load: 260
        },
        "{report:?}"
    );
    assert_eq!(report.eased, [0, 0, 3]);
    assert!(clock.time.get() < ms(18_200), "{:?}", clock.time.get());
    // Three in a minute and a fourth later are four separate moments.
    let (mut lamp, mut clock) = folded(Duration::from_secs(90));
    lamp.strains = [1_200, 6_000, 12_000, 75_000]
        .map(|at| (ms(at), ms(at + 200), YAW, 260))
        .to_vec();
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [0, 0, 4]);
}

#[test]
fn a_joint_still_loaded_after_it_stopped_pushing_ends_the_run() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let ms = Duration::from_millis;
    // Half a second of it: longer than giving way explains.
    lamp.strains = vec![(ms(1_200), ms(1_700), ROLL, 240)];
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(
        report.stop,
        Stop::Load {
            joint: 4,
            load: 240
        },
        "{report:?}"
    );
    assert_eq!(report.eased, [0, 1, 0]);
    // Twelve steps: six to give way and six more of the same.
    let ended = clock.time.get();
    assert!(
        (ms(1_200 + 11 * 20)..ms(1_200 + 13 * 20)).contains(&ended),
        "{ended:?}"
    );
}

#[test]
fn a_new_flag_a_moved_elbow_or_a_hot_joint_stops_it() {
    let ended = |index: usize, event: Event| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        lamp.event = Some((Duration::from_millis(1_500), index, event));
        // Heat comes on slowly: from two degrees under, not 18 in a step
        // (`judge_temperatures`).
        if let Event::Heat(to) = event {
            lamp.servos[index].temperature = to - 2;
        }
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
        // At once, except for heat, which has to last a second to count.
        let by = if matches!(event, Event::Heat(_)) {
            2_600
        } else {
            1_600
        };
        assert!(clock.time.get() < Duration::from_millis(by));
        assert!(report.held_at.is_some());
        assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
        report.stop
    };
    // The shoulder trips its overload flag, though nothing commands it.
    assert_eq!(
        ended(1, Event::Flag(0x20)),
        Stop::Status {
            joint: 2,
            found: 0,
            now: 0x20
        }
    );
    // The elbow's old flag was there at start; a different one is news.
    assert_eq!(
        ended(2, Event::Flag(0x24)),
        Stop::Status {
            joint: 3,
            found: 0x20,
            now: 0x24
        }
    );
    assert_eq!(
        ended(2, Event::Push(9.0)),
        Stop::Drift {
            joint: 3,
            found: 2_047,
            now: 2_056
        }
    );
    assert_eq!(
        ended(PITCH, Event::Heat(70)),
        Stop::Temperature {
            joint: 5,
            temperature: 70
        }
    );
}

#[test]
fn one_hot_reading_while_it_moves_is_not_heat() {
    // As on lamp-4ace: the yaw servo read 72 on one step of its first move.
    // 27 over the step before is a bad read, not the peak.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.event = Some((Duration::from_millis(3_200), YAW, Event::HeatOnce(72)));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.peak_temperature[2], 45);
    assert_eq!(report.bad_temperatures, [1, 0, 0, 0, 0]);
}

#[test]
fn a_home_it_is_given_is_reached_slowly_from_where_it_is_found() {
    // Left 43 counts above its home by an earlier stop, and turned a little.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].position = 1_973.0;
    lamp.servos[PITCH].goal = 1_973;
    lamp.servos[YAW].position = 2_033.0;
    lamp.servos[YAW].goal = 2_033;
    let home = [1_930, 2_044, 2_015];
    let news = script(&clock.time);
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(home),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.home, Some(home));
    // Every write is a small step from the one before, starting where it was.
    let mut previous = [1_973, 2_044, 2_033];
    for write in &lamp.goals {
        for (index, joint) in COMMANDED.iter().enumerate() {
            let goal = i32::from(goal_of(write, *joint));
            assert!(
                (goal - previous[index]).abs() <= 2,
                "{joint} {previous:?} {write:?}"
            );
            previous[index] = goal;
        }
    }
    // The head never moved away from its home on the way in.
    assert!(
        lamp.goals
            .iter()
            .all(|write| goal_of(write, Joint::WristPitch) <= 1_973)
    );
    assert_eq!(
        [
            lamp.servos[PITCH].goal,
            lamp.servos[ROLL].goal,
            lamp.servos[YAW].goal
        ],
        home
    );

    // Too far from the home it is given: nothing is written.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    let news = script(&clock.time);
    let far = Some([1_900, 2_044, 2_015]);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, far, news, |_| {});
    assert!(
        matches!(&report.stop, Stop::Refused { why } if why.contains("100 counts")),
        "{:?}",
        report.stop
    );
    assert!(lamp.nothing_was_written());
}

#[test]
fn a_wider_reach_and_speed_can_be_chosen_only_inside_their_caps() {
    let tuning = Tuning {
        reach: [150, 15, 80, 200],
        speed: 200,
        servo_speed: 600,
        servo_acceleration: 100,
    };
    let limits = Limits::folded_with(tuning).unwrap();
    assert_eq!(
        (limits.pitch_up, limits.yaw, limits.speed),
        (150.0, 200.0, 200.0)
    );
    // What is not a reach or a speed is exactly as before.
    assert_eq!(limits.pitch_window, Limits::FOLDED.pitch_window);
    assert_eq!(limits.load, Limits::FOLDED.load);
    assert_eq!(limits.bystander_drift, Limits::FOLDED.bystander_drift);
    for refused in [
        Tuning {
            reach: [181, 15, 80, 200],
            ..tuning
        },
        Tuning {
            reach: [150, 26, 80, 200],
            ..tuning
        },
        Tuning {
            reach: [150, 15, 101, 200],
            ..tuning
        },
        Tuning {
            reach: [150, 15, 80, 251],
            ..tuning
        },
        Tuning {
            reach: [0, 15, 80, 200],
            ..tuning
        },
        Tuning {
            speed: 301,
            ..tuning
        },
        Tuning {
            servo_speed: 1_001,
            ..tuning
        },
        Tuning {
            servo_acceleration: 151,
            ..tuning
        },
    ] {
        assert!(Limits::folded_with(refused).is_err(), "{refused:?}");
    }

    // With it the head turns much farther, still in small steps and still
    // never past the pitch window: a glance when the answer comes soon,
    // and the whole look away only when the lamp goes on thinking.
    let turned = |thinks_until_ms: u64, lasts: u64| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(lasts));
        lamp.servos[PITCH].position = 1_950.0;
        lamp.servos[PITCH].goal = 1_950;
        for servo in [PITCH, ROLL, YAW] {
            lamp.servos[servo].speed = 600;
            lamp.servos[servo].acceleration = 100;
        }
        let time = clock.time.clone();
        let news = move || {
            let at = time.get().as_millis() as u64;
            Some(match at {
                0..1_000 => (Mood::Resting, 0),
                1_000..3_000 => (Mood::Listening, 120),
                at if at < thinks_until_ms => (Mood::Thinking, 0),
                at if at < thinks_until_ms + 2_500 => (Mood::Speaking, 30),
                _ => (Mood::Resting, 0),
            })
        };
        let report = run(&mut lamp, &mut clock, limits, None, news, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        lamp
    };
    // An answer after 1.2 s: the base has glanced aside, 36 counts and a
    // little more, and no farther.
    let lamp = turned(4_200, 9);
    let farthest = |lamp: &Lamp, joint: Joint, home: u16| {
        lamp.goals
            .iter()
            .map(|write| goal_of(write, joint).abs_diff(home))
            .max()
            .unwrap()
    };
    let glanced = farthest(&lamp, Joint::BaseYaw, 2_015);
    assert!((30..=50).contains(&glanced), "{glanced}");
    // Six seconds of thinking: the head all the way, the base still at its
    // glance (#1722, 20 Oct: a base turning on in a slow answer was heard
    // as someone speaking).
    let lamp = turned(9_000, 14);
    let farthest = |joint: Joint, home: u16| farthest(&lamp, joint, home);
    assert!(
        (30..=50).contains(&farthest(Joint::BaseYaw, 2_015)),
        "{}",
        farthest(Joint::BaseYaw, 2_015)
    );
    assert!(farthest(Joint::WristPitch, 1_950) >= 90);
    let mut previous = [1_950, 2_044, 2_015];
    for write in &lamp.goals {
        for (index, joint) in COMMANDED.iter().enumerate() {
            let goal = i32::from(goal_of(write, *joint));
            assert!(
                (goal - previous[index]).abs() <= 5,
                "{joint} {previous:?} {write:?}"
            );
            previous[index] = goal;
        }
        assert!(goal_of(write, Joint::WristPitch) <= 2_030);
    }
}

/// #7418, #8432's row on lamp-06c1 (25 Nov): over 115 s of a make's
/// thinking the head's pitch moved 1.14 degrees, its roll none, and the
/// lamp was still for 13.1 s once. A slow wander's joint came to rest at
/// every step under `ARRIVED_SPEED` and woke only 20 counts behind. With a
/// roll the reach lets the head take, a minute of thinking moves the head's
/// pitch and roll by degrees and never leaves the joints still longer than
/// `WANDER_STILL_MOST_S`.
#[test]
fn a_long_thinkings_joints_are_kept_awake_through_its_wander() {
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 100, 250],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let (mut lamp, mut clock) = folded(Duration::from_secs(72));
    lamp.servos[PITCH].position = 1_950.0;
    lamp.servos[PITCH].goal = 1_950;
    for servo in [PITCH, ROLL, YAW] {
        lamp.servos[servo].speed = 1_000;
        lamp.servos[servo].acceleration = 60;
    }
    let time = clock.time.clone();
    let news = move || {
        let at = time.get().as_millis() as u64;
        Some(match at {
            0..1_000 => (Mood::Resting, 0),
            1_000..3_000 => (Mood::Listening, 120),
            3_000..68_000 => (Mood::Thinking, 0),
            _ => (Mood::Listening, 120),
        })
    };
    let mut seen = Vec::new();
    let report = run(&mut lamp, &mut clock, limits, None, news, |glimpse| {
        seen.push(*glimpse)
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let degrees = |counts: u16| f32::from(counts) / lease::COUNTS_PER_DEGREE;
    // Past the deep pose (3 s + 4.8 s) to the end of the thinking.
    let thinking: Vec<&Glimpse> = seen
        .iter()
        .filter(|glimpse| glimpse.mood == Mood::Thinking && glimpse.step * 20 >= 8_000)
        .collect();
    assert!(thinking.len() > 2_500, "{}", thinking.len());
    for (index, most) in [(0, 2.5), (1, 2.0)] {
        let low = thinking.iter().map(|g| g.positions[index]).min().unwrap();
        let high = thinking.iter().map(|g| g.positions[index]).max().unwrap();
        assert!(
            degrees(high - low) >= most,
            "joint {index}: {low} to {high}"
        );
    }
    // Kept awake through each move: the head follows what the pose wants
    // within a few counts, never left resting until it is nearly
    // `WAKE_COUNTS` behind (without it, 612 steps here were 14 or more).
    let behind = thinking
        .iter()
        .flat_map(|glimpse| {
            (0..2).map(|index| glimpse.wanted[index].abs_diff(glimpse.positions[index]))
        })
        .max()
        .unwrap();
    assert!(behind < 14, "{behind} counts behind");
    // Still: every joint within half a degree (6 counts) of where it was.
    let mut anchor = thinking[0].positions;
    let mut from = thinking[0].step;
    let mut longest = 0;
    for glimpse in &thinking {
        if (0..3).any(|index| glimpse.positions[index].abs_diff(anchor[index]) >= 6) {
            anchor = glimpse.positions;
            from = glimpse.step;
        }
        longest = longest.max(glimpse.step - from);
    }
    assert!(
        (longest * 20) as f32 <= crate::gesture::WANDER_STILL_MOST_S * 1_000.0,
        "still for {} ms",
        longest * 20
    );
}

/// The first builder's answer on #8678 (1 Dec): never still past
/// `WANDER_STILL_MOST_S`, at every energy level. On lamp-06c1 (1 Dec, energy
/// level 1, the product's `--reach 150,15,1,250`) a make's 28.8 s wander
/// moved the head's pitch 0.18 degrees, its roll none and the base 7.82,
/// and the lamp was still for 8.6 s once: the head's roll has a count of
/// reach there and its pitch sat at its bound, so a step either of them led
/// was a hold. Here the same roll and a home low in the head's pitch window
/// (the lift, and the wander's pitch with it, cut at the window's floor)
/// leave only the base to wander, and a minute of thinking still never
/// leaves the joints still longer than that.
#[test]
fn a_long_thinking_whose_base_alone_can_wander_is_never_still_for_long() {
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let (mut lamp, mut clock) = folded(Duration::from_secs(72));
    lamp.servos[PITCH].position = 1_790.0;
    lamp.servos[PITCH].goal = 1_790;
    for servo in [PITCH, ROLL, YAW] {
        lamp.servos[servo].speed = 1_000;
        lamp.servos[servo].acceleration = 60;
    }
    let time = clock.time.clone();
    let news = move || {
        let at = time.get().as_millis() as u64;
        Some(match at {
            0..1_000 => (Mood::Resting, 0),
            1_000..3_000 => (Mood::Listening, 120),
            3_000..68_000 => (Mood::Thinking, 0),
            _ => (Mood::Listening, 120),
        })
    };
    let mut seen = Vec::new();
    let report = run(&mut lamp, &mut clock, limits, None, news, |glimpse| {
        seen.push(*glimpse)
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // Past the deep pose (3 s + 4.8 s) to the end of the thinking.
    let thinking: Vec<&Glimpse> = seen
        .iter()
        .filter(|glimpse| glimpse.mood == Mood::Thinking && glimpse.step * 20 >= 8_000)
        .collect();
    assert!(thinking.len() > 2_500, "{}", thinking.len());
    // The bounds hold the head's pitch and roll: only the base wanders, at
    // least 4 degrees.
    let span = |index: usize| {
        let low = thinking.iter().map(|g| g.positions[index]).min().unwrap();
        let high = thinking.iter().map(|g| g.positions[index]).max().unwrap();
        high - low
    };
    assert!(
        span(0) < 6 && span(1) < 6,
        "pitch {} roll {}",
        span(0),
        span(1)
    );
    assert!(span(2) >= 46, "yaw {}", span(2));
    // Still: every joint within half a degree (6 counts) of where it was.
    let mut anchor = thinking[0].positions;
    let mut from = thinking[0].step;
    let mut longest = 0;
    for glimpse in &thinking {
        if (0..3).any(|index| glimpse.positions[index].abs_diff(anchor[index]) >= 6) {
            anchor = glimpse.positions;
            from = glimpse.step;
        }
        longest = longest.max(glimpse.step - from);
    }
    assert!(
        (longest * 20) as f32 <= crate::gesture::WANDER_STILL_MOST_S * 1_000.0,
        "still for {} ms",
        longest * 20
    );
}

#[test]
fn every_step_can_be_watched_with_the_mood_it_acted_on() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled);
    assert_eq!(seen.len() as u64, report.steps);
    let moods: Vec<Mood> = seen.iter().map(|glimpse| glimpse.mood).collect();
    for mood in [
        Mood::Resting,
        Mood::Listening,
        Mood::Thinking,
        Mood::Speaking,
    ] {
        assert!(moods.contains(&mood), "{mood:?}");
    }
    // While it looked away its goal and its position were both off home.
    let away = seen
        .iter()
        .find(|glimpse| glimpse.mood == Mood::Thinking && glimpse.goals[2] != 2_015);
    assert!(away.is_some());
    assert!(
        seen.iter()
            .any(|glimpse| glimpse.positions[2].abs_diff(2_015) >= 20)
    );
}

#[test]
fn at_rest_a_joint_that_stopped_short_is_no_longer_pushed() {
    // The yaw servo comes to rest eight counts from wherever it is sent.
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.short = Some((YAW, 8.0));
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // From two and a half seconds into the rest that follows speaking until
    // it is asked to stop, the yaw goal is the yaw position: nothing pushes.
    let rested: Vec<&Glimpse> = seen
        .iter()
        .filter(|glimpse| glimpse.step > 9_500 / 20 && glimpse.step < 11_900 / 20)
        .collect();
    assert!(!rested.is_empty());
    assert!(
        rested
            .iter()
            .all(|glimpse| glimpse.goals[2] == glimpse.positions[2])
    );
    // And it still turned away while it thought, a real move from there.
    assert!(seen.iter().any(|glimpse| glimpse.mood == Mood::Thinking
        && glimpse.goals[2].abs_diff(2_015) >= 25));
}

#[test]
fn a_joint_that_has_arrived_is_not_pushed_at_and_a_small_change_does_not_move_it() {
    // The roll servo stops five counts from wherever it is sent, as the
    // head's did on lamp-4ace from the goals of its nods.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.short = Some((ROLL, 5.0));
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [0; 3]);
    let during = |from: u64, until: u64| -> Vec<&Glimpse> {
        seen.iter()
            .filter(|glimpse| (from / 20..until / 20).contains(&glimpse.step))
            .collect()
    };
    // Listening, once the head has tilted: every goal is where its joint
    // is, the one that stopped short included.
    let listening = during(2_600, 2_950);
    assert!(!listening.is_empty());
    for glimpse in &listening {
        assert_eq!(glimpse.goals, glimpse.positions, "{glimpse:?}");
    }
    assert!(listening[0].goals[1].abs_diff(HOME[1]) >= 15, "it did tilt");
    // Speaking: it came down from its thinking pose, and the nods on its
    // voice, a few counts each at this reach, ask nothing of it.
    let speaking = during(5_800, 6_950);
    assert!(
        speaking
            .iter()
            .all(|glimpse| glimpse.mood == Mood::Speaking)
    );
    assert!(
        speaking
            .iter()
            .all(|glimpse| glimpse.goals == speaking[0].goals),
        "a goal changed while it spoke"
    );
    assert!(speaking[0].goals[0] < HOME[0] && speaking[0].goals[0] > HOME[0] - 20);
    // A real move still happens: thinking turned it and lifted it.
    assert!(seen.iter().any(|glimpse| glimpse.mood == Mood::Thinking
        && glimpse.goals[2].abs_diff(HOME[2]) >= 25
        && glimpse.goals[0] + 25 <= HOME[0]));
}

#[test]
fn a_wire_that_goes_silent_stops_it_after_half_a_second() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.silent_from = Some(Duration::from_millis(1_500));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(matches!(report.stop, Stop::Bus { .. }), "{:?}", report.stop);
    assert_eq!(report.missed_reads, u64::from(WIRE_STEPS));
    // And one try at torque off on each of the five, not waited on.
    assert!(clock.time.get() < Duration::from_millis(1_500 + 20 * 27) + EXCHANGE * 5);
    // Nothing was asked of the joints once the wire had gone silent, but
    // the hold: no goal moved further from where the joints were.
    let last = lamp.goals.last().unwrap();
    for (id, goal) in last {
        let servo = lamp.servos[usize::from(*id) - 1];
        assert!(
            goal.abs_diff(servo.position.round() as u16) <= 8,
            "{last:?}"
        );
    }
}

#[test]
fn a_wire_that_fails_for_a_moment_is_ridden_out() {
    // Four steps of nothing, as after a stall of the whole machine, in the
    // middle of the look away.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.silent_from = Some(Duration::from_millis(3_400));
    lamp.silent_until = Some(Duration::from_millis(3_480));
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!((3..=6).contains(&report.missed_reads), "{report:?}");
    // It went on with the look away afterwards and came home at the end.
    assert!(seen.iter().any(|glimpse| glimpse.mood == Mood::Thinking
        && glimpse.step > 3_500 / 20
        && glimpse.goals[2].abs_diff(HOME[2]) >= 25));
    assert_eq!(lamp.goals.last().unwrap()[0], (5, HOME[0]));
}

#[test]
fn a_mood_that_stops_arriving_is_rest() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(6));
    let time = clock.time.clone();
    // Listening for a second and a half, then the sender is gone.
    let news = move || (time.get() < Duration::from_millis(1_500)).then_some((Mood::Listening, 90));
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled);
    let tilted = lamp
        .goals
        .iter()
        .any(|write| goal_of(write, Joint::WristRoll).abs_diff(2_044) >= 20);
    assert!(tilted);
    // Long before it was asked to stop, the goals were back at home.
    assert_eq!(lamp.servos[ROLL].goal, 2_044);
    assert!((lamp.servos[ROLL].position - 2_044.0).abs() <= 1.0);
    let last_change = lamp.goals.len();
    assert!(last_change < 260, "{last_change}");
}

#[test]
fn the_heads_pitch_never_passes_its_window_however_it_is_found() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    // Found near the top of where it may be found: little room to dip.
    lamp.servos[PITCH].position = 2_018.0;
    lamp.servos[PITCH].goal = 2_018;
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let highest = lamp
        .goals
        .iter()
        .map(|write| goal_of(write, Joint::WristPitch))
        .max()
        .unwrap();
    assert!(highest <= 2_030, "{highest}");
}

/// A lamp's own window holds the head inside it as lamp-4ace's does, and is
/// taken only inside the head pitch servo's own limits.
#[test]
fn a_lamp_s_own_pitch_window_holds_the_head_and_must_fit_its_servo() {
    let own = Limits {
        pitch_window: (1_670, 1_995),
        ..Limits::FOLDED
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].position = 1_990.0;
    lamp.servos[PITCH].goal = 1_990;
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, own, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let pitches: Vec<u16> = lamp
        .goals
        .iter()
        .map(|write| goal_of(write, Joint::WristPitch))
        .collect();
    // Found five counts under the window's top: every goal stays inside it.
    assert!(
        pitches.iter().all(|pitch| (1_670..=1_995).contains(pitch)),
        "{pitches:?}"
    );
    // A servo that may not reach the low end refuses the run, writing nothing.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[PITCH].range = (1_700, 3_000);
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, own, None, news, |_| {});
    match &report.stop {
        Stop::Refused { why } => assert!(why.contains("1700..=3000"), "{why}"),
        stop => panic!("{stop:?}"),
    }
    assert!(lamp.nothing_was_written());
}

/// Without a window of its own, a servo's limits are not even read: a lamp
/// whose servo says it can reach nothing runs exactly as before.
#[test]
fn without_a_window_of_its_own_the_lamp_runs_exactly_as_before() {
    let writes = |range: (u16, u16)| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        lamp.servos[PITCH].range = range;
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (lamp.goals, lamp.registers)
    };
    assert_eq!(writes((0, 0)), writes((0, 4_095)));
}

/// A pose to stand in for the simulated lamp, whose arm is found folded at
/// 2,050 and 2,047: the whole way in four seconds unless said otherwise.
fn standing(share: u8, awake: u16) -> Standing {
    Standing::new(
        [2_050, 2_047],
        [1_900, 2_044, 2_015, 2_650, 2_600],
        share,
        4,
        awake,
        [950, 950],
    )
    .unwrap()
}

/// Spoken to from one second to seven, then left alone.
fn spoken_to(time: &Rc<Cell<Duration>>) -> impl FnMut() -> Option<(Mood, u8)> + use<> {
    let time = time.clone();
    move || {
        let at = time.get().as_millis() as u64;
        Some(match at {
            1_000..3_000 => (Mood::Listening, 120),
            3_000..4_500 => (Mood::Thinking, 0),
            4_500..7_000 => (Mood::Speaking, 60),
            _ => (Mood::Resting, 0),
        })
    }
}

#[test]
fn the_two_writes_of_a_lamp_that_stands_are_exactly_these_bytes() {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(&all_goals_write(HOME, [2_048, 2_047])),
        "fffffe13832a0205d00704fc0701df0702000803ff0762"
    );
    assert_eq!(hex(&torque_write(Joint::ElbowPitch, 1)), "ffff0304032801cc");
}

/// The force limit: off unless chosen; written to the joints that carry
/// the lamp and no other, before anything moves; and read back.
#[test]
fn a_force_limit_is_written_to_the_joints_that_carry_the_lamp_and_read_back() {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(&force_write(Joint::BasePitch, 600)),
        "ffff0205033058026b"
    );
    let force_writes = |lamp: &Lamp| -> Vec<(u8, Vec<u8>)> {
        lamp.registers
            .iter()
            .filter(|(_, address, _)| *address == 48)
            .map(|(id, _, bytes)| (*id, bytes.clone()))
            .collect()
    };
    let capped = Limits {
        force: Some(600),
        ..Limits::FOLDED
    };

    // A lamp that stays folded: the base's turn alone. The shoulder and
    // the elbow are not this body's to write to unless it may stand.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, capped, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.force_writes, report.force), (1, Some(600)));
    assert_eq!(force_writes(&lamp), vec![(1, vec![88, 2])]);
    assert_eq!(
        lamp.servos.map(|servo| servo.force),
        [600, 1_000, 1_000, 1_000, 1_000]
    );
    // It was written before the first goal was.
    assert!(report.moved);

    // A lamp that may stand: the base's turn, the shoulder and the elbow,
    // and it stands up as before.
    let (mut lamp, mut clock) = folded(Duration::from_secs(22));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let news = spoken_to(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        capped,
        Some(HOME),
        Some(standing(100, 5)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood && report.retreats.is_empty());
    assert_eq!((report.force_writes, report.force), (3, Some(600)));
    assert_eq!(
        force_writes(&lamp),
        vec![(1, vec![88, 2]), (2, vec![88, 2]), (3, vec![88, 2])]
    );
    assert_eq!(
        lamp.servos.map(|servo| servo.force),
        [600, 600, 600, 1_000, 1_000]
    );

    // With none chosen nothing is written to that register at all.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!((report.force_writes, report.force), (0, None));
    assert!(force_writes(&lamp).is_empty());
}

/// A servo that does not keep the limit it was given is not moved: the
/// run ends before the first goal, and says what was read back.
#[test]
fn a_force_limit_that_is_not_kept_ends_the_run_before_anything_moves() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[0].keeps_force = false;
    let news = script(&clock.time);
    let capped = Limits {
        force: Some(600),
        ..Limits::FOLDED
    };
    let report = run(&mut lamp, &mut clock, capped, None, news, |_| {});
    assert_eq!(
        report.stop,
        Stop::Bus {
            detail: "force limit read back as [1000]".into()
        },
        "{report:?}"
    );
    assert!(!report.moved && lamp.goals.is_empty());
    assert_eq!(report.force, None);
}

/// A force limit read back that is not answered once is asked again: a
/// servo slow on the wire at start does not stop the run (#6591, lamp-e82d
/// on 13 Nov: "force limit read back: a reply did not come in time").
#[test]
fn a_force_limit_read_back_that_goes_unanswered_once_is_asked_again() {
    let capped = Limits {
        force: Some(600),
        ..Limits::FOLDED
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.lost_reads = vec![(48, 1)];
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, capped, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.force_writes, report.force), (1, Some(600)));
    assert!(report.moved);

    // A servo that never answers still ends the run before anything moves.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.lost_reads = vec![(48, u8::MAX)];
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, capped, None, news, |_| {});
    assert_eq!(
        report.stop,
        Stop::Bus {
            detail: "force limit read back: a reply did not come in time".into()
        },
        "{report:?}"
    );
    assert!(!report.moved && lamp.goals.is_empty());
    assert_eq!(report.force, None);
}

/// Each of a start's read-backs is asked `READ_BACK_TRIES` times in all
/// while no answer comes (#6591, Heron's P2 on #7096): two lost answers are
/// ridden, a third ends it with the read's own error, and nothing is asked
/// a fourth time. The same for the arm's profiles, the commanded joints'
/// profiles and the force limits.
#[test]
fn every_start_read_back_is_asked_three_times_in_all_and_no_more() {
    type Read = fn(&mut Bus<'_, Lamp, Clock>) -> Result<(), String>;
    let reads: [(&str, u8, Read); 3] = [
        ("arm profiles", 40, |bus| bus.arm_profiles().map(drop)),
        ("profiles", 40, |bus| bus.profiles().map(drop)),
        ("force limits", 48, |bus| {
            bus.force_limits(&[Joint::BaseYaw]).map(drop)
        }),
    ];
    for (name, address, read) in reads {
        for lost in 0..=3u8 {
            let (mut lamp, mut clock) = folded(Duration::from_secs(5));
            lamp.lost_reads = vec![(address, lost)];
            let result = {
                let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
                bus.read_back(read)
            };
            let asked = lamp
                .sync_reads
                .iter()
                .filter(|read| **read == address)
                .count();
            if lost < 3 {
                assert_eq!(result, Ok(()), "{name}, {lost} lost");
                assert_eq!(asked, usize::from(lost) + 1, "{name}, {lost} lost");
            } else {
                assert_eq!(
                    result,
                    Err("a reply did not come in time".into()),
                    "{name}, {lost} lost"
                );
                assert_eq!(asked, 3, "{name}, {lost} lost");
            }
        }
    }
}

#[test]
fn a_standing_pose_is_taken_only_inside_its_caps() {
    let pose = [1_900, 2_044, 2_015, 2_650, 2_600];
    let new = |folded, pose, share, seconds, awake, load| {
        Standing::new(folded, pose, share, seconds, awake, load)
    };
    let taken = new([2_050, 2_047], pose, 30, 5, 90, [950, 950]).unwrap();
    assert_eq!((taken.share, taken.seconds), (0.3, 5.0));
    assert_eq!(taken.awake, Duration::from_secs(90));
    // Too far for a shoulder, off the encoder, no share, too quick, too
    // briefly awake, a load bound that is no bound.
    assert!(
        new(
            [2_050, 2_047],
            [1_900, 2_044, 2_015, 3_500, 2_600],
            30,
            5,
            90,
            [950, 950]
        )
        .is_err()
    );
    assert!(
        new(
            [2_050, 2_047],
            [4_096, 2_044, 2_015, 2_650, 2_600],
            30,
            5,
            90,
            [950, 950]
        )
        .is_err()
    );
    assert!(new([2_050, 2_047], pose, 0, 5, 90, [950, 950]).is_err());
    assert!(new([2_050, 2_047], pose, 101, 5, 90, [950, 950]).is_err());
    assert!(new([2_050, 2_047], pose, 30, 1, 90, [950, 950]).is_err());
    assert!(new([2_050, 2_047], pose, 30, 5, 4, [950, 950]).is_err());
    assert!(new([2_050, 2_047], pose, 30, 5, 90, [950, 1_001]).is_err());
    // The way up eases in and out, and its inverse finds the same place.
    assert_eq!((smooth(0.0), smooth(0.5), smooth(1.0)), (0.0, 0.5, 1.0));
    for share in [0.1f32, 0.37, 0.8] {
        assert!((unsmooth(smooth(share)) - share).abs() < 0.001);
    }
    assert_eq!(head_share(0.25), 0.0);
    assert_eq!(head_share(1.0), 1.0);
}

/// Held by `pai-control`'s lease (#3504): a lamp spoken to stands, and
/// while held it stays up after its awake time, as with someone in front
/// of it; let go, it folds. A hold never stands a folded lamp up by itself.
#[test]
fn a_lamp_held_by_its_lease_stays_up_and_a_hold_alone_never_stands_it() {
    let run = |held_from: Duration, held_until: Duration, spoken: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(30));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let heard = clock.time.clone();
        let stood_at = clock.time.clone();
        let mut stand = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 5)),
            None,
            move || {
                let at = heard.get();
                Some(
                    if spoken && (Duration::from_secs(1)..Duration::from_secs(3)).contains(&at) {
                        (Mood::Listening, 120)
                    } else {
                        (Mood::Resting, 0)
                    },
                )
            },
            move || Asked {
                held: (held_from..held_until).contains(&time.get()),
                ..Asked::default()
            },
            |glimpse| stand.push((stood_at.get(), glimpse.stand)),
        );
        stand
    };
    let at = |stand: &[(Duration, f32)], seconds: u64| {
        stand
            .iter()
            .find(|(at, _)| *at >= Duration::from_secs(seconds))
            .map(|(_, stand)| *stand)
            .unwrap()
    };
    // Spoken to and never held: down well before 20 s (3 s + 5 s awake +
    // 4 s down).
    let alone = run(Duration::ZERO, Duration::ZERO, true);
    assert_eq!(at(&alone, 20), 0.0);
    // Held from 2 s to 18 s: still up at 20 s (awake 5 s past the hold),
    // and down again by 29 s.
    let held = run(Duration::from_secs(2), Duration::from_secs(18), true);
    assert_eq!(at(&held, 20), 1.0, "a held lamp stays up");
    assert_eq!(at(&held, 29), 0.0, "let go, it folds");
    // Held all along and never spoken to: it never stands.
    let never = run(Duration::ZERO, Duration::from_secs(30), false);
    assert!(never.iter().all(|(_, stand)| *stand == 0.0));
}

/// The lease holder's look (#3504's `look`): taken only while held, in
/// place of the gaze's, and eased to; let go, the base comes back.
#[test]
fn a_held_lamp_looks_where_its_holder_asks_and_comes_back_when_let_go() {
    let run = |held_until: Duration| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        let time = clock.time.clone();
        let seen = clock.time.clone();
        let mut yaw = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            None,
            None,
            || Some((Mood::Resting, 0)),
            move || {
                let now = time.get();
                Asked {
                    held: now < held_until,
                    aim: (now >= Duration::from_secs(1)).then_some([-30.0, 0.0]),
                    aim_from_home: false,
                    ..Asked::default()
                }
            },
            |glimpse| yaw.push((seen.get(), glimpse.goals[2])),
        );
        yaw
    };
    let at = |yaw: &[(Duration, u16)], seconds: u64| {
        yaw.iter()
            .find(|(at, _)| *at >= Duration::from_secs(seconds))
            .map(|(_, yaw)| i32::from(*yaw))
            .unwrap()
    };
    let home = i32::from(HOME[2]);
    // Held from the start until 6 s: turned the 30 counts by 4 s, back by 11 s.
    let held = run(Duration::from_secs(6));
    assert!((at(&held, 0) - home).abs() <= 2);
    assert!((at(&held, 4) - (home - 30)).abs() <= 3, "{}", at(&held, 4));
    assert!((at(&held, 11) - home).abs() <= 3, "{}", at(&held, 11));
    // Never held: an aim alone moves nothing.
    let never = run(Duration::ZERO);
    assert!(
        never
            .iter()
            .all(|(_, yaw)| (i32::from(*yaw) - home).abs() <= 3)
    );
}

/// The look as the body applies it (`Glimpse::look_aimed`): whole inside the
/// bounds, cut where a joint's own bound cuts it, as the pitch window cuts a
/// head asked up past it (lamp-a0ae on 29 Oct: asked 5 degrees up, kept 4,
/// said 5); and nothing when the lamp isn't held.
#[test]
fn a_held_look_is_said_as_applied_after_the_joints_own_bounds() {
    let run = |aim: [f32; 2], held: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(5));
        let time = clock.time.clone();
        let mut aimed = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            None,
            None,
            || Some((Mood::Resting, 0)),
            move || Asked {
                held,
                aim: (time.get() >= Duration::from_secs(1)).then_some(aim),
                aim_from_home: false,
                ..Asked::default()
            },
            |glimpse| aimed.push((glimpse.look_aimed, glimpse.goals)),
        );
        aimed
    };
    // Inside every bound: applied whole.
    let whole = run([-30.0, -20.0], true);
    let (last, _) = whole.last().copied().unwrap();
    assert_eq!(last, Some([-30.0, -20.0]));
    // Up 400 counts: a folded lamp's pitch bounds keep far less of it, and
    // what is said is what the head is asked, up still.
    let cut = run([0.0, -400.0], true);
    let (last, goals) = cut.last().copied().unwrap();
    let last = last.unwrap();
    assert_eq!(last[0], 0.0);
    assert!(last[1] > -400.0 && last[1] < 0.0, "{last:?}");
    assert!(goals[0] >= Limits::FOLDED.pitch_window.0, "{goals:?}");
    // Not held: no look is applied, and none is said.
    assert!(
        run([-30.0, -20.0], false)
            .iter()
            .all(|(aimed, _)| aimed.is_none())
    );
}

/// The Reviewer-lead's P2 on #4023: held still on its look, the head
/// arrives and its goals stop being written, as any pose's do; a longer
/// hold writes no more than a shorter one.
#[test]
fn a_held_look_arrives_and_stops_being_written() {
    let writes = |seconds: u64| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
        // A real base stops a few counts short of its goal, against its
        // own friction: where the swing showed.
        lamp.short = Some((YAW, 8.0));
        let time = clock.time.clone();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            None,
            None,
            || Some((Mood::Resting, 0)),
            move || Asked {
                held: true,
                aim: (time.get() >= Duration::from_secs(1)).then_some([-30.0, 0.0]),
                aim_from_home: false,
                ..Asked::default()
            },
            |_| {},
        )
        .goal_writes
    };
    let (short, long) = (writes(10), writes(30));
    assert!(long <= short + 2, "{short} writes in 10 s, {long} in 30 s");
}

#[test]
fn spoken_to_it_stands_up_and_left_alone_it_folds_down_again() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(22));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let news = spoken_to(&clock.time);
    let up = standing(100, 5);
    let mut highest = 0.0f32;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(up),
        news,
        |glimpse| highest = highest.max(glimpse.stand),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.standing, Some(up));
    assert_eq!(report.standing_refused, None);
    assert!(report.stood && report.retreats.is_empty());
    assert_eq!(highest, 1.0);

    // The elbow's old flag: torque written once, to it alone, and it is
    // gone. Then the slow profile on all five.
    assert_eq!(report.torque_writes, 1);
    let torque: Vec<_> = lamp
        .registers
        .iter()
        .filter(|(_, address, _)| *address == 40)
        .collect();
    assert_eq!(torque, vec![&(3, 40, vec![1])]);
    assert_eq!(lamp.servos[2].status, 0);
    for id in [2u8, 3] {
        assert!(
            lamp.registers
                .iter()
                .any(|(to, address, _)| (*to, *address) == (id, 46))
        );
        assert!(
            lamp.registers
                .iter()
                .any(|(to, address, _)| (*to, *address) == (id, 41))
        );
    }

    // Every goal write names all five joints, the arm stays between folded
    // and stood up, reaches the pose, and no goal jumps.
    let mut previous = [2_050i32, 2_047];
    let mut top = [0u16; 2];
    for write in &lamp.goals {
        let ids: Vec<u8> = write.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec![5, 4, 1, 2, 3]);
        for (index, joint) in ARM.iter().enumerate() {
            let goal = goal_of(write, *joint);
            assert!(
                (up.folded[index]..=up.pose[3 + index]).contains(&goal),
                "{write:?}"
            );
            assert!(
                (i32::from(goal) - previous[index]).abs() <= 6,
                "{previous:?} {write:?}"
            );
            previous[index] = i32::from(goal);
            top[index] = top[index].max(goal);
        }
    }
    assert_eq!(top, [2_650, 2_600]);
    // The head went with it: its home rose to the standing pose's, and its
    // gestures stayed within their reach of that.
    let lowest = lamp
        .goals
        .iter()
        .map(|write| goal_of(write, Joint::WristPitch))
        .min()
        .unwrap();
    assert!((1_855..=1_900).contains(&lowest), "{lowest}");
    // And it is folded again as it was found, the head at its home.
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
    assert!((lamp.servos[1].position - 2_050.0).abs() <= 2.0);
    assert!((lamp.servos[2].position - 2_047.0).abs() <= 2.0);
    assert_eq!(lamp.servos[PITCH].goal, 2_000);
    assert!((lamp.servos[PITCH].position - 2_000.0).abs() <= 2.0);
    serde_json::to_string(&report).unwrap();
}

#[test]
fn the_head_keeps_its_folded_pose_until_the_arm_has_lifted_it_clear() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(9));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    // A pose whose head pitch is toward the base: it must not go there early.
    let up = Standing::new(
        [2_050, 2_047],
        [2_100, 2_044, 2_015, 2_650, 2_600],
        100,
        4,
        60,
        [950, 950],
    )
    .unwrap();
    let news = spoken_to(&clock.time);
    let mut seen = Vec::new();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(up),
        news,
        |glimpse| seen.push((glimpse.stand, glimpse.goals[0])),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let limits = Limits::FOLDED;
    for (stand, pitch) in &seen {
        if *stand <= 0.25 {
            // Beside the base: inside the folded reach and window.
            assert!(
                f32::from(*pitch) <= 2_000.0 + limits.pitch_down,
                "{stand} {pitch}"
            );
            assert!(*pitch <= limits.pitch_window.1);
        }
    }
    assert!(
        seen.iter()
            .any(|(stand, pitch)| *stand > 0.99 && *pitch > 2_060)
    );
    assert_eq!(lamp.servos[PITCH].goal, 2_000);
}

#[test]
fn an_arm_that_strains_goes_back_down_and_stays_down_for_a_while() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    // The shoulder reads over its bound for a second on the way up.
    lamp.strains = vec![(
        Duration::from_millis(2_500),
        Duration::from_millis(3_500),
        1,
        990,
    )];
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let mut after = Vec::new();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| {
            if time.get() > Duration::from_secs(9) {
                after.push(glimpse.stand);
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood);
    assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
    assert!(
        report.retreats[0].contains("base_pitch load 990"),
        "{:?}",
        report.retreats
    );
    assert_eq!(report.arm_peak_load[0], 990);
    // Still spoken to, and it stays down: it is resting.
    assert!(
        !after.is_empty() && after.iter().all(|stand| *stand == 0.0),
        "{after:?}"
    );
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
}

/// A lamp standing for 75 s, its elbow reading `load` throughout and
/// otherwise as `set` makes it: the arm goals and positions of the last
/// step it was fully stood up.
fn elbow_standing(load: u16, set: impl FnOnce(&mut Lamp)) -> ([u16; 2], [u16; 2]) {
    elbow_standing_for(
        Duration::from_secs(75),
        load,
        Duration::from_secs(75),
        &[],
        set,
    )
}

/// As [`elbow_standing`], standing for `ends`, the elbow reading `load`
/// until `loaded` only, and speaking (so leaning, `LEAN`) in `speaks`
/// (seconds, from and until).
fn elbow_standing_for(
    ends: Duration,
    load: u16,
    loaded: Duration,
    speaks: &'static [(u64, u64)],
    set: impl FnOnce(&mut Lamp),
) -> ([u16; 2], [u16; 2]) {
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.strains = vec![(Duration::ZERO, loaded, 2, load)];
    set(&mut lamp);
    // Listened to otherwise: awake, and at energy level 1 no lean moves
    // the arm off its stand goal.
    let time = clock.time.clone();
    let news = move || {
        let at = time.get().as_secs();
        Some(
            if speaks
                .iter()
                .any(|(from, until)| (*from..*until).contains(&at))
            {
                (Mood::Speaking, 100)
            } else {
                (Mood::Listening, 100)
            },
        )
    };
    let mut leant = false;
    let mut last = None;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 600)),
        news,
        |glimpse| {
            if glimpse.stand == 1.0 {
                // The shoulder is never eased here: stood, a goal this far
                // under its stand is a lean.
                leant |= glimpse.arm_goals[0] <= 2_650 - 40;
                last = Some((glimpse.arm_goals, glimpse.arm_positions));
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood && report.retreats.is_empty(), "{report:?}");
    assert_eq!(leant, !speaks.is_empty());
    last.unwrap()
}

/// lamp-74ff on 13373 (#7289): standing, its elbow held 41 to 47 counts
/// short of its stand goal (2,600 here) at a load of 176 to 200 and heated
/// until the lamp sat down. Held 45 short at 190 past `STAND_EASE_STEPS`,
/// its stand goal is eased to where it holds plus `STAND_EASE_MARGIN`.
#[test]
fn a_standing_elbow_held_45_short_at_load_190_has_its_stand_goal_eased() {
    let (goals, at) = elbow_standing(190, |lamp| lamp.short = Some((2, 45.0)));
    assert_eq!(at[1], 2_555);
    assert_eq!(goals, [2_650, 2_555 + STAND_EASE_MARGIN], "at {at:?}");
}

/// lamp-74ff on 13508 with #7294 (#7289, 19:57 to 20:05): goal 2,562
/// eased to 2,527, held at 2,522, load 172; then eased to 2,494, held at
/// 2,489, load 164; then 40 short at 172, past the floor. Each ease only
/// lowered the lamp: the elbow drooped ~40 under the new goal at the same
/// load. Eased once and still loaded, it goes back to its measured stand
/// and is not eased again this run.
#[test]
fn a_standing_elbow_still_loaded_after_its_ease_goes_back_to_its_stand_and_eases_no_more() {
    let (goals, at) = elbow_standing_for(
        Duration::from_secs(200),
        172,
        Duration::from_secs(200),
        &[],
        |lamp| lamp.short = Some((2, 40.0)),
    );
    assert_eq!(goals, [2_650, 2_600], "at {at:?}");
    assert_eq!(at[1], 2_560);
}

/// An ease after which the load comes under `STAND_EASE_LOAD` is kept.
#[test]
fn a_standing_elbow_whose_load_drops_after_its_ease_keeps_it() {
    let (goals, at) = elbow_standing_for(
        Duration::from_secs(200),
        190,
        Duration::from_secs(80),
        &[],
        |lamp| lamp.short = Some((2, 45.0)),
    );
    assert_eq!(goals, [2_650, 2_555 + STAND_EASE_MARGIN], "at {at:?}");
}

/// lamp-52e6 on 14083 (#7281): its shoulder held 52 short at 220 on every
/// 10 s line but read 176, 144 and 64 right after moves, and leant and
/// gestured every 10 to 25 s; it was never eased and heated. Here the elbow
/// holds 50 short at 220 with one 140 read every 30 s and a lean between
/// each: a dip takes a step off a leaky count, not the count, so it is
/// eased, and once its load drops (at 100 s) the ease is kept.
#[test]
fn a_standing_elbow_whose_load_dips_once_every_30_s_between_leans_is_still_eased() {
    let ms = Duration::from_millis;
    let (goals, at) = elbow_standing_for(
        Duration::from_secs(130),
        220,
        Duration::from_secs(100),
        &[(12, 16), (42, 46), (72, 76)],
        |lamp| {
            lamp.short = Some((2, 50.0));
            // Ahead of the steady load, which `Lamp::strains` finds after.
            for at in [30_000, 60_000, 90_000] {
                lamp.strains.insert(0, (ms(at), ms(at + 30), 2, 140));
            }
        },
    );
    assert!(at[1] <= 2_600 - STAND_EASE_SHORT, "at {at:?}");
    assert_eq!(goals, [2_650, at[1] + STAND_EASE_MARGIN], "at {at:?}");
}

/// The elbow's load in spells from `from` until `until` seconds: `a`'s
/// seconds at its load, then `b`'s, and again.
fn spells(
    from: u64,
    until: u64,
    a: (u64, u16),
    b: (u64, u16),
) -> Vec<(Duration, Duration, usize, u16)> {
    let mut out = Vec::new();
    let mut at = from;
    while at < until {
        for (secs, load) in [a, b] {
            out.push((
                Duration::from_secs(at),
                Duration::from_secs(at + secs),
                2,
                load,
            ));
            at += secs;
        }
    }
    out
}

/// lamp-52e6's 15:06 ROW (#7281): the shoulder spent 30 s at 38 short and
/// load 164, then landed at its stand (load 20) for 30 s, and again, and
/// heated to 52-53 degrees; each landing's settle zeroed the count. Here
/// the elbow, with a lean in each landing: the leaky count gains 20 s of
/// strain a minute, so it is eased within 3 min, and the ease is kept.
#[test]
fn a_standing_elbow_loaded_in_30_s_spells_between_landings_is_eased_within_3_min() {
    let (goals, at) = elbow_standing_for(
        Duration::from_secs(185),
        164,
        Duration::ZERO,
        &[(45, 49), (105, 109)],
        |lamp| {
            lamp.short = Some((2, 38.0));
            lamp.strains = spells(0, 185, (35, 164), (30, 20));
        },
    );
    assert_eq!(at[1], 2_600 - 38, "at {at:?}");
    assert_eq!(goals, [2_650, 2_562 + STAND_EASE_MARGIN], "at {at:?}");
}

/// Held 50 short at a steady 220: eased once `STAND_EASE_STEPS` (60 s) of
/// strain are counted from fully stood (about 4.7 s), not before.
#[test]
fn a_standing_elbow_held_short_at_a_steady_220_is_eased_at_60_s() {
    let short = |lamp: &mut Lamp| lamp.short = Some((2, 50.0));
    let at_62 = elbow_standing_for(
        Duration::from_secs(62),
        220,
        Duration::from_secs(62),
        &[],
        short,
    );
    assert_eq!(at_62.0, [2_650, 2_600], "{at_62:?}");
    let at_70 = elbow_standing_for(
        Duration::from_secs(70),
        220,
        Duration::from_secs(70),
        &[],
        short,
    );
    assert_eq!(at_70.0, [2_650, 2_550 + STAND_EASE_MARGIN], "{at_70:?}");
}

/// Truly settled, 50 short at a load of 20 for 10 min: never eased.
#[test]
fn a_standing_elbow_short_but_settled_for_10_min_is_never_eased() {
    let (goals, at) = elbow_standing_for(
        Duration::from_secs(600),
        20,
        Duration::from_secs(600),
        &[],
        |lamp| lamp.short = Some((2, 50.0)),
    );
    assert_eq!(goals, [2_650, 2_600], "at {at:?}");
}

/// The other bound: 5 s spells at 220 among 25 s settled at 20, for
/// 10 min. A 25 s settle takes off more than a 5 s spell adds, so the
/// leaky count stays near 0 and it is never eased.
#[test]
fn a_standing_elbow_loaded_in_5_s_spells_among_25_s_settled_is_never_eased() {
    let (goals, at) =
        elbow_standing_for(Duration::from_secs(600), 220, Duration::ZERO, &[], |lamp| {
            lamp.short = Some((2, 50.0));
            lamp.strains = spells(0, 600, (5, 220), (25, 20));
        });
    assert_eq!(goals, [2_650, 2_600], "at {at:?}");
}

/// #7338's undo counts leakily too: eased at about 65 s, then at 190 in
/// 30 s spells between 30 s settled at 20 from 75 s, its strain still
/// reaches `STAND_EASE_STEPS` (at about 245 s) and the ease is undone.
/// With a load that stays under, it is kept
/// (`a_standing_elbow_whose_load_drops_after_its_ease_keeps_it`).
#[test]
fn a_standing_elbow_loaded_in_spells_after_its_ease_has_the_ease_undone() {
    let (goals, at) =
        elbow_standing_for(Duration::from_secs(270), 190, Duration::ZERO, &[], |lamp| {
            lamp.short = Some((2, 45.0));
            lamp.strains = vec![(Duration::ZERO, Duration::from_secs(75), 2, 190)];
            lamp.strains.extend(spells(75, 270, (30, 20), (30, 190)));
        });
    assert_eq!(goals, [2_650, 2_600], "at {at:?}");
}

/// lamp-52e6 on the same build: 3 short at a load of 24. Nothing changes.
#[test]
fn a_standing_elbow_3_short_at_load_24_keeps_its_stand_goal() {
    let (goals, _) = elbow_standing(24, |lamp| lamp.short = Some((2, 3.0)));
    assert_eq!(goals, [2_650, 2_600]);
}

/// A hand pushing the stood elbow 120 down, past `STAND_EASE_FLOOR`: not
/// where the arm can hold. It is not eased.
#[test]
fn a_standing_elbow_pushed_120_down_by_a_hand_is_not_eased() {
    let (goals, at) = elbow_standing(190, |lamp| {
        lamp.hand = Some((Duration::from_secs(8), Duration::from_secs(75), 2, 2_480.0));
    });
    assert_eq!(at[1], 2_480);
    assert_eq!(goals, [2_650, 2_600]);
}

/// lamp-4ace, 20 to 24 Oct: three strains of the elbow in half an hour sat
/// the lamp down for the rest of a five-day run, and it never stood again
/// until restarted. Three inside `Standing::RETREAT_WINDOW` rest it
/// `Standing::LONG_REST`, and then, still spoken to, it stands again.
#[test]
fn three_strains_rest_the_lamp_a_long_while_not_for_the_rest_of_the_run() {
    let long = Standing::LONG_REST;
    let ends = long + Duration::from_secs(300);
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    // The shoulder over its bound for a second on each of the first three
    // rises: at once, then after each minute's rest.
    lamp.strains = [2_500u64, 64_000, 126_000]
        .iter()
        .map(|&at| {
            (
                Duration::from_millis(at),
                Duration::from_millis(at + 1_000),
                1,
                990,
            )
        })
        .collect();
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let (mut resting, mut resting_s, mut after, mut after_s) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| {
            let now = time.get();
            if now > Duration::from_secs(200) && now < long {
                resting.push(glimpse.stand);
                resting_s.push(glimpse.resting_s);
            }
            if now > ends - Duration::from_secs(60) {
                after.push(glimpse.stand);
                after_s.push(glimpse.resting_s);
            }
        },
    );
    assert_eq!(report.retreats.len(), 3, "{:?}", report.retreats);
    assert!(
        !resting.is_empty() && resting.iter().all(|stand| *stand == 0.0),
        "it rests after the third"
    );
    // Its health says so all through the rest, the seconds counting down.
    assert!(
        resting_s.iter().all(|left| *left > 0),
        "said while it rests"
    );
    assert!(resting_s.first() > resting_s.last(), "counting down");
    assert!(
        !after_s.is_empty() && after_s.iter().all(|left| *left == 0),
        "no longer said once it may rise: {after_s:?}"
    );
    assert!(
        after.iter().any(|stand| *stand > 0.99),
        "it stands again after the long rest: {:?}",
        after.last()
    );
}

/// lamp-4ace, 29 Oct (#4390): its elbow could not lift. Each stand pushed it
/// to its load bound without moving a count, and the lamp sat down, rested,
/// and tried again every half hour. Now each such sit-down lets the folded
/// arm go a moment and takes it back where it lies, and after two long
/// rests' tries it stays folded until started again, and says why.
#[test]
fn an_elbow_that_cannot_lift_stops_trying_after_two_long_rests_and_rests_unpressed() {
    let long = Standing::LONG_REST;
    let ends = long * 2 + Duration::from_secs(600);
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    lamp.pinned = Some((2, 990));
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let (mut given_up, mut last_minutes) = (None, Vec::new());
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| {
            if glimpse.cannot_lift.is_some() && given_up.is_none() {
                given_up = Some(time.get());
            }
            if time.get() > ends - Duration::from_secs(60) {
                last_minutes.push((glimpse.stand, glimpse.cannot_lift));
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // Three tries before each of the two long rests, and none after.
    assert_eq!(report.retreats.len(), 6, "{:?}", report.retreats);
    assert!(
        report
            .retreats
            .iter()
            .all(|why| why.contains("elbow_pitch load 990")),
        "{:?}",
        report.retreats
    );
    let given_up = given_up.expect("it gave up");
    assert!(given_up > long && given_up < long * 2, "{given_up:?}");
    assert_eq!(report.cannot_lift, Some("elbow_pitch"));
    // Still spoken to, a long rest later: folded, and still saying why.
    assert!(
        !last_minutes.is_empty()
            && last_minutes
                .iter()
                .all(|(stand, why)| *stand == 0.0 && *why == Some("elbow_pitch")),
        "{:?}",
        last_minutes.last()
    );
    // Each sit-down let the folded arm go and took it back: torque off,
    // then on, to the shoulder (2) and the elbow (3).
    assert_eq!(report.arm_releases, 6);
    let torque: Vec<(u8, u8)> = lamp
        .registers
        .iter()
        .filter(|(id, address, _)| *address == 40 && (*id == 2 || *id == 3))
        .map(|(id, _, bytes)| (*id, bytes[0]))
        .collect();
    assert_eq!(
        torque.iter().filter(|(_, on)| *on == 0).count(),
        12,
        "{torque:?}"
    );
    assert_eq!(
        torque.iter().filter(|(_, on)| *on == 1).count(),
        12,
        "{torque:?}"
    );
    // And it rests where it lies, pushing at nothing.
    assert_eq!(lamp.servos[2].goal, lamp.servos[2].position as u16);
    assert_eq!(lamp.servos[2].load, 20);
}

/// A sit-down for a strain of an arm that did lift is as before: no
/// release, and it may stand again after its rest.
#[test]
fn a_strain_of_an_arm_that_lifted_lets_nothing_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.strains = vec![(
        Duration::from_millis(2_500),
        Duration::from_millis(3_500),
        1,
        990,
    )];
    let news = move || Some((Mood::Listening, 100));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
    assert_eq!(report.arm_releases, 0);
    assert_eq!(report.cannot_lift, None);
}

/// A report to count into, from a run cancelled at once.
fn spare_report() -> BodyReport {
    let (mut lamp, mut clock) = folded(Duration::ZERO);
    run(&mut lamp, &mut clock, Limits::FOLDED, None, || None, |_| {})
}

/// A folded arm let go whose shoulder sags 120 counts, over a goal's step
/// from the goal it had: its goal is rewritten where it now lies, so torque
/// comes back there with no jolt back up, and no stop is left behind.
#[test]
fn a_sag_over_50_while_let_go_leaves_no_jolt_and_no_stop() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(5));
    // Under a bad read's jump, over a goal's step from the goal it had.
    lamp.event = Some((Duration::from_millis(20), 1, Event::Push(120.0)));
    let mut report = spare_report();
    let (result, refused, goal) = {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        bus.write_goal(Joint::BasePitch, 2_050, false).unwrap();
        let result = release_arm(&mut bus, &mut report);
        (result, bus.refused.clone(), bus.goals[1])
    };
    let now = result.expect("the release ends well");
    assert!(refused.is_none(), "{refused:?}");
    assert_eq!(report.arm_releases, 1);
    assert_eq!((lamp.servos[1].torque, lamp.servos[2].torque), (1, 1));
    let sagged = now[1].position;
    assert!(sagged.abs_diff(2_050) > 50, "{sagged}");
    assert_eq!((goal, lamp.servos[1].goal), (Some(sagged), sagged));
}

/// A torque-off to the folded arm that the shoulder takes and the elbow
/// does not: the shoulder gets torque back on, so no joint is left limp.
#[test]
fn a_torque_off_that_fails_part_way_puts_torque_back_on_the_joint_it_let_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(5));
    lamp.deaf = Some((2, 1));
    let mut report = spare_report();
    let result = {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        release_arm(&mut bus, &mut report)
    };
    assert!(result.is_err(), "{result:?}");
    assert_eq!(report.arm_releases, 0);
    assert_eq!((lamp.servos[1].torque, lamp.servos[2].torque), (1, 1));
    assert_eq!(
        lamp.registers
            .iter()
            .filter(|(id, address, _)| *id == 2 && *address == 40)
            .map(|(_, _, bytes)| bytes[0])
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

/// A torque-off the elbow takes but whose answer is lost: the elbow is
/// still counted as holding, yet it is limp, so torque comes back on it too.
#[test]
fn a_torque_off_whose_answer_is_lost_still_puts_torque_back_on_that_joint() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(5));
    lamp.mute = Some((2, 1));
    let mut report = spare_report();
    let result = {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        release_arm(&mut bus, &mut report)
    };
    assert!(result.is_err(), "{result:?}");
    assert_eq!(report.arm_releases, 0);
    assert_eq!((lamp.servos[1].torque, lamp.servos[2].torque), (1, 1));
    assert_eq!(
        lamp.registers
            .iter()
            .filter(|(id, address, _)| *id == 3 && *address == 40)
            .map(|(_, _, bytes)| bytes[0])
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

/// Under the strain guard (#4501), standing with the elbow at 500, over the
/// guard's 450, for `seconds`: the elbow's long strain sits the lamp down
/// and is said, a second inside the hour seats it, its arm let go, and it
/// stays seated, still spoken to, until a person lets it stand. `unseat_at`
/// is when that person comes. What each step said: when, how far it stood,
/// strained, seated.
#[allow(clippy::type_complexity)]
fn strained_twice(
    guard: Option<StrainGuard>,
    unseat_at: Duration,
    ends: Duration,
) -> (
    BodyReport,
    Vec<(
        Duration,
        f32,
        Option<(&'static str, u16)>,
        Option<(&'static str, &'static str)>,
    )>,
) {
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    // Up within its four seconds; each strain lasts well over 10 s.
    lamp.strains = vec![
        (Duration::from_secs(6), Duration::from_secs(30), 2, 500),
        (Duration::from_secs(80), Duration::from_secs(110), 2, 500),
    ];
    let time = clock.time.clone();
    let asked_time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: guard,
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        news,
        move || Asked {
            unseat: asked_time.get() >= unseat_at,
            ..Asked::default()
        },
        |glimpse| seen.push((time.get(), glimpse.stand, glimpse.strained, glimpse.seated)),
    );
    (report, seen)
}

#[test]
fn a_long_strain_twice_in_an_hour_seats_the_lamp_until_a_person_lets_it_stand() {
    let guard = StrainGuard {
        load: 450,
        seconds: 10,
        cools: false,
        rest_cools: false,
    };
    let unseat_at = Duration::from_secs(200);
    let (report, seen) = strained_twice(Some(guard), unseat_at, Duration::from_secs(280));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.retreats.len(), 2, "{:?}", report.retreats);
    assert!(
        report
            .retreats
            .iter()
            .all(|why| why.contains("elbow_pitch strained: load 500")),
        "{:?}",
        report.retreats
    );
    // The first sit-down, 10 s into the strain, says the elbow and its load
    // while it rests, and does not seat it.
    let first = seen
        .iter()
        .find(|(_, _, strained, _)| strained.is_some())
        .expect("said");
    assert!(
        (Duration::from_secs(15)..Duration::from_secs(18)).contains(&first.0),
        "{:?}",
        first.0
    );
    assert_eq!(first.2, Some(("elbow_pitch", 500)));
    assert_eq!(first.3, None);
    // It stood again after its minute, and the second seats it.
    assert!(seen.iter().any(|(at, stand, _, _)| {
        (Duration::from_secs(60)..Duration::from_secs(90)).contains(at) && *stand > 0.99
    }));
    let seated_at = seen
        .iter()
        .find(|(_, _, _, seated)| seated.is_some())
        .expect("seated")
        .0;
    assert!(seated_at > Duration::from_secs(85), "{seated_at:?}");
    // Seated and still spoken to: down, and saying why, until the person.
    let seated: Vec<_> = seen
        .iter()
        .filter(|(at, ..)| *at > seated_at + Duration::from_secs(20) && *at < unseat_at)
        .collect();
    assert!(
        !seated.is_empty()
            && seated.iter().all(
                |(_, stand, _, why)| *stand == 0.0 && *why == Some(("elbow_pitch", "strained"))
            ),
        "{:?}",
        seated.last()
    );
    // Its arm was let go once down.
    assert_eq!(report.arm_releases, 1);
    // A person lets it stand: it does, and is no longer said seated.
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > unseat_at)
            .all(|(_, _, _, seated)| seated.is_none())
    );
    assert!(
        seen.iter()
            .any(|(at, stand, ..)| *at > unseat_at && *stand > 0.99)
    );
}

/// With the guard off, the same strains under the load bound are the body
/// as before: it stands through them.
#[test]
fn without_the_strain_guard_a_load_under_the_bound_never_sits_it_down() {
    let (report, seen) = strained_twice(None, Duration::MAX, Duration::from_secs(120));
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    assert!(
        seen.iter()
            .all(|(_, _, strained, seated)| strained.is_none() && seated.is_none())
    );
    let low = seen
        .iter()
        // Up from 10 s until it is asked to stop at 120 s.
        .filter(|(at, ..)| (Duration::from_secs(10)..Duration::from_secs(120)).contains(at))
        .find(|(_, stand, ..)| *stand <= 0.99);
    assert!(low.is_none(), "{low:?} {:?}", report.stop);
}

/// #4390 under the strain guard: an elbow that cannot lift is said the
/// first time, its arm let go, and the second try seats the lamp, with no
/// long rest in between.
#[test]
fn under_the_strain_guard_an_elbow_that_cannot_lift_is_said_at_once_and_seats_on_the_second_try() {
    let ends = Duration::from_secs(400);
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    lamp.pinned = Some((2, 990));
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: Some(StrainGuard {
                load: StrainGuard::LOAD,
                seconds: StrainGuard::SECONDS,
                cools: false,
                rest_cools: false,
            }),
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| seen.push((time.get(), glimpse.stand, glimpse.unlifted, glimpse.seated)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.retreats.len(), 2, "{:?}", report.retreats);
    assert_eq!(report.cannot_lift, None);
    // Said from the first sit-down, a minute before the second try.
    let said = seen
        .iter()
        .find(|(_, _, unlifted, _)| unlifted.is_some())
        .expect("said");
    assert!(said.0 < Duration::from_secs(10), "{:?}", said.0);
    assert_eq!(said.2, Some("elbow_pitch"));
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at < said.0 + Duration::from_secs(50))
            .all(|(.., seated)| seated.is_none())
    );
    let last: Vec<_> = seen
        .iter()
        .filter(|(at, ..)| *at > ends - Duration::from_secs(120))
        .collect();
    assert!(
        !last.is_empty()
            && last.iter().all(|(_, stand, unlifted, seated)| *stand == 0.0
                && *unlifted == Some("elbow_pitch")
                && *seated == Some(("elbow_pitch", "strained"))),
        "{:?}",
        last.last()
    );
    // Each sit-down let the folded arm go, and it rests pushing at nothing.
    assert_eq!(report.arm_releases, 2);
    assert_eq!(lamp.servos[2].load, 20);
}

/// What each step of [`hot_elbow`] said: when, how far it stood, the seat
/// and whether it ends by itself.
type SeatSeen = Vec<(Duration, f32, Option<(&'static str, &'static str)>, bool)>;

/// The elbow warmed from 52 to 70 a degree each 0.1 s from `from`, one
/// over the heat stop (69).
fn warms(from: Duration) -> impl Iterator<Item = (Duration, usize, u8)> {
    (53..=70u8)
        .zip(0u64..)
        .map(move |(to, n)| (from + Duration::from_millis(100 * n), 2, to))
}

/// The elbow cooled from 62 to 45 a degree each second from `from`: under
/// [`StrainGuard::COOL`] (50) from 13 s on, when it reads 49.
fn cools(from: Duration) -> impl Iterator<Item = (Duration, usize, u8)> {
    (45..=62u8)
        .rev()
        .zip(0u64..)
        .map(move |(to, n)| (from + Duration::from_secs(n), 2, to))
}

/// Under the strain guard (#7281), standing with the elbow at 70 from 6 s:
/// it sits down hot, cools from 12 s and stands again after its minute,
/// and hot again from 80 s, the second sit-down seats it at about 83 s.
/// `heats` follow; it is never touched.
fn hot_elbow(
    seat_cools: bool,
    heats: Vec<(Duration, usize, u8)>,
    ends: Duration,
) -> (BodyReport, SeatSeen) {
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    lamp.heats = warms(Duration::from_secs(6))
        .chain(cools(Duration::from_secs(12)))
        .chain(warms(Duration::from_secs(80)))
        .chain(heats)
        .collect();
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: Some(StrainGuard {
                load: StrainGuard::LOAD,
                seconds: StrainGuard::SECONDS,
                cools: seat_cools,
                rest_cools: false,
            }),
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        news,
        Asked::default,
        |glimpse| {
            seen.push((
                time.get(),
                glimpse.stand,
                glimpse.seated,
                glimpse.seat_rests,
            ))
        },
    );
    (report, seen)
}

/// When it was first seated, and when it first stood fully once down.
fn seated_then_stood(seen: &SeatSeen) -> (Duration, Option<Duration>) {
    let seated_at = seen
        .iter()
        .find(|(_, _, seated, _)| seated.is_some())
        .expect("seated")
        .0;
    let down = seen
        .iter()
        .find(|(at, stand, ..)| *at > seated_at && *stand == 0.0)
        .map_or(Duration::MAX, |(at, ..)| *at);
    let stood = seen
        .iter()
        .find(|(at, stand, ..)| *at > down && *stand > 0.99)
        .map(|(at, ..)| *at);
    (seated_at, stood)
}

/// #7281: a lamp seated hot stands again by itself once the elbow has read
/// under 50 for five minutes, and says that it will from the seat on. Off,
/// the same lamp waits for a person.
#[test]
fn a_hot_seat_stands_again_after_five_cool_minutes() {
    let ends = Duration::from_secs(480);
    let heats: Vec<_> = cools(Duration::from_secs(100)).collect();
    let (report, seen) = hot_elbow(true, heats.clone(), ends);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        report
            .retreats
            .iter()
            .all(|why| why.contains("elbow_pitch at 70 degrees")),
        "{:?}",
        report.retreats
    );
    let (seated_at, stood) = seated_then_stood(&seen);
    assert!(
        (Duration::from_secs(80)..Duration::from_secs(90)).contains(&seated_at),
        "{seated_at:?}"
    );
    // Under 50 from 113 s: five minutes on, at 413 s, it stands again.
    let cool_from = Duration::from_secs(113);
    let stood = stood.expect("stood again");
    assert!(
        (cool_from + StrainGuard::COOL_FOR
            ..cool_from + StrainGuard::COOL_FOR + Duration::from_secs(10))
            .contains(&stood),
        "{stood:?}"
    );
    // Seated hot and saying it will rest, down, until then.
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > seated_at + Duration::from_secs(10)
                && *at < cool_from + StrainGuard::COOL_FOR)
            .all(|(_, stand, seated, rests)| *stand == 0.0
                && *seated == Some(("elbow_pitch", "hot"))
                && *rests),
    );
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at >= stood)
            .all(|(_, _, seated, _)| seated.is_none())
    );
    // Off, it waits for a person, and never says it will rest.
    let (_, seen) = hot_elbow(false, heats, ends);
    let (seated_at, stood) = seated_then_stood(&seen);
    assert_eq!(stood, None);
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > seated_at)
            .all(|(_, _, seated, rests)| seated.is_some() && !rests)
    );
}

/// #7281: cool for a second under its five minutes, it stays seated.
#[test]
fn a_hot_seat_cool_for_under_five_minutes_stays_seated() {
    // Under 50 from 113 s; it ends a second short of 413 s.
    let ends = Duration::from_secs(412);
    let (_, seen) = hot_elbow(true, cools(Duration::from_secs(100)).collect(), ends);
    let (seated_at, stood) = seated_then_stood(&seen);
    assert_eq!(stood, None);
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > seated_at + Duration::from_secs(10))
            .all(|(_, stand, seated, _)| *stand == 0.0 && seated.is_some())
    );
}

/// lamp-74ff's arm warmth on 16 Nov (its journal, `warmth [shoulder, elbow]`
/// on the step lines), from step 95122 (16:13:18, standing, the elbow at
/// 61) to step 159640 (16:34:49, the journal's last): standing at 61 to 62,
/// it sat down hot at 16:15:23, stood again at 16:16:32, and was seated hot
/// at step 122133 (16:22:19, offset 27011, "elbow_pitch sat down hot for
/// the second time in an hour"), then cooled to 51 by the file's end. Each
/// entry is a change: steps after 95122, shoulder, elbow.
const PAI_74FF_WARMTH: &[(u64, u8, u8)] = &[
    (0, 52, 61),
    (3500, 52, 62),
    (5000, 52, 61),
    (5066, 52, 62),
    (5141, 52, 61),
    (5166, 52, 62),
    (6318, 52, 61),
    (6343, 52, 62),
    (7696, 52, 61),
    (7721, 52, 62),
    (7769, 52, 61),
    (7844, 52, 62),
    (7870, 52, 61),
    (8007, 52, 62),
    (8032, 52, 61),
    (8170, 52, 62),
    (8419, 52, 61),
    (9933, 52, 62),
    (9958, 52, 61),
    (10216, 51, 61),
    (10241, 52, 61),
    (10527, 51, 61),
    (10552, 52, 61),
    (10602, 51, 61),
    (10614, 52, 61),
    (10664, 51, 61),
    (10788, 51, 63),
    (10810, 52, 61),
    (11118, 51, 61),
    (11143, 52, 61),
    (11219, 51, 61),
    (11719, 52, 61),
    (12219, 51, 61),
    (12595, 52, 61),
    (12620, 52, 60),
    (13120, 52, 61),
    (13620, 51, 61),
    (13819, 52, 61),
    (18025, 50, 61),
    (18050, 52, 61),
    (26542, 52, 62),
    (29878, 52, 61),
    (31692, 51, 61),
    (33192, 51, 60),
    (35912, 50, 60),
    (37412, 50, 59),
    (38912, 50, 58),
    (41561, 50, 57),
    (44561, 49, 56),
    (49061, 49, 55),
    (52908, 49, 54),
    (53193, 48, 54),
    (53218, 49, 54),
    (53644, 48, 54),
    (53658, 49, 54),
    (53758, 48, 54),
    (53772, 49, 54),
    (53922, 48, 54),
    (53947, 49, 54),
    (54237, 48, 54),
    (54262, 49, 54),
    (54374, 48, 54),
    (54399, 49, 54),
    (54458, 48, 54),
    (54483, 49, 54),
    (54508, 48, 54),
    (54553, 49, 54),
    (54654, 49, 53),
    (54679, 48, 54),
    (54692, 49, 54),
    (54717, 48, 54),
    (54742, 48, 53),
    (54767, 48, 54),
    (54792, 49, 54),
    (54817, 49, 53),
    (54842, 49, 54),
    (54867, 48, 54),
    (54892, 49, 53),
    (54942, 49, 54),
    (54992, 48, 53),
    (55067, 49, 53),
    (55092, 49, 54),
    (55095, 49, 53),
    (55311, 48, 53),
    (55336, 49, 53),
    (55386, 48, 54),
    (55411, 48, 53),
    (55461, 49, 53),
    (55745, 48, 53),
    (55889, 49, 53),
    (57389, 48, 53),
    (58998, 48, 52),
    (59016, 48, 53),
    (59509, 48, 52),
    (59522, 48, 53),
    (59885, 48, 52),
    (59910, 48, 53),
    (59935, 48, 52),
    (59985, 48, 54),
    (61485, 48, 52),
    (63394, 49, 52),
    (63419, 48, 52),
    (64386, 47, 52),
    (64411, 48, 52),
    (64461, 48, 51),
    (64468, 48, 52),
    (64518, 48, 51),
];

/// How far [`lamp_74ff_replay`] lifts 74ff's elbow (#8828): its journal sat
/// it down at 62, the stop then; lifted by the stop's rise, the seat tests
/// that replay it still meet the stop (69) where 74ff met its own.
const PAI_74FF_LIFT: u8 = Standing::TEMPERATURE - 62;

/// [`PAI_74FF_WARMTH`] played from `from` (a step is 20 ms), shoulder and
/// elbow, the elbow SYNTHETICALLY [`PAI_74FF_LIFT`] warmer. Its last read,
/// 51 and so 58, never gets under [`StrainGuard::COOL`] (50): SYNTHETIC from
/// there, the elbow cools a degree a minute as 74ff's did (62 to 51 in 12
/// min) down to 48. The heats, and when the elbow first reads under 50.
fn lamp_74ff_replay(from: Duration) -> (Vec<(Duration, usize, u8)>, Duration) {
    lamp_74ff_replay_lifted(from, PAI_74FF_LIFT)
}

/// [`PAI_74FF_WARMTH`] played from `from` with the elbow `lift` warmer, and
/// the cooling tail after it (as [`lamp_74ff_replay`]).
fn lamp_74ff_replay_lifted(from: Duration, lift: u8) -> (Vec<(Duration, usize, u8)>, Duration) {
    let mut heats: Vec<_> = PAI_74FF_WARMTH
        .iter()
        .flat_map(|(step, shoulder, elbow)| {
            let at = from + TICK * *step as u32;
            [(at, 1, *shoulder), (at, 2, *elbow + lift)]
        })
        .collect();
    let last = from + TICK * PAI_74FF_WARMTH.last().unwrap().0 as u32;
    // Synthetic cooling tail, past the journal's end.
    let last_elbow = PAI_74FF_WARMTH.last().unwrap().2 + lift;
    let mut under = None;
    for (to, minutes) in (48..last_elbow).rev().zip(1u64..) {
        let at = last + Duration::from_secs(60 * minutes);
        heats.push((at, 2, to));
        if to < StrainGuard::COOL && under.is_none() {
            under = Some(at);
        }
    }
    (heats, under.expect("cools under COOL"))
}

/// lamp-74ff's elbow standing as it did on 16 Nov (`PAI_74FF_WARMTH` from
/// 6 s on, and `then`), under the strain guard with the seat's cooling:
/// what each step said, and each line its seat would say (`SeatSay`, out
/// of the quiet hours). The elbow is [`PAI_74FF_LIFT`] warmer, as
/// [`lamp_74ff_replay`] plays it.
fn lamp_74ff(
    then: Vec<(Duration, usize, u8)>,
    ends: Duration,
) -> (BodyReport, SeatSeen, Vec<&'static str>) {
    lamp_74ff_lifted(PAI_74FF_LIFT, then, ends)
}

/// [`lamp_74ff`] with the elbow `lift` warmer: 0 is 74ff's own journal.
fn lamp_74ff_lifted(
    lift: u8,
    then: Vec<(Duration, usize, u8)>,
    ends: Duration,
) -> (BodyReport, SeatSeen, Vec<&'static str>) {
    let (mut lamp, mut clock) = folded(ends);
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    let (first, second) = (PAI_74FF_WARMTH[0].1, PAI_74FF_WARMTH[0].2 + lift);
    (lamp.servos[1].temperature, lamp.servos[2].temperature) = (first, second);
    lamp.heats = lamp_74ff_replay_lifted(Duration::from_secs(6), lift)
        .0
        .into_iter()
        .chain(then)
        .collect();
    let time = clock.time.clone();
    let news = move || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let mut say = crate::seat_say::SeatSay::default();
    let mut lines = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: Some(StrainGuard {
                load: StrainGuard::LOAD,
                seconds: StrainGuard::SECONDS,
                cools: true,
                rest_cools: false,
            }),
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        news,
        Asked::default,
        |glimpse| {
            seen.push((
                time.get(),
                glimpse.stand,
                glimpse.seated,
                glimpse.seat_rests,
            ));
            lines.extend(say.step(glimpse.seated.is_some(), glimpse.seat_rests, || false));
        },
    );
    (report, seen, lines)
}

/// #8828: lamp-74ff's own journal of 16 Nov, standing at 61 to 63, sat it
/// down hot twice under the stop at 62; under 69 it stands through the
/// whole journal and is never seated.
#[test]
fn lamp_74ff_standing_at_61_to_63_is_never_sat_down_hot() {
    let (_, under) = lamp_74ff_replay_lifted(Duration::from_secs(6), 0);
    let (report, seen, lines) = lamp_74ff_lifted(0, Vec::new(), under);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    assert!(seen.iter().all(|(_, _, seated, _)| seated.is_none()));
    assert!(lines.is_empty(), "{lines:?}");
}

/// #7281, lamp-74ff's seat at 16:22:19 replayed: seated hot, it says it
/// will rest, once, stays down through the journal's whole cooling (62 to
/// 51 in 12 min), and stands again by itself five minutes after the elbow
/// reads under 50 (the synthetic tail). Before #7281 it stayed seated.
#[test]
fn lamp_74ff_hot_seat_at_16_22_stands_again_after_five_cool_minutes() {
    let (_, under) = lamp_74ff_replay(Duration::from_secs(6));
    let ends = under + StrainGuard::COOL_FOR + Duration::from_secs(30);
    let (report, seen, lines) = lamp_74ff(Vec::new(), ends);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        report
            .retreats
            .iter()
            .all(|why| why.contains("elbow_pitch at 69 degrees")),
        "{:?}",
        report.retreats
    );
    let (seated_at, stood) = seated_then_stood(&seen);
    // Seated hot, saying it rests, and down until five cool minutes are up.
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > seated_at + Duration::from_secs(10)
                && *at < under + StrainGuard::COOL_FOR)
            .all(|(_, stand, seated, rests)| *stand == 0.0
                && *seated == Some(("elbow_pitch", "hot"))
                && *rests)
    );
    let stood = stood.expect("stood again by itself");
    assert!(
        (under + StrainGuard::COOL_FOR..under + StrainGuard::COOL_FOR + Duration::from_secs(10))
            .contains(&stood),
        "{stood:?}, under 50 from {under:?}"
    );
    assert_eq!(lines, [crate::seat_say::RESTS]);
}

/// #7281, 74ff's numbers: stood by itself after its seat, its elbow warms
/// back to 74ff's standing 61 to 62 (a degree each 10 s from 48, then the
/// journal again), and the hot seat that follows within the hour waits for
/// a person through the same cooling and five minutes more; its line says
/// so, once.
#[test]
fn a_hot_seat_after_standing_by_itself_within_the_hour_stays_seated() {
    let (_, under) = lamp_74ff_replay(Duration::from_secs(6));
    let stands = under + StrainGuard::COOL_FOR;
    let warm: Vec<_> = (49..=61u8 + PAI_74FF_LIFT)
        .zip(1u32..)
        .map(|(to, n)| (stands + Duration::from_secs(10) * n, 2, to))
        .collect();
    let again_from = stands + Duration::from_secs(140);
    let (replay, under_again) = lamp_74ff_replay(again_from);
    let ends = under_again + StrainGuard::COOL_FOR + Duration::from_secs(30);
    let (report, seen, lines) = lamp_74ff(warm.into_iter().chain(replay).collect(), ends);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let (_, stood) = seated_then_stood(&seen);
    let stood = stood.expect("stood by itself");
    let again = seen
        .iter()
        .find(|(at, _, seated, _)| *at > stood && seated.is_some())
        .expect("seated again")
        .0;
    assert!(again < stood + Duration::from_secs(60 * 60), "{again:?}");
    let after: Vec<_> = seen
        .iter()
        .filter(|(at, ..)| *at > again + Duration::from_secs(10))
        .collect();
    assert!(
        !after.is_empty()
            && after.iter().all(|(_, stand, seated, rests)| *stand == 0.0
                && *seated == Some(("elbow_pitch", "hot"))
                && !rests),
        "{:?}",
        after.last()
    );
    assert_eq!(lines, [crate::seat_say::RESTS, crate::seat_say::WAITS]);
}

/// #7281: a seat for a strain never stands by itself, cool as it is.
#[test]
fn a_strained_seat_stays_seated_however_cool() {
    let guard = StrainGuard {
        load: 450,
        seconds: 10,
        cools: true,
        rest_cools: false,
    };
    let (report, seen) = strained_twice(Some(guard), Duration::MAX, Duration::from_secs(480));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let seated_at = seen
        .iter()
        .find(|(.., seated)| seated.is_some())
        .expect("seated")
        .0;
    assert!(
        seen.iter()
            .filter(|(at, ..)| *at > seated_at + Duration::from_secs(20))
            .all(|(_, stand, _, seated)| *stand == 0.0
                && *seated == Some(("elbow_pitch", "strained")))
    );
}

/// #4501: a joint rising 8 degrees within five minutes, while under 55, is
/// said to warm fast; a slower rise, one past 55 or one older than the
/// window is not.
#[test]
fn a_joint_warming_eight_degrees_in_five_minutes_is_said_before_it_is_warm() {
    let at = |seconds: u64| Duration::from_secs(seconds);
    let elbow = |degrees: u8| {
        let mut all = [40; 5];
        all[Joint::ElbowPitch.index()] = degrees;
        all
    };
    let mut climb = Climb::default();
    assert_eq!(climb.observe(at(0), elbow(42)), None);
    assert_eq!(climb.observe(at(120), elbow(47)), None);
    assert_eq!(
        climb.observe(at(240), elbow(50)),
        Some(("elbow_pitch", 42, 50))
    );
    // At 55 the warm warning is the one said.
    assert_eq!(climb.observe(at(250), elbow(55)), None);
    // The rise a degree a minute is not.
    let mut slow = Climb::default();
    for minute in 0..20u8 {
        assert_eq!(
            slow.observe(at(u64::from(minute) * 60), elbow(40 + minute)),
            None,
            "{minute}"
        );
    }
    // A reading of 0 is no reading.
    let mut zero = Climb::default();
    assert_eq!(zero.observe(at(0), elbow(0)), None);
    assert_eq!(zero.observe(at(10), elbow(45)), None);
}

/// #1518, the reviewer's P2: the fold that is itself the sit-down for a
/// strain, on the way up or while standing, says so, not "nothing retreated".
#[test]
fn the_fold_line_counts_a_sit_down_for_a_strain_on_the_way_up_or_standing() {
    for (from_ms, to_ms) in [(2_500, 3_500), (6_000, 7_000)] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        lamp.strains = vec![(
            Duration::from_millis(from_ms),
            Duration::from_millis(to_ms),
            1,
            990,
        )];
        let news = move || Some((Mood::Listening, 100));
        let mut said = crate::bus_out::FoldSaid::default();
        let mut lines = Vec::new();
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 60)),
            news,
            |glimpse| lines.extend(said.step(glimpse)),
        );
        assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
        assert_eq!(lines.len(), 1, "strain {from_ms} ms: {lines:?}");
        assert!(
            lines[0].ends_with("it sat down for a strain once since it was last folded"),
            "strain {from_ms} ms: {}",
            lines[0]
        );
    }
}

#[test]
fn an_arm_still_strained_two_seconds_on_ends_the_run_where_it_is() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.strains = vec![(
        Duration::from_millis(2_500),
        Duration::from_secs(60),
        2,
        990,
    )];
    let news = || Some((Mood::Listening, 100));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(
        report.stop,
        Stop::Load {
            joint: 3,
            load: 990
        },
        "{report:?}"
    );
    assert_eq!(report.retreats.len(), 1);
    // Nothing is written after it: the arm holds where it had got to.
    let last = lamp.goals.last().unwrap();
    assert_eq!(goal_of(last, Joint::ElbowPitch), lamp.servos[2].goal);
}

#[test]
fn found_standing_it_is_taken_as_it_is_and_folds_down_when_asked_to_stop() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.arm_moves = true;
    for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
        lamp.servos[index].position = at;
        lamp.servos[index].goal = at as u16;
        lamp.servos[index].status = 0;
    }
    let news = || Some((Mood::Resting, 0));
    let mut first = None;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| {
            first.get_or_insert(glimpse.stand);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_writes, 0);
    assert!(first.unwrap() > 0.98, "{first:?}");
    // Down again, by its own way, before it left.
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
    assert_eq!(lamp.servos[PITCH].goal, 2_000);
    assert!((lamp.servos[1].position - 2_050.0).abs() <= 2.0);

    // Found somewhere that is not on the way, it runs as a folded lamp
    // would have to: it refuses, since its head is not at its home either.
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[1].position = 2_650.0;
    lamp.servos[1].goal = 2_650;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || None,
        |_| {},
    );
    assert_eq!(report.standing, None);
    assert!(report.standing_refused.unwrap().contains("off the way"));
    assert!(lamp.goals.iter().all(|write| write.len() == 3));
}

/// `--let-go-at-stop` (the factory's, #1682; the first builder on #1722,
/// 19 Oct): a lamp found standing and asked to stop folds down first, as
/// always, and only then is let go, torque off on all five, so that it can
/// be read at rest. Without it the same stop keeps holding.
#[test]
fn asked_to_stop_standing_it_folds_first_and_only_then_lets_go_with_let_go_at_stop() {
    for let_go_at_stop in [true, false] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(1));
        lamp.arm_moves = true;
        for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
            lamp.servos[index].position = at;
            lamp.servos[index].goal = at as u16;
            lamp.servos[index].status = 0;
        }
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits {
                let_go_at_stop,
                ..Limits::FOLDED
            },
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        // Down first, by its own way, whichever.
        assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
        assert!((lamp.servos[1].position - 2_050.0).abs() <= 2.0);
        assert_eq!(report.let_go_at_stop, let_go_at_stop);
        if let_go_at_stop {
            assert_eq!(report.torque_writes, 5, "{report:?}");
            assert!(lamp.servos.iter().all(|servo| servo.torque == 0));
        } else {
            assert_eq!(report.torque_writes, 0);
            assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
        }
    }
}

/// The rule that keeps a standing arm from dropping (the reviewer's P2 on
/// #1776): a lamp that did not get down keeps holding even with the option.
/// Here the elbow stops 40 counts short of folded, which is no surprise (its
/// goal step is 50) but is not down either.
#[test]
fn asked_to_stop_with_its_elbow_short_of_folded_it_keeps_holding_with_let_go_at_stop() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.arm_moves = true;
    for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
        lamp.servos[index].position = at;
        lamp.servos[index].goal = at as u16;
        lamp.servos[index].status = 0;
    }
    lamp.short = Some((2, 40.0));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits {
            let_go_at_stop: true,
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 60)),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // Told to fold, it got 40 short of it, and is left resting there.
    assert!(lamp.servos[2].goal >= 2_080, "{}", lamp.servos[2].goal);
    assert!(
        lamp.servos[2].position >= 2_080.0,
        "{}",
        lamp.servos[2].position
    );
    assert!(!report.let_go_at_stop);
    assert_eq!(report.torque_writes, 0, "{report:?}");
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// And a lamp folded at rest the whole run is let go at the stop with it,
/// and held without it.
#[test]
fn asked_to_stop_folded_at_rest_it_lets_go_only_with_let_go_at_stop() {
    let mut writes = Vec::new();
    for let_go_at_stop in [true, false] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(1));
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits {
                let_go_at_stop,
                ..Limits::FOLDED
            },
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert!(!report.stood);
        assert_eq!(report.let_go_at_stop, let_go_at_stop);
        writes.push(report.torque_writes);
        assert_eq!(
            lamp.servos.iter().all(|servo| servo.torque == 0),
            let_go_at_stop
        );
    }
    // The elbow's old flag has its torque written at start either way; the
    // stop adds one torque off to each of the five.
    assert_eq!(writes[0], writes[1] + 5, "{writes:?}");
}

#[test]
fn a_flag_that_stays_or_a_missing_home_keeps_it_folded_and_it_runs_as_before() {
    // Torque on, then off and on: the flag is still there.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.arm_moves = true;
    let news = script(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_writes, 3);
    assert_eq!(report.standing, None);
    assert!(
        report
            .standing_refused
            .unwrap()
            .contains("elbow_pitch keeps status 0x20")
    );
    assert!(!report.stood);
    assert!(lamp.goals.len() > 100);
    assert!(lamp.goals.iter().all(|write| write.len() == 3));
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
    assert_eq!(lamp.servos[2].torque, 1);

    // One that clears only when torque goes off and on again does stand.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.arm_moves = true;
    lamp.overload_clears = 2;
    let news = spoken_to(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(report.torque_writes, 3);
    assert!(report.stood && report.standing.is_some(), "{report:?}");

    // Without a home there is no telling folded from stood up.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    let news = script(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled);
    assert_eq!(report.standing, None);
    assert_eq!(report.torque_writes, 0);
    assert!(report.standing_refused.unwrap().contains("needs a home"));
}

/// The eyes: a face at this bearing (counts of yaw and pitch from the home
/// direction), seen by a camera in the simulated head six times a second.
fn face_at(
    lamp_yaw_pitch: Rc<Cell<(f32, f32)>>,
    time: &Rc<Cell<Duration>>,
    bearing: (f32, f32),
) -> impl FnMut() -> Option<Seen> + use<> {
    let time = time.clone();
    let mut last = Duration::ZERO;
    move || {
        let now = time.get();
        if now.saturating_sub(last) < Duration::from_millis(150) {
            return None;
        }
        last = now;
        let (yaw, pitch) = lamp_yaw_pitch.get();
        // The picture is worth 342 counts across and 200 down, each half.
        let x = (bearing.0 - (yaw - f32::from(HOME[2]))) / 342.0;
        let y = (bearing.1 - (pitch - f32::from(HOME[0]))) / 200.0;
        Some(Seen {
            face: (x.abs() <= 1.0 && y.abs() <= 1.0).then_some(crate::gaze::Sight {
                x,
                y,
                size: 0.2,
                turned: 0.0,
            }),
        })
    }
}

#[test]
fn the_eyes_take_the_head_further_round_than_any_pose_does() {
    // A person standing 300 counts to one side, about 26 degrees: further
    // than this body turns for any pose (150), inside what its eyes may ask.
    let turned_for = |gaze_reach: u16| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(16));
        let looking = Looking::new([342, 200], [gaze_reach, 120]).unwrap();
        let limits = Limits::folded_with(Tuning {
            reach: [100, 15, 30, 150],
            speed: 120,
            servo_speed: 300,
            servo_acceleration: 60,
        })
        .unwrap();
        let seen_from = Rc::new(Cell::new((f32::from(HOME[2]), f32::from(HOME[0]))));
        let eyes = face_at(seen_from.clone(), &clock.time, (300.0, -60.0));
        let news = || Some((Mood::Listening, 100));
        let furthest = Cell::new(0.0f32);
        let report = run_looking(
            &mut lamp,
            &mut clock,
            limits,
            None,
            None,
            Some(looking),
            news,
            eyes,
            |glimpse| {
                seen_from.set((
                    f32::from(glimpse.positions[2]),
                    f32::from(glimpse.positions[0]),
                ));
                let yaw = f32::from(glimpse.positions[2]) - f32::from(HOME[2]);
                furthest.set(furthest.get().max(yaw));
            },
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        furthest.get()
    };
    // With the eyes held to the poses' own reach it stops there, short.
    let short = turned_for(150);
    assert!((140.0..=152.0).contains(&short), "{short}");
    // Given more, it comes round to the person, and not past them.
    let round = turned_for(400);
    assert!((250.0..=330.0).contains(&round), "{round}");
}

#[test]
fn with_eyes_the_head_turns_to_the_face_while_it_listens_and_not_beyond_its_reach() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    let looking = Looking::new([342, 200], [250, 120]).unwrap();
    // A reach wide enough to turn to someone 120 counts to one side and 60
    // above: a third of the way to the edge of the picture.
    let limits = Limits::folded_with(Tuning {
        reach: [100, 15, 30, 150],
        speed: 120,
        servo_speed: 300,
        servo_acceleration: 60,
    })
    .unwrap();
    let seen_from = Rc::new(Cell::new((f32::from(HOME[2]), f32::from(HOME[0]))));
    let eyes = face_at(seen_from.clone(), &clock.time, (120.0, -60.0));
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() < Duration::from_secs(10) {
            (Mood::Listening, 100)
        } else {
            (Mood::Resting, 0)
        })
    };
    let mut looks = Vec::new();
    let while_listening = Cell::new((0.0f32, 0.0f32));
    let watched = clock.time.clone();
    let report = run_looking(
        &mut lamp,
        &mut clock,
        limits,
        None,
        None,
        Some(looking),
        news,
        eyes,
        |glimpse| {
            // The camera is where the head is.
            seen_from.set((
                f32::from(glimpse.positions[2]),
                f32::from(glimpse.positions[0]),
            ));
            if watched.get() < Duration::from_secs(9) {
                while_listening.set(seen_from.get());
            }
            looks.push(glimpse.look);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // It ended up looking toward the face, within what counts as near.
    // (The last looks are of it letting go, once it was asked to stop.)
    let turned = looks
        .iter()
        .copied()
        .max_by(|a, b| a[0].total_cmp(&b[0]))
        .unwrap();
    assert!((turned[0] - 120.0).abs() < 342.0 * 0.15, "{turned:?}");
    // Lifting to listen had already brought the face near the middle up
    // and down, so nothing was added there. Where the camera ended up, the
    // face is near the middle of its picture both ways.
    let (yaw, pitch) = while_listening.get();
    assert!(((120.0 - (yaw - 2_015.0)) / 342.0).abs() < 0.15, "{yaw}");
    assert!(
        ((-60.0 - (pitch - 2_000.0)) / 200.0).abs() < 0.20,
        "{pitch}"
    );
    // The head did go there, and every goal stayed inside the same reach
    // as every gesture.
    let furthest = lamp
        .goals
        .iter()
        .map(|write| goal_of(write, Joint::BaseYaw))
        .max()
        .unwrap();
    assert!(furthest >= 2_015 + 60, "{furthest}");
    for write in &lamp.goals {
        let yaw = f32::from(goal_of(write, Joint::BaseYaw));
        let pitch = f32::from(goal_of(write, Joint::WristPitch));
        assert!((yaw - 2_015.0).abs() <= limits.yaw, "{write:?}");
        assert!(pitch >= 2_000.0 - limits.pitch_up && pitch <= 2_000.0 + limits.pitch_down);
        assert_eq!(write.len(), 3);
    }
    // And it came home when asked to stop.
    assert_eq!(lamp.servos[YAW].goal, 2_015);
    assert_eq!(lamp.servos[PITCH].goal, 2_000);
}

/// The eyes may send the face the lamp answers (#1810), but a hand on the
/// base still wins: a base turning to that face meets the hand, is left
/// where it is for the whole ease, and is not turned on to the face. This
/// guards the body's existing rule, which #1810 rests on: the body can't
/// tell which face the eyes chose, so it is not a test of that choice.
#[test]
fn a_base_turning_to_a_face_that_meets_a_hand_is_left_where_it_is() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    let looking = Looking::new([342, 200], [400, 120]).unwrap();
    let limits = Limits::folded_with(Tuning {
        reach: [100, 15, 30, 150],
        speed: 120,
        servo_speed: 300,
        servo_acceleration: 60,
    })
    .unwrap();
    let seen_from = Rc::new(Cell::new((f32::from(HOME[2]), f32::from(HOME[0]))));
    // The one answered, 300 counts to one side, about 26 degrees.
    let eyes = face_at(seen_from.clone(), &clock.time, (300.0, 0.0));
    let (hand_from, hand_until) = (ms(3_000), ms(3_200));
    lamp.strains = vec![(hand_from, hand_until, YAW, 300)];
    let news = || Some((Mood::Speaking, 100));
    let watched = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_looking(
        &mut lamp,
        &mut clock,
        limits,
        None,
        None,
        Some(looking),
        news,
        eyes,
        |glimpse| {
            seen_from.set((
                f32::from(glimpse.positions[2]),
                f32::from(glimpse.positions[0]),
            ));
            seen.push((watched.get(), *glimpse));
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // It was turning to the face when the hand came.
    let before = seen.iter().rfind(|step| step.0 < hand_from).unwrap().1;
    assert!(before.look[0] > 0.0, "{before:?}");
    // It met the hand once, and was left where it was for the whole ease,
    // the face still to one side.
    assert_eq!(report.eased[2], 1, "{report:?}");
    let gave = seen.iter().position(|step| step.1.eased[2] == 1).unwrap();
    let held = seen[gave].1.goals[2];
    assert!(
        seen[gave..gave + usize::from(EASE_STEPS) - 1]
            .iter()
            .all(|step| step.1.goals[2] == held)
    );
    assert!(held < 2_015 + 300 - 30, "{held}");
    // And it goes on to the face once the ease is over.
    let after = seen[gave + usize::from(EASE_STEPS)..]
        .iter()
        .filter(|step| step.1.mood == Mood::Speaking)
        .map(|step| step.1.goals[2])
        .max()
        .unwrap();
    assert!(after > held, "{after} {held}");
}

#[test]
fn without_a_face_or_without_eyes_nothing_is_added_to_what_the_mood_wants() {
    let run_with = |looking: Option<Looking>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        let news = script(&clock.time);
        let report = run_looking(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            None,
            None,
            looking,
            news,
            || Some(Seen { face: None }),
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        lamp.goals
    };
    let plain = run_with(None);
    let eyed = run_with(Some(Looking::new([342, 200], [250, 120]).unwrap()));
    assert!(plain.len() > 100);
    assert_eq!(plain, eyed);
}

#[test]
fn an_elbow_pushing_under_an_old_overload_is_told_to_stop_and_then_carries_the_lamp() {
    // As lamp-4ace's was found: three counts short of its goal, which its
    // own friction keeps it from, flagged, and the flag goes only once it
    // is no longer pushing.
    let (mut lamp, mut clock) = folded(Duration::from_secs(22));
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    lamp.short = Some((2, 3.0));
    lamp.servos[2].position = 2_044.0;
    lamp.servos[2].goal = 2_047;
    let news = spoken_to(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 5)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.standing_refused, None);
    // No torque was written: stopping the push was enough.
    assert_eq!(report.torque_writes, 0);
    assert!(lamp.registers.contains(&(3, 42, vec![0xfc, 0x07])));
    assert!(report.stood, "{report:?}");
    assert_eq!(lamp.servos[2].status, 0);
    // Down again, its arm is left resting where it is, not pushed at.
    let (shoulder, elbow) = (lamp.servos[1], lamp.servos[2]);
    assert!((f32::from(shoulder.goal) - shoulder.position).abs() < 1.0);
    assert!((f32::from(elbow.goal) - elbow.position).abs() < 1.0);
}

#[test]
fn stood_up_the_head_may_look_down_as_far_as_up_and_folded_it_may_not() {
    // A face well below the middle of the picture, for a lamp that listens.
    let below = || {
        Some(Seen {
            face: Some(crate::gaze::Sight {
                x: 0.0,
                y: 0.9,
                size: 0.2,
                turned: 0.0,
            }),
        })
    };
    let looking = Looking::new([342, 200], [250, 120]).unwrap();
    // The furthest down the head's pitch was asked to go, folded and at
    // its full height.
    let lowest = |stands: Option<Standing>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let (mut down, mut up) = (0u16, 0u16);
        let report = run_looking(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            stands,
            Some(looking),
            || Some((Mood::Listening, 100)),
            below,
            |glimpse| {
                if glimpse.stand <= 0.0 {
                    down = down.max(glimpse.goals[0]);
                } else if glimpse.stand >= 1.0 {
                    up = up.max(glimpse.goals[0]);
                }
            },
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (down, up)
    };
    // Folded, with its home at 2,000: fifteen counts under it and no more,
    // whatever is seen.
    assert_eq!(lowest(None), (2_015, 0));
    // Stood up, with its home at 1,900: down by its whole upward reach of 45.
    let (folded_low, stood_low) = lowest(Some(standing(100, 60)));
    assert!(folded_low <= 2_015, "{folded_low}");
    // (It comes to rest within a count of that bound.)
    assert!((1_944..=1_945).contains(&stood_low), "{stood_low}");
}

/// One step of a run as a gesture test watches it: when, the gesture being
/// made, the head's goals and the arm's.
type Step = (Duration, Option<&'static str>, [u16; 3], [u16; 2]);

/// A lamp that stands at once and is spoken to throughout, asked for one
/// gesture at a given moment.
fn gesture_run(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Lamp, Vec<Step>) {
    gesture_run_over(clip, ask_at, seconds, prepare, None)
}

/// 75c9's servos' own stored limits, read on 10 Nov 2026 (`own_ranges` of its
/// exit report), by `Joint::index`: yaw, shoulder, elbow, roll, pitch.
const PAI_75C9_RANGES: [(u16, u16); 5] = [
    (820, 3_268),
    (0, 4_095),
    (0, 4_095),
    (897, 3_153),
    (1_457, 3_029),
];

/// [`gesture_run`], with a holder's look (`Asked::aim`, as `{"look":…}` on
/// the lamp's lease socket) at `yaw` counts from the pose's own direction from the
/// given moment on: the lamp is turned that far, as a look at a person turns
/// it, when the gesture is asked.
fn gesture_run_over(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
    looking: Option<(Duration, f32)>,
) -> (BodyReport, Lamp, Vec<Step>) {
    gesture_run_full(clip, ask_at, seconds, prepare, looking, Knobs::default())
}

/// [`gesture_run_over`], the base's yaw reach set to `yaw` counts when given: 40, what a lamp
/// started without `--reach` has (`Limits::FOLDED.yaw`).
fn gesture_run_yaw(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
    looking: Option<(Duration, f32)>,
    yaw: Option<f32>,
) -> (BodyReport, Lamp, Vec<Step>) {
    gesture_run_glancing(clip, ask_at, seconds, prepare, looking, yaw, false)
}

/// [`gesture_run_yaw`], and when `glancing`, on a lamp at rest (mood Resting) with `--rest-glance` whose
/// Expression asks a small head glance without a break from 6 s on (the lamp has stood by then): the
/// glance that begins takes the head out of rest (`glance_from`) and keeps it out, as on lamp-75c9.
fn gesture_run_glancing(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
    looking: Option<(Duration, f32)>,
    yaw: Option<f32>,
    glancing: bool,
) -> (BodyReport, Lamp, Vec<Step>) {
    gesture_run_full(
        clip,
        ask_at,
        seconds,
        prepare,
        looking,
        Knobs {
            yaw,
            glancing,
            ..Knobs::default()
        },
    )
}

/// [`gesture_run_over`], with the app's reach on for a lamp whose servos
/// store `ranges` (`PAI_75C9_RANGES`) when given.
fn gesture_run_app(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
    looking: Option<(Duration, f32)>,
    ranges: Option<[(u16, u16); 5]>,
) -> (BodyReport, Lamp, Vec<Step>) {
    gesture_run_full(
        clip,
        ask_at,
        seconds,
        prepare,
        looking,
        Knobs {
            ranges: ranges.map(|ranges| (ranges, true)),
            ..Knobs::default()
        },
    )
}

/// What a gesture run sets besides the clip and the clock.
#[derive(Default)]
struct Knobs {
    /// The base's yaw reach, 40 for a lamp started without `--reach`.
    yaw: Option<f32>,
    /// The servos' stored ranges, and whether the lamp read them at start
    /// (`Limits::own_ranges`); the switch is on whenever ranges are given.
    ranges: Option<([(u16, u16); 5], bool)>,
    /// The mood is Resting, as on a lamp whose computer plays a move; else Speaking.
    resting: bool,
    /// A second clip, asked at this time (after the first has ended).
    then: Option<(Duration, &'static Clip)>,
    /// `--rest-glance` is on and Expression is asking something small all the time, as it does on a lamp
    /// at rest (a glance under way).
    glancing: bool,
}

fn gesture_run_full(
    clip: &'static Clip,
    ask_at: Duration,
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp),
    looking: Option<(Duration, f32)>,
    knobs: Knobs,
) -> (BodyReport, Lamp, Vec<Step>) {
    let Knobs {
        yaw,
        ranges,
        resting,
        then,
        glancing,
    } = knobs;
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    let own_ranges = ranges.is_some_and(|(_, read)| read);
    let ranges = ranges.map(|(ranges, _)| ranges);
    if let Some(ranges) = ranges {
        for (servo, range) in lamp.servos.iter_mut().zip(ranges) {
            servo.range = range;
        }
    }
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .map(|limits| Limits {
        yaw: yaw.unwrap_or(limits.yaw),
        // 40 is `Limits::FOLDED`'s: the lamp started without `--reach`.
        yaw_unset: yaw == Some(Limits::FOLDED.yaw),
        own_ranges,
        app_reach: ranges.is_some(),
        rest_glance: glancing,
        ..limits
    })
    .unwrap();
    let time = clock.time.clone();
    let expression_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asked_once = false;
    let mut then_asked = false;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || {
            Some((
                if resting || glancing {
                    Mood::Resting
                } else {
                    Mood::Speaking
                },
                60,
            ))
        },
        move || {
            let due = !asked_once && time.get() >= ask_at;
            asked_once |= due;
            let second = then.filter(|(at, _)| !then_asked && time.get() >= *at);
            then_asked |= second.is_some();
            Asked {
                toward: None,
                seen: None,
                gesture: due.then_some(clip).or(second.map(|(_, clip)| clip)),
                expression: (glancing && expression_at.get() >= Duration::from_secs(6))
                    .then_some([-30.0, 0.0, 0.0]),
                called: false,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: looking.is_some_and(|(from, _)| time.get() >= from),
                aim: looking.map(|(_, yaw)| [yaw, 0.0]),
                limp: false,
                unseat: false,
                aim_from_home: false,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (report, lamp, seen)
}

/// Lead, 17:03 on 10 Nov, from run 6 on lamp-75c9: a computer's move over a lamp at rest was taken and its
/// base offset dropped whenever a rest glance (Expression asking the head) was under way: "the base is not
/// turned for a glance" skipped the base's whole goal, the move's yaw with it. A move turns the base.
/// NOTE: this harness cannot hold a glance open through a move (the head's glance ends before the move
/// plays), so the test passes without the fix too; the lamp's trace (run 6) is the proof, this one holds
/// the behaviour.
#[test]
fn a_move_turns_the_base_while_a_rest_glance_is_under_way() {
    static SWAY: Clip = Clip {
        name: "sway",
        step_ms: 500,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, 60, 0, 0],
            [0, 0, 120, 0, 0],
            [0, 0, 120, 0, 0],
            [0, 0, 60, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    // Asked in the middle of an odd second, a glance under way.
    let (report, _, seen) = gesture_run_glancing(
        &SWAY,
        Duration::from_millis(9_300),
        16,
        |_| {},
        None,
        None,
        true,
    );
    assert_eq!(report.gestures_dropped, 0, "{report:?}");
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_millis(9_300))
        .unwrap()
        .2[2];
    let most = seen
        .iter()
        .filter(|step| step.1 == Some("sway"))
        .map(|step| step.2[2])
        .max()
        .unwrap_or(0);
    assert!(
        most >= rested + 100,
        "the base's goal went {} counts from {rested}, the move asked 120",
        most.saturating_sub(rested)
    );
}

/// A lamp that stands at once and is in one mood throughout, asked by
/// Expression for `offsets` from `from` until `until`. Each step: when,
/// and the head's three goals.
fn expression_run(
    mood: Mood,
    offsets: [f32; 3],
    from: Duration,
    until: Duration,
    seconds: u64,
) -> (BodyReport, Vec<(Duration, [u16; 3])>) {
    expression_run_with(mood, offsets, from, until, seconds, false)
}

fn expression_run_with(
    mood: Mood,
    offsets: [f32; 3],
    from: Duration,
    until: Duration,
    seconds: u64,
    rest_glance: bool,
) -> (BodyReport, Vec<(Duration, [u16; 3])>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .map(|limits| Limits {
        rest_glance,
        ..limits
    })
    .unwrap();
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || Some((mood, 60)),
        move || Asked {
            toward: None,
            seen: None,
            gesture: None,
            expression: (time.get() >= from && time.get() < until).then_some(offsets),
            called: false,
            still: false,
            paused: false,
            stand_share: None,
            pose: None,
            unplug: false,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            unseat: false,
            aim_from_home: false,
            asleep: false,
            woken: false,
            replace: false,
            lively: false,
            energy: 0,
            present: false,
            quiet: false,
        },
        |glimpse| seen.push((seen_at.get(), glimpse.goals)),
    );
    (report, seen)
}

/// What Expression asks is added to the pose the lamp listens in: the
/// head dips for as long as it is asked and comes back to where it was,
/// at the speed everything else moves at, and nothing else turns.
#[test]
fn a_listening_lamp_dips_its_head_for_expression_and_comes_back() {
    let (from, until) = (Duration::from_secs(8), Duration::from_millis(8_600));
    // The run goes on for four seconds after what is looked at here: a
    // lamp that is told to stop folds down, and that is not the dip.
    let watched = Duration::from_secs(12);
    let (report, seen) = expression_run(Mood::Listening, [40.0, 0.0, 0.0], from, until, 16);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.expression_steps, 30, "0.6 s of 20 ms steps");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().1;
    let before = at(from);
    // It listens with its head lifted, well clear of its home.
    assert!(before[0] + 40 < HOME[0], "{before:?} against {HOME:?}");
    let lowest = seen
        .iter()
        .filter(|step| step.0 >= from && step.0 < watched)
        .map(|step| step.1[0])
        .max()
        .unwrap();
    // A dip of 40 was asked for 0.6 s. The pose follows at 120 counts a
    // second with its own gentle start, so most of it is made.
    let dip = lowest - before[0];
    assert!((24..=41).contains(&dip), "the head dipped {dip} counts");
    // Back where it listened from, and at rest there.
    let after = at(Duration::from_millis(11_500));
    assert!(
        after[0].abs_diff(before[0]) <= 6,
        "{after:?} against {before:?}"
    );
    // Nothing else moved, and no goal leapt.
    for (index, name) in [(1, "roll"), (2, "yaw")] {
        let values: Vec<u16> = seen
            .iter()
            .filter(|step| step.0 >= from && step.0 < watched)
            .map(|step| step.1[index])
            .collect();
        let swing = values.iter().max().unwrap() - values.iter().min().unwrap();
        assert!(swing <= 1, "{name} moved {swing}");
    }
    for pair in seen
        .windows(2)
        .filter(|pair| pair[0].0 >= from && pair[1].0 < watched)
    {
        assert!(pair[1].1[0].abs_diff(pair[0].1[0]) <= 3, "{pair:?}");
    }
}

/// What is asked is cut to a few degrees and then to the joint's own
/// reach, a number that is not one is nothing, and a lamp at rest is not
/// stirred by it.
#[test]
fn expression_is_held_to_its_own_reach_and_the_joints_and_does_not_stir_a_resting_lamp() {
    let (from, until) = (Duration::from_secs(8), Duration::from_secs(10));
    let (report, seen) =
        expression_run(Mood::Listening, [500.0, f32::NAN, -500.0], from, until, 14);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let before = seen.iter().rfind(|step| step.0 < from).unwrap().1;
    let during: Vec<[u16; 3]> = seen
        .iter()
        .filter(|step| step.0 >= from && step.0 < until)
        .map(|step| step.1)
        .collect();
    let lowest = during.iter().map(|goals| goals[0]).max().unwrap();
    let leftmost = during.iter().map(|goals| goals[2]).min().unwrap();
    // Sixty counts of dip at the most, and never past what the head may
    // dip below its home; seventy of turn.
    assert!(lowest - before[0] <= 60, "dipped {}", lowest - before[0]);
    assert!(lowest <= HOME[0] + 15, "{lowest} against {HOME:?}");
    assert!(
        (60..=70).contains(&(before[2] - leftmost)),
        "turned {}",
        before[2] - leftmost
    );
    let roll: Vec<u16> = during.iter().map(|goals| goals[1]).collect();
    assert!(roll.iter().max().unwrap() - roll.iter().min().unwrap() <= 1);
    // At rest for eight seconds, and then asked: nothing is written.
    let (report, seen) = expression_run(Mood::Resting, [40.0, 0.0, 40.0], from, until, 14);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let before = seen.iter().rfind(|step| step.0 < from).unwrap().1;
    for step in seen
        .iter()
        .filter(|step| step.0 >= from && step.0 < Duration::from_secs(11))
    {
        assert_eq!(step.1, before, "at {:?}", step.0);
    }
}

/// A lamp that stands at once, listens, is in `mood` from six seconds to
/// twelve and listens again, asked by Expression for `offsets` from `from` until
/// `until`; `strains` as `Lamp::strains`. Each step: when, and the glimpse.
fn speaking_run(
    mood: Mood,
    offsets: [f32; 3],
    from: Duration,
    until: Duration,
    strains: Vec<(Duration, Duration, usize, u16)>,
) -> (BodyReport, Vec<(Duration, Glimpse)>) {
    speaking_run_with(mood, offsets, from, until, strains, |_, _| {})
}

/// The same, with the lamp and its limits changed first.
fn speaking_run_with(
    mood: Mood,
    offsets: [f32; 3],
    from: Duration,
    until: Duration,
    strains: Vec<(Duration, Duration, usize, u16)>,
    prepare: impl FnOnce(&mut Lamp, &mut Limits),
) -> (BodyReport, Vec<(Duration, Glimpse)>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(18));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.strains = strains;
    let mut limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    prepare(&mut lamp, &mut limits);
    let time = clock.time.clone();
    let mood_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let at = mood_at.get().as_millis();
            Some(if (6_000..12_000).contains(&at) {
                (mood, 60)
            } else {
                (Mood::Listening, 60)
            })
        },
        move || Asked {
            toward: None,
            seen: None,
            gesture: None,
            expression: (time.get() >= from && time.get() < until).then_some(offsets),
            called: false,
            still: false,
            paused: false,
            stand_share: None,
            pose: None,
            unplug: false,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            unseat: false,
            aim_from_home: false,
            asleep: false,
            woken: false,
            replace: false,
            lively: false,
            energy: 0,
            present: false,
            quiet: false,
        },
        |glimpse| seen.push((seen_at.get(), *glimpse)),
    );
    (report, seen)
}

/// Speaking, a standing lamp leans toward the person by `LEAN`, eased in
/// as the answer starts and out as it ends, no faster than the pose
/// follows; and a turn of the base Expression asks while it speaks (a sway
/// between sentences) is made, within 70 counts, and comes back.
#[test]
fn a_speaking_lamp_leans_in_and_back_and_its_base_sways_for_expression() {
    let ms = Duration::from_millis;
    let (report, seen) = speaking_run(
        Mood::Speaking,
        [0.0, 0.0, 52.0],
        ms(8_000),
        ms(9_500),
        vec![],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().1;
    let stood = at(ms(6_000));
    assert_eq!(stood.arm_goals, [2_650, 2_600], "{stood:?}");
    let leaning = at(ms(11_900));
    for (index, lean) in LEAN.iter().enumerate() {
        let by = f32::from(leaning.arm_goals[index]) - f32::from(stood.arm_goals[index]);
        assert!((by - lean).abs() <= 1.0, "{leaning:?}");
    }
    // Back as it stood once it listens again.
    assert_eq!(at(ms(15_900)).arm_goals, stood.arm_goals);
    // The base turned for the sway, by most of what was asked and never
    // more, and came back.
    let turned = seen
        .iter()
        .filter(|step| step.0 >= ms(8_000) && step.0 < ms(11_000))
        .map(|step| step.1.goals[2].abs_diff(stood.goals[2]))
        .max()
        .unwrap();
    assert!((35..=52).contains(&turned), "turned {turned}");
    assert!(at(ms(11_900)).goals[2].abs_diff(stood.goals[2]) <= 6);
    // Nothing leapt: no faster than 120 counts a second, 2.4 a step.
    for pair in seen
        .windows(2)
        .filter(|pair| pair[0].0 >= ms(6_000) && pair[1].0 < ms(16_000))
    {
        let (was, is) = (pair[0].1, pair[1].1);
        assert!(is.goals[2].abs_diff(was.goals[2]) <= 3, "{pair:?}");
        for index in 0..2 {
            assert!(
                is.arm_goals[index].abs_diff(was.arm_goals[index]) <= 3,
                "{pair:?}"
            );
        }
    }
}

/// A base that meets resistance while Expression asks it to sway is left
/// where it gave way: what Expression asks does not push it on.
#[test]
fn a_base_that_meets_a_hand_is_not_swayed_on_by_expression() {
    let ms = Duration::from_millis;
    let (report, seen) = speaking_run(
        Mood::Speaking,
        [0.0, 0.0, 52.0],
        ms(8_000),
        ms(10_500),
        vec![(ms(8_200), ms(8_400), YAW, 300)],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased[2], 1, "{report:?}");
    let gave = seen.iter().position(|step| step.1.eased[2] == 1).unwrap();
    let held = seen[gave].1.goals[2];
    // Held for two seconds, through the rest of what was asked.
    assert!(
        seen[gave..gave + usize::from(EASE_STEPS) - 1]
            .iter()
            .all(|step| step.1.goals[2] == held)
    );
}

/// An elbow held by a hand as the lamp leans in to speak is held where the
/// hand has it, and the lean waits: it does not ease out by itself, which
/// would end the hold with the hand still there, and lean into the hand
/// again. Only once the answer is over does the arm go back to standing.
#[test]
fn an_arm_held_while_it_speaks_is_not_leaned_into_again() {
    let ms = Duration::from_millis;
    let (report, seen) = speaking_run_with(
        Mood::Speaking,
        [0.0; 3],
        ms(0),
        ms(0),
        vec![],
        |lamp, limits| {
            // From half a second into the answer, a hand keeps the elbow
            // where it stands, and pushes back as hard as the arm does.
            lamp.hand = Some((ms(6_500), ms(11_000), 2, 2_600.0));
            lamp.strains = vec![(ms(6_500), ms(11_000), 2, 400)];
            limits.give_way = Some(GiveWay::Return);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.stalls[4], 1, "it stopped pushing once: {report:?}");
    let stalled = seen.iter().position(|step| step.1.stalls[4] == 1).unwrap();
    let held = seen[stalled].1.arm_goals;
    // Held there while the hand is on it: no lean, in or out.
    for step in seen[stalled..].iter().filter(|step| step.0 < ms(11_000)) {
        assert_eq!(step.1.arm_goals, held, "{step:?}");
    }
    // And standing as before once it listens again.
    let after = seen.iter().rfind(|step| step.0 < ms(15_900)).unwrap().1;
    assert_eq!(after.arm_goals, [2_650, 2_600], "{after:?}");
}

/// A lamp that stands at once and speaks in `answers` (milliseconds, from
/// and until), listening otherwise, until it is asked to stop at `stop`.
fn held_lean_run(
    stop: Duration,
    answers: &'static [(u128, u128)],
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Vec<(Duration, Glimpse)>) {
    let (mut lamp, mut clock) = folded(stop);
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let mut limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    limits.give_way = Some(GiveWay::Return);
    let mood_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let at = mood_at.get().as_millis();
            Some(
                if answers
                    .iter()
                    .any(|(from, until)| (*from..*until).contains(&at))
                {
                    (Mood::Speaking, 60)
                } else {
                    (Mood::Listening, 60)
                },
            )
        },
        Asked::default,
        |glimpse| seen.push((seen_at.get(), *glimpse)),
    );
    (report, seen)
}

/// The most any arm goal moves in one step from `from` until `until`.
fn largest_arm_step_between(seen: &[(Duration, Glimpse)], from: Duration, until: Duration) -> u16 {
    seen.windows(2)
        .filter(|pair| pair[0].0 >= from && pair[1].0 < until)
        .flat_map(|pair| {
            (0..2).map(|index| pair[1].1.arm_goals[index].abs_diff(pair[0].1.arm_goals[index]))
        })
        .max()
        .unwrap_or(0)
}

/// A hand holds one arm joint (`servo` 1 the shoulder, 2 the elbow) at `at`
/// from half a second into the 6–12 s answer until `until`. After the
/// answer no arm goal moves more than the lean's own step, and while the
/// hand is there none goes past the held place toward the lean; once it has
/// gone the arm stands as before.
fn eased_out_from_a_hand(servo: usize, at: f32, until: Duration) {
    let ms = Duration::from_millis;
    let (report, seen) = held_lean_run(ms(18_000), &[(6_000, 12_000)], |lamp| {
        lamp.hand = Some((ms(6_500), until, servo, at));
        lamp.strains = vec![(ms(6_500), until, servo, 400)];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let arm = servo - 1;
    let stalled = seen
        .iter()
        .position(|step| step.1.stalls[3 + arm] >= 1)
        .unwrap();
    let held = seen[stalled].1.arm_goals[arm];
    // About 1.2 counts a step at `--speed` 120, rounded.
    let largest = largest_arm_step_between(&seen, ms(12_000), ms(18_000));
    assert!(largest <= 2, "moved {largest} in a step");
    // `LEAN` is down for both: past the held place is below it.
    for step in seen[stalled..].iter().filter(|step| step.0 < until) {
        assert!(step.1.arm_goals[arm] >= held, "{step:?} held {held}");
    }
    let last = seen.iter().rfind(|step| step.0 < ms(17_900)).unwrap().1;
    assert_eq!(last.arm_goals, [2_650, 2_600], "{last:?}");
}

#[test]
fn a_lean_eases_out_from_where_a_hand_held_it() {
    eased_out_from_a_hand(2, 2_600.0, Duration::from_millis(11_000));
}

#[test]
fn a_lean_eases_out_from_a_hand_still_there_after_the_answer() {
    eased_out_from_a_hand(2, 2_600.0, Duration::from_millis(15_000));
}

/// The reviewer's 16:28 probes: a hand that lets go of the elbow while the
/// lean eases out, held at three places in the lean's way.
#[test]
fn a_hand_letting_go_mid_ease_out_leaves_no_jump() {
    for at in [2_570.0, 2_580.0, 2_600.0] {
        eased_out_from_a_hand(2, at, Duration::from_millis(12_700));
    }
}

#[test]
fn a_held_shoulder_eases_out_as_an_elbow_does() {
    eased_out_from_a_hand(1, 2_650.0, Duration::from_millis(15_000));
    eased_out_from_a_hand(1, 2_650.0, Duration::from_millis(11_000));
}

/// Folding while a held lean eases out, asked to stop or retreating from
/// a hard push: the held joint folds with the rest of the arm, no step of
/// it larger than the same fold makes with no hand at all.
#[test]
fn a_held_lean_folds_with_the_arm_without_a_jump() {
    let ms = Duration::from_millis;
    let elbow = |until: Duration, push: bool| {
        move |lamp: &mut Lamp| {
            lamp.hand = Some((ms(6_500), until, 2, 2_600.0));
            lamp.strains = if push {
                vec![(ms(9_000), ms(9_300), 2, 1_000), (ms(6_500), until, 2, 400)]
            } else {
                vec![(ms(6_500), until, 2, 400)]
            };
        }
    };
    // Asked to stop at 11 s, the hand gone soon after or still there.
    let (_, bare) = held_lean_run(ms(11_000), &[(6_000, 12_000)], |_| {});
    let unheld = largest_arm_step_between(&bare, ms(10_000), Duration::MAX);
    for until in [ms(11_500), ms(15_000)] {
        let (report, seen) = held_lean_run(ms(11_000), &[(6_000, 12_000)], elbow(until, false));
        assert_eq!(report.stalls[4], 1, "{report:?}");
        let largest = largest_arm_step_between(&seen, ms(10_000), Duration::MAX);
        assert!(largest <= unheld, "{largest} against {unheld} with no hand");
    }
    // Pushed hard enough to retreat, the hand gone at 9.3 s.
    let (_, bare) = held_lean_run(ms(18_000), &[(6_000, 12_000)], |lamp| {
        lamp.strains = vec![(ms(9_000), ms(9_300), 2, 1_000)];
    });
    let unheld = largest_arm_step_between(&bare, ms(8_000), ms(18_000));
    let (report, seen) = held_lean_run(ms(18_000), &[(6_000, 12_000)], elbow(ms(9_300), true));
    assert_eq!(report.retreats.len(), 1, "{report:?}");
    // From the stall on: the stall itself only stops the goal where the elbow is.
    let stalled = seen.iter().find(|step| step.1.stalls[4] == 1).unwrap().0;
    let largest = largest_arm_step_between(&seen, stalled, ms(18_000));
    assert!(largest <= unheld, "{largest} against {unheld} with no hand");
}

/// A hold is not kept with no hand on the arm: held at or past standing,
/// or pressed down past the lean, and let go before the answer ends, the
/// arm stands as before after it and the next answer leans again.
#[test]
fn a_hand_gone_does_not_keep_the_next_answer_from_leaning() {
    let ms = Duration::from_millis;
    for at in [2_600.0, 2_603.0, 2_520.0] {
        let (report, seen) =
            held_lean_run(ms(25_000), &[(6_000, 12_000), (17_000, 23_000)], |lamp| {
                lamp.hand = Some((ms(6_500), ms(11_000), 2, at));
                lamp.strains = vec![(ms(6_500), ms(11_000), 2, 400)];
            });
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        let before = seen.iter().rfind(|step| step.0 < ms(17_000)).unwrap().1;
        assert_eq!(before.arm_goals, [2_650, 2_600], "{at}: {before:?}");
        let leant = seen.iter().rfind(|step| step.0 < ms(23_000)).unwrap().1;
        assert_eq!(leant.arm_goals, [2_605, 2_540], "{at}: {leant:?}");
        let largest = largest_arm_step_between(&seen, ms(11_000), ms(25_000));
        assert!(largest <= 2, "{at}: moved {largest} in a step");
    }
}

/// The reviewer's 15:49 probe: a hand pushes the standing elbow 30 counts
/// up while the lamp listens and lets go; the answer after it leans.
#[test]
fn a_hold_from_before_the_answer_does_not_keep_it_from_leaning() {
    let ms = Duration::from_millis;
    let (report, seen) = held_lean_run(ms(14_000), &[(8_000, 12_000)], |lamp| {
        lamp.hand = Some((ms(5_000), ms(7_000), 2, 2_630.0));
        lamp.strains = vec![(ms(5_000), ms(7_000), 2, 400)];
    });
    assert_eq!(report.stalls[4], 1, "{report:?}");
    let leant = seen.iter().rfind(|step| step.0 < ms(12_000)).unwrap().1;
    assert_eq!(leant.arm_goals, [2_605, 2_540], "{leant:?}");
    let largest = largest_arm_step_between(&seen, ms(7_000), ms(14_000));
    assert!(largest <= 2, "moved {largest} in a step");
}

/// The reviewer's 23:39 probe: the wire goes silent for four steps while
/// the lamp leans. The lean is kept as it stands, not dropped and taken
/// again: no arm goal written moves more than the lean's own step.
#[test]
fn a_wire_failing_mid_lean_keeps_the_lean_as_it_stands() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(ms(14_000));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.silent_from = Some(ms(10_000));
    lamp.silent_until = Some(ms(10_080));
    let mut limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    limits.give_way = Some(GiveWay::Return);
    let mood_at = clock.time.clone();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let at = mood_at.get().as_millis();
            Some(if (6_000..12_000).contains(&at) {
                (Mood::Speaking, 60)
            } else {
                (Mood::Listening, 60)
            })
        },
        Asked::default,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.missed_reads >= 3, "{report:?}");
    // Every arm goal written from 9 s until the stop, joint by joint.
    for id in ARM.map(Joint::id) {
        let written: Vec<u16> = lamp
            .goals
            .iter()
            .zip(&lamp.goal_times)
            .filter(|(_, at)| (ms(9_000)..ms(14_000)).contains(*at))
            .flat_map(|(goals, _)| {
                goals
                    .iter()
                    .filter(|(of, _)| *of == id)
                    .map(|(_, goal)| *goal)
            })
            .collect();
        let largest = written
            .windows(2)
            .map(|pair| pair[1].abs_diff(pair[0]))
            .max()
            .unwrap_or(0);
        assert!(largest <= 2, "servo {id} moved {largest} in a write");
    }
}

/// The reviewer's 23:39 probe: asked to stop mid-answer with a hand still
/// pressing the elbow down past the lean. Leaving, no stall check runs, so
/// the hand's offset is not kept: the elbow folds to its folded pose.
#[test]
fn a_hand_on_the_elbow_does_not_take_the_fold_past_its_pose() {
    let ms = Duration::from_millis;
    let (report, seen) = held_lean_run(ms(11_000), &[(6_000, 12_000)], |lamp| {
        lamp.hand = Some((ms(6_500), ms(15_000), 2, 2_450.0));
        lamp.strains = vec![(ms(6_500), ms(15_000), 2, 400)];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let last = seen.last().unwrap().1;
    assert_eq!(last.arm_goals[1], 2_047, "{last:?}");
    assert!(
        seen.iter().all(|step| step.1.arm_goals[1] >= 2_047),
        "went past the fold"
    );
}

/// Reading, a standing lamp looks down at the desk as far as its head may
/// look down stood up, leans its arm forward, holds that, and comes back
/// once it is not reading; what Expression asks of the head's pitch does
/// not bob it meanwhile.
#[test]
fn a_reading_lamp_looks_down_at_the_desk_holds_it_and_comes_back() {
    let ms = Duration::from_millis;
    let (report, seen) = speaking_run(
        Mood::Reading,
        [-40.0, 0.0, 0.0],
        ms(9_000),
        ms(10_000),
        vec![],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().1;
    let listening = at(ms(6_000));
    // Stood up at 1,900, the head may look down 150 counts, its upward
    // reach: 2,050, reached (a joint that has arrived rests a count or
    // two short) and held to the end of reading.
    for when in [8_500, 9_500, 11_900] {
        let reading = at(ms(when));
        assert!(
            (2_048..=2_050).contains(&reading.goals[0]),
            "at {when}: {reading:?}"
        );
        for (index, lean) in LEAN.iter().enumerate() {
            let by = f32::from(reading.arm_goals[index]) - f32::from(listening.arm_goals[index]);
            assert!((by - lean).abs() <= 1.0, "at {when}: {reading:?}");
        }
    }
    let back = at(ms(15_900));
    assert!(back.goals[0].abs_diff(listening.goals[0]) <= 6, "{back:?}");
    assert_eq!(back.arm_goals, listening.arm_goals);
    // Never farther down than that, nor faster than the pose follows.
    assert!(seen.iter().all(|step| step.1.goals[0] <= 2_050));
    for pair in seen
        .windows(2)
        .filter(|pair| pair[0].0 >= ms(6_000) && pair[1].0 < ms(16_000))
    {
        let (was, is) = (pair[0].1, pair[1].1);
        assert!(is.goals[0].abs_diff(was.goals[0]) <= 3, "{pair:?}");
        for index in 0..2 {
            assert!(
                is.arm_goals[index].abs_diff(was.arm_goals[index]) <= 3,
                "{pair:?}"
            );
        }
    }
}

/// A lamp in `mood` from six seconds to twelve, listening before and after,
/// asked to turn `toward` a place across the picture all the while, with
/// `looking` as its gaze and the eyes seeing a `face` that far across, if
/// any, every step. Each step: when, and the glimpse.
fn toward_run(
    mood: Mood,
    looking: Option<Looking>,
    toward: Option<f32>,
    face: Option<f32>,
) -> (BodyReport, Vec<(Duration, Glimpse)>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(18));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let mood_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        looking,
        move || {
            let at = mood_at.get().as_millis();
            Some(if (6_000..12_000).contains(&at) {
                (mood, 60)
            } else {
                (Mood::Listening, 60)
            })
        },
        move || Asked {
            toward,
            seen: face.map(|x| Seen {
                face: Some(crate::gaze::Sight {
                    x,
                    y: 0.0,
                    size: 0.2,
                    turned: 0.0,
                }),
            }),
            ..Asked::default()
        },
        |glimpse| seen.push((seen_at.get(), *glimpse)),
    );
    (report, seen)
}

/// #1679, "light my book": reading toward a place on the left of the
/// picture, the base turns as it would to a face there (70% of the
/// half-picture's 342 counts times a half: 120), at the pose's own speed,
/// holds it while reading and comes back after. Not without a gaze, which
/// alone knows how far a place in the picture is, nor in another mood; a
/// place past the gaze's reach is turned to as far as the reach.
#[test]
fn a_reading_lamp_turns_toward_the_place_it_is_asked_and_back() {
    let ms = Duration::from_millis;
    let looking = Looking::new([342, 200], [250, 120]).unwrap();
    let at = |seen: &[(Duration, Glimpse)], when: Duration| {
        seen.iter().rfind(|step| step.0 < when).unwrap().1
    };
    let (report, seen) = toward_run(Mood::Reading, Some(looking), Some(-0.5), None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let (_, plain) = toward_run(Mood::Reading, Some(looking), None, None);
    for when in [9_000, 11_900] {
        let (turned, straight) = (at(&seen, ms(when)), at(&plain, ms(when)));
        let by = i32::from(turned.goals[2]) - i32::from(straight.goals[2]);
        assert!((118..=121).contains(&by.abs()), "at {when}: {by}");
        // The head still looks down at the desk as reading does.
        assert_eq!(turned.goals[0], straight.goals[0], "at {when}");
    }
    let back = at(&seen, ms(15_900));
    assert!(
        back.goals[2].abs_diff(at(&plain, ms(15_900)).goals[2]) <= 6,
        "{back:?}"
    );
    for pair in seen
        .windows(2)
        .filter(|pair| pair[0].0 >= ms(6_000) && pair[1].0 < ms(16_000))
    {
        assert!(
            pair[1].1.goals[2].abs_diff(pair[0].1.goals[2]) <= 3,
            "{pair:?}"
        );
    }
    // Without a gaze, or listening: as if nothing were asked.
    let (_, blind) = toward_run(Mood::Reading, None, Some(-0.5), None);
    let (_, blind_plain) = toward_run(Mood::Reading, None, None, None);
    assert_eq!(blind, blind_plain);
    let (_, listening) = toward_run(Mood::Listening, Some(looking), Some(-0.5), None);
    let (_, listening_plain) = toward_run(Mood::Listening, Some(looking), None, None);
    assert_eq!(listening, listening_plain);
    // Past the reach (1.0 would be 239 counts): as far as a reach of 100.
    let near = Looking::new([342, 200], [100, 120]).unwrap();
    let (_, far) = toward_run(Mood::Reading, Some(near), Some(1.0), None);
    let (_, far_plain) = toward_run(Mood::Reading, Some(near), None, None);
    let by =
        i32::from(at(&far, ms(11_900)).goals[2]) - i32::from(at(&far_plain, ms(11_900)).goals[2]);
    assert!((98..=101).contains(&by.abs()), "{by}");
}

/// #1738, "look for my keys": a search never looks toward a person. A face
/// seen on the left keeps a look to the left over the desk, as if none were
/// asked, and says which place it refused; a face on the right refuses
/// nothing to the left, and no face turns as before.
#[test]
fn a_search_does_not_turn_toward_the_side_a_face_is_seen_on() {
    let ms = Duration::from_millis;
    let looking = Looking::new([342, 200], [250, 120]).unwrap();
    let at = |seen: &[(Duration, Glimpse)], when: Duration| {
        seen.iter().rfind(|step| step.0 < when).unwrap().1
    };
    let run = |toward, face| toward_run(Mood::Reading, Some(looking), toward, face).1;
    let (left, left_plain) = (run(Some(-0.5), Some(-0.5)), run(None, Some(-0.5)));
    let (right, right_plain) = (run(Some(-0.5), Some(0.5)), run(None, Some(0.5)));
    let (none, none_plain) = (run(Some(-0.5), None), run(None, None));
    for when in [9_000, 11_900] {
        let by = |turned: &[(Duration, Glimpse)], plain: &[(Duration, Glimpse)]| {
            i32::from(at(turned, ms(when)).goals[2]) - i32::from(at(plain, ms(when)).goals[2])
        };
        assert_eq!(by(&left, &left_plain), 0, "at {when}");
        assert_eq!(at(&left, ms(when)).toward_refused, Some(-0.5), "at {when}");
        assert!(
            (118..=121).contains(&by(&right, &right_plain).abs()),
            "at {when}"
        );
        assert_eq!(at(&right, ms(when)).toward_refused, None, "at {when}");
        assert!(
            (118..=121).contains(&by(&none, &none_plain).abs()),
            "at {when}"
        );
        assert_eq!(at(&none, ms(when)).toward_refused, None, "at {when}");
    }
}

/// Without `rest_glance`, a lamp at rest writes exactly what it writes
/// when nothing is asked of it.
#[test]
fn without_the_switch_a_resting_lamp_writes_exactly_as_when_nothing_is_asked() {
    let (from, until) = (Duration::from_secs(8), Duration::from_millis(9_500));
    let (_, asked) = expression_run(Mood::Resting, [-46.0, 30.0, 40.0], from, until, 14);
    let (_, quiet) = expression_run(Mood::Resting, [0.0; 3], from, from, 14);
    assert_eq!(asked, quiet);
}

/// With `rest_glance`, a lamp at rest lifts its head for as long as it is
/// asked, within the smaller reach, turns no base, and rests again where it
/// was.
#[test]
fn a_resting_lamp_glances_with_the_switch_and_comes_back_to_rest() {
    let (from, until) = (Duration::from_secs(8), Duration::from_millis(9_500));
    let (report, seen) =
        expression_run_with(Mood::Resting, [-500.0, 500.0, 40.0], from, until, 14, true);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let before = seen.iter().rfind(|step| step.0 < from).unwrap().1;
    let during: Vec<[u16; 3]> = seen
        .iter()
        .filter(|step| step.0 >= from && step.0 < until)
        .map(|step| step.1)
        .collect();
    let highest = during.iter().map(|goals| goals[0]).min().unwrap();
    let lift = before[0] - highest;
    // Fifty counts at the most, its goal led forty ahead of that.
    assert!((80..=90).contains(&lift), "lifted {lift}");
    let tilt = during.iter().map(|goals| goals[1]).max().unwrap() - before[1];
    // The roll's own reach here is one count, and it is kept to it.
    assert!(tilt <= 1, "tilted {tilt}");
    assert!(during.iter().all(|goals| goals[2] == before[2]));
    let after = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_millis(13_500))
        .unwrap()
        .1;
    for index in 0..3 {
        assert!(
            after[index].abs_diff(before[index]) <= 6,
            "{after:?} against {before:?}"
        );
    }
}

const GLANCE_FROM: Duration = Duration::from_secs(10);
const GLANCE_UNTIL: Duration = Duration::from_millis(11_000);

/// The glance of the rest-glance tests: from `GLANCE_FROM` to
/// `GLANCE_UNTIL` Expression dips the head of a lamp resting where the
/// factory's self-test finds it, and `set` gives the lamp and the limits
/// what the test needs. Each step's time, and the pitch's goal and position.
fn rest_glance(
    set: impl FnOnce(&mut Lamp, &mut Limits),
) -> (BodyReport, Vec<(Duration, u16, u16)>) {
    rest_glances(set, vec![(GLANCE_FROM, GLANCE_UNTIL, 40.0)])
}

/// The same with these glances: from, until and the pitch asked.
fn rest_glances(
    set: impl FnOnce(&mut Lamp, &mut Limits),
    glances: Vec<(Duration, Duration, f32)>,
) -> (BodyReport, Vec<(Duration, u16, u16)>) {
    rest_glances_watched(set, glances, |_, _| {})
}

/// The same fixture, with each full step available to reporting tests.
fn rest_glances_watched(
    set: impl FnOnce(&mut Lamp, &mut Limits),
    glances: Vec<(Duration, Duration, f32)>,
    mut watch: impl FnMut(Duration, &Glimpse),
) -> (BodyReport, Vec<(Duration, u16, u16)>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(16));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    // Found standing, as the factory's self-test finds it, its head at its
    // goal there.
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_015, 2_650, 2_600, 2_044, 1_900])
    {
        servo.position = f32::from(at);
        servo.goal = at;
    }
    let mut limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .map(|limits| Limits {
        rest_glance: true,
        ..limits
    })
    .unwrap();
    set(&mut lamp, &mut limits);
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Resting, 0)),
        move || Asked {
            toward: None,
            seen: None,
            gesture: None,
            expression: glances
                .iter()
                .find(|(from, until, _)| (*from..*until).contains(&time.get()))
                .map(|(_, _, pitch)| [*pitch, 0.0, 0.0]),
            called: false,
            still: false,
            paused: false,
            stand_share: None,
            pose: None,
            unplug: false,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            unseat: false,
            aim_from_home: false,
            asleep: false,
            woken: false,
            replace: false,
            lively: false,
            energy: 0,
            present: false,
            quiet: false,
        },
        |glimpse| {
            let at = seen_at.get();
            seen.push((at, glimpse.goals[0], glimpse.positions[0]));
            watch(at, glimpse);
        },
    );
    (report, seen)
}

/// A computer holds the body and asks a look `down` counts below home (a degree every 200 ms from 12 s, the last one held) while
/// Expression asks a rest glance from `GLANCE_FROM` to 18 s: each step's time, and the pitch's goal and position (#8720).
fn rest_glance_under_a_held_look(down: f32, glance: bool) -> Vec<(Duration, u16, u16)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_015, 2_650, 2_600, 2_044, 1_900])
    {
        servo.position = f32::from(at);
        servo.goal = at;
    }
    let limits = Limits::folded_with(Tuning {
        reach: [150, 25, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .map(|limits| Limits {
        rest_glance: true,
        ..limits
    })
    .unwrap();
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let now = time.get();
            let looking = now >= Duration::from_secs(12);
            let steps = ((now.as_millis() as f32 - 12_000.0) / 200.0).floor() + 1.0;
            Asked {
                toward: None,
                seen: None,
                gesture: None,
                expression: (glance && (GLANCE_FROM..Duration::from_secs(18)).contains(&now))
                    .then_some([40.0, 0.0, 0.0]),
                called: false,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: looking,
                aim: looking.then(|| [0.0, (steps * 11.4).clamp(0.0, down)]),
                limp: false,
                unseat: false,
                aim_from_home: looking,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.goals[0], glimpse.positions[0])),
    );
    seen
}

/// #8720: a held look is not overridden by a rest glance. The head's goal followed the glance (the rest pose) and the look was answered
/// `there` unclamped while the head had not moved; now a glance gives way to a held look and the head goes where the look asks.
#[test]
fn a_rest_glance_gives_way_to_a_held_look() {
    let seen = rest_glance_under_a_held_look(20.0, true);
    let alone = rest_glance_under_a_held_look(20.0, false);
    // From 14 s the look is held and the glance is still asked (until 18 s): the head goes where the look asks (an expression's own
    // few counts laid over it, as in any other mood), not to the glance's goal 40 counts above rest (home's pitch is the look's frame).
    // The look alone reaches what it asks (20 counts is nearly the deepest a stock reach box allows: Tuning refuses a pitch reach
    // down of more than 25), so the glance run is held to it.
    let at = |run: &[(Duration, u16, u16)], second: u64| {
        run.iter()
            .find(|s| s.0 >= Duration::from_secs(second))
            .unwrap()
            .1
    };
    assert!(
        at(&alone, 17).abs_diff(HOME[0] + 20) <= 6,
        "alone {}",
        at(&alone, 17)
    );
    for second in 14..18u64 {
        assert!(
            at(&seen, second) >= HOME[0] + 20 - 6 && at(&seen, second) <= HOME[0] + 20 + 45,
            "t={second}: with a glance the head's goal is {}, alone {}, the look asks {}",
            at(&seen, second),
            at(&alone, second),
            HOME[0] + 20
        );
    }
}

/// A stationary hand can cross the pitch's contact floor while a glance
/// permits a higher motion load. Contact still pins it, and the hand must
/// be reported throughout that hold before sustained pressure makes it slump.
#[test]
fn a_pitch_contact_during_glance_cooling_is_said_as_a_hand_before_it_slumps() {
    let ms = Duration::from_millis;
    let pressed = GLANCE_UNTIL;
    let load = 675;
    let mut seen = Vec::new();
    let (report, _) = rest_glances_watched(
        |lamp, limits| {
            assert!(limits.load[0] < load);
            assert!(CONTACT_FLOOR[0] < load && load <= GESTURE_LOAD);
            limits.give_way = Some(GiveWay::Return);
            limits.limp = true;
            lamp.strains
                .push((pressed, pressed + ms(2_000), PITCH, load));
        },
        vec![(GLANCE_FROM, pressed + ms(3_000), 40.0)],
        |at, glimpse| seen.push((at, *glimpse)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.expression_steps > 0, "{report:?}");
    assert_eq!(report.eased, [1, 0, 0], "{report:?}");
    assert_eq!(report.released_by_hand, [1, 0, 0], "{report:?}");
    assert_eq!(report.released.len(), 1, "{report:?}");
    assert_eq!(report.released[0].joint, Joint::WristPitch.name());
    assert_eq!(report.released[0].load, load);

    // Contact's three reads pin it before the ordinary load guard's six.
    let first = seen.iter().find(|(_, g)| g.eased[0] == 1).unwrap();
    assert!(
        first.0 >= pressed && first.0 < pressed + TICK * u32::from(Limits::FOLDED.load_steps),
        "first contact at {:?}, pressed at {pressed:?}",
        first.0
    );
    let window = pressed + ms(200)..pressed + ms(900);
    assert!(Duration::from_secs_f32(report.released[0].seconds) > window.end);
    let held: Vec<_> = seen.iter().filter(|(at, _)| window.contains(at)).collect();
    assert!(!held.is_empty(), "no steps before the slump");
    for (_, g) in held {
        assert!(!g.limp && g.released == 0 && g.eased == [1, 0, 0], "{g:?}");
        assert_eq!(g.loads[0], load, "{g:?}");
        assert!(g.positions[0].abs_diff(first.1.positions[0]) <= HAND_MOVED);
        assert!(g.goals[0].abs_diff(g.positions[0]) <= HAND_MOVED);
        assert!(g.hand, "the pinned contact was not reported: {g:?}");
    }
}

/// A head that stops short only when it lifts, as lamp-52e6's does (26
/// counts short in the factory's self-test on #2818): dipped by a glance at
/// rest, it is led back up to where it rested, and is back within the
/// self-test's 12 counts within its 3 s, not left resting 26 below.
#[test]
fn a_resting_head_dipped_by_a_glance_is_led_back_up_where_it_stops_short_lifting() {
    let (report, seen) = rest_glance(|lamp, _| {
        // Lifting, the head stops 26 short of its goal; it dips all the way.
        lamp.heavy = Some((PITCH, 0.0, 26.0, 25));
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    let before = at(GLANCE_FROM);
    let lowest = seen
        .iter()
        .filter(|step| step.0 >= GLANCE_FROM && step.0 < GLANCE_UNTIL)
        .map(|step| step.2)
        .max()
        .unwrap();
    assert!(lowest >= before + 30, "dipped from {before} to {lowest}");
    let after = at(GLANCE_UNTIL + Duration::from_secs(3));
    assert!(
        after.abs_diff(before) <= 12,
        "back at {after}, rested at {before}"
    );
}

/// How far the goal is above where the head was read: led, it is more than
/// `ARRIVED_COUNTS`.
fn lead_of(step: &(Duration, u16, u16)) -> f32 {
    f32::from(step.2) - f32::from(step.1)
}

/// A head that arrives is no longer led: a free head back within
/// `ARRIVED_COUNTS` of its way is never led at all, and one led back up
/// from 26 short (above) has its goal back at its way once it is there.
#[test]
fn a_resting_head_back_within_its_way_after_a_glance_is_not_led() {
    let (report, seen) = rest_glance(|_, _| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let most = seen.iter().map(lead_of).fold(f32::MIN, f32::max);
    assert!(most <= ARRIVED_COUNTS, "a free head led {most} counts");
    let (report, seen) = rest_glance(|lamp, _| lamp.heavy = Some((PITCH, 0.0, 26.0, 25)));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        seen.iter()
            .any(|step| lead_of(step) > GLANCE_LIFT_LEAD / 2.0)
    );
    let back = GLANCE_UNTIL + Duration::from_secs(1);
    for step in seen.iter().filter(|step| step.0 >= back) {
        assert!(
            lead_of(step).abs() <= ARRIVED_COUNTS,
            "at {:?} the goal is {} and the head {}",
            step.0,
            step.1,
            step.2
        );
    }
}

/// A head held part way up by a hand as a glance lets it go back: a glance
/// is judged with a gesture's bounds, so neither the load nor the tracking
/// check ends a lead into the hand. It is led for no more steps than the
/// tracking check lets a head stay off its goal, and then pushes no
/// harder than its way. The hand reads 150, under the run's own bound.
#[test]
fn a_head_held_part_way_back_from_a_glance_is_not_led_into_the_hand() {
    let held = (GLANCE_UNTIL, GLANCE_UNTIL + Duration::from_secs(3));
    let mut tracking_steps = 0;
    let (report, seen) = rest_glance(|lamp, limits| {
        lamp.hand = Some((held.0, held.1, PITCH, 1_920.0));
        lamp.strains.push((held.0, held.1, PITCH, 150));
        tracking_steps = usize::from(limits.tracking_steps);
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let led = seen
        .iter()
        .filter(|step| (held.0..held.1).contains(&step.0) && lead_of(step) > GLANCE_LIFT_LEAD)
        .count();
    assert!(
        led <= usize::from(GLANCE_LEAD_STILL_STEPS) + 1,
        "led {led} steps into a hand"
    );
}

/// A head that stops 26 short lifting and rises slowly, 2 counts a step,
/// keeps closing on its way, so it stays led until it arrives: on #2818
/// lamp-52e6's reached its way only 10 s later once its lead was cut after
/// a count of steps rather than when it stopped closing.
#[test]
fn a_head_rising_slowly_back_from_a_glance_stays_led_until_it_arrives() {
    let mut tracking_steps = 0;
    let (report, seen) = rest_glance(|lamp, limits| {
        lamp.heavy = Some((PITCH, 0.0, 26.0, 25));
        lamp.climb = Some((PITCH, 100.0));
        tracking_steps = usize::from(limits.tracking_steps);
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // Led for longer than the tracking check's steps, while it closes.
    let led = seen
        .iter()
        .filter(|step| step.0 >= GLANCE_UNTIL && lead_of(step) > GLANCE_LIFT_LEAD / 2.0)
        .count();
    assert!(led > tracking_steps + 1, "led {led} steps only");
    // And back within the self-test's 12 counts within its 3 s.
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    let before = at(GLANCE_FROM);
    let after = at(GLANCE_UNTIL + Duration::from_secs(3));
    assert!(
        after.abs_diff(before) <= 12,
        "back at {after}, rested at {before}"
    );
}

/// A head that creeps back up from 40 counts down, 2 counts a step for
/// 100 ms and then still for 400 ms, over and over, as lamp-52e6's did on
/// #2818: its pauses are not a hand, so it keeps its lead through them and
/// is back within the self-test's 12 counts within its 3 s.
#[test]
fn a_head_creeping_back_from_a_glance_with_pauses_keeps_its_lead() {
    let (report, seen) = rest_glance(|lamp, _| {
        lamp.heavy = Some((PITCH, 0.0, 26.0, 25));
        lamp.climb = Some((PITCH, 100.0));
        lamp.creep = Some((
            PITCH,
            Duration::from_millis(100),
            Duration::from_millis(400),
        ));
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    let before = at(GLANCE_FROM);
    let lowest = seen
        .iter()
        .filter(|step| step.0 >= GLANCE_FROM && step.0 < GLANCE_UNTIL)
        .map(|step| step.2)
        .max()
        .unwrap();
    assert!(lowest >= before + 36, "dipped from {before} to {lowest}");
    let after = at(GLANCE_UNTIL + Duration::from_secs(3));
    assert!(
        after.abs_diff(before) <= 12,
        "back at {after}, rested at {before}"
    );
}

/// The self-test's moves come before a lamp that has just stood up has
/// rested a second, and each next one before it rests again: still at
/// rest, its head is led back up from the dip all the same, not left where
/// it stopped short. On lamp-52e6 it rested 17 below after the factory's
/// self-test, and no lead began (#2818).
#[test]
fn a_head_dipped_before_its_rest_has_lasted_is_led_back_up() {
    let ms = Duration::from_millis;
    let dip = (ms(1_800), ms(2_800));
    let (report, seen) = rest_glances(
        |lamp, _| lamp.heavy = Some((PITCH, 0.0, 26.0, 25)),
        vec![(ms(400), ms(1_200), -40.0), (dip.0, dip.1, 40.0)],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    let before = at(dip.0);
    let lowest = seen
        .iter()
        .filter(|step| (dip.0..dip.1).contains(&step.0))
        .map(|step| step.2)
        .max()
        .unwrap();
    assert!(lowest >= before + 30, "dipped from {before} to {lowest}");
    let after = at(dip.1 + Duration::from_secs(3));
    assert!(
        after.abs_diff(before) <= 12,
        "back at {after}, rested at {before}"
    );
}

/// The largest change of the pitch's goal from one step to the next.
fn largest_goal_step(seen: &[(Duration, u16, u16)], from: Duration) -> u16 {
    seen.windows(2)
        .filter(|pair| pair[0].0 >= from)
        .map(|pair| pair[1].1.abs_diff(pair[0].1))
        .max()
        .unwrap_or(0)
}

/// The lift's lead comes on and goes off over several steps: switched in
/// one, its 40 counts were a jump of the goal each way, and a head that
/// reads low and high by turns shivered 1.4 to 3.4 degrees at 2 to 3 Hz
/// (lamp-75c9, 17 Dec).
#[test]
fn the_lead_back_up_from_a_glance_comes_on_and_off_without_a_jump() {
    let (report, seen) = rest_glance(|lamp, _| lamp.heavy = Some((PITCH, 0.0, 26.0, 25)));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        seen.iter()
            .any(|step| lead_of(step) > GLANCE_LIFT_LEAD / 2.0),
        "the head was never led"
    );
    let largest = largest_goal_step(&seen, GLANCE_FROM);
    assert!(largest <= 10, "the goal jumped {largest} counts in a step");
}

/// Asked up for a moment only, as Expression is in the step or two between
/// one gesture's end and the next one's start, the head is not flicked up
/// by the whole lead and back.
#[test]
fn a_head_asked_up_for_two_steps_is_not_flicked_by_the_lead() {
    let ms = Duration::from_millis;
    let blip = (ms(10_000), ms(10_040));
    let (report, seen) = rest_glances(|_, _| {}, vec![(blip.0, blip.1, -40.0)]);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let before = seen.iter().rfind(|step| step.0 < blip.0).unwrap().1;
    let highest = seen
        .iter()
        .filter(|step| step.0 >= blip.0 && step.0 < blip.1 + ms(1_000))
        .map(|step| step.1)
        .min()
        .unwrap();
    let up = before.saturating_sub(highest);
    assert!(
        up <= 15,
        "asked up for two steps, the goal went {up} counts up"
    );
}

/// How many times the goal turns round by at least `by` counts, up then down or down then up: a lead switched on and off
/// by a head that lags across its line draws a zigzag; one that is led back up once draws none.
fn goal_zigzags(goals: &[u16], by: i32) -> usize {
    let (mut turns, mut extreme, mut going) = (0, i32::from(goals[0]), 0i32);
    for goal in goals.iter().map(|goal| i32::from(*goal)) {
        match going {
            0 if (goal - extreme).abs() >= by => {
                (going, extreme) = ((goal - extreme).signum(), goal)
            }
            1 if goal > extreme => extreme = goal,
            -1 if goal < extreme => extreme = goal,
            1 if extreme - goal >= by => (turns, going, extreme) = (turns + 1, -1, goal),
            -1 if goal - extreme >= by => (turns, going, extreme) = (turns + 1, 1, goal),
            _ => {}
        }
    }
    turns
}

/// A head that stops 26 short lifting reads more than 6 below its way, is led, lifts past it, is no longer led, sags
/// back, and reads low again, every 6 to 13 steps (lamp-75c9, 17 Dec: the head shivered 1.4 to 3.4 degrees at 2 to 3 Hz).
/// Led back up once, the goal turns round at most once on the way (on main, 7 times).
#[test]
fn a_head_lagging_across_the_line_is_not_led_on_and_off_on_its_way_back() {
    let (report, seen) = rest_glance(|lamp, _| lamp.heavy = Some((PITCH, 0.0, 26.0, 25)));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let goals: Vec<u16> = seen
        .iter()
        .filter(|step| step.0 >= GLANCE_UNTIL && step.0 < GLANCE_UNTIL + Duration::from_secs(3))
        .map(|step| step.1)
        .collect();
    assert!(goals.len() > 100, "{} steps", goals.len());
    let turns = goal_zigzags(&goals, 12);
    assert!(
        turns <= 1,
        "the goal turned round {turns} times on the way back"
    );
}

/// A move that sways the base 250 counts either way (the lamp's own yaw
/// reach, 22 degrees) and back in 2 s, 500 counts a second at most.
static SWAY_250: Clip = Clip {
    name: "sway",
    step_ms: 250,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 125, 0, 0],
        [0, 0, 250, 0, 0],
        [0, 0, 125, 0, 0],
        [0, 0, 0, 0, 0],
        [0, 0, -125, 0, 0],
        [0, 0, -250, 0, 0],
        [0, 0, -125, 0, 0],
        [0, 0, 0, 0, 0],
    ],
};

/// The person, 12:36 on 10 Nov: the move check takes a base yaw up to the
/// lamp's own reach (250 counts), so the engine must play one that far, not
/// cut it to the 170 `GESTURE_REACH` held before (banana's P2 on
/// ten/move-reach): a standing lamp's base goes 250 either way of where it
/// was, and is back to it.
#[test]
fn a_sway_of_the_lamps_whole_yaw_reach_is_played_and_not_cut_short() {
    let (report, _, seen) = gesture_run(&SWAY_250, Duration::from_secs(8), 16, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 0),
        "{report:?}"
    );
    let before = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    let during: Vec<u16> = seen
        .iter()
        .filter(|step| step.1 == Some("sway"))
        .map(|step| step.2[2])
        .collect();
    let (high, low) = (*during.iter().max().unwrap(), *during.iter().min().unwrap());
    assert!(
        high >= before + 248 && low + 248 <= before,
        "swayed {low} to {high} from {before}, not 250 either way"
    );
    // And no farther: the move asked 250, the body adds no more.
    assert!(
        high <= before + 252 && low + 252 >= before,
        "{low} {high} {before}"
    );
    let after = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(13))
        .unwrap()
        .2[2];
    assert!(
        after.abs_diff(before) <= 4,
        "back at {after}, rested at {before}"
    );
}

/// The base is never asked past its reach whatever is laid over what (the
/// Reviewer-lead's P2 on ten/move-reach): a look that has the lamp turned,
/// 170 counts (15 degrees) or the whole 250, and a sway of 250 laid over it
/// sum to more than the reach, and the goal stops at the reach: 250 counts
/// (22 degrees) from where the lamp rests, held there until the sway is
/// back inside it, and the journal says it was cut. The way back toward
/// home is never cut.
#[test]
fn a_sway_over_a_turned_look_goes_only_to_the_yaw_reach() {
    for look in [170.0f32, 250.0] {
        let (report, _, seen) = gesture_run_over(
            &SWAY_250,
            Duration::from_secs(10),
            18,
            |_| {},
            Some((Duration::from_secs(6), look)),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(
            (report.gestures, report.gestures_dropped),
            (1, 0),
            "{report:?}"
        );
        let rest = seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(6))
            .unwrap()
            .2[2];
        let turned = seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(10))
            .unwrap()
            .2[2];
        assert!(
            turned >= rest + (look as u16) - 10,
            "look {look}: rest {rest} turned {turned}"
        );
        let during: Vec<u16> = seen
            .iter()
            .filter(|step| step.1 == Some("sway"))
            .map(|step| step.2[2])
            .collect();
        let (high, low) = (*during.iter().max().unwrap(), *during.iter().min().unwrap());
        assert!(
            high <= rest + 252,
            "look {look}: rest {rest}, the sway went to {high}, past the reach"
        );
        assert!(
            high >= rest + 245,
            "look {look}: held at the reach, not short: {high}"
        );
        // Toward home it goes the whole way: the look less the sway.
        assert!(
            low + 245 <= turned,
            "look {look}: turned {turned}, sway low {low}: cut on the way back"
        );
    }
}

/// Third's P2 on #6002 (14:09): a lamp started without `--reach` has a yaw reach of 40 (`Limits::FOLDED`)
/// and its moves are admitted to 150 counts (`YAW_REACH_DEFAULT`); the sum clamp must not cut such a move to
/// the 40: an accepted move of 150 is played whole, as it was before the clamp.
#[test]
fn a_lamp_without_a_reach_plays_an_accepted_150_count_sway_whole() {
    static SWAY_150: Clip = Clip {
        name: "sway",
        step_ms: 1_000,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, -75, 0, 0],
            [0, 0, -150, 0, 0],
            [0, 0, -75, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 75, 0, 0],
            [0, 0, 150, 0, 0],
            [0, 0, 75, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let (report, _, seen) = gesture_run_yaw(
        &SWAY_150,
        Duration::from_secs(8),
        18,
        |_| {},
        None,
        Some(40.0),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 0),
        "{report:?}"
    );
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    let during: Vec<u16> = seen
        .iter()
        .filter(|step| step.1 == Some("sway"))
        .map(|step| step.2[2])
        .collect();
    let (high, low) = (*during.iter().max().unwrap(), *during.iter().min().unwrap());
    assert!(
        high >= rested + 148 && low + 148 <= rested,
        "swayed {low} to {high} from {rested}, cut short of 150 either way"
    );
}

/// One joint leaned `reach` counts one way and back over 8 s (a second a step,
/// no step over half the lean), the rest still.
macro_rules! lean_clip {
    ($name:literal, $joint:literal, $reach:literal) => {{
        static LEAN: Clip = Clip {
            name: $name,
            step_ms: 1_000,
            frames: &{
                let mut frames = [[0i16; 5]; 9];
                frames[1][$joint] = $reach / 2;
                frames[2][$joint] = $reach;
                frames[3][$joint] = $reach / 2;
                frames[5][$joint] = $reach / 2;
                frames[6][$joint] = $reach;
                frames[7][$joint] = $reach / 2;
                frames
            },
        };
        &LEAN
    }};
}

/// How far a joint's goal went either way of where it rested while the lean played, from the
/// `pick`ed goal of each step: (the most under, the most over).
fn leaned(seen: &[Step], name: &str, rested: u16, pick: &dyn Fn(&Step) -> u16) -> (u16, u16) {
    let during: Vec<u16> = seen
        .iter()
        .filter(|step| step.1 == Some(name))
        .map(pick)
        .collect();
    (
        rested.saturating_sub(*during.iter().min().unwrap_or(&rested)),
        during
            .iter()
            .max()
            .unwrap_or(&rested)
            .saturating_sub(rested),
    )
}

/// The person, 14:04 on 10 Nov: a move may take each joint 90% of its hardware range from the
/// pose; on 75c9 the base 1,072 down and 1,127 up (its range 820..3,268 from the pose's 2,015),
/// where the 22 degrees of `--reach` held it to 250. Since #7513's switch-on the wide reach is
/// only for the joints the reach map holds; the base's yaw is not one yet, so a sway of 1,000 is
/// dropped whole, as a lamp without the switch drops it, until the map covers the yaw (PR 2).
#[test]
fn with_the_app_reach_a_yaw_sway_of_a_thousand_counts_is_dropped_until_the_map_covers_the_yaw() {
    static SWAY: Clip = Clip {
        name: "sway",
        step_ms: 1_000,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, -500, 0, 0],
            [0, 0, -1_000, 0, 0],
            [0, 0, -500, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 500, 0, 0],
            [0, 0, 1_000, 0, 0],
            [0, 0, 500, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let (report, _, seen) = gesture_run_app(
        &SWAY,
        Duration::from_secs(8),
        20,
        |_| {},
        None,
        Some(PAI_75C9_RANGES),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 1),
        "{report:?}"
    );
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    let (under, over) = leaned(&seen, "sway", rested, &|step| step.2[2]);
    assert_eq!(
        (under, over),
        (0, 0),
        "the base swayed under the app reach with no map over its yaw"
    );
}

/// The head's roll: a lamp whose `--reach` roll is 1 does not tilt in a gesture (its round head
/// turns about its own axis, which nobody sees); an app's move could roll it 90% of the range.
/// Since #7513's switch-on the roll keeps today's reach until the map covers it (PR 2): a roll of
/// 900 is dropped whole.
#[test]
fn with_the_app_reach_a_roll_of_nine_hundred_counts_is_dropped_until_the_map_covers_the_roll() {
    let lean = lean_clip!("roll", 1, 900);
    let (report, _, seen) = gesture_run_app(
        lean,
        Duration::from_secs(8),
        20,
        |_| {},
        None,
        Some(PAI_75C9_RANGES),
    );
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 1),
        "{report:?}"
    );
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[1];
    let (_, over) = leaned(&seen, "roll", rested, &|step| step.2[1]);
    assert_eq!(
        over, 0,
        "the head rolled {over} under the app reach with no map over its roll"
    );
}

/// The head's pitch up: the floor (1,670, a lamp-4ace servo's own limit) held it to 230 counts from
/// the standing pose's 1,900; with the app reach it is the servo's own stored limit (75c9: 1,457)
/// less the margin: a lean of 380 up is played whole.
#[test]
fn with_the_app_reach_the_head_pitches_up_to_its_own_range_not_the_floor() {
    let lean = lean_clip!("up", 0, -380);
    let (report, _, seen) = gesture_run_app(
        lean,
        Duration::from_secs(8),
        20,
        |_| {},
        None,
        Some(PAI_75C9_RANGES),
    );
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 0),
        "{report:?}"
    );
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[0];
    let (under, _) = leaned(&seen, "up", rested, &|step| step.2[0]);
    assert!(under >= 370, "pitched up {under} of 380");
}

/// The arm: the app's reach on the shoulder toward folded is 918 counts (90% of the window, 1,020 from
/// the standing pose's 2,650 down to the folded 2,050 less the margin). The anti-tip rule (22 mm
/// off the base's axis) stands as it was and decides what the arm may do from the pose it is in, and
/// on this pose it refuses a shoulder alone past about 300 counts: a lean of 800, inside the reach,
/// is refused by it whole (the run going on) and not by the reach; one of 1,000, past the reach, is
/// dropped by the reach before the rule is asked. So the arm's usable reach is the rule's, not 90%.
#[test]
fn with_the_app_reach_the_arm_is_still_held_by_the_anti_tip_rule() {
    let run = |lean: &'static Clip| {
        gesture_run_app(
            lean,
            Duration::from_secs(8),
            20,
            |_| {},
            None,
            Some(PAI_75C9_RANGES),
        )
    };
    let (report, _, seen) = run(lean_clip!("tips", 3, -800));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.tipping.refused, 1, "{:?}", report.tipping);
    assert_eq!(report.gestures_dropped, 0, "{report:?}");
    assert!(seen.iter().all(|step| step.1 != Some("tips")));
    let (report, _, seen) = run(lean_clip!("past", 3, -1_000));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
    assert_eq!(report.tipping.refused, 0, "{:?}", report.tipping);
    assert!(seen.iter().all(|step| step.1 != Some("past")));
}

/// A move past the reach the body computed is dropped whole and said, never played cut short.
#[test]
fn with_the_app_reach_a_move_past_it_is_dropped_whole() {
    let lean = lean_clip!("past", 2, 1_200);
    let (report, _, seen) = gesture_run_app(
        lean,
        Duration::from_secs(8),
        20,
        |_| {},
        None,
        Some(PAI_75C9_RANGES),
    );
    // Asked (counted), then dropped whole at its start: no step of it was played.
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    assert!(
        seen.iter()
            .all(|step| step.1 != Some("past") && step.2[2].abs_diff(rested) < 10),
        "the base moved"
    );
}

#[test]
fn with_the_switch_on_and_the_ranges_unread_a_move_past_todays_reach_is_dropped_and_said() {
    // The servos hold ranges, but the lamp did not read them (`own_ranges`
    // off): its reach is not known, so a 600-count sway (past
    // `GESTURE_REACH`) is dropped whole with its reason, not cut short.
    let lean = lean_clip!("unknown", 2, 600);
    let (report, _, seen) = gesture_run_full(
        lean,
        Duration::from_secs(8),
        20,
        |_| {},
        None,
        Knobs {
            ranges: Some((PAI_75C9_RANGES, false)),
            ..Knobs::default()
        },
    );
    assert_eq!(report.app_reach, None, "{report:?}");
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
    assert!(
        seen.iter().all(|step| step.1 != Some("unknown")),
        "it played"
    );
}

/// Since #7513's switch-on the base's yaw keeps today's reach until the map covers it (PR 2): the
/// 90-degree sway below, played whole before, is dropped whole and the base does not move. The frames
/// are kept as they were, for PR 2 to play again.
/// A one-sided 90-degree sway as the SDK's `move_poses` makes it at a 0.4 share (50 ms frames,
/// 1,024 counts of yaw out, held, and back; 9.3 s), as run 3 asked it of lamp-75c9 (15:34).
#[test]
fn with_the_app_reach_a_ninety_degree_sway_is_dropped_until_the_map_covers_the_yaw() {
    let mut frames = vec![[0i16; 5]];
    let ease = |from: f32, to: f32, steps: usize, frames: &mut Vec<[i16; 5]>| {
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let at = from + (to - from) * (1.0 - (std::f32::consts::PI * t).cos()) / 2.0;
            frames.push([0, 0, at.round() as i16, 0, 0]);
        }
    };
    ease(0.0, 1_024.0, 80, &mut frames);
    for _ in 0..8 {
        frames.push([0, 0, 1_024, 0, 0]);
    }
    ease(1_024.0, 0.0, 80, &mut frames);
    let clip: &'static Clip = Box::leak(Box::new(Clip {
        name: "ninety",
        step_ms: 50,
        frames: Box::leak(frames.into_boxed_slice()),
    }));
    let (report, _, seen) = gesture_run_app(
        clip,
        Duration::from_secs(8),
        24,
        |_| {},
        None,
        Some(PAI_75C9_RANGES),
    );
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    // Every step from the move's start on: the base's goal never leaves the rest.
    let most = seen
        .iter()
        .filter(|step| step.0 >= Duration::from_secs(8))
        .map(|step| step.2[2])
        .max()
        .unwrap();
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
    assert!(
        most <= rested + 2,
        "the base went {} counts",
        most.saturating_sub(rested)
    );
}

/// Lead, 16:21 on 10 Nov, run 4 on lamp-75c9: YAW80R and YAW80L were taken ("starts: yaw offsets
/// 0..910"), played their 8 s and ended with the base's goal at 2001 throughout. A computer's move is
/// played while the mood is Resting, nothing wakes a base that has arrived and gone to sleep, and
/// the asleep joint skipped its goal before the move's offset was laid over it. The move wakes it.
#[test]
fn a_move_over_a_resting_lamp_wakes_a_base_that_has_gone_to_sleep() {
    let mut frames = vec![[0i16; 5]];
    // Since #7513's switch-on the yaw keeps today's reach (250) under the app reach: the move stays inside it.
    for step in 1..=40 {
        frames.push([0, 0, (step * 6) as i16, 0, 0]);
    }
    for step in (0..40).rev() {
        frames.push([0, 0, (step * 6) as i16, 0, 0]);
    }
    let clip: &'static Clip = Box::leak(Box::new(Clip {
        name: "wide",
        step_ms: 100,
        frames: Box::leak(frames.into_boxed_slice()),
    }));
    // The first move, then the same one 12 s after it has ended: the base has arrived and slept.
    let (report, _, seen) = gesture_run_full(
        clip,
        Duration::from_secs(8),
        40,
        |_| {},
        None,
        Knobs {
            ranges: Some((PAI_75C9_RANGES, true)),
            resting: true,
            then: Some((Duration::from_secs(24), clip)),
            ..Knobs::default()
        },
    );
    assert_eq!(report.gestures_dropped, 0, "{report:?}");
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap()
        .2[2];
    let most = seen
        .iter()
        .filter(|step| step.1 == Some("wide") && step.0 > Duration::from_secs(24))
        .map(|step| step.2[2])
        .max()
        .unwrap_or(0);
    assert!(
        most > rested + 200,
        "the second move took the base's goal {} counts from {rested}",
        most.saturating_sub(rested)
    );
}

/// Lead, 16:47, run 5 on lamp-75c9 (trace): every move after the first was taken, its gesture layer
/// wanted 683 counts of yaw, and the base's goal stayed the look's own (2025). Expression's rest glance
/// was under way (`glance_from`), and "the base is not turned for a glance" skipped the base whole, the
/// move's offset with it. A move turns the base over a glance. NOTE: in this harness the glance has ended
/// (`glance_from` is None) by the time the move starts, so this test passes with or without the fix; it
/// holds the behaviour, it does not reproduce the lamp (run 6's trace prints `glance` to settle it).
#[test]
fn a_move_turns_the_base_over_a_rest_glance_that_does_not() {
    let mut frames = vec![[0i16; 5]];
    // Since #7513's switch-on the yaw keeps today's reach (250) under the app reach: the move stays inside it.
    for step in 1..=34 {
        frames.push([0, 0, (step * 7) as i16, 0, 0]);
    }
    for step in (0..34).rev() {
        frames.push([0, 0, (step * 7) as i16, 0, 0]);
    }
    let clip: &'static Clip = Box::leak(Box::new(Clip {
        name: "wide",
        step_ms: 100,
        frames: Box::leak(frames.into_boxed_slice()),
    }));
    let (report, _, seen) = gesture_run_full(
        clip,
        Duration::from_secs(5),
        20,
        |_| {},
        None,
        Knobs {
            ranges: Some((PAI_75C9_RANGES, true)),
            resting: true,
            glancing: true,
            ..Knobs::default()
        },
    );
    assert_eq!(report.gestures_dropped, 0, "{report:?}");
    let rested = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(5))
        .unwrap()
        .2[2];
    let most = seen
        .iter()
        .filter(|step| step.1 == Some("wide"))
        .map(|step| step.2[2])
        .max()
        .unwrap_or(0);
    assert!(
        most > rested + 200,
        "over a glance the base's goal went {} counts from {rested}",
        most.saturating_sub(rested)
    );
}

/// Leo's P2 on #6184: a servo that stores the whole turn (`0..=4095`, uncalibrated, as `own_window`
/// reads it) has no hardware range to take 90% of; that joint keeps today's reach, the others get
/// theirs.
#[test]
fn an_uncalibrated_head_joint_keeps_todays_reach_under_the_app_reach() {
    // yaw, shoulder, elbow, roll, pitch: the base and the pitch store the whole turn.
    let ranges = [(0, 4_095), (0, 4_095), (0, 4_095), (897, 3_153), (0, 4_095)];
    let reach = app_reach_of(&ranges, None, None, 150);
    let today = crate::moves::Reach::today(150);
    assert_eq!(reach.low[2], today.low[2], "{reach:?}");
    assert_eq!(reach.high[2], today.high[2], "{reach:?}");
    assert_eq!(reach.low[0], today.low[0], "{reach:?}");
    assert_eq!(reach.high[0], today.high[0], "{reach:?}");
    // The calibrated roll (897..3153 from a pose of 2048) is 90% of its room on each side.
    assert_eq!((reach.low[1], reach.high[1]), (1_035, 994), "{reach:?}");
}

/// #7513's switch-on: the app's reach for the joints the lamp's map holds only. On 75c9's ranges the
/// shoulder, the elbow and the pitch take 90% of the hardware's room; the roll and the yaw keep
/// today's reach until the map covers them.
#[test]
fn the_mapped_app_reach_keeps_todays_roll_and_yaw() {
    let wide = app_reach_of(&PAI_75C9_RANGES, None, None, 150);
    let mapped = app_reach_mapped(&PAI_75C9_RANGES, None, None, 150);
    let today = crate::moves::Reach::today(150);
    for joint in [1, 2] {
        assert_eq!(
            (mapped.low[joint], mapped.high[joint]),
            (today.low[joint], today.high[joint]),
            "{mapped:?}"
        );
        assert_ne!(
            (wide.low[joint], wide.high[joint]),
            (today.low[joint], today.high[joint]),
            "{wide:?}"
        );
    }
    for joint in [0, 3, 4] {
        assert_eq!(
            (mapped.low[joint], mapped.high[joint]),
            (wide.low[joint], wide.high[joint]),
            "{mapped:?}"
        );
    }
}

/// Reviewer-three's P2 on #8983: on a lamp whose configured yaw reach is below 250 (150 here), the mapped app reach keeps
/// the yaw at 150, and a smooth move of 200 counts on the base is dropped whole before any frame plays, not taken and then
/// played cut to 150. One within the 150 still plays whole.
#[test]
fn with_the_mapped_app_reach_a_yaw_move_past_a_configured_reach_below_250_is_dropped_whole_not_cut()
{
    static FAR: Clip = Clip {
        name: "far-yaw",
        step_ms: 500,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, 100, 0, 0],
            [0, 0, 200, 0, 0],
            [0, 0, 100, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    static NEAR: Clip = Clip {
        name: "near-yaw",
        step_ms: 500,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, 70, 0, 0],
            [0, 0, 140, 0, 0],
            [0, 0, 70, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let knobs = || Knobs {
        yaw: Some(150.0),
        ranges: Some((PAI_75C9_RANGES, true)),
        ..Knobs::default()
    };
    let (report, _, steps) =
        gesture_run_full(&FAR, Duration::from_secs(8), 16, |_| {}, None, knobs());
    let app = report.app_reach.expect("the app reach is on");
    assert_eq!((app.low[2], app.high[2]), (150, 150), "{app:?}");
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
    // The base never went past the 150 the move was cut to before: dropped before any frame played.
    let farthest = |steps: &[Step]| {
        steps
            .iter()
            .map(|step| step.2[2].abs_diff(2015))
            .max()
            .unwrap_or(0)
    };
    assert!(
        farthest(&steps) <= 10,
        "the base moved {} for a dropped move",
        farthest(&steps)
    );
    let (report, _, steps) =
        gesture_run_full(&NEAR, Duration::from_secs(8), 16, |_| {}, None, knobs());
    assert_eq!(
        (report.gestures, report.gestures_dropped),
        (1, 0),
        "{report:?}"
    );
    assert!(
        farthest(&steps) >= 120,
        "the near move did not play whole: {}",
        farthest(&steps)
    );
}

/// The same on a body: with the base's servo storing the whole turn, a sway of 1,000 counts (played
/// whole where the base is calibrated) is dropped, as a lamp without the switch drops it.
#[test]
fn with_the_app_reach_an_uncalibrated_base_still_drops_a_sway_past_todays_reach() {
    static SWAY: Clip = Clip {
        name: "sway",
        step_ms: 1_000,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, -500, 0, 0],
            [0, 0, -1_000, 0, 0],
            [0, 0, -500, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let mut ranges = PAI_75C9_RANGES;
    ranges[0] = (0, 4_095);
    let (report, _, _) = gesture_run_app(
        &SWAY,
        Duration::from_secs(8),
        16,
        |_| {},
        None,
        Some(ranges),
    );
    assert_eq!(report.gestures_dropped, 1, "{report:?}");
}

#[test]
fn the_report_carries_app_reach_only_with_the_switch_on() {
    let off = lean_clip!("off", 2, 100);
    let (report, _, _) = gesture_run_over(off, Duration::from_secs(8), 12, |_| {}, None);
    assert!(report.app_reach.is_none());
    let text = serde_json::to_string(&report).unwrap();
    assert!(!text.contains("app_reach"), "{text}");
}

/// Second's P2 on #6002 (14:41): a lamp configured with a yaw reach under 150 keeps it. With a look
/// 100 counts out and an accepted sway of 100 more, the base is asked no farther than 100 from home,
/// not the 150 a lamp started without `--reach` is given (the no-argument and 250 controls are above).
#[test]
fn a_configured_yaw_reach_of_100_is_kept_under_a_look_and_a_sway() {
    static SWAY_100: Clip = Clip {
        name: "sway",
        step_ms: 1_000,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 0, -50, 0, 0],
            [0, 0, -100, 0, 0],
            [0, 0, -50, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 50, 0, 0],
            [0, 0, 100, 0, 0],
            [0, 0, 50, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let (report, _, seen) = gesture_run_yaw(
        &SWAY_100,
        Duration::from_secs(10),
        18,
        |_| {},
        Some((Duration::from_secs(6), 100.0)),
        Some(100.0),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let rest = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(6))
        .unwrap()
        .2[2];
    let high = seen
        .iter()
        .filter(|step| step.1 == Some("sway"))
        .map(|step| step.2[2])
        .max()
        .unwrap();
    assert!(
        high <= rest + 102,
        "rest {rest}: the base went to {high}, past the configured 100"
    );
    assert!(high >= rest + 95, "held at the reach, not short: {high}");
}

#[test]
fn a_standing_lamp_nods_and_is_left_exactly_where_it_was() {
    // Standing takes a little over four seconds; the nod is asked at eight.
    let (report, lamp, seen) = gesture_run(&crate::clips::NOD, Duration::from_secs(8), 16, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.gestures, report.gestures_dropped), (1, 0));
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    let during: Vec<_> = seen.iter().filter(|step| step.1 == Some("nod")).collect();
    let before = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap();
    let after = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(13))
        .unwrap();
    // It lasted as long as the clip, moved the head's pitch and both joints
    // of the arm by about what the clip says, and nothing else.
    let lasted = during.last().unwrap().0 - during[0].0;
    assert!(
        (lasted.as_millis() as i64 - 3_068).abs() < 100,
        "{lasted:?}"
    );
    let swing = |pick: &dyn Fn(&Step) -> u16| {
        let values: Vec<u16> = during.iter().map(|step| pick(step)).collect();
        values.iter().max().unwrap() - values.iter().min().unwrap()
    };
    assert!(
        (100..=115).contains(&swing(&|step| step.2[0])),
        "{}",
        swing(&|step| step.2[0])
    );
    assert!(
        (135..=150).contains(&swing(&|step| step.3[0])),
        "{}",
        swing(&|step| step.3[0])
    );
    assert!(
        (200..=220).contains(&swing(&|step| step.3[1])),
        "{}",
        swing(&|step| step.3[1])
    );
    assert_eq!(swing(&|step| step.2[2]), 0);
    // No goal jumps: a clip is followed, not leapt to.
    for pair in during.windows(2) {
        assert!(pair[1].2[0].abs_diff(pair[0].2[0]) <= 24, "{pair:?}");
        assert!(pair[1].3[1].abs_diff(pair[0].3[1]) <= 21, "{pair:?}");
    }
    // And afterwards it stands as it stood.
    assert_eq!((before.2, before.3), (after.2, after.3));
    assert_eq!(after.1, None);
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
}

/// V1's anti-tip rule (src/cog.rs): a gesture any frame of which would
/// take the lamp's centre of gravity more than 22 mm off its base's axis is
/// refused whole before it moves anything, and the run goes on.
/// A clip made here past the line, so the test does not hang on how far
/// the shipped clips reach: the shoulder and elbow swung 400 counts.
static PAST_THE_LINE: Clip = Clip {
    name: "past_the_line",
    step_ms: 50,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 0, 200, -200],
        [0, 0, 0, 400, -400],
        [0, 0, 0, 200, -200],
        [0, 0, 0, 0, 0],
    ],
};

#[test]
fn a_gesture_past_v1s_tip_over_line_is_refused_whole_and_one_inside_it_plays() {
    let (report, lamp, seen) = gesture_run(&PAST_THE_LINE, Duration::from_secs(8), 12, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.tipping.refused, 1, "{:?}", report.tipping);
    let (name, _, mm) = report.tipping.last_refused.unwrap();
    assert_eq!(name, "past_the_line");
    assert!(mm > 22.0, "{mm}");
    assert!(seen.iter().all(|step| step.1.is_none()));
    // Nothing of it was played: the pose before is the pose after.
    let at = |when: u64| {
        let step = seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(when))
            .unwrap();
        (step.2, step.3)
    };
    assert_eq!(at(8), at(12));
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
    // One inside the line plays as before, and nothing is said of it.
    let (report, _, _) = gesture_run(&crate::clips::NOD, Duration::from_secs(8), 12, |_| {});
    assert_eq!(report.gestures, 1);
    assert_eq!(report.tipping, Tipping::default());
}

/// A skill's move, sent whole on the mood socket (`{"move":{...}}`),
/// becomes a gesture like the body's own and is played the same way: a
/// move with `nod`'s frames writes every goal `nod` writes, and one inside
/// the move rules but past V1's 22 mm (the shoulder and elbow swung their
/// whole 350 counts) is refused whole by the anti-tip rule, which the
/// journal says as `anti-tip: REFUSED gesture NAME`.
#[test]
fn a_skills_move_plays_as_a_kept_move_does_and_one_past_v1s_line_is_refused() {
    let mut sent = crate::moves::Sent::default();
    let mut send = |name: &str, step_ms: u16, frames: &[[i16; 5]]| {
        let datagram =
            serde_json::json!({ "move": { "name": name, "step_ms": step_ms, "frames": frames }})
                .to_string();
        sent.take(datagram.as_bytes()).unwrap().unwrap()
    };
    let nod = &crate::clips::NOD;
    let nod_again = send("nod-again", nod.step_ms, nod.frames);
    let (kept, _, kept_steps) = gesture_run(&crate::clips::NOD, Duration::from_secs(8), 12, |_| {});
    let (skills, _, skills_steps) = gesture_run(nod_again, Duration::from_secs(8), 12, |_| {});
    assert_eq!(skills.gestures, 1, "{skills:?}");
    assert_eq!(skills.tipping, Tipping::default());
    let goals = |steps: &[Step]| -> Vec<_> { steps.iter().map(|s| (s.0, s.2, s.3)).collect() };
    // A move kept from a file (`--moves`) is a move as well, so it is led the same: its steps are the skill's, goal for goal.
    let kept_move: &'static Clip = Box::leak(Box::new(Clip {
        name: "nod-kept",
        step_ms: nod.step_ms,
        // A copy of its own: a move is known by where its frames are, and the built-in nod's must stay not one (the registry is
        // shared by every test of the process).
        frames: Box::leak(nod.frames.to_vec().into_boxed_slice()),
    }));
    crate::moves::kept_for_test(kept_move);
    let (_, _, move_steps) = gesture_run(kept_move, Duration::from_secs(8), 12, |_| {});
    assert_eq!(
        skills_steps.iter().map(|s| (s.2, s.3)).collect::<Vec<_>>(),
        move_steps.iter().map(|s| (s.2, s.3)).collect::<Vec<_>>(),
        "a skill's move and the same move from a file are led alike"
    );
    // The built-in nod is not a move and is not led: the move's arm goals are its goals plus the lead, at most its cap more (and it did lead).
    assert_eq!(goals(&skills_steps).len(), goals(&kept_steps).len());
    let mut led = false;
    for (a, b) in skills_steps.iter().zip(&kept_steps) {
        led |= a.3 != b.3;
        // The simulated servo's time moves a few microseconds with the arm's goals, so only the head's goals are held equal.
        assert_eq!(a.2, b.2);
        for (index, cap) in crate::lead::CAP.iter().enumerate() {
            assert!(
                f32::from(a.3[index]) >= f32::from(b.3[index])
                    && f32::from(a.3[index]) - f32::from(b.3[index]) <= *cap,
                "{a:?} {b:?}"
            );
        }
    }
    assert!(led, "the move was never led");
    assert_eq!(kept.gestures, 1);
    assert!(skills_steps.iter().any(|s| s.1 == Some("nod-again")));
    // Past the line: refused whole, named, and nothing of it played.
    let swing: Vec<[i16; 5]> = (0..=40i16)
        .map(|step| {
            let counts = 35 * step.min(10).min(40 - step);
            [0, 0, 0, counts, -counts]
        })
        .collect();
    let past = send("past-the-line", 50, &swing);
    let (report, lamp, seen) = gesture_run(past, Duration::from_secs(8), 12, |_| {});
    assert_eq!(report.tipping.refused, 1, "{:?}", report.tipping);
    let (name, _, mm) = report.tipping.last_refused.unwrap();
    assert_eq!(name, "past-the-line");
    assert!(mm > 22.0, "{mm}");
    assert!(seen.iter().all(|step| step.1.is_none()));
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
}

/// V1's anti-tip rule: no goal leans the lamp back past 22 mm while it
/// rises, nor past where it is once it stands (16 mm, and it is past
/// that): a standing pose behind that line is stopped short of, and said.
#[test]
fn a_lamp_is_not_stood_up_farther_back_than_v1s_line() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    // The shoulder 250 counts under folded: some 27 mm back.
    let pose = [1_900, 2_044, 2_015, 1_800, 2_047];
    let up = Standing::new([2_050, 2_047], pose, 100, 4, 60, [950, 950]).unwrap();
    let back = |head: [u16; 3], arm: [u16; 2]| {
        crate::cog::lean_back_mm([head[2], arm[0], arm[1], head[1], head[0]].map(f32::from))
    };
    assert!(back([1_900, 2_044, 2_015], [1_800, 2_047]) > 25.0);
    let mut steps = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(up),
        None,
        || Some((Mood::Speaking, 60)),
        || Asked {
            toward: None,
            seen: None,
            gesture: None,
            expression: None,
            called: false,
            still: false,
            paused: false,
            stand_share: None,
            pose: None,
            unplug: false,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            unseat: false,
            aim_from_home: false,
            asleep: false,
            woken: false,
            replace: false,
            lively: false,
            energy: 0,
            present: false,
            quiet: false,
        },
        |glimpse| steps.push((glimpse.goals, glimpse.arm_goals, glimpse.stand)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood);
    assert_eq!(report.tipping.cuts, 1, "{:?}", report.tipping);
    assert_eq!(report.tipping.ceiling_mm, 22.0);
    assert!(report.tipping.would_mm > 22.0);
    let most = steps
        .iter()
        .map(|(head, arm, _)| back(*head, *arm))
        .fold(0.0, f64::max);
    assert!(most <= 22.0 && most > 21.5, "{most}");
    // It stood as far as the line, not where it was told.
    let lowest = steps.iter().map(|(_, arm, _)| arm[0]).min().unwrap();
    assert!(lowest > 1_850 && lowest < 2_050, "{lowest}");
    // Held there as the head is: its way up goes no farther than the
    // arm, so nothing is left to jump the rest once the rule lets go.
    for (_, arm, stand) in &steps {
        let way = 2_050.0 + (1_800.0 - 2_050.0) * smooth(*stand);
        assert!((f32::from(arm[0]) - way).abs() <= 2.0, "{arm:?} at {stand}");
    }
    assert!(steps.last().unwrap().2 < 1.0);
}

#[test]
fn a_gesture_waits_for_a_lamp_that_is_rising_and_is_forgotten_by_one_that_is_not() {
    // Asked three seconds in, while it rises: it begins once it stands.
    let (report, _, seen) = gesture_run(&crate::clips::NOD, Duration::from_secs(3), 12, |_| {});
    assert_eq!(report.gestures, 1, "{report:?}");
    let began = seen.iter().find(|step| step.1.is_some()).unwrap().0;
    assert!(
        began > Duration::from_millis(4_400) && began < Duration::from_secs(6),
        "{began:?}"
    );
    // Asked at once, more than three seconds before it stands: it waits
    // for the rest of the rise too (the reviewer on #1080), and begins.
    let (report, _, seen) = gesture_run(&crate::clips::NOD, Duration::from_millis(100), 10, |_| {});
    assert_eq!(report.gestures, 1, "{report:?}");
    assert!(seen.iter().any(|step| step.1.is_some()));
    // A folded lamp that may not stand makes none either.
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    let mut asked_once = false;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        None,
        None,
        None,
        || Some((Mood::Speaking, 60)),
        move || Asked {
            toward: None,
            seen: None,
            gesture: (!std::mem::replace(&mut asked_once, true)).then_some(&crate::clips::NOD),
            expression: None,
            called: false,
            still: false,
            paused: false,
            stand_share: None,
            pose: None,
            unplug: false,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            unseat: false,
            aim_from_home: false,
            asleep: false,
            woken: false,
            replace: false,
            lively: false,
            energy: 0,
            present: false,
            quiet: false,
        },
        |_| {},
    );
    assert_eq!((report.stop, report.gestures), (Stop::Cancelled, 0));
    assert!(lamp.goals.iter().all(|write| write.len() == 3));
}

#[test]
fn a_joint_that_cannot_keep_up_ends_the_gesture_and_not_the_run() {
    // The head's pitch meets something a little above where it stands.
    let (report, lamp, seen) =
        gesture_run(&crate::clips::NOD, Duration::from_secs(8), 16, |lamp| {
            lamp.strains = vec![(
                Duration::from_millis(8_600),
                Duration::from_millis(9_200),
                PITCH,
                900,
            )];
        });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.gestures, report.gestures_dropped), (1, 1));
    // It let go early, went back to where it stood, and stayed standing.
    let during: Vec<_> = seen.iter().filter(|step| step.1 == Some("nod")).collect();
    let lasted = during.last().unwrap().0 - during[0].0;
    assert!(lasted < Duration::from_millis(1_200), "{lasted:?}");
    let before = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(8))
        .unwrap();
    let after = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(13))
        .unwrap();
    assert_eq!((before.2, before.3), (after.2, after.3));
    assert!(report.retreats.is_empty());
    assert_eq!(lamp.servos[2].status, 0);
}

#[test]
fn the_heads_pitch_is_never_asked_under_its_floor_whatever_adds_up() {
    // A stretch lifts the head 112 counts; with a floor just under where it
    // stands, the head stops there and the arm makes its move all the same.
    let (mut lamp, mut clock) = folded(Duration::from_secs(16));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        pitch_floor: 1_880,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let mut asked_once = false;
    let (mut lowest, mut highest_arm) = (u16::MAX, 0u16);
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Thinking, 0)),
        move || {
            let due = !asked_once && time.get() >= Duration::from_secs(8);
            asked_once |= due;
            Asked {
                toward: None,
                seen: None,
                gesture: due.then_some(&crate::clips::STRETCHING),
                expression: None,
                called: false,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                unseat: false,
                aim_from_home: false,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| {
            lowest = lowest.min(glimpse.goals[0]);
            highest_arm = highest_arm.max(glimpse.arm_goals[0]);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.gestures, report.gestures_dropped), (1, 0));
    assert_eq!(lowest, 1_880);
    assert!(highest_arm >= 2_650 + 290, "{highest_arm}");
}

#[test]
fn stood_up_the_head_tilts_to_listen_and_folded_it_does_not() {
    // A lamp whose head cannot tilt where it is folded: a roll reach of one
    // count, and more once it has stood up.
    let tilt = |stand_roll: f32| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let limits = Limits {
            stand_roll,
            ..Limits::folded_with(Tuning {
                reach: [150, 15, 1, 250],
                speed: 120,
                servo_speed: 1_000,
                servo_acceleration: 60,
            })
            .unwrap()
        };
        let (mut folded_tilt, mut stood_tilt) = (0u16, 0u16);
        let report = run_standing(
            &mut lamp,
            &mut clock,
            limits,
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Listening, 100)),
            |glimpse| {
                let tilt = glimpse.goals[1].abs_diff(HOME[1]);
                if glimpse.stand <= 0.25 {
                    folded_tilt = folded_tilt.max(tilt);
                } else if glimpse.stand >= 1.0 {
                    stood_tilt = stood_tilt.max(tilt);
                }
            },
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (folded_tilt, stood_tilt)
    };
    // Listening tilts 85% of the reach: of one count folded, and of 110
    // once it stands.
    let (folded_tilt, stood_tilt) = tilt(110.0);
    assert!(folded_tilt <= 1, "{folded_tilt}");
    assert!((90..=94).contains(&stood_tilt), "{stood_tilt}");
    // Without a standing reach it never tilts.
    assert!(tilt(0.0).1 <= 1);
}

/// A shift at rest seen in a run: when it began, when it ended, which.
type Shift = (Duration, Duration, &'static str);

/// Spoken to for two seconds, then left standing for `minutes`, in `mood`
/// after that, with a hand bumping the head's tilt every `bumps` seconds
/// if given (and giving way to it): the shifts it made.
fn shifts_at_rest(
    idle: bool,
    minutes: u64,
    mood: Mood,
    share: u8,
    bumps: Option<u64>,
    stream: Option<fn(Duration) -> Asked>,
) -> (BodyReport, Vec<Shift>) {
    let (report, shifts, _) = run_at_rest(idle, minutes, mood, share, bumps, stream);
    (report, shifts)
}

/// The same, and the head's pitch goal at every step.
#[allow(clippy::type_complexity)]
fn run_at_rest(
    idle: bool,
    minutes: u64,
    mood: Mood,
    share: u8,
    bumps: Option<u64>,
    stream: Option<fn(Duration) -> Asked>,
) -> (BodyReport, Vec<Shift>, Vec<(Duration, u16)>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(minutes * 60));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    if let Some(every) = bumps {
        lamp.strains = (1..minutes * 60 / every)
            .map(|at| {
                let from = Duration::from_secs(at * every);
                (from, from + Duration::from_millis(200), ROLL, 217)
            })
            .collect();
    }
    let limits = Limits {
        give_way: bumps.map(|_| GiveWay::Return),
        rest_glance: stream.is_some(),
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let heard = clock.time.clone();
    let mut shifts: Vec<Shift> = Vec::new();
    let mut playing: Option<(Duration, &'static str)> = None;
    let mut pitch: Vec<(Duration, u16)> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(share, 3_600).idling(idle).seeded(5)),
        None,
        move || {
            Some(if time.get() < Duration::from_secs(2) {
                (Mood::Listening, 100)
            } else {
                (mood, 0)
            })
        },
        move || stream.map_or_else(Asked::default, |stream| stream(heard.get())),
        |glimpse| {
            pitch.push((watched.get(), glimpse.goals[0]));
            let shift = glimpse
                .gesture
                .filter(|name| idle::MOVES.iter().any(|shift| shift.name == *name));
            match (playing, shift) {
                (None, Some(name)) => playing = Some((watched.get(), name)),
                (Some((from, name)), now) if now != Some(name) => {
                    shifts.push((from, watched.get(), name));
                    playing = now.map(|name| (watched.get(), name));
                }
                _ => {}
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    (report, shifts, pitch)
}

/// Left standing at rest, it shifts now and then: never sooner than 40 s
/// after the last shift ended, nor later than three minutes, no two waits
/// alike, and by more than one move. The first comes at least 40 s after it
/// was spoken to.
#[test]
fn standing_with_nothing_to_do_it_shifts_rarely_and_irregularly() {
    let (report, shifts) = shifts_at_rest(true, 20, Mood::Resting, 100, None, None);
    assert_eq!(report.idles as usize, shifts.len());
    assert!(shifts.len() >= 4, "{shifts:?}");
    assert!(
        shifts[0].0 >= Duration::from_secs(2) + idle::GAP_LEAST,
        "{shifts:?}"
    );
    let mut waits: Vec<Duration> = shifts
        .windows(2)
        .map(|pair| pair[1].0 - pair[0].1)
        .collect();
    for wait in &waits {
        assert!(*wait >= idle::GAP_LEAST, "{shifts:?}");
        assert!(*wait <= idle::GAP_MOST + TICK, "{shifts:?}");
    }
    assert!(
        shifts.iter().any(|shift| shift.2 != shifts[0].2),
        "{shifts:?}"
    );
    waits.sort();
    waits.dedup();
    assert_eq!(waits.len(), shifts.len() - 1, "{shifts:?}");
    // Each move is played whole, at one of its variants' paces, and a repeat
    // of it never at the pace of its last play.
    let mut last = std::collections::BTreeMap::new();
    for (from, to, name) in &shifts {
        let clip = *idle::MOVES
            .iter()
            .find(|shift| shift.name == *name)
            .unwrap();
        let long = |variant| {
            let one = crate::vary::made(clip, &crate::vary::SHIFTS, variant);
            Duration::from_micros(one.duration_us())
        };
        let played = *to - *from;
        let variant = (0..4)
            .find(|variant| played.abs_diff(long(*variant)) <= TICK * 2)
            .unwrap_or_else(|| panic!("{name} played {played:?}"));
        assert_ne!(last.insert(*name, variant), Some(variant), "{shifts:?}");
    }
    assert!(report.retreats.is_empty());
    // Not asked to, it stands still.
    let (report, shifts) = shifts_at_rest(false, 10, Mood::Resting, 100, None, None);
    assert_eq!((report.idles, shifts.len()), (0, 0));
}

/// Never while someone talks near it, never folded or half up, and never
/// while a hand is on it: each push on the head starts the wait again.
#[test]
fn it_does_not_shift_while_talked_to_folded_or_held() {
    for mood in [Mood::Listening, Mood::Speaking, Mood::Thinking] {
        let (report, _) = shifts_at_rest(true, 10, mood, 100, None, None);
        assert_eq!(report.idles, 0, "{mood:?}");
    }
    let (report, _) = shifts_at_rest(true, 10, Mood::Resting, 60, None, None);
    assert_eq!(report.idles, 0);
    // A bump every 30 s: always inside the shortest wait.
    let (report, _) = shifts_at_rest(true, 10, Mood::Resting, 100, Some(30), None);
    assert!(report.eased[1] >= 15, "{report:?}");
    assert_eq!(report.idles, 0, "{report:?}");
}

/// Under presence (`presence`, #7301) or not: spoken to for two
/// seconds, then left at rest for `minutes`, asked `asked` at each time,
/// its awake window the product unit's 90 s and its energy switch as
/// given; a servo's temperature from a time if given. Its shifts, when it
/// first began to fold after standing, and each arm goal's lowest and
/// highest while a shift played.
#[allow(clippy::type_complexity)]
fn at_rest_with(
    presence: bool,
    energy: bool,
    minutes: u64,
    asked: fn(Duration) -> Asked,
    heat: Option<(Duration, usize, u8)>,
    strain: Option<(Duration, Duration, usize, u16)>,
) -> (
    BodyReport,
    Vec<Shift>,
    Option<Duration>,
    [(u16, u16); 2],
    Option<Duration>,
) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(minutes * 60));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.heats.extend(heat);
    lamp.strains.extend(strain);
    let limits = Limits {
        presence,
        energy,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let heard = clock.time.clone();
    let mut shifts: Vec<Shift> = Vec::new();
    let mut playing: Option<(Duration, &'static str)> = None;
    let mut stood = false;
    let mut folding: Option<Duration> = None;
    let mut down = false;
    let mut rose_again: Option<Duration> = None;
    let mut arm = [(u16::MAX, 0u16); 2];
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 90).idling(true).seeded(5)),
        None,
        move || {
            Some(if time.get() < Duration::from_secs(2) {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            })
        },
        move || asked(heard.get()),
        |glimpse| {
            stood |= glimpse.stand >= 1.0;
            // Not the fold at the run's own end.
            if stood
                && glimpse.stand < 1.0
                && folding.is_none()
                && watched.get() < Duration::from_secs(minutes * 60)
            {
                folding = Some(watched.get());
            }
            // Folded all the way after standing, then rising again.
            down |= folding.is_some() && glimpse.stand <= 0.0;
            if down && glimpse.stand > 0.0 && rose_again.is_none() {
                rose_again = Some(watched.get());
            }
            let shift = glimpse
                .gesture
                .filter(|name| idle::MOVES.iter().any(|shift| shift.name == *name));
            if shift.is_some() {
                for (index, (low, high)) in arm.iter_mut().enumerate() {
                    *low = (*low).min(glimpse.arm_goals[index]);
                    *high = (*high).max(glimpse.arm_goals[index]);
                }
            }
            match (playing, shift) {
                (None, Some(name)) => playing = Some((watched.get(), name)),
                (Some((from, name)), now) if now != Some(name) => {
                    shifts.push((from, watched.get(), name));
                    playing = now.map(|name| (watched.get(), name));
                }
                _ => {}
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    (report, shifts, folding, arm, rose_again)
}

fn someone_there(_: Duration) -> Asked {
    Asked {
        present: true,
        quiet: false,
        ..Asked::default()
    }
}

/// The waits between shifts that began in `from..to`.
fn waits_in(shifts: &[Shift], from: Duration, to: Duration) -> Vec<Duration> {
    shifts
        .windows(2)
        .filter(|pair| (from..to).contains(&pair[1].0))
        .map(|pair| pair[1].0 - pair[0].1)
        .collect()
}

/// Someone at the desk keeps a standing lamp up past its 90 s: still up at
/// nine minutes, and folding calmly once 15 minutes have passed with no
/// talk and no arrival, the person still there. Off, or with nobody there,
/// it folds 90 s after the talk, as today.
#[test]
fn someone_there_keeps_it_standing_for_fifteen_quiet_minutes() {
    let (report, _, folding, _, _) = at_rest_with(true, false, 20, someone_there, None, None);
    let folding = folding.expect("it never folded");
    assert!(
        folding >= Duration::from_secs(2) + QUIET_STAND,
        "{folding:?} {report:?}"
    );
    assert!(
        folding <= Duration::from_secs(2 + 90 + 1) + QUIET_STAND,
        "{folding:?}"
    );
    for (presence, asked) in [
        (false, someone_there as fn(Duration) -> Asked),
        (true, |_| Asked::default()),
    ] {
        let (_, _, folding, _, _) = at_rest_with(presence, false, 3, asked, None, None);
        let folding = folding.expect("it never folded");
        assert!(
            (Duration::from_secs(91)..=Duration::from_secs(93)).contains(&folding),
            "{presence}: {folding:?}"
        );
    }
}

/// Someone who leaves: it folds 90 s after the last step they were there
/// (the eyes' own two minutes of grace come before, `presence_in`).
#[test]
fn someone_who_leaves_is_folded_for_ninety_seconds_later() {
    let (_, _, folding, _, _) = at_rest_with(
        true,
        false,
        8,
        |at| Asked {
            present: at < Duration::from_secs(4 * 60),
            ..Asked::default()
        },
        None,
        None,
    );
    let folding = folding.expect("it never folded");
    assert!(
        (Duration::from_secs(4 * 60)..=Duration::from_secs(4 * 60 + 91)).contains(&folding),
        "{folding:?}"
    );
}

/// An arm joint as warm as `bus_out::WARM` keeps it up no longer: it folds
/// calmly at the end of its window, before the strain guard's hot sit-down.
#[test]
fn a_warm_arm_is_not_kept_standing_for_someone() {
    let (_, _, folding, _, _) = at_rest_with(
        true,
        false,
        8,
        someone_there,
        Some((Duration::from_secs(3 * 60), 1, crate::bus_out::WARM)),
        None,
    );
    let folding = folding.expect("it never folded");
    assert!(
        (Duration::from_secs(3 * 60)..=Duration::from_secs(3 * 60 + 92)).contains(&folding),
        "{folding:?}"
    );
}

/// Sixth's P1 on #7313: presence never stands a lamp folded for its load.
/// Spoken to, then the shoulder loaded at 990 at 60 s, so its tired rest
/// outlasts the talk's 90 s: it folds and stays folded, someone there or not.
#[test]
fn someone_there_does_not_stand_a_lamp_folded_for_its_load() {
    for presence in [false, true] {
        let (report, _, folding, _, rose_again) = at_rest_with(
            presence,
            false,
            4,
            someone_there,
            None,
            Some((Duration::from_secs(60), Duration::from_secs(61), 1, 990)),
        );
        let folding = folding.expect("it never folded");
        assert!(folding < Duration::from_secs(62), "{presence}: {folding:?}");
        assert!(!report.retreats.is_empty(), "{presence}: {report:?}");
        assert_eq!(rose_again, None, "{presence}: {report:?}");
    }
}

/// With someone there for ten minutes at the product's level 1 (the energy
/// switch off): a shift at least every minute, livelier in the four after
/// the talk, from 20 s apart after; half the moves or so sag the arm, only
/// toward the fold and never past it, by enough to be seen at 1 m.
#[test]
fn someone_there_sees_a_shift_every_twenty_to_sixty_seconds() {
    let (report, shifts, folding, arm, _) =
        at_rest_with(true, false, 10, someone_there, None, None);
    assert_eq!(folding, None);
    assert_eq!(report.idles as usize, shifts.len());
    assert!(shifts.len() >= 10, "{shifts:?}");
    assert!(
        shifts[0].0 <= Duration::from_secs(2 + 6 + 42) + TICK,
        "{shifts:?}"
    );
    let all = waits_in(&shifts, Duration::ZERO, Duration::from_secs(600));
    assert!(
        all.iter()
            .all(|wait| (Duration::from_secs(14)..=Duration::from_secs(60) + TICK).contains(wait)),
        "{shifts:?}"
    );
    // Lively after the talk: level 3's waits in its first two minutes.
    let lively = waits_in(&shifts, Duration::ZERO, Duration::from_secs(2 + 120));
    assert!(!lively.is_empty(), "{shifts:?}");
    assert!(
        lively
            .iter()
            .all(|wait| *wait <= Duration::from_secs(42) + TICK),
        "{shifts:?}"
    );
    // Settled at its own level 1 after four.
    let settled = waits_in(
        &shifts,
        Duration::from_secs(2 + 240 + 60),
        Duration::from_secs(600),
    );
    assert!(!settled.is_empty(), "{shifts:?}");
    assert!(
        settled.iter().all(|wait| *wait >= Duration::from_secs(20)),
        "{shifts:?}"
    );
    assert!(
        shifts.iter().any(|shift| shift.2 == clips::SETTLE.name),
        "{shifts:?}"
    );
    // The stand is 2,650 and 2,600 from a fold of 2,050 and 2,047.
    assert!(arm[0].1 <= 2_650 && arm[1].1 <= 2_600, "{arm:?}");
    assert!(arm[0].0 >= 2_050 && arm[1].0 >= 2_047, "{arm:?}");
    assert!(2_650 - arm[0].0 >= 45 && 2_600 - arm[1].0 >= 30, "{arm:?}");
    assert!(report.retreats.is_empty(), "{report:?}");
}

/// At energy level 5, waits of 10 s to 30 s.
#[test]
fn at_level_five_someone_there_sees_a_shift_every_ten_to_thirty_seconds() {
    let (_, shifts, folding, _, _) = at_rest_with(
        true,
        true,
        8,
        |_| Asked {
            present: true,
            quiet: false,
            energy: 5,
            ..Asked::default()
        },
        None,
        None,
    );
    assert_eq!(folding, None);
    let waits = waits_in(&shifts, Duration::ZERO, Duration::from_secs(480));
    assert!(waits.len() >= 10, "{shifts:?}");
    assert!(
        waits
            .iter()
            .all(|wait| (Duration::from_secs(10)..=Duration::from_secs(30) + TICK).contains(wait)),
        "{shifts:?}"
    );
}

/// Held by pai-control's lease: under presence no shift at
/// rest, even with nothing else asked of it (usage: "While held, no shift
/// at rest"). With the switch off (`run_at_rest`'s `Limits` leave
/// `presence` false) it shifts while held as before #7301, exactly as an
/// unheld run does (switches.md, "Off:").
#[test]
fn held_by_a_lease_it_does_not_shift_only_with_presence_on() {
    let held = |_| Asked {
        held: true,
        ..Asked::default()
    };
    let (held_off, held_shifts) = shifts_at_rest(true, 10, Mood::Resting, 100, None, Some(held));
    let (unheld, unheld_shifts) = shifts_at_rest(
        true,
        10,
        Mood::Resting,
        100,
        None,
        Some(|_| Asked::default()),
    );
    assert!(held_off.idles > 0, "{held_off:?}");
    assert_eq!(held_shifts, unheld_shifts);
    assert_eq!(held_off.idles, unheld.idles);
    let (report, shifts, _, _, _) = at_rest_with(
        true,
        false,
        10,
        |_| Asked {
            held: true,
            present: true,
            quiet: false,
            ..Asked::default()
        },
        None,
        None,
    );
    assert_eq!((report.idles, shifts.len()), (0, 0), "{shifts:?}");
}

/// Expression's rest stream, renewed every step under `--rest-glance`
/// (zeros, or a small breath), is no reason not to shift: the shift plays
/// over it as with no stream. Stillness asked of it (a hold) and a pause
/// are: no shift at all.
#[test]
fn it_shifts_over_expressions_rest_stream_and_not_while_held_still_or_paused() {
    let (_, alone) = shifts_at_rest(true, 20, Mood::Resting, 100, None, None);
    let zeros: fn(Duration) -> Asked = |_| Asked {
        expression: Some([0.0; 3]),
        ..Asked::default()
    };
    let breath: fn(Duration) -> Asked = |at| Asked {
        expression: Some([(at.as_secs_f32() * 1.2).sin() * 4.0, 0.0, 0.0]),
        ..Asked::default()
    };
    for stream in [zeros, breath] {
        let (report, shifts) = shifts_at_rest(true, 20, Mood::Resting, 100, None, Some(stream));
        assert_eq!(report.idles as usize, shifts.len());
        assert!(shifts.len() >= 4, "{shifts:?}");
        let names = |all: &[Shift]| all.iter().map(|shift| shift.2).collect::<Vec<_>>();
        assert_eq!(names(&shifts), names(&alone));
    }
    let held: fn(Duration) -> Asked = |_| Asked {
        still: true,
        ..Asked::default()
    };
    let paused: fn(Duration) -> Asked = |_| Asked::PAUSED;
    for stream in [held, paused] {
        let (report, _) = shifts_at_rest(true, 10, Mood::Resting, 100, None, Some(stream));
        assert_eq!(report.idles, 0);
    }
}

/// One layer with Expression's: a shift starts and ends where Expression's
/// rest offsets hold the head, lifted 30 counts here, with no dip back to
/// plain rest before it or after it.
#[test]
fn a_shift_starts_and_ends_at_expressions_rest_offset() {
    let lifted: fn(Duration) -> Asked = |_| Asked {
        expression: Some([-30.0, 0.0, 0.0]),
        ..Asked::default()
    };
    let (_, shifts, pitch) = run_at_rest(true, 20, Mood::Resting, 100, None, Some(lifted));
    assert!(shifts.len() >= 4, "{shifts:?}");
    let goal_at = |at: Duration| pitch.iter().rfind(|step| step.0 <= at).unwrap().1;
    for (from, to, name) in &shifts {
        let before = goal_at(*from - Duration::from_secs(1));
        // Its first 0.2 s: the clip has barely begun, and the head stays
        // where the rest offset had it (it would sink 30 counts otherwise).
        for step in pitch
            .iter()
            .filter(|step| step.0 >= *from && step.0 < *from + Duration::from_millis(200))
        {
            assert!(
                step.1.abs_diff(before) <= 4,
                "{name} at {from:?}: {step:?} from {before}"
            );
        }
        // Over: back where it was, and not by way of plain rest.
        let after = goal_at(*to + Duration::from_secs(2));
        assert!(
            after.abs_diff(before) <= 2,
            "{name} at {to:?}: {after} from {before}"
        );
        let lowest_after = pitch
            .iter()
            .filter(|step| step.0 >= *to && step.0 < *to + Duration::from_secs(2))
            .map(|step| step.1.abs_diff(before))
            .max()
            .unwrap();
        assert!(lowest_after <= 6, "{name} at {to:?}: {lowest_after}");
    }
}

/// One quiet window: no shift starts within 30 s of a drift of
/// Expression's rest layer (a breath, and every 50 s the head drifts 20
/// counts up or back down over 3 s), and shifts still come between them.
#[test]
fn no_shift_starts_within_thirty_seconds_of_a_drift() {
    let drifting: fn(Duration) -> Asked = |at| {
        let seconds = at.as_secs_f32();
        let drift = |seconds: f32| {
            let into = (seconds % 50.0 / 3.0).min(1.0);
            let ease = (1.0 - (into * std::f32::consts::PI).cos()) / 2.0;
            let (from, to) = if ((seconds / 50.0) as u32).is_multiple_of(2) {
                (0.0, -20.0)
            } else {
                (-20.0, 0.0)
            };
            from + (to - from) * ease
        };
        let breath = (1.0 - (seconds / 5.2 * std::f32::consts::TAU).cos()) / 2.0 * -20.0;
        Asked {
            expression: Some([drift(seconds) + breath, 0.0, 0.0]),
            ..Asked::default()
        }
    };
    let (_, shifts) = shifts_at_rest(true, 20, Mood::Resting, 100, None, Some(drifting));
    assert!(shifts.len() >= 3, "{shifts:?}");
    let mut seen_early = 0;
    for (from, _, name) in &shifts {
        let since_drift = from.as_secs_f32() % 50.0;
        // A drift is seen by the average a few seconds into it: a shift
        // begun before then plays on (the two overlap as one move), and
        // none can begin once it is seen.
        assert!(
            !(4.0..30.0).contains(&since_drift),
            "{name} at {from:?}: {since_drift} s after a drift"
        );
        seen_early += usize::from(since_drift < 4.0);
    }
    assert!(seen_early * 3 < shifts.len(), "{shifts:?}");
    // The breath alone holds off nothing.
    let breathing: fn(Duration) -> Asked = |at| Asked {
        expression: Some([
            (1.0 - (at.as_secs_f32() / 5.2 * std::f32::consts::TAU).cos()) / 2.0 * -20.0,
            0.0,
            0.0,
        ]),
        ..Asked::default()
    };
    let (_, alone) = shifts_at_rest(true, 20, Mood::Resting, 100, None, None);
    let (_, breathed) = shifts_at_rest(true, 20, Mood::Resting, 100, None, Some(breathing));
    assert_eq!(breathed.len(), alone.len(), "{breathed:?} {alone:?}");
}

/// Spoken to in the middle of a shift, it lets the shift go at once.
#[test]
fn spoken_to_in_the_middle_of_a_shift_it_lets_it_go_at_once() {
    let (_, shifts) = shifts_at_rest(true, 5, Mood::Resting, 100, None, None);
    let (from, _, _) = shifts[0];
    let again = from + Duration::from_secs(1);
    let (mut lamp, mut clock) = folded(again + Duration::from_secs(10));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mut seen: Vec<(Duration, Option<&'static str>)> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap(),
        Some(HOME),
        Some(standing(100, 3_600).idling(true).seeded(5)),
        None,
        move || {
            let at = time.get();
            Some(if at < Duration::from_secs(2) || at >= again {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            })
        },
        Asked::default,
        |glimpse| seen.push((watched.get(), glimpse.gesture)),
    );
    assert_eq!(report.idles, 1);
    let last = seen.iter().rfind(|step| step.1.is_some()).unwrap().0;
    assert!(last >= from && last < again + TICK * 5, "{last:?}");
}

#[test]
fn it_stands_up_for_somebody_in_front_of_it_and_stays_up_while_they_are_there() {
    // Nobody speaks. A face is in front of the lamp from two seconds to
    // twenty, seen six times a second, and then gone.
    let company = |from: u64, until: u64| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(34));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let watched = clock.time.clone();
        let mut last = Duration::ZERO;
        let mut stood: Vec<(Duration, f32)> = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 5)),
            Some(Looking::new([342, 200], [250, 120]).unwrap()),
            || Some((Mood::Resting, 0)),
            move || {
                let now = time.get();
                if now.saturating_sub(last) < Duration::from_millis(150) {
                    return Asked::default();
                }
                last = now;
                let there = (from..until).contains(&now.as_secs());
                Asked {
                    toward: None,
                    seen: Some(Seen {
                        face: there.then_some(crate::gaze::Sight {
                            x: 0.0,
                            y: 0.0,
                            size: 0.2,
                            turned: 0.0,
                        }),
                    }),
                    gesture: None,
                    expression: None,
                    called: false,
                    still: false,
                    paused: false,
                    stand_share: None,
                    pose: None,
                    unplug: false,
                    held_by_test: false,
                    missed_by_test: 0,
                    held: false,
                    aim: None,
                    limp: false,
                    unseat: false,
                    aim_from_home: false,
                    asleep: false,
                    woken: false,
                    replace: false,
                    lively: false,
                    energy: 0,
                    present: false,
                    quiet: false,
                }
            },
            |glimpse| stood.push((watched.get(), glimpse.stand)),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        stood
    };
    let stood = company(2, 20);
    let at = |seconds: u64| {
        stood
            .iter()
            .rfind(|step| step.0 <= Duration::from_secs(seconds))
            .unwrap()
            .1
    };
    // Folded until a second after the face appeared, standing by eight
    // seconds, still standing while it is there, and through the five
    // seconds it stays awake after; folded again after that.
    assert_eq!(at(2), 0.0);
    assert_eq!(at(9), 1.0);
    assert_eq!(at(19), 1.0);
    assert_eq!(at(24), 1.0);
    assert_eq!(at(33), 0.0);
    // A face for half a second, somebody walking past, wakes nothing.
    let passed = company(2, 2);
    assert!(passed.iter().all(|step| step.1 == 0.0));
}

/// Paused while somebody is still in front of it, a standing lamp sees
/// nobody from then on and folds once its awake time runs out.
#[test]
fn paused_with_somebody_still_in_front_of_it_a_standing_lamp_folds() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(34));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mut last = Duration::ZERO;
    let mut stood: Vec<(Duration, f32)> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 5)),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        || Some((Mood::Resting, 0)),
        move || {
            let now = time.get();
            if now.saturating_sub(last) < Duration::from_millis(150) {
                return Asked::default();
            }
            last = now;
            // A face from two seconds on, all the way; paused at twelve.
            if now >= Duration::from_secs(12) {
                return Asked::PAUSED;
            }
            Asked {
                toward: None,
                seen: Some(Seen {
                    face: (now >= Duration::from_secs(2)).then_some(crate::gaze::Sight {
                        x: 0.0,
                        y: 0.0,
                        size: 0.2,
                        turned: 0.0,
                    }),
                }),
                gesture: None,
                expression: None,
                called: false,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                unseat: false,
                aim_from_home: false,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| stood.push((watched.get(), glimpse.stand)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |seconds: u64| {
        stood
            .iter()
            .rfind(|step| step.0 <= Duration::from_secs(seconds))
            .unwrap()
            .1
    };
    assert_eq!(at(11), 1.0);
    assert_eq!(at(33), 0.0);
}

/// Put to sleep by a hand on its head (#1362) with somebody in front of it
/// and a long awake time, a standing lamp folds at once, not when its awake
/// time runs out: the slow fold is the sleep a person sees. Asked to listen
/// once it is awake again, it stands back up: the lift.
#[test]
fn put_to_sleep_by_the_head_with_somebody_in_front_of_it_a_standing_lamp_folds_now() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(44));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let moods = clock.time.clone();
    let watched = clock.time.clone();
    let mut last = Duration::ZERO;
    let mut stood: Vec<(Duration, f32)> = Vec::new();
    let asleep = Duration::from_secs(12)..Duration::from_secs(30);
    let sleeping = asleep.clone();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        // Awake for 90 s after the last mood or face, as the product.
        Some(standing(100, 90)),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        // Listening once woken, as the voice is after the tap.
        move || {
            let now = moods.get();
            Some(
                if now >= sleeping.end && now < sleeping.end + Duration::from_secs(2) {
                    (Mood::Listening, 0)
                } else {
                    (Mood::Resting, 0)
                },
            )
        },
        move || {
            let now = time.get();
            if now.saturating_sub(last) < Duration::from_millis(150) {
                return Asked::default();
            }
            last = now;
            // A face from two seconds on, all the way; asleep from twelve
            // to thirty.
            if asleep.contains(&now) {
                return Asked::ASLEEP;
            }
            Asked {
                toward: None,
                seen: Some(Seen {
                    face: (now >= Duration::from_secs(2)).then_some(crate::gaze::Sight {
                        x: 0.0,
                        y: 0.0,
                        size: 0.2,
                        turned: 0.0,
                    }),
                }),
                gesture: None,
                expression: None,
                called: false,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                asleep: false,
                woken: false,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                unseat: false,
                aim_from_home: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| stood.push((watched.get(), glimpse.stand)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |seconds: u64| {
        stood
            .iter()
            .rfind(|step| step.0 <= Duration::from_secs(seconds))
            .unwrap()
            .1
    };
    assert_eq!(at(11), 1.0);
    // Folding from the hold on, and down within its four seconds and a
    // little settling, with the face still there.
    assert!(at(13) < 1.0, "{}", at(13));
    assert_eq!(at(20), 0.0);
    assert_eq!(at(29), 0.0);
    // Woken and spoken to: up again.
    assert_eq!(at(38), 1.0);
}

/// Told to take hold: what would refuse it for want of torque is given
/// torque, each joint's goal first set to where it is. Without the switch
/// such a lamp is refused as before (see the test of a lamp that is not as
/// expected) and nothing is written.
#[test]
fn a_joint_found_without_torque_is_given_it_goal_first_and_does_not_move() {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(&goal_write(Joint::WristPitch, 2_000)),
        "ffff0505032ad007f1"
    );
    assert_eq!(hex(&torque_write(Joint::WristPitch, 1)), "ffff0504032801ca");
    let holding = Limits {
        torque_on: true,
        ..Limits::FOLDED
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.may_take_hold = true;
    // As on lamp-52e6 after its old runtime stopped: torque off, and each
    // goal some way from where the joint is.
    for (index, stale) in [(PITCH, 2_025), (ROLL, 2_014), (YAW, 2_033)] {
        lamp.servos[index].torque = 0;
        lamp.servos[index].goal = stale;
    }
    let found = lamp.servos.map(|servo| servo.position);
    let report = run(
        &mut lamp,
        &mut clock,
        holding,
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_writes, 3);
    assert_eq!(
        report.torque_given,
        vec!["wrist_pitch", "wrist_roll", "base_yaw"]
    );
    // Goal, then torque, for each in turn, before anything else.
    let goal = |value: u16| value.to_le_bytes().to_vec();
    assert_eq!(
        lamp.registers[..6],
        [
            (5, 42, goal(2_000)),
            (5, 40, vec![1]),
            (4, 42, goal(2_044)),
            (4, 40, vec![1]),
            (1, 42, goal(2_015)),
            (1, 40, vec![1]),
        ]
    );
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
    assert_eq!(lamp.servos.map(|servo| servo.position), found);
}

/// A servo just given power that does not answer its first writes is
/// written again, a little later, and the lamp is taken hold of as if it
/// had answered at once; one that never answers still ends the run.
#[test]
fn a_joint_that_does_not_answer_its_first_writes_is_taken_hold_of_a_little_later() {
    let holding = Limits {
        torque_on: true,
        ..Limits::FOLDED
    };
    let ran = |deaf: u8| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(6));
        lamp.may_take_hold = true;
        lamp.servos[ROLL].torque = 0;
        lamp.servos[ROLL].goal = 2_074;
        lamp.deaf = Some((ROLL, deaf));
        let report = run(
            &mut lamp,
            &mut clock,
            holding,
            None,
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        (report, lamp)
    };
    let (report, lamp) = ran(3);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_given, vec!["wrist_roll"]);
    let goal = |value: u16| value.to_le_bytes().to_vec();
    assert_eq!(
        lamp.registers[..2],
        [(4, 42, goal(2_044)), (4, 40, vec![1])]
    );
    assert_eq!(lamp.servos[ROLL].torque, 1);
    let (report, _) = ran(u8::MAX);
    assert_eq!(
        report.stop,
        Stop::Bus {
            detail: "taking hold: wrist_roll did not acknowledge a write".into()
        },
        "{report:?}"
    );
}

/// A goal that was not taken shows as a joint that moves when its torque
/// comes on: the run ends there, naming it, with its goal where it went.
#[test]
fn a_joint_that_moves_when_its_torque_comes_on_ends_the_run() {
    let holding = Limits {
        torque_on: true,
        ..Limits::FOLDED
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.may_take_hold = true;
    lamp.servos[ROLL].torque = 0;
    lamp.servos[ROLL].goal = 2_074;
    lamp.drops_goal = Some(ROLL);
    let report = run(
        &mut lamp,
        &mut clock,
        holding,
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(
        report.stop,
        Stop::Refused {
            why: "wrist_roll moved 30 counts when its torque came on".into()
        }
    );
    assert!(!report.moved && lamp.goals.is_empty());
    // Goal, torque, and the goal that stops it pushing; nothing else.
    let goal = |value: u16| value.to_le_bytes().to_vec();
    assert_eq!(
        lamp.registers,
        [(4, 42, goal(2_044)), (4, 40, vec![1]), (4, 42, goal(2_074))]
    );
    assert_eq!(lamp.servos[ROLL].goal, 2_074);
}

/// The shoulder and the elbow are taken hold of only on a lamp that may
/// stand; on any other they are never written.
#[test]
fn the_arm_is_taken_hold_of_only_on_a_lamp_that_may_stand() {
    let holding = Limits {
        torque_on: true,
        ..Limits::FOLDED
    };
    let without_torque = || {
        let (mut lamp, clock) = folded(Duration::from_secs(1));
        lamp.may_take_hold = true;
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        lamp.servos[1].torque = 0;
        lamp.servos[1].goal = 2_070;
        lamp.servos[2].torque = 0;
        lamp.servos[2].goal = 2_022;
        (lamp, clock)
    };

    let (mut lamp, mut clock) = without_torque();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        holding,
        Some(HOME),
        Some(standing(100, 5)),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.standing.is_some(), "{report:?}");
    assert_eq!(report.torque_given, vec!["base_pitch", "elbow_pitch"]);
    let goal = |value: u16| value.to_le_bytes().to_vec();
    assert_eq!(
        lamp.registers[..4],
        [
            (2, 42, goal(2_050)),
            (2, 40, vec![1]),
            (3, 42, goal(2_047)),
            (3, 40, vec![1]),
        ]
    );
    assert_eq!(
        (lamp.servos[1].position, lamp.servos[2].position),
        (2_050.0, 2_047.0)
    );

    let (mut lamp, mut clock) = without_torque();
    let report = run(
        &mut lamp,
        &mut clock,
        holding,
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_writes, 0);
    assert!(lamp.registers.iter().all(|(id, _, _)| *id != 2 && *id != 3));
}

/// The folded limits with waking on.
fn waking() -> Limits {
    Limits {
        wake: true,
        ..Limits::FOLDED
    }
}

/// The goals a joint was written, every write in order.
fn goals_of(lamp: &Lamp, joint: Joint) -> Vec<u16> {
    lamp.goals
        .iter()
        .map(|write| goal_of(write, joint))
        .collect()
}

#[test]
fn a_head_found_pressed_on_the_base_rises_out_of_it_slowly_and_then_runs() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.servos[PITCH].position = 2_095.0;
    lamp.servos[PITCH].goal = 2_095;
    let mut first = None;
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |glimpse| {
            first.get_or_insert(glimpse.positions);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let woke = report.woke.unwrap();
    assert_eq!(woke.joints, vec!["wrist_pitch"]);
    assert_eq!((woke.from, woke.to), (vec![2_095], vec![2_000]));
    // A stir of 24 counts, a second's pause and the rest of the 95, each
    // eased at 20 counts a second at most: a little over eight seconds.
    assert!((8.0..9.0).contains(&woke.seconds), "{}", woke.seconds);
    // It ran once it was up, inside its window.
    let first = first.unwrap();
    assert!((1_760..=2_020).contains(&first[0]), "{first:?}");
    // Never toward the base, and never more than a count a write.
    let pitch = goals_of(&lamp, Joint::WristPitch);
    assert_eq!(pitch[0], 2_094);
    let risen = pitch.iter().position(|goal| *goal == 2_000).unwrap();
    assert!(
        pitch[..=risen]
            .windows(2)
            .all(|two| two[1] <= two[0] && two[0] - two[1] <= 1)
    );
    assert!(
        pitch[risen..].iter().all(|goal| *goal <= 2_030),
        "{pitch:?}"
    );

    // Without waking, the same lamp is refused as it always was.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[PITCH].position = 2_095.0;
    let report = run(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        || None,
        |_| {},
    );
    assert_eq!(
        report.stop,
        Stop::Refused {
            why: "head pitch 2095 is outside 1760..=2020".into()
        }
    );
    assert!(lamp.nothing_was_written() && report.woke.is_none());

    // Waking needs a home it was given: without one, where it is found is home.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[PITCH].position = 2_095.0;
    let report = run(&mut lamp, &mut clock, waking(), None, || None, |_| {});
    assert!(matches!(report.stop, Stop::Refused { .. }), "{report:?}");
    assert!(lamp.nothing_was_written());
}

/// lamp-0c89 (#1682): rested at pitch 1755, under its window, held with
/// torque on, its arm where its person confirmed it folded (2057, 2056).
fn held_at_1755(arm: [u16; 2], folded_arm: Option<[u16; 2]>) -> (Lamp, BodyReport) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[PITCH].position = 1_755.0;
    lamp.servos[PITCH].goal = 1_755;
    for (index, counts) in [1, 2].into_iter().zip(arm) {
        lamp.servos[index].position = f32::from(counts);
        lamp.servos[index].goal = counts;
    }
    let let_go = Limits {
        let_go_at_stop: true,
        let_go_folded_arm: folded_arm,
        ..Limits::FOLDED
    };
    let report = run(&mut lamp, &mut clock, let_go, None, || None, |_| {});
    (lamp, report)
}

/// #2396, a seated lamp (no --stand) resting on its stop at 1755 with the
/// measured --home 1760: woken (pai-body's default), its head is brought
/// home and it runs; with --wake off its start refuses the live 1755.
#[test]
fn a_seated_lamp_at_1755_with_home_1760_wakes_home_and_without_waking_is_refused() {
    let at_1755 = |limits: Limits| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.servos[PITCH].position = 1_755.0;
        lamp.servos[PITCH].goal = 1_755;
        let home = [1_760, HOME[1], HOME[2]];
        run(&mut lamp, &mut clock, limits, Some(home), || None, |_| {})
    };
    let woken = at_1755(waking());
    assert_eq!(woken.stop, Stop::Cancelled, "{woken:?}");
    assert_eq!(woken.woke.unwrap().to[0], 1_760);
    assert_eq!(
        at_1755(Limits::FOLDED).stop,
        Stop::Refused {
            why: "head pitch 1755 is outside 1760..=2020".into()
        }
    );
}

/// A let-go run outside the window, its arm at the folded counts given,
/// is let go: torque off on all five, no goal, until asked to stop.
#[test]
fn a_let_go_run_outside_the_window_with_its_arm_folded_writes_torque_off_only() {
    let (lamp, report) = held_at_1755([2_057, 2_056], Some([2_057, 2_056]));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.let_go_at_stop && report.let_go_outside_window.is_some());
    assert!(lamp.goals.is_empty() && report.goal_writes == 0);
    let off: Vec<_> = (1..=5).map(|id| (id, 40, vec![0])).collect();
    assert_eq!(lamp.registers, off);
    assert!(lamp.servos.iter().all(|servo| servo.torque == 0));
}

/// The same with its arm standing, or with no folded counts given, is
/// refused as before, nothing written: nothing standing falls.
#[test]
fn a_let_go_run_outside_the_window_standing_or_without_folded_counts_is_refused() {
    for (arm, folded_arm) in [
        ([2_657, 2_602], Some([2_057, 2_056])),
        ([2_057, 2_056], None),
    ] {
        let (lamp, report) = held_at_1755(arm, folded_arm);
        assert_eq!(
            report.stop,
            Stop::Refused {
                why: "head pitch 1755 is outside 1760..=2020".into()
            },
            "{arm:?} {folded_arm:?}"
        );
        assert!(lamp.nothing_was_written() && report.let_go_outside_window.is_none());
    }
}

/// Every other run outside the window is refused, nothing written: one
/// with a home, or with --torque on, though it lets go at the stop.
#[test]
fn a_run_that_is_not_only_a_let_go_outside_the_window_is_still_refused() {
    for (home, torque_on) in [(Some(HOME), false), (None, true)] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(2));
        lamp.servos[PITCH].position = 1_755.0;
        lamp.servos[PITCH].goal = 1_755;
        let limits = Limits {
            let_go_at_stop: true,
            torque_on,
            ..Limits::FOLDED
        };
        let report = run(&mut lamp, &mut clock, limits, home, || None, |_| {});
        assert_eq!(
            report.stop,
            Stop::Refused {
                why: "head pitch 1755 is outside 1760..=2020".into()
            }
        );
        assert!(lamp.nothing_was_written() && report.let_go_outside_window.is_none());
    }
}

#[test]
fn a_base_turned_300_counts_comes_home_without_moving_away_or_faster_than_waking() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(28));
    lamp.servos[YAW].position = 2_315.0;
    lamp.servos[YAW].goal = 2_315;
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let woke = report.woke.unwrap();
    assert_eq!(woke.joints, vec!["base_yaw"]);
    // 1.8 s of stir, a second, then 276 counts eased at 20 a second at most.
    assert!((23.0..24.5).contains(&woke.seconds), "{}", woke.seconds);
    let yaw = goals_of(&lamp, Joint::BaseYaw);
    assert!(
        yaw.windows(2)
            .all(|two| two[1] <= two[0] && two[0] - two[1] <= 1)
    );
    assert!(yaw.iter().all(|goal| (2_015..2_315).contains(goal)));
    assert_eq!(lamp.servos[YAW].goal, 2_015);
    // The others were never asked to move.
    assert!(
        goals_of(&lamp, Joint::WristRoll)
            .iter()
            .all(|goal| *goal == 2_044)
    );

    // The way itself, step by step: never away from home and never over
    // the wake's speed.
    let (from, to) = ([2_000, 2_044, 2_315], [2_000, 2_044, 2_015]);
    let mut was = wake_pose(from, to, 0.0, WAKE_SPEED).0;
    assert_eq!(was, [2_000.0, 2_044.0, 2_315.0]);
    let mut elapsed = 0.0f32;
    loop {
        elapsed += TICK.as_secs_f32();
        let (now, over) = wake_pose(from, to, elapsed, WAKE_SPEED);
        let moved = was[2] - now[2];
        assert!((0.0..=WAKE_SPEED * TICK.as_secs_f32() + 0.001).contains(&moved));
        assert_eq!(&now[..2], &[2_000.0, 2_044.0]);
        was = now;
        if over {
            break;
        }
    }
    assert_eq!(was[2], 2_015.0);
}

#[test]
fn a_head_slumped_on_the_base_lifts_before_the_base_turns() {
    // As lamp-52e6 on 2026-10-16: the head on its own base and the base
    // turned, both to wake. The base must not drag the head across it.
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    lamp.servos[PITCH].position = 2_095.0;
    lamp.servos[PITCH].goal = 2_095;
    lamp.servos[YAW].position = 2_115.0;
    lamp.servos[YAW].goal = 2_115;
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let woke = report.woke.unwrap();
    assert_eq!(woke.joints, vec!["wrist_pitch", "base_yaw"]);
    let (pitch, yaw) = (
        goals_of(&lamp, Joint::WristPitch),
        goals_of(&lamp, Joint::BaseYaw),
    );
    let lifted = pitch.iter().position(|goal| *goal == 2_000).unwrap();
    let turned = yaw.iter().position(|goal| *goal != 2_115).unwrap();
    assert!(
        lifted < turned,
        "pitch home at {lifted}, yaw moved at {turned}"
    );
    assert_eq!(lamp.servos[YAW].goal, 2_015);
}

#[test]
fn a_joint_beyond_what_waking_brings_back_is_refused() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[YAW].position = 2_465.0;
    lamp.servos[YAW].goal = 2_465;
    let report = run(&mut lamp, &mut clock, waking(), Some(HOME), || None, |_| {});
    assert_eq!(
        report.stop,
        Stop::Refused {
            why: "base_yaw is 450 counts from its home, more than waking brings back (400)".into()
        }
    );
    assert!(lamp.nothing_was_written());
}

/// The elbow's old overload flag (`folded`'s 0x20) stands against folding
/// an arm found off its way (#5693): nothing is written to the arm, and the
/// lamp runs folded and says why.
#[test]
fn an_arm_found_off_its_way_with_a_flagged_elbow_is_not_folded_and_the_lamp_runs_folded() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[1].position = 2_650.0;
    lamp.servos[1].goal = 2_650;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        Some(standing(100, 60)),
        || Some((Mood::Listening, 120)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.standing, None);
    assert!(
        report
            .standing_refused
            .unwrap()
            .ends_with("; it is not folded: elbow_pitch status is 0x20")
    );
    // Not a goal to the arm, and nothing to wake.
    assert!(lamp.goals.iter().all(|write| write.len() == 3));
    assert!(report.woke.is_none());
}

/// #6834: a customer lamp's body ran, moved its head and never stood, and
/// the only why was in a report nobody read. A run that will not stand says
/// on the body's diagnostic what the owner can do, as a let-go body's ask
/// (`crate::ask::asks`, said aloud once by the voice), and says the same
/// line on every step of the run, so it is one ask, never a new one each
/// report.
#[test]
fn a_run_that_will_not_stand_asks_the_owner_once_why() {
    let off_way = "My arm isn't folded all the way down, so I won't stand up. Please fold it down gently, then unplug me and plug me back in.";
    let fault = "Something in my arm isn't right, so I won't stand up. Please unplug me and plug me back in.";
    let warm =
        "My arm is too warm to stand up. Once it has cooled, please unplug me and plug me back in.";
    let no_home = "I don't know where my resting place is, so I won't stand up. I need someone to set me up again.";
    let asked = |lamp: &mut Lamp,
                 clock: &mut Clock,
                 limits,
                 home,
                 news: &mut dyn FnMut() -> Option<(Mood, u8)>| {
        let mut asks = Vec::new();
        let report = run_standing(
            lamp,
            clock,
            limits,
            home,
            Some(standing(100, 60)),
            news,
            |glimpse| {
                let health = crate::bus_out::health(glimpse, 0, Standing::TEMPERATURE);
                let ask = crate::ask::asks(&health).map(str::to_owned);
                if asks.last() != Some(&ask) {
                    asks.push(ask);
                }
            },
        );
        assert_eq!(report.standing, None, "{report:?}");
        asks
    };

    // Its shoulder found off the way between folded and stood up.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[1].position = 2_650.0;
    lamp.servos[1].goal = 2_650;
    let asks = asked(&mut lamp, &mut clock, waking(), Some(HOME), &mut || {
        Some((Mood::Listening, 120))
    });
    assert_eq!(asks, [Some(off_way.to_owned())]);

    // An elbow whose flag stays when its torque goes off and on.
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.arm_moves = true;
    let mut news = script(&clock.time);
    let asks = asked(&mut lamp, &mut clock, Limits::FOLDED, Some(HOME), &mut news);
    assert_eq!(asks, [Some(fault.to_owned())]);

    // A shoulder with a flag other than overload.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[1].status = 0x01;
    let asks = asked(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        &mut || None,
    );
    assert_eq!(asks, [Some(fault.to_owned())]);

    // A shoulder already at the heat it stops at.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[1].temperature = Standing::TEMPERATURE;
    let asks = asked(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        &mut || None,
    );
    assert_eq!(asks, [Some(warm.to_owned())]);

    // No home: no telling folded from stood up.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    let asks = asked(&mut lamp, &mut clock, Limits::FOLDED, None, &mut || None);
    assert_eq!(asks, [Some(no_home.to_owned())]);

    // A lamp that may stand asks nothing.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[2].status = 0;
    let mut asks = Vec::new();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || None,
        |glimpse| {
            asks.push(
                crate::ask::asks(&crate::bus_out::health(glimpse, 0, Standing::TEMPERATURE))
                    .is_some(),
            )
        },
    );
    assert!(report.standing.is_some(), "{report:?}");
    assert!(!asks.is_empty() && asks.iter().all(|asks| !asks));
}

#[test]
fn waking_on_a_lamp_found_as_expected_writes_exactly_what_it_did_without() {
    let writes = |limits: Limits| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert!(report.woke.is_none());
        (lamp.goals, lamp.registers)
    };
    assert_eq!(writes(waking()), writes(Limits::FOLDED));
}

/// The folded limits with room to lift the head 100 counts, and a choice of
/// how it gives way.
fn giving_way(give_way: GiveWay) -> Limits {
    Limits {
        give_way: Some(give_way),
        ..Limits::folded_with(Tuning {
            reach: [100, 15, 30, 40],
            speed: 50,
            servo_speed: 150,
            servo_acceleration: 50,
        })
        .unwrap()
    }
}

/// Resting for six seconds, then listening.
fn rest_then_listen(time: &Rc<Cell<Duration>>) -> impl FnMut() -> Option<(Mood, u8)> + use<> {
    let time = time.clone();
    move || {
        Some(if time.get() < Duration::from_secs(6) {
            (Mood::Resting, 0)
        } else {
            (Mood::Listening, 100)
        })
    }
}

/// The time of a step, from its number.
fn clock_of(glimpse: &Glimpse) -> Duration {
    TICK * glimpse.step as u32
}

/// Told to stay, a bump that does not move the head, and a hand that moves
/// it for under a second, each give way and come back as without it.
#[test]
fn told_to_stay_a_short_push_still_gives_way_and_comes_back() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.strains = vec![(ms(1_200), ms(1_400), ROLL, 217)];
    let news = script(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            give_way: Some(GiveWay::Stay),
            ..Limits::FOLDED
        },
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.eased, report.kept_where_put), ([0, 1, 0], [0; 3]));
    let gave = seen.iter().position(|g| g.eased[1] == 1).unwrap();
    let held = seen[gave].goals[1];
    assert!(
        seen[gave + usize::from(EASE_STEPS)..]
            .iter()
            .any(|g| g.goals[1].abs_diff(held) >= 10),
        "it came back"
    );

    // A hand lifts the head 40 counts for half a second, while it listens.
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.hand = Some((ms(7_200), ms(7_700), PITCH, 1_920.0));
    lamp.strains = vec![(ms(7_200), ms(7_700), PITCH, 300)];
    let news = rest_then_listen(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Stay),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.eased, report.kept_where_put), ([1, 0, 0], [0; 3]));
    // Listening lifts it 40 counts; it is back near there once the hold is
    // over, and not where the hand had it, 40 counts further.
    let back = seen
        .iter()
        .rev()
        .find(|g| clock_of(g) < ms(11_900))
        .unwrap();
    assert!(back.goals[0].abs_diff(1_960) <= 12, "{back:?}");
    assert!(back.positions[0].abs_diff(1_960) <= 12, "{back:?}");
}

/// Told to stay, a hand that moves the head for a second and a half leaves
/// it there, and the next mood is laid from where it was put.
#[test]
fn told_to_stay_a_head_moved_by_hand_stays_and_the_next_mood_is_relative_to_it() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    // Lifted 30 counts, held there, let go.
    lamp.hand = Some((ms(1_500), ms(3_000), PITCH, 1_970.0));
    lamp.strains = vec![(ms(1_500), ms(3_000), PITCH, 300)];
    let news = rest_then_listen(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Stay),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [1, 0, 0]);
    assert_eq!(report.kept_where_put, [1, 0, 0]);
    // Let go, it stays where it was put while it rests.
    let resting: Vec<_> = seen
        .iter()
        .filter(|g| (ms(3_500)..ms(6_000)).contains(&clock_of(g)))
        .collect();
    assert!(
        resting.iter().all(|g| g.goals[0].abs_diff(1_970) <= 1),
        "{:?}",
        resting.iter().map(|g| g.goals[0]).collect::<Vec<_>>()
    );
    // Listening lifts it 40 counts from there, not from home, and on the way
    // no goal jumps.
    let listening = seen
        .iter()
        .rev()
        .find(|g| (ms(8_500)..ms(10_000)).contains(&clock_of(g)))
        .unwrap();
    assert!(listening.goals[0].abs_diff(1_930) <= 2, "{listening:?}");
    let after: Vec<_> = seen.iter().filter(|g| clock_of(g) > ms(3_500)).collect();
    assert!(
        after
            .windows(2)
            .all(|pair| pair[1].goals[0].abs_diff(pair[0].goals[0]) <= 2),
        "it jumped"
    );
    // Asked to stop, it goes home, not to where it was put.
    assert_eq!(lamp.servos[PITCH].goal, HOME[0]);
}

/// A light head: a hand that lifts it 40 counts reads only 120, under the
/// head's load bound of 240, as lamp-52e6's did. Told to stay, it stays
/// where it was put; told to come back, it comes back.
#[test]
fn a_light_head_lifted_by_hand_stays_when_told_to_and_comes_back_when_not() {
    let ms = Duration::from_millis;
    let ran = |give_way: GiveWay| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        // It reaches 1,920 in under half a second and is held there for
        // a second and a half.
        lamp.hand = Some((ms(1_500), ms(3_500), PITCH, 1_920.0));
        lamp.strains = vec![(ms(1_500), ms(3_500), PITCH, 120)];
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let report = run(
            &mut lamp,
            &mut clock,
            giving_way(give_way),
            None,
            news,
            |glimpse| seen.push(*glimpse),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        let after = *seen.iter().rev().find(|g| clock_of(g) < ms(7_900)).unwrap();
        (report, after)
    };
    let (report, after) = ran(GiveWay::Stay);
    assert_eq!(report.kept_where_put, [1, 0, 0], "{report:?}");
    assert!(after.goals[0].abs_diff(1_920) <= 6, "{after:?}");
    // Listening holds it at 1,960; the same hand, told to come back.
    let (report, after) = ran(GiveWay::Return);
    assert_eq!(report.kept_where_put, [0; 3], "{report:?}");
    assert!(after.goals[0].abs_diff(1_960) <= 6, "{after:?}");
}

/// lamp-52e6, 15 Oct, run 4: a hand lifts the head 60 counts; it gives way
/// as the push begins (that read 192 there), and the hand then holds it for
/// three seconds at a load of only 95, under every load bound, the head kept
/// 30 to 40 counts off the goal it is held at. Told to stay it stays
/// where it was put; told to come back it comes back; without the option
/// the same hand ends the run, as before.
#[test]
fn a_head_held_off_its_goal_by_a_hand_at_a_low_load_is_in_the_hand() {
    let ms = Duration::from_millis;
    let ran = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.hand = Some((ms(1_500), ms(4_500), PITCH, 1_900.0));
        lamp.strains = vec![
            (ms(1_500), ms(2_100), PITCH, 150),
            (ms(2_100), ms(4_500), PITCH, 95),
        ];
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let limits = Limits {
            give_way,
            ..giving_way(GiveWay::Return)
        };
        let report = run(&mut lamp, &mut clock, limits, None, news, |glimpse| {
            seen.push(*glimpse)
        });
        let after = *seen.iter().rev().find(|g| clock_of(g) < ms(9_900)).unwrap();
        (report, after)
    };
    let (report, after) = ran(Some(GiveWay::Stay));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.kept_where_put[0] >= 1, "{report:?}");
    assert!(after.goals[0].abs_diff(1_900) <= 8, "{after:?}");
    // Listening holds it at 1,960.
    let (report, after) = ran(Some(GiveWay::Return));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.kept_where_put, [0; 3], "{report:?}");
    assert!(after.goals[0].abs_diff(1_960) <= 6, "{after:?}");
    let (report, _) = ran(None);
    assert!(
        matches!(report.stop, Stop::Tracking { joint: 5, .. }),
        "{report:?}"
    );
}

/// #3925: a joint turning toward a goal that moved faster than it turns is
/// following, whether the gap shrinks or, while the goal ramps away, grows;
/// held still (its reading jittering), or turned away by a hand, it is not.
/// Step by step, as the loop calls it: (goal, position, steps off track).
#[test]
fn a_joint_turning_toward_its_goal_is_following_not_pushed() {
    let walk = |steps: &[(u16, u16, u8)]| {
        let (mut recent, mut seen) = ([0; FOLLOW_STEPS], 0);
        steps
            .iter()
            .map(|&(goal, position, off)| note_turn(&mut recent, &mut seen, goal, position, off))
            .collect::<Vec<_>>()
    };
    // lamp-52e6, 27 Oct, 01:26:22: the base's goal jumped from 2,025 to
    // 2,061, the base closing on it.
    let closing = walk(&[
        (2_025, 2_025, 0),
        (2_061, 2_025, 1),
        (2_061, 2_028, 2),
        (2_061, 2_031, 3),
        (2_061, 2_034, 4),
        (2_061, 2_037, 5),
        (2_061, 2_040, 6),
        (2_061, 2_043, 7),
    ]);
    assert!(closing.iter().all(|f| *f), "{closing:?}");
    // lamp-52e6, 28 Oct (8001): a goal ramping away faster than the base
    // gathers speed; the gap grows, the base turns toward it all the same.
    let ramping = walk(&[
        (1_991, 1_991, 0),
        (1_955, 1_989, 1),
        (1_920, 1_986, 2),
        (1_885, 1_982, 3),
        (1_850, 1_976, 4),
        (1_815, 1_968, 5),
        (1_780, 1_958, 6),
        (1_745, 1_946, 7),
    ]);
    assert!(ramping.iter().all(|f| *f), "{ramping:?}");
    // Caught partway and held, its reading jittering two counts back and
    // forth (the Reviewer-lead's P2): not following once the window holds
    // only the hold.
    let mut held = vec![(2_215, 2_015, 0), (2_215, 2_040, 1), (2_215, 2_070, 2)];
    for step in 0..10u8 {
        held.push((2_215, 2_095 + 2 * u16::from(step % 2), 3 + step));
    }
    let held = walk(&held);
    assert!(!held[3 + FOLLOW_STEPS + 1], "{held:?}");
    assert!(!held[held.len() - 1], "{held:?}");
    // Turned away from its goal by a hand: not following.
    let away = walk(&[
        (2_015, 2_015, 0),
        (2_015, 2_030, 1),
        (2_015, 2_045, 2),
        (2_015, 2_060, 3),
        (2_015, 2_075, 4),
        (2_015, 2_090, 5),
        (2_015, 2_105, 6),
        (2_015, 2_120, 7),
    ]);
    assert!(away[2..].iter().all(|f| !*f), "{away:?}");
}

/// lamp-06c1, 23 Oct: a head pitch that reads 124 to 136 at its own rest,
/// over `STALL_LOAD`, with nothing on it and its position unmoving all
/// night. Given way to a short push, it is let go after its ease and is
/// asked its moods again, not held for good.
#[test]
fn a_head_resting_still_at_its_own_load_over_100_is_let_go_after_its_ease() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.strains = vec![
        (ms(1_500), ms(2_000), PITCH, 300),
        (ms(0), ms(12_000), PITCH, 130),
    ];
    let news = rest_then_listen(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Return),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [1, 0, 0], "{report:?}");
    // Its ease of two seconds from the push's end, and a second more.
    let late: Vec<_> = seen.iter().filter(|g| clock_of(g) >= ms(5_000)).collect();
    assert!(
        late.iter().all(|g| !g.hand),
        "still held at {:?}",
        late.iter().rev().find(|g| g.hand).map(|g| clock_of(g))
    );
    // Listening, from six seconds, lifts it 40 counts.
    let listening = seen
        .iter()
        .rev()
        .find(|g| clock_of(g) < ms(11_900))
        .unwrap();
    assert!(listening.goals[0].abs_diff(1_960) <= 2, "{listening:?}");
}

/// lamp-06c1, 22 Oct: the head pitch never moved (1,765 in every sample)
/// while its goal wandered away from it, and its load rose with the gap (96
/// to 112, once 192, all under its bound of 240). It gave way as a joint
/// held off its goal does, where its goal was, not where it stood. Still
/// where it stood, it is let go after its ease and asked its moods again.
#[test]
fn a_head_that_never_moves_while_its_goal_wanders_off_is_let_go_after_its_ease() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    // The servo stays at 1,995 whatever its goal; listening asks 1,960.
    lamp.hand = Some((ms(0), ms(12_000), PITCH, 1_995.0));
    lamp.strains = vec![
        (ms(2_000), ms(2_100), PITCH, 192),
        (ms(0), ms(12_000), PITCH, 130),
    ];
    let news = || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Return),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[0] >= 1, "{report:?}");
    let first = seen.iter().find(|g| g.hand).map(clock_of).unwrap();
    // Let go within its ease and a second of giving way, and asked toward
    // listening's 1,960 again, not left at where it stands.
    let let_go = seen
        .iter()
        .filter(|g| clock_of(g) > first)
        .find(|g| !g.hand)
        .map(clock_of);
    assert!(
        let_go.is_some_and(|at| at <= first + ms(3_000)),
        "gave way at {first:?}, let go at {let_go:?}"
    );
    assert!(
        seen.iter()
            .filter(|g| clock_of(g) > let_go.unwrap())
            .any(|g| g.goals[0] + 15 < 1_995),
        "never asked its moods again"
    );
}

/// The same head, pressed past its bound of 240 for a tenth of a second
/// while it rests at 130: that brief press is no hand left on it, and the
/// distance from the goal it first gave at is not pressure. Still let go
/// within its ease (reviewer-two, #3308).
#[test]
fn a_head_that_never_moves_pressed_briefly_past_its_bound_is_let_go_after_its_ease() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    // The servo stays at 1,995 whatever its goal; listening asks 1,960.
    lamp.hand = Some((ms(0), ms(12_000), PITCH, 1_995.0));
    lamp.strains = vec![
        (ms(2_000), ms(2_100), PITCH, 192),
        (ms(2_300), ms(2_400), PITCH, 300),
        (ms(0), ms(12_000), PITCH, 130),
    ];
    let news = || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Return),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[0] >= 1, "{report:?}");
    let first = seen.iter().find(|g| g.hand).map(clock_of).unwrap();
    // Let go within its ease and a second of giving way, and asked toward
    // listening's 1,960 again, not left at where it stands.
    let let_go = seen
        .iter()
        .filter(|g| clock_of(g) > first)
        .find(|g| !g.hand)
        .map(clock_of);
    assert!(
        let_go.is_some_and(|at| at <= first + ms(3_000)),
        "gave way at {first:?}, let go at {let_go:?}"
    );
    assert!(
        seen.iter()
            .filter(|g| clock_of(g) > let_go.unwrap())
            .any(|g| g.goals[0] + 15 < 1_995),
        "never asked its moods again"
    );
}

/// What keeps a joint held over its own resting load: a hand that moved it
/// 40 counts and holds it there at 120, or one pressing past the head's
/// bound of 240 without moving it. Either keeps it held for as long as it
/// stays.
#[test]
fn a_head_moved_and_held_or_pressed_past_its_bound_stays_held_while_the_hand_does() {
    let ms = Duration::from_millis;
    let ran = |moved: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        if moved {
            lamp.hand = Some((ms(1_500), ms(10_000), PITCH, f32::from(HOME[0]) + 40.0));
            lamp.strains = vec![(ms(1_500), ms(10_000), PITCH, 120)];
        } else {
            lamp.strains = vec![(ms(1_500), ms(10_000), PITCH, 300)];
        }
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let report = run(
            &mut lamp,
            &mut clock,
            giving_way(GiveWay::Return),
            None,
            news,
            |glimpse| seen.push(*glimpse),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert!(report.eased[0] >= 1, "{report:?}");
        let let_go = seen
            .iter()
            .filter(|g| (ms(3_000)..ms(10_000)).contains(&clock_of(g)))
            .find(|g| !g.hand)
            .map(clock_of);
        assert_eq!(let_go, None, "moved {moved}");
    };
    ran(true);
    ran(false);
}

/// #5196, lamp-06c1: a head whose pitch reads 130 at its own rest, moved 40
/// counts by a hand that then lets go and leaves it there, nothing on it
/// after. Its own weight there is over `STALL_LOAD`, and away from where its
/// hold began that alone renewed the hold on every step: held, and said a
/// hand on `body/hand`, until pai-body was restarted. Those readings are a
/// hand holding it still too, so a push is never said without end: held
/// still for `HAND_STILL_STEPS` it is let go within its ease.
#[test]
fn a_head_moved_by_a_hand_then_left_at_its_own_load_over_100_is_let_go() {
    let ms = Duration::from_millis;
    for limp in [false, true] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(40));
        lamp.hand = Some((ms(1_500), ms(4_000), PITCH, f32::from(HOME[0]) - 40.0));
        lamp.strains = vec![
            (ms(1_500), ms(2_000), PITCH, 300),
            (ms(0), ms(40_000), PITCH, 130),
        ];
        let news = || Some((Mood::Resting, 0));
        let mut seen = Vec::new();
        let report = run(
            &mut lamp,
            &mut clock,
            Limits {
                limp,
                ..giving_way(GiveWay::Return)
            },
            None,
            news,
            |glimpse| seen.push(*glimpse),
        );
        assert_eq!(report.stop, Stop::Cancelled, "limp {limp}: {report:?}");
        assert!(report.eased[0] >= 1, "limp {limp}: {report:?}");
        assert!(
            seen.iter()
                .any(|g| g.hand && (ms(1_500)..ms(4_000)).contains(&clock_of(g))),
            "limp {limp}: the hand was never said"
        );
        // Still from two seconds: twenty seconds held still, its ease of two
        // and a second more, and it is no longer said, nor held.
        let late: Vec<_> = seen.iter().filter(|g| clock_of(g) >= ms(25_000)).collect();
        assert!(!late.is_empty());
        assert!(
            late.iter().all(|g| !g.hand),
            "limp {limp}: still said a hand at {:?}",
            late.iter().rev().find(|g| g.hand).map(|g| clock_of(g))
        );
    }
}

/// A hand that takes the head past its reach leaves it at the edge of it.
#[test]
fn told_to_stay_a_head_pushed_past_its_reach_is_kept_at_the_edge() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    // 150 counts up where the reach is 100.
    lamp.hand = Some((ms(1_500), ms(3_000), PITCH, 1_850.0));
    lamp.strains = vec![(ms(1_500), ms(3_000), PITCH, 300)];
    let news = rest_then_listen(&clock.time);
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Stay),
        None,
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.kept_where_put[0], 1, "{report:?}");
    assert!(
        lamp.goals
            .iter()
            .all(|write| goal_of(write, Joint::WristPitch) >= 1_900)
    );
    let rested = seen.iter().find(|g| clock_of(g) >= ms(5_500)).unwrap();
    assert_eq!(rested.goals[0], 1_900, "{rested:?}");
    assert!(rested.positions[0].abs_diff(1_900) <= 1, "{rested:?}");
}

/// Told to come back, a hand that tilts the head and holds it there for
/// three seconds, past where it first gave way, does not end the run: it
/// gives way again where the hand has it, and comes back once let go. As on
/// lamp-52e6 on 2026-10-15, where the run ended on tracking 45 counts on.
#[test]
fn told_to_return_a_head_tilted_and_held_by_hand_gives_way_again_and_comes_back() {
    let ms = Duration::from_millis;
    let ran = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.hand = Some((ms(1_500), ms(4_500), ROLL, f32::from(HOME[1]) + 60.0));
        lamp.strains = vec![(ms(1_500), ms(4_500), ROLL, 240)];
        // Awake: a lamp at rest lies where it is whatever the option.
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let limits = Limits {
            give_way,
            ..giving_way(GiveWay::Return)
        };
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |glimpse| {
            seen.push(*glimpse)
        });
        (report, seen)
    };
    let (report, seen) = ran(Some(GiveWay::Return));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[1] >= 1, "{report:?}");
    assert_eq!(report.kept_where_put, [0; 3]);
    // Let go, it is back where it was before the hand, within what counts
    // as arrived (it gave way a few counts into the push), and not where
    // the hand had it, 35 counts on.
    let before = seen.iter().rev().find(|g| clock_of(g) < ms(1_500)).unwrap();
    let back = seen.iter().rev().find(|g| clock_of(g) < ms(9_900)).unwrap();
    assert!(back.goals[1].abs_diff(before.goals[1]) <= 6, "{back:?}");
    assert!(
        back.positions[1].abs_diff(before.positions[1]) <= 6,
        "{back:?}"
    );
    // Without the option it goes as before: the same hand ends the run.
    let (report, _) = ran(None);
    assert_ne!(report.stop, Stop::Cancelled, "{report:?}");
}

/// While a joint is held where a hand made it give way, each step says so
/// (`body/hand`); before the hand and once it is back, never.
#[test]
fn a_step_says_a_hand_while_a_joint_is_held_where_it_gave_way_and_never_without_one() {
    let ms = Duration::from_millis;
    let ran = |hand: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        if hand {
            lamp.hand = Some((ms(1_500), ms(4_500), YAW, f32::from(HOME[2]) + 40.0));
            lamp.strains = vec![(ms(1_500), ms(4_500), YAW, 120)];
        }
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        run(
            &mut lamp,
            &mut clock,
            giving_way(GiveWay::Return),
            Some(HOME),
            news,
            |glimpse| seen.push(*glimpse),
        );
        seen
    };
    let seen = ran(true);
    assert!(
        seen.iter()
            .filter(|g| clock_of(g) < ms(1_500))
            .all(|g| !g.hand)
    );
    assert!(
        seen.iter()
            .any(|g| g.hand && (ms(1_500)..ms(4_500)).contains(&clock_of(g)))
    );
    assert!(
        seen.iter()
            .filter(|g| clock_of(g) > ms(8_000))
            .all(|g| !g.hand)
    );
    assert!(ran(false).iter().all(|g| !g.hand));
}

/// lamp-06c1's head on 2026-10-23: resting, nobody at the lamp, it pushed
/// at its own rest for a moment (a load over its bound, without moving) and
/// gave way; held where it gave, it went on reading its own weight (124 to
/// 136, over the 100 a hand under its bound reads) and jittered a few counts,
/// and every step said a hand (`body/hand pushed`, 969 in 120 s). A joint
/// resting inside its band, whatever its rest and its resting load, never
/// says a hand. A real one, moving it or pressing past its bound, still does.
#[test]
fn a_resting_joint_jittering_inside_its_band_never_says_a_hand() {
    let ms = Duration::from_millis;
    // Pitch resting at `rest` counts from its default place, reading `load`
    // at rest; `push` is what else is done to it from 1 s to 3 s.
    let ran = |rest: f32, load: u16, push: Option<(f32, u16)>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        let at = lamp.servos[PITCH].position + rest;
        lamp.servos[PITCH].position = at;
        lamp.servos[PITCH].goal = at as u16;
        lamp.strains = match push {
            // Its own push at its rest, 300 ms, then its weight.
            None => vec![
                (ms(0), ms(1_000), PITCH, load),
                (ms(1_000), ms(1_300), PITCH, 300),
                (ms(1_300), ms(12_000), PITCH, load),
            ],
            Some((_, pressed)) => vec![
                (ms(0), ms(1_000), PITCH, load),
                (ms(1_000), ms(3_000), PITCH, pressed),
                (ms(3_000), ms(12_000), PITCH, load),
            ],
        };
        if let Some((by, _)) = push
            && by != 0.0
        {
            lamp.hand = Some((ms(1_000), ms(3_000), PITCH, at + by));
        }
        // Read a few counts either side of where it rests, every 100 ms,
        // unless a hand moves it.
        let moved = push.is_some_and(|(moved, _)| moved != 0.0);
        lamp.misreads = (0..if moved { 0 } else { 120u32 })
            .map(|tick| {
                let by = [3, -3, 2, -1, 0, -2][tick as usize % 6];
                (ms(u64::from(tick) * 100), PITCH, (at as i32 + by) as u16, 1)
            })
            .collect();
        let mut seen = Vec::new();
        let report = run(
            &mut lamp,
            &mut clock,
            Limits {
                limp: true,
                ..giving_way(GiveWay::Return)
            },
            None,
            || Some((Mood::Resting, 0)),
            |glimpse| seen.push(*glimpse),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (report, seen)
    };
    for rest in [0.0, 12.0, -14.0] {
        for load in [130, 68, 160] {
            let (report, seen) = ran(rest, load, None);
            // It did give way to its own push, and is held where it gave.
            assert!(report.eased[0] >= 1, "{rest} {load} {report:?}");
            let said: Vec<&Glimpse> = seen
                .iter()
                .filter(|g| clock_of(g) > ms(2_500) && g.hand)
                .collect();
            assert!(
                said.is_empty(),
                "rest {rest}, load {load}: {} steps said a hand, first {:?}",
                said.len(),
                said.first()
            );
        }
    }
    // A hand moving the head 40 counts, and one pressing it past its bound
    // without moving it, each still say a hand while they are on it.
    for push in [(-40.0, 130), (0.0, 300)] {
        let (_, seen) = ran(12.0, 130, Some(push));
        assert!(
            seen.iter()
                .any(|g| g.hand && (ms(1_000)..ms(3_000)).contains(&clock_of(g))),
            "{push:?}"
        );
    }
}

/// A hand that moves the head 40 counts and keeps it there, pressing
/// gently (130, under the head's bound), is a hand for as long as it stays:
/// re-held where it is each second, the head is still that far from where
/// it first gave, so every step of the hold says a hand, and none does once
/// the hand has gone and the hold has run out (held where it is, its goal
/// where it is, it reads next to nothing: lamp-06c1's pitch read 0 a count
/// off its goal).
#[test]
fn a_hand_holding_a_joint_off_where_it_gave_says_a_hand_until_it_lets_go() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    let at = lamp.servos[PITCH].position + 12.0;
    lamp.servos[PITCH].position = at;
    lamp.servos[PITCH].goal = at as u16;
    lamp.strains = vec![
        (ms(0), ms(1_000), PITCH, 130),
        (ms(1_000), ms(6_000), PITCH, 130),
    ];
    lamp.hand = Some((ms(1_000), ms(6_000), PITCH, at - 40.0));
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..giving_way(GiveWay::Return)
        },
        None,
        || Some((Mood::Resting, 0)),
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[0] >= 1, "{report:?}");
    let late: Vec<&Glimpse> = seen
        .iter()
        .filter(|g| (ms(2_500)..ms(6_000)).contains(&clock_of(g)))
        .collect();
    assert!(!late.is_empty());
    let dropped: Vec<Duration> = late
        .iter()
        .filter(|g| !g.hand)
        .map(|g| clock_of(g))
        .collect();
    assert!(
        dropped.is_empty(),
        "{} of {} steps in the hold said no hand, first at {:?}",
        dropped.len(),
        late.len(),
        dropped.first()
    );
    assert!(
        seen.iter()
            .filter(|g| clock_of(g) > ms(8_500))
            .all(|g| !g.hand),
        "a hand said after it let go"
    );
}

/// The release acceptance rule: once both load and displacement are gone,
/// the hand report clears within one control tick. This is a new reporting
/// requirement, not a claim about how long the earlier body kept a hand.
#[test]
fn stationary_pressure_clears_within_one_tick_after_load_and_displacement_clear() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(7));
    // Above pitch's ordinary bound, below its contact floor: no motion,
    // no physical hand displacement and no contact-floor slump. Releasing
    // the pressure restores the fixture's quiet load of 25 at the goal.
    lamp.strains = vec![(ms(1_500), ms(4_500), PITCH, 300)];
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let pressed: Vec<_> = seen
        .iter()
        .filter(|g| (ms(2_500)..ms(4_400)).contains(&clock_of(g)))
        .collect();
    assert!(!pressed.is_empty());
    assert!(
        pressed
            .iter()
            .all(|g| { g.loads[0] == 300 && g.positions[0] == g.goals[0] && g.hand }),
        "stationary pressure was not reported: {pressed:?}"
    );
    let first_pressed = seen.iter().position(|g| g.loads[0] == 300).unwrap();
    let quiet_at = seen
        .iter()
        .enumerate()
        .skip(first_pressed + 1)
        .find(|(_, g)| g.loads[0] == 25 && g.positions[0] == g.goals[0])
        .map(|(index, _)| index)
        .expect("the pressure never cleared at the pinned goal");
    let quiet = &seen[quiet_at..];
    assert!(
        quiet.len() >= 2,
        "no observation after the first quiet read"
    );
    assert_eq!(quiet[1].step, quiet[0].step + 1);
    // `Glimpse` may precede this step's hand decision. Allow that first
    // quiet row, then require every subsequent row to report no hand.
    assert!(
        quiet[1..]
            .iter()
            .all(|g| { g.loads[0] == 25 && g.positions[0] == g.goals[0] && !g.hand }),
        "hand outlasted the first quiet read by more than one tick: {:?}",
        quiet.iter().take(3).collect::<Vec<_>>()
    );
}

/// The hysteresis acceptance rule: a push admitted above the ordinary
/// bound remains a hand above half that bound, even without displacement.
/// This specifies the new retention rule, not the earlier body's policy.
#[test]
fn stationary_pressure_remains_a_hand_when_it_eases_above_half_the_bound() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    // Pitch's bound is 240. First qualify at 300, then hold at 130: below
    // entry but above retention at 120. Its position never leaves its goal.
    lamp.strains = vec![
        (ms(1_500), ms(3_000), PITCH, 300),
        (ms(3_000), ms(7_000), PITCH, 130),
    ];
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    for (from, until, load) in [(ms(2_000), ms(2_900), 300), (ms(5_000), ms(6_900), 130)] {
        let held: Vec<_> = seen
            .iter()
            .filter(|g| (from..until).contains(&clock_of(g)))
            .collect();
        assert!(!held.is_empty(), "no observations at load {load}");
        assert!(
            held.iter()
                .all(|g| g.loads[0] == load && g.positions[0] == g.goals[0] && g.hand),
            "stationary pressure at load {load} was not retained: {held:?}"
        );
    }
}

/// Once contact has pinned a joint, thirteen counts of displacement keep
/// its limp guard held even without load: above LIMP_LAG, below HAND_MOVED.
/// That continuing physical hold must not disappear from the hand report.
#[test]
fn a_pinned_pitch_held_thirteen_counts_away_still_says_a_hand_before_slump() {
    let ms = Duration::from_millis;
    let pressed = GLANCE_UNTIL;
    let moved = 13;
    let mut pinned_at = 0;
    let mut seen = Vec::new();
    let (report, _) = rest_glances_watched(
        |lamp, limits| {
            assert!(LIMP_LAG < moved && moved <= HAND_MOVED);
            limits.give_way = Some(GiveWay::Return);
            limits.limp = true;
            pinned_at = lamp.servos[PITCH].position.round() as u16;
            lamp.strains = vec![
                (pressed, pressed + ms(200), PITCH, 675),
                (pressed + ms(200), Duration::from_secs(16), PITCH, 0),
            ];
            // After contact stops it, a hand moves the real simulated
            // joint; this is not a changed goal or an injected misreading.
            lamp.hand = Some((
                pressed + ms(600),
                pressed + ms(2_500),
                PITCH,
                f32::from(pinned_at + moved),
            ));
        },
        vec![(GLANCE_FROM, pressed + ms(3_000), 0.0)],
        |at, glimpse| seen.push((at, *glimpse)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [1, 0, 0], "{report:?}");
    assert_eq!(report.released_by_hand, [1, 0, 0], "{report:?}");
    assert_eq!(report.released.len(), 1, "{report:?}");
    assert_eq!(report.released[0].joint, Joint::WristPitch.name());
    assert_eq!(report.released[0].load, 0, "the slump must be from lag");

    let first = seen.iter().find(|(_, g)| g.eased[0] == 1).unwrap();
    assert!(first.0 >= pressed && first.0 < pressed + ms(100));
    assert_eq!(first.1.positions[0], pinned_at);
    // Establish that contact itself was reported before the later move.
    let contact: Vec<_> = seen
        .iter()
        .filter(|(at, _)| (pressed + ms(100)..pressed + ms(180)).contains(at))
        .collect();
    assert!(!contact.is_empty());
    assert!(contact.iter().all(|(_, g)| {
        g.hand && g.eased == [1, 0, 0] && g.loads[0] == 675 && g.positions[0] == pinned_at
    }));

    // The initial load evidence is more than a second old. The real joint
    // remains held thirteen counts from the pinned goal until the slump.
    let window = pressed + ms(1_300)..pressed + ms(1_600);
    assert!(Duration::from_secs_f32(report.released[0].seconds) > window.end);
    let held: Vec<_> = seen.iter().filter(|(at, _)| window.contains(at)).collect();
    assert!(!held.is_empty(), "no held steps before the slump");
    for (_, g) in held {
        assert!(!g.limp && g.released == 0 && g.eased == [1, 0, 0], "{g:?}");
        assert_eq!(g.goals[0], pinned_at, "{g:?}");
        assert_eq!(g.positions[0], pinned_at + moved, "{g:?}");
        assert_eq!(g.loads[0], 0, "{g:?}");
        assert!(g.hand, "the continuing limp hold disappeared: {g:?}");
    }
}

/// A gentle hand that stays on the base is still said after the joint has
/// repeatedly adopted its position. Reporting must not time out while
/// the same physical push still holds it there under its load bound.
#[test]
fn a_sustained_gentle_push_is_said_until_the_hand_lets_go() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    let held_at = HOME[2] + 40;
    lamp.hand = Some((ms(1_500), ms(9_500), YAW, f32::from(held_at)));
    lamp.strains = vec![(ms(1_500), ms(9_500), YAW, 120)];
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Return),
        Some(HOME),
        || Some((Mood::Listening, 100)),
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[2] >= 1, "the push never gave way: {report:?}");
    // This window begins well after both the first give-way and the
    // subsequent one-second observations of the continuing hand.
    let held: Vec<_> = seen
        .iter()
        .filter(|g| (ms(5_000)..ms(9_400)).contains(&clock_of(g)))
        .collect();
    assert!(!held.is_empty());
    assert!(
        held.iter()
            .all(|g| g.positions[2] == held_at && g.loads[2] == 120),
        "the fixture did not maintain the physical push: {held:?}"
    );
    assert!(
        held.iter().all(|g| g.hand),
        "the continuing hand disappeared: {:?}",
        held.iter().find(|g| !g.hand)
    );
    let released: Vec<_> = seen
        .iter()
        .filter(|g| (ms(13_000)..ms(13_900)).contains(&clock_of(g)))
        .collect();
    assert!(!released.is_empty());
    assert!(released.iter().all(|g| !g.hand), "{released:?}");
}

/// Told to come back, a base turned by a hand gives way though it reads
/// under the load that ends a run (lamp-52e6's read 120 turned 38 counts),
/// and comes back once let go; without the option the run ends on
/// tracking, as before.
#[test]
fn told_to_return_a_base_turned_by_hand_under_its_load_gives_way_and_comes_back() {
    let ms = Duration::from_millis;
    let ran = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.hand = Some((ms(1_500), ms(4_500), YAW, f32::from(HOME[2]) + 40.0));
        lamp.strains = vec![(ms(1_500), ms(4_500), YAW, 120)];
        // Awake: a lamp at rest lies where it is whatever the option.
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let limits = Limits {
            give_way,
            ..giving_way(GiveWay::Return)
        };
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |glimpse| {
            seen.push(*glimpse)
        });
        (report, seen)
    };
    let (report, seen) = ran(Some(GiveWay::Return));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.eased[2] >= 1, "{report:?}");
    let before = seen.iter().rev().find(|g| clock_of(g) < ms(1_500)).unwrap();
    let back = seen.iter().rev().find(|g| clock_of(g) < ms(9_900)).unwrap();
    assert!(back.goals[2].abs_diff(before.goals[2]) <= 3, "{back:?}");
    assert!(
        back.positions[2].abs_diff(before.positions[2]) <= 6,
        "{back:?}"
    );
    let (report, _) = ran(None);
    assert!(
        matches!(report.stop, Stop::Tracking { joint: 1, .. }),
        "{report:?}"
    );
}

/// A head that pushes at a goal it does not reach, without moving, is told
/// to stop after a second and a half; without the option it goes on.
#[test]
fn a_joint_pushing_without_moving_is_told_to_stop_after_a_second_and_a_half() {
    let ran = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(6));
        // It stops 27 counts short of any goal, pushing at 130: past where
        // a joint that has arrived is let rest, short of a tracking stop.
        lamp.short = Some((PITCH, 27.0));
        lamp.strains = vec![(Duration::ZERO, Duration::from_secs(60), PITCH, 130)];
        let news = || Some((Mood::Listening, 100));
        let mut seen = Vec::new();
        let limits = Limits {
            give_way,
            ..giving_way(GiveWay::Return)
        };
        let report = run(&mut lamp, &mut clock, limits, None, news, |glimpse| {
            seen.push(*glimpse)
        });
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (report, seen)
    };
    let (report, seen) = ran(Some(GiveWay::Return));
    assert_eq!(report.stalls, [1, 0, 0, 0, 0]);
    // Pushing without moving from the step it came within six counts of
    // where it stops...
    let began = seen
        .iter()
        .position(|g| g.positions[0] <= 1_987 + STALL_SLACK)
        .unwrap();
    // ...to the step its goal became where it is.
    let stopped = seen
        .iter()
        .position(|g| g.goals[0] == g.positions[0] && g.stalls[0] == 1)
        .unwrap();
    let steps = stopped - began;
    assert!((75..=78).contains(&steps), "{steps}");
    // And it is not pushed at again while it listens.
    assert!(
        seen[stopped..]
            .iter()
            .filter(|g| clock_of(g) < Duration::from_secs(6))
            .all(|g| g.goals[0] == 1_987)
    );
    // Without the option it pushes for as long as it listens.
    let (report, seen) = ran(None);
    assert_eq!(report.stalls, [0; 5]);
    assert!(
        seen.iter()
            .filter(|g| (Duration::from_secs(3)..Duration::from_secs(6)).contains(&clock_of(g)))
            .all(|g| g.goals[0] == 1_960)
    );
}

/// A head whose lamp holds more than 100 to stand (lamp-75c9's, 140 short of
/// its goal) is told to stop pushing at the stall bound of 100, and not with
/// its lamp's own `--head-stall-load` over that; pushed past it, it is.
#[test]
fn a_head_that_holds_more_to_stand_keeps_pushing_under_its_own_stall_bound() {
    let ran = |head_stall_load: u16, load: u16| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(6));
        lamp.short = Some((PITCH, 27.0));
        // From a second on: a head found loaded over 170 is not started.
        lamp.strains = vec![(Duration::from_secs(1), Duration::from_secs(60), PITCH, load)];
        let news = || Some((Mood::Listening, 100));
        let limits = Limits {
            head_stall_load,
            ..giving_way(GiveWay::Return)
        };
        let report = run(&mut lamp, &mut clock, limits, None, news, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        report.stalls
    };
    assert_eq!(ran(STALL_LOAD, 140), [1, 0, 0, 0, 0]);
    assert_eq!(ran(HEAD_STALL_LOAD_MOST, 140), [0; 5]);
    assert_eq!(ran(HEAD_STALL_LOAD_MOST, 235), [1, 0, 0, 0, 0]);
}

/// A standing shoulder that rests short of its goal and is pushed well over
/// what it stands with is told to stop: its goal becomes where it is, and
/// torque is never written off.
#[test]
fn a_standing_shoulder_pushing_short_of_its_goal_is_told_to_stop_and_keeps_its_torque() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    // As lamp-52e6's did: 30 counts short of where it stands, at 150, its
    // own weight and not counted; then a hand pushes it at 400.
    lamp.short = Some((1, 30.0));
    lamp.strains = vec![
        (Duration::ZERO, Duration::from_secs(7), 1, 150),
        (Duration::from_secs(7), Duration::from_secs(60), 1, 400),
    ];
    let news = || Some((Mood::Listening, 100));
    let mut seen = Vec::new();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Stay),
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood && report.retreats.is_empty(), "{report:?}");
    assert_eq!(report.stalls, [0, 0, 0, 1, 0]);
    let held = seen.iter().find(|g| g.stalls[3] == 1).unwrap();
    assert_eq!(held.arm_goals[0], 2_620, "{held:?}");
    // Torque was written once, on, to clear the elbow's old flag; never off.
    assert!(
        lamp.registers
            .iter()
            .filter(|(_, address, _)| *address == 40)
            .all(|(_, _, data)| data == &vec![1]),
        "{:?}",
        lamp.registers
    );
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// A shoulder already held 30 counts short at 400 when the lamp stands up
/// does not learn 400 as what it carries: its bound stays 100, and the same
/// push is told to stop.
#[test]
fn a_shoulder_already_pushed_when_the_lamp_stands_learns_no_load_and_still_stops() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.short = Some((1, 30.0));
    lamp.strains = vec![(Duration::ZERO, Duration::from_secs(60), 1, 400)];
    let news = || Some((Mood::Listening, 100));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Stay),
        Some(HOME),
        Some(standing(100, 60)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood, "{report:?}");
    assert!(report.stalls[3] >= 1, "{report:?}");
}

/// A folded arm lifted by a hand and held is told to stop pushing, and is
/// held there only for a while: then it goes back down to where it rested,
/// so that the next start does not find it off its way.
#[test]
fn a_folded_elbow_lifted_and_held_by_a_hand_goes_back_down_once_let_go() {
    let ms = Duration::from_millis;
    let ran = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(14));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let rest = lamp.servos[2].position;
        // Lifted 200 counts, past what a standing arm may be off its goal,
        // held there for three seconds, let go.
        lamp.hand = Some((ms(3_000), ms(7_000), 2, rest + 200.0));
        lamp.strains = vec![(ms(3_000), ms(7_000), 2, 200)];
        let news = || Some((Mood::Resting, 0));
        let mut seen = Vec::new();
        let limits = Limits {
            give_way,
            ..giving_way(GiveWay::Return)
        };
        let report = run_standing(
            &mut lamp,
            &mut clock,
            limits,
            Some(HOME),
            Some(standing(100, 60)),
            news,
            |glimpse| seen.push(*glimpse),
        );
        (report, seen, rest)
    };
    let (report, seen, rest) = ran(Some(GiveWay::Return));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(!report.stood, "{report:?}");
    assert!(report.stalls[4] >= 1, "{report:?}");
    let end = seen.last().unwrap();
    assert!(
        (f32::from(end.arm_goals[1]) - rest).abs() <= 2.0
            && (f32::from(end.arm_positions[1]) - rest).abs() <= 6.0,
        "{end:?}"
    );
    // Without the option, as before: no stall rule, and the elbow's goal
    // never leaves where it rested.
    let (report, seen, rest) = ran(None);
    assert_eq!(report.stalls, [0; 5], "{report:?}");
    assert!(
        seen.iter()
            .all(|g| (f32::from(g.arm_goals[1]) - rest).abs() <= 2.0),
        "{report:?}"
    );
}

/// `--give-way off --limp off` (#857) gives the body Limits::FOLDED's
/// give_way None and limp false; over a session with moods and a hand on the
/// head, those limits write exactly what the body wrote before give-way was on
/// by default, and with give-way on the same session does not.
#[test]
fn off_is_the_body_before_give_way_was_on_by_default() {
    let ms = Duration::from_millis;
    let session = |limits: Limits| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.hand = Some((ms(1_500), ms(3_000), ROLL, f32::from(HOME[1]) + 40.0));
        lamp.strains = vec![(ms(1_500), ms(3_000), ROLL, 240)];
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |_| {});
        (report.stop, lamp.goals, lamp.registers)
    };
    let off = Limits {
        give_way: None,
        limp: false,
        ..Limits::FOLDED
    };
    let before = session(Limits::FOLDED);
    assert_eq!(session(off), before);
    let on = Limits {
        give_way: Some(GiveWay::Return),
        limp: true,
        ..Limits::FOLDED
    };
    assert_ne!(session(on), before, "the comparison can tell on from off");
}

/// lamp-52e6 after its power was cut and came back on 2026-10-14: every
/// servo with torque off and a goal of 0, the head drooped from 1,771 to
/// 2,034, the base and the roll moved. Its unit's options, with `--wake on`.
#[test]
fn a_head_that_drooped_in_a_power_cut_is_lifted_home_with_lamp_52e6s_options() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [
        (YAW, 1_958.0),
        (1, 2_045.0),
        (2, 2_083.0),
        (ROLL, 2_100.0),
        (PITCH, 2_034.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    // Lifting from the droop it lags its goal by 37 counts at a load of
    // 280, and does not move for a goal less far ahead.
    lamp.heavy = Some((PITCH, 1_850.0, 37.0, 320));
    let limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.standing.is_some(), "{report:?}");
    let woke = report.woke.unwrap();
    // All three come home, the base after the head.
    assert_eq!(woke.joints, vec!["wrist_pitch", "wrist_roll", "base_yaw"]);
    assert_eq!(
        (woke.from, woke.to),
        (vec![2_034, 2_100, 1_958], vec![1_771, 2_035, 2_035])
    );
    // A stir that reaches 80 counts ahead, a pause, then the rest of 263;
    // then the base's 77, in its stir and a pause.
    assert!((26.0..30.0).contains(&woke.seconds), "{}", woke.seconds);
    // Lifting, it read 320 and lagged its goal by 37, and was let.
    assert!(report.peak_load[0] >= 320, "{:?}", report.peak_load);
    // Never toward the base.
    let pitch = goals_of(&lamp, Joint::WristPitch);
    let home = pitch.iter().position(|goal| *goal == 1_771).unwrap();
    assert!(
        pitch[..=home].windows(2).all(|two| two[1] <= two[0]),
        "{pitch:?}"
    );
    assert!(pitch.iter().all(|goal| *goal <= 2_034));
    assert!((lamp.servos[PITCH].position - 1_771.0).abs() <= 30.0);
}

#[test]
fn a_head_that_cannot_lift_ends_the_wake_held_where_it_is_and_says_how_far_it_got() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    lamp.servos[PITCH].position = 2_095.0;
    lamp.servos[PITCH].goal = 2_095;
    // It never moves for a goal less than 150 counts ahead: its goal gets
    // home, it stays still for half a second, and the run ends.
    lamp.heavy = Some((PITCH, 1_850.0, 150.0, 200));
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| panic!("a lamp that did not wake does not run"),
    );
    assert!(
        report.stop
            == Stop::Tracking {
                joint: 5,
                goal: 2_000,
                position: 2_095
            },
        "{:?}",
        report.stop
    );
    let woke = report.woke.unwrap();
    assert_eq!(woke.from, vec![2_095]);
    assert_eq!(woke.to, vec![2_000]);
    assert_eq!(report.held_at.map(|held| held[0]), Some(2_095));
    // Held, then let go of, as any surprise: a head pushing at a goal it
    // cannot reach heats.
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
}

/// lamp-52e6 woken from a real droop on 2026-10-14: the head lifted and
/// stayed 32 counts short of home. It has woken there, and runs from there.
#[test]
fn a_head_that_settles_32_short_of_home_wakes_there_and_runs_from_where_it_is() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(50));
    lamp.may_take_hold = true;
    for (index, at) in [(YAW, 1_979.0), (ROLL, 2_101.0), (PITCH, 2_029.0)] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque) = (at, 0, 0);
    }
    lamp.servos[2].status = 0;
    // Lifting, it always stops 32 short of its goal.
    lamp.heavy = Some((PITCH, 0.0, 32.0, 232));
    let limits = Limits {
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let report = run(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let woke = report.woke.unwrap();
    assert_eq!(woke.to, vec![1_771, 2_035, 2_035]);
    assert_eq!(woke.settled, vec![1_803, 2_035, 2_035]);
    // Its home is where it settled; nothing pushes at the gap.
    assert_eq!(report.home, Some([1_803, 2_035, 2_035]));
    let pitch = goals_of(&lamp, Joint::WristPitch);
    // Home stays its goal while the base wakes after it; then the run's.
    let home = pitch.iter().position(|goal| *goal == 1_771).unwrap();
    let settled = home
        + pitch[home..]
            .iter()
            .position(|goal| *goal != 1_771)
            .unwrap();
    assert_eq!(pitch[settled], 1_803);
    assert!(
        pitch[settled..].iter().all(|goal| *goal >= 1_803),
        "{pitch:?}"
    );
    assert_eq!(lamp.servos[PITCH].goal, 1_803);
    assert_eq!(lamp.servos[PITCH].position, 1_803.0);
}

/// lamp-52e6 unplugged while it stood, on 2026-10-14: the shoulder stayed
/// up at 2,633 on its gears and the elbow fell folded, to 2,074; every
/// servo without torque and with a goal of 0; the head drooped.
#[test]
fn a_shoulder_left_up_by_a_power_cut_is_lowered_first_and_the_lamp_may_then_stand() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(70));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [
        (YAW, 1_979.0),
        (1, 2_633.0),
        (2, 2_074.0),
        (ROLL, 2_101.0),
        (PITCH, 2_029.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    lamp.heavy = Some((PITCH, 1_850.0, 37.0, 232));
    let limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    // Spoken to once it is awake.
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() > Duration::from_secs(50) {
            (Mood::Listening, 120)
        } else {
            (Mood::Resting, 0)
        })
    };
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.standing_refused, None, "{report:?}");
    let lowered = report.lowered.clone().unwrap();
    assert_eq!((lowered.from, lowered.to), (vec![2_633], vec![2_053]));
    // 580 counts eased at 40 a second at most: a little under 22 s.
    assert!(
        (21.5..23.0).contains(&lowered.seconds),
        "{}",
        lowered.seconds
    );
    assert!(report.woke.is_some());
    assert!(report.stood, "{report:?}");
    // On the way down the shoulder only ever went down, under a count a
    // write, and the elbow was never asked to move.
    let shoulder = goals_of(&lamp, Joint::BasePitch);
    let down = shoulder.iter().position(|goal| *goal == 2_053).unwrap();
    assert!(
        shoulder[..=down]
            .windows(2)
            .all(|two| two[1] <= two[0] && two[0] - two[1] <= 1),
        "{shoulder:?}"
    );
    assert!(
        goals_of(&lamp, Joint::ElbowPitch)[..=down]
            .iter()
            .all(|goal| *goal == 2_074)
    );

    // Without waking it is refused standing, as before.
    let (mut lamp, mut clock) = folded(Duration::from_secs(2));
    lamp.servos[1].position = 2_633.0;
    lamp.servos[1].goal = 2_633;
    lamp.servos[2].status = 0;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || None,
        |_| {},
    );
    assert!(report.lowered.is_none());
    assert!(report.standing_refused.unwrap().contains("off the way"));
}

/// A standing lamp let go by a hand on its base. The shoulder reads 700
/// for `shoulder_strain`, if given. Spoken to from 190 s to 200 s.
fn let_go_standing(
    shoulder_strain: Option<(f32, f32)>,
) -> (Lamp, BodyReport, Vec<(Duration, Glimpse)>) {
    let secs = Duration::from_secs_f32;
    let (mut lamp, mut clock) = folded(secs(215.0));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    // Found standing.
    for (index, at) in [
        (YAW, 2_035.0),
        (1, 2_657.0),
        (2, 2_602.0),
        (ROLL, 2_035.0),
        (PITCH, 1_772.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.status) = (at, at as u16, 0);
    }
    lamp.hand = Some((secs(1.5), secs(3.0), YAW, 2_065.0));
    lamp.strains = vec![(secs(1.5), secs(3.0), YAW, 600)];
    if let Some((from, until)) = shoulder_strain {
        lamp.strains.push((secs(from), secs(until), 1, 700));
    }
    let limits = Limits {
        force: Some(600),
        give_way: Some(GiveWay::Return),
        limp: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    // Spoken to also while the shoulder is strained: a mood that wants the
    // lamp up while a hand stops it.
    let strained = shoulder_strain.map_or(Duration::ZERO..Duration::ZERO, |(from, until)| {
        secs(from)..secs(until)
    });
    let time = clock.time.clone();
    let news = move || {
        let now = time.get();
        Some(
            if (secs(190.0)..secs(200.0)).contains(&now) || strained.contains(&now) {
                (Mood::Speaking, 60)
            } else {
                (Mood::Resting, 0)
            },
        )
    };
    let mut seen: Vec<(Duration, Glimpse)> = Vec::new();
    let time = clock.time.clone();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        news,
        |g| seen.push((time.get(), *g)),
    );
    (lamp, report, seen)
}

/// Spoken to, it stands by the ordinary way up: fully stood, the arm at
/// its pose or within a speaking lean of it (up to 60 counts, #1010), and
/// the arm where it is asked to be.
fn stood_when_spoken_to(seen: &[(Duration, Glimpse)]) {
    let (_, after) = seen
        .iter()
        .rfind(|(t, _)| *t < Duration::from_secs(200))
        .unwrap();
    assert!(after.stands && after.stand == 1.0, "{after:?}");
    for (index, pose) in [2_657u16, 2_602].into_iter().enumerate() {
        assert!(after.arm_goals[index].abs_diff(pose) <= 60, "{after:?}");
        assert!(
            after.arm_positions[index].abs_diff(after.arm_goals[index]) <= 2,
            "{after:?}"
        );
    }
}

/// The shoulder's and the elbow's goals, in every write from when it was
/// first taken up again (each joint's goal written as where it lay) until
/// it is spoken to, never more than `most` counts from the last.
fn arm_never_jumps(lamp: &Lamp, report: &BodyReport, most: u16) {
    let taken = Duration::from_secs_f32(report.released[0].seconds) + Duration::from_secs(1);
    for joint in ARM {
        let goals: Vec<u16> = lamp
            .goals
            .iter()
            .zip(&lamp.goal_times)
            .filter(|(_, t)| (taken..Duration::from_secs(190)).contains(*t))
            .map(|(write, _)| goal_of(write, joint))
            .collect();
        assert!(
            goals.windows(2).all(|two| two[0].abs_diff(two[1]) <= most),
            "{joint}: {:?}",
            goals.windows(2).find(|two| two[0].abs_diff(two[1]) > most)
        );
    }
}

/// Let go standing, its elbow did not fall: nothing is lowered, the lamp
/// counts as standing as far as the arm is, and spoken to it stands from
/// there.
#[test]
fn let_go_standing_with_the_arm_still_up_nothing_is_lowered_and_it_stands_from_there() {
    let (lamp, report, seen) = let_go_standing(None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released.len(), 1, "{report:?}");
    assert!(report.lowered.is_none(), "{report:?}");
    assert_eq!(report.standing_refused, None, "{report:?}");
    let taken = seen
        .iter()
        .filter(|(t, g)| g.released > 0 && !g.limp && *t < Duration::from_secs(190));
    assert!(taken.clone().count() > 0);
    assert!(taken.into_iter().all(|(_, g)| g.stand > 0.9), "{report:?}");
    arm_never_jumps(&lamp, &report, 2);
    stood_when_spoken_to(&seen);
}

/// #3702: a standing lamp under `--limp on` that a hand trips lets go of
/// the head and the base only. Torque off is written to head pitch, head
/// roll and base yaw, never to the shoulder or the elbow, and the lamp
/// stays standing: no step while it is let go or after says it folded.
#[test]
fn a_hand_lets_go_of_the_head_and_base_only_and_a_standing_lamp_stays_up() {
    let (lamp, report, seen) = let_go_standing(None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released_by_hand, [0, 0, 1]);
    let off: Vec<u8> = lamp
        .registers
        .iter()
        .filter(|(_, address, data)| *address == 40 && data == &vec![0])
        .map(|(id, _, _)| *id)
        .collect();
    assert_eq!(off, COMMANDED.map(|joint| joint.id()), "{off:?}");
    assert!(
        lamp.registers
            .iter()
            .all(|(id, address, _)| *address != 40 || ARM.iter().all(|j| j.id() != *id)),
        "an arm joint was written torque"
    );
    assert!(report.standing.is_some(), "{report:?}");
    let tripped = Duration::from_secs_f32(report.released[0].seconds);
    let after: Vec<&Glimpse> = seen
        .iter()
        .filter(|(t, _)| *t >= tripped && *t < Duration::from_secs(190))
        .map(|(_, g)| g)
        .collect();
    assert!(after.iter().any(|g| g.limp));
    assert!(after.iter().all(|g| g.stand > 0.9), "{report:?}");
}

/// #3702 review: during a hand's rest the arm is still held, and keeps the
/// overload rule. A person pressing the limp head down into a standing lamp
/// strains the shoulder (700, over the 480 cut-off) from 3.5 s to 7.5 s,
/// inside the hand's rest (from about 2.5 s): it trips as an overload, all
/// five are let go, and the arm's peak load is in the report.
#[test]
fn a_strained_arm_during_a_hands_rest_lets_go_of_all_five_as_an_overload() {
    let (lamp, report, _) = let_go_standing(Some((3.5, 7.5)));
    assert_eq!(report.released.len(), 2, "{report:?}");
    assert_eq!(
        report.released[1].joint,
        Joint::BasePitch.name(),
        "{report:?}"
    );
    assert!(report.released[1].load >= 480, "{report:?}");
    assert!(report.released[1].seconds < 7.5, "{report:?}");
    let off: Vec<u8> = lamp
        .registers
        .iter()
        .filter(|(_, address, data)| *address == 40 && data == &vec![0])
        .map(|(id, _, _)| *id)
        .collect();
    for joint in Joint::ALL {
        assert!(off.contains(&joint.id()), "{joint}: {off:?}");
    }
    assert!(report.arm_peak_load[0] >= 700, "{report:?}");
}

/// A shoulder left up by a power cut that does not come down when it is
/// lowered: the run ends there, held where it is, and the whole lamp is
/// let go, as any surprise.
#[test]
fn a_shoulder_that_will_not_come_down_ends_the_run_and_holds_the_whole_lamp() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(70));
    lamp.may_take_hold = true;
    lamp.arm_moves = false;
    for (index, at) in [
        (YAW, 1_979.0),
        (1, 2_633.0),
        (2, 2_074.0),
        (ROLL, 2_101.0),
        (PITCH, 2_029.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    let limits = Limits {
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    // Stopped on tracking, it stays up, held, asking for a hand (#5693).
    assert!(
        matches!(
            report.stop,
            Stop::Cancelled | Stop::Tracking { joint: 2, .. }
        ),
        "{:?}",
        report.stop
    );
    assert_eq!(report.refused_let_go, Some(ARM_HELD), "{report:?}");
    assert!(report.held_at.is_some(), "{report:?}");
    assert!(report.kept_holding, "{report:?}");
    assert!(held_with_torque_on(&lamp), "{:?}", lamp.registers);
}

/// A head held 35 counts short of its goal by its own weight, at rest:
/// with `--wake on` it rests where it is; without, the run ends as before.
#[test]
fn with_waking_a_head_held_35_short_at_rest_rests_where_it_is() {
    let held = |limits: Limits| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        lamp.servos[PITCH].position = 2_035.0;
        lamp.servos[PITCH].goal = 2_035;
        lamp.servos[PITCH].load = 120;
        lamp.short = Some((PITCH, 35.0));
        let report = run(
            &mut lamp,
            &mut clock,
            limits,
            Some(HOME),
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        (report, lamp.servos[PITCH].position)
    };
    let (report, _) = held(Limits {
        pitch_home: (1_760, 2_040),
        pitch_window: (1_740, 2_040),
        ..Limits::FOLDED
    });
    assert!(
        matches!(report.stop, Stop::Tracking { joint: 5, .. }),
        "{:?}",
        report.stop
    );
    let (report, at) = held(Limits {
        pitch_home: (1_760, 2_040),
        pitch_window: (1_740, 2_040),
        ..waking()
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.rested_short[0] >= 1, "{report:?}");
    assert!(report.woke.is_none());
    assert_eq!(at, 2_035.0);
}

/// lamp-4ace woken toward a base home 286 counts round on 2026-10-14: the
/// base stuck 34 behind its slow goal. Led and given room, it comes round.
#[test]
fn a_base_that_sticks_34_behind_a_slow_goal_is_led_round_and_settles() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    lamp.servos[YAW].position = 2_029.0;
    lamp.servos[YAW].goal = 2_029;
    lamp.short = Some((YAW, 34.0));
    let home = [2_000, 2_044, 2_315];
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(home),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let woke = report.woke.unwrap();
    assert_eq!((woke.from, woke.to), (vec![2_029], vec![2_315]));
    assert_eq!(woke.settled, vec![2_281]);
    // It runs from where it settled, and nothing pushes at the gap.
    assert_eq!(report.home, Some([2_000, 2_044, 2_281]));
    assert_eq!(lamp.servos[YAW].position, 2_281.0);
    // Its goal never went back on the way round.
    let yaw = goals_of(&lamp, Joint::BaseYaw);
    let round = yaw.iter().position(|goal| *goal == 2_315).unwrap();
    assert!(yaw[..=round].windows(2).all(|two| two[1] >= two[0]));
}

/// lamp-4ace woken the other way: as the base turned, the shoulder swayed
/// 7 counts. That is a sway, not a move; 20 is a move.
#[test]
fn an_arm_that_sways_7_counts_as_the_base_wakes_is_let_and_one_that_moves_20_is_not() {
    let swayed = |by: f32| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(40));
        lamp.servos[YAW].position = 2_029.0;
        lamp.servos[YAW].goal = 2_029;
        lamp.event = Some((Duration::from_secs(10), 1, Event::Push(by)));
        run(
            &mut lamp,
            &mut clock,
            waking(),
            Some([2_000, 2_044, 1_729]),
            || Some((Mood::Resting, 0)),
            |_| {},
        )
    };
    let report = swayed(7.0);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.woke.unwrap().settled, vec![1_729]);
    assert_eq!(
        swayed(20.0).stop,
        Stop::Drift {
            joint: 2,
            found: 2_050,
            now: 2_070
        }
    );
}

/// When, the gesture it makes, how far up it is and its base's goal.
type CalledStep = (Duration, Option<&'static str>, f32, u16);

/// A folded lamp at rest, called by its name at `calls` (seconds), with a
/// face in view from `face_from` on if given, in `mood` throughout; once
/// stood, shifting now and then at rest if `idle`: then it stays up and
/// runs until 20 s past the last call, as shifts are a minute or more apart.
fn called_run(
    look_at_name: bool,
    idle: bool,
    mood: Mood,
    calls: &'static [u64],
    face_from: Option<u64>,
) -> (BodyReport, Lamp, Vec<CalledStep>) {
    let (run_for, awake) = match calls.last() {
        Some(last) if idle => (20 + last, 3_600),
        _ => (20, 30),
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(run_for));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        look_at_name,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mut answered = 0;
    let mut last = Duration::ZERO;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, awake).idling(idle)),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        move || Some((mood, 0)),
        move || {
            let now = time.get();
            let called = calls
                .get(answered)
                .is_some_and(|at| now >= Duration::from_secs(*at));
            answered += usize::from(called);
            // The eyes look six times a second.
            let look = now.saturating_sub(last) >= Duration::from_millis(150);
            if look {
                last = now;
            }
            Asked {
                toward: None,
                seen: look.then(|| Seen {
                    face: face_from
                        .is_some_and(|from| now >= Duration::from_secs(from))
                        .then_some(crate::gaze::Sight {
                            x: 0.0,
                            y: 0.0,
                            size: 0.2,
                            turned: 0.0,
                        }),
                }),
                gesture: None,
                expression: None,
                called,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                unseat: false,
                aim_from_home: false,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| {
            seen.push((
                watched.get(),
                glimpse.gesture,
                glimpse.stand,
                glimpse.goals[2],
            ))
        },
    );
    (report, lamp, seen)
}

/// What `called_run` does, with a rest glance asked all the time, a face in
/// view from `face_from` for 20 s (the lamp stands for it), and everything
/// the head did: step time, mood, goals, wanted, positions, gesture.
#[allow(clippy::type_complexity)]
fn called_standing_run(
    look_at_name: bool,
    idle: bool,
    mood: Mood,
    calls: &'static [u64],
    face_from: Option<u64>,
) -> (
    BodyReport,
    Lamp,
    Vec<(Duration, Mood, [u16; 3], [u16; 3], [u16; 3], String)>,
) {
    let (run_for, awake) = match calls.last() {
        Some(last) if idle => (20 + last, 3_600),
        _ => (20, 30),
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(run_for));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        look_at_name,
        rest_glance: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mut answered = 0;
    let mut last = Duration::ZERO;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, awake).idling(idle)),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        move || Some((mood, 0)),
        move || {
            let now = time.get();
            let called = calls
                .get(answered)
                .is_some_and(|at| now >= Duration::from_secs(*at));
            answered += usize::from(called);
            // The eyes look six times a second.
            let look = now.saturating_sub(last) >= Duration::from_millis(150);
            if look {
                last = now;
            }
            Asked {
                toward: None,
                seen: look.then(|| Seen {
                    face: face_from
                        .is_some_and(|from| {
                            now >= Duration::from_secs(from) && now < Duration::from_secs(from + 20)
                        })
                        .then_some(crate::gaze::Sight {
                            x: 0.0,
                            y: 0.0,
                            size: 0.2,
                            turned: 0.0,
                        }),
                }),
                gesture: None,
                expression: Some([(now.as_secs_f32() * 1.2).sin() * 4.0, 0.0, 0.0]),
                called,
                still: false,
                paused: false,
                stand_share: None,
                pose: None,
                unplug: false,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                unseat: false,
                aim_from_home: false,
                asleep: false,
                woken: false,
                replace: false,
                lively: false,
                energy: 0,
                present: false,
                quiet: false,
            }
        },
        |glimpse| {
            seen.push((
                watched.get(),
                glimpse.mood,
                glimpse.goals,
                glimpse.wanted,
                glimpse.positions,
                format!("{:?} stand={:.2}", glimpse.gesture, glimpse.stand),
            ))
        },
    );
    (report, lamp, seen)
}

/// Its name heard at rest, a standing lamp lifts its head to listen and then
/// puts it back where it was: it does not keep the listening pose as its
/// rest (our test lamp, 15 Dec: it stayed lifted at the listening pose, 60 to 100 counts above its rest, until a nod).
#[test]
fn a_call_at_rest_leaves_the_head_where_it_was_with_a_glance_asked() {
    let calls: &'static [u64] = &[60];
    let (_, _, seen) = called_standing_run(true, true, Mood::Resting, calls, Some(5));
    let at = |secs: u64| {
        seen.iter()
            .find(|step| step.0 >= Duration::from_secs(secs))
            .unwrap()
    };
    // Before it the head rests, swaying a few degrees as the glance asks.
    let rest = (50..59).map(|secs| at(secs).2[0]).max().unwrap();
    // The call lifts it (listening) ...
    assert!(at(61).2[0] + 40 < rest, "listening lifts: {}", at(61).2[0]);
    // ... and it comes back: a glance dips it and returns it to rest, never
    // to the listening pose, which it keeps 60 counts above rest (fewer counts of pitch is lifted).
    let after = seen
        .iter()
        .filter(|step| step.0 >= Duration::from_secs(64) && step.0 < Duration::from_secs(78))
        .map(|step| step.2[0])
        .max()
        .unwrap();
    assert!(
        after + 10 >= rest,
        "rest {rest}, highest after the call {after}"
    );
}

/// Without the switch a call changes nothing: the lamp writes exactly
/// what one that was never called writes.
#[test]
fn without_the_switch_a_called_lamp_writes_exactly_as_one_never_called() {
    let (called, called_lamp, _) = called_run(false, false, Mood::Resting, &[1, 12], None);
    let (quiet, quiet_lamp, _) = called_run(false, false, Mood::Resting, &[], None);
    assert_eq!(called.calls, 0);
    assert_eq!(called_lamp.goals, quiet_lamp.goals);
    assert_eq!(called_lamp.registers, quiet_lamp.registers);
    assert_eq!(called.stop, quiet.stop);
}

/// Called with nobody in view: it rises at once, glances a little to one
/// side and the other once it stands, comes back to where it looked, and
/// a second call within ten seconds is let go.
#[test]
fn called_with_nobody_in_view_it_rises_and_glances_once() {
    let (report, _, seen) = called_run(true, false, Mood::Resting, &[1, 6], None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.calls, report.gestures), (1, 1), "{report:?}");
    let rising = seen.iter().find(|step| step.2 > 0.0).unwrap().0;
    assert!(rising < Duration::from_millis(1_100), "{rising:?}");
    let glance: Vec<_> = seen
        .iter()
        .filter(|step| step.1 == Some("called"))
        .collect();
    let (first, last) = (glance[0].0, glance[glance.len() - 1].0);
    assert!(first >= Duration::from_secs(5) && last - first <= Duration::from_millis(1_100));
    let yaw: Vec<i32> = glance
        .iter()
        .map(|step| i32::from(step.3) - 2_015)
        .collect();
    let (left, right) = (*yaw.iter().min().unwrap(), *yaw.iter().max().unwrap());
    assert!(
        (-60..=-30).contains(&left) && (30..=60).contains(&right),
        "{yaw:?}"
    );
    // Back where it looked from by the end of the run.
    assert_eq!(seen.last().unwrap().3, 2_015);
}

/// Called with somebody in view: no glance; the gaze has them. Called
/// while it speaks: nothing.
#[test]
fn called_with_a_face_in_view_it_does_not_glance_and_speaking_it_takes_no_call() {
    let (report, _, seen) = called_run(true, false, Mood::Resting, &[1], Some(0));
    assert_eq!((report.calls, report.gestures), (1, 0), "{report:?}");
    assert!(seen.iter().all(|step| step.1.is_none()));
    let (report, _, _) = called_run(true, false, Mood::Speaking, &[1], None);
    assert_eq!(report.calls, 0);
}

/// A lamp that stands and shifts now and then at rest, called again in the
/// middle of a shift: the shift gives way to the glance.
#[test]
fn a_call_is_glanced_for_over_a_shift_at_rest() {
    // When its first shift begins, called once (and again far later).
    let (_, _, seen) = called_run(true, true, Mood::Resting, &[1, 400], None);
    let shift = seen
        .iter()
        .find(|step| step.1.is_some_and(|name| name != "called"))
        .unwrap()
        .0
        .as_secs()
        + 1;
    let calls: &'static [u64] = Box::leak(vec![1, shift].into_boxed_slice());
    let (report, _, seen) = called_run(true, true, Mood::Resting, calls, None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.idles >= 1, "{report:?}");
    assert_eq!((report.calls, report.gestures), (2, 2), "{report:?}");
    let second = seen
        .iter()
        .find(|step| step.0 >= Duration::from_secs(shift) && step.1 == Some("called"))
        .unwrap()
        .0;
    assert!(second < Duration::from_secs(shift) + Duration::from_millis(300));
}

/// As V1: a base held by a hand a second after it stopped hands over to
/// the overload cut-off, of the head and the base only (#3702): torque off
/// to those three, byte for byte, never to the shoulder or the elbow;
/// nothing written for `HAND_REST` (seconds, not V1's two minutes, which
/// are for overload); then each of the three held where it lies, goal first. Pushed again once it is up, it slumps again and the run goes on:
/// a hand never ends it. Without the option no torque is ever written and
/// the same hand ends the run as before.
#[test]
fn a_base_still_pushed_a_second_after_it_stopped_makes_the_lamp_slump_as_v1() {
    let secs = Duration::from_secs_f32;
    let ran = |give_way: Option<GiveWay>, limp: bool, cancel: f32, again: f32| {
        let (mut lamp, mut clock) = folded(secs(cancel));
        lamp.may_take_hold = true;
        // A hand turns the base 30 counts and holds it there until 3 s;
        // pushed again, without moving it, once it is up.
        lamp.hand = Some((secs(1.5), secs(3.0), YAW, 2_045.0));
        // Over V1's contact floor for the base (550): only a joint stopped
        // there may make the lamp slump.
        lamp.strains = vec![
            (secs(1.5), secs(3.0), YAW, 600),
            (secs(again), secs(again + 2.0), YAW, 600),
        ];
        let limits = Limits {
            give_way,
            limp,
            ..giving_way(GiveWay::Return)
        };
        let report = run(
            &mut lamp,
            &mut clock,
            limits,
            None,
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        (lamp, report)
    };

    let (lamp, report) = ran(Some(GiveWay::Return), true, 40.0, 20.0);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released.len(), 2, "{:?}", report.released);
    assert_eq!(report.released[0].joint, "base_yaw");
    assert_eq!(report.released_by_hand, [0, 0, 2]);
    // The first: a second after it stopped (about 1.62 s), torque off to
    // the head and the base, nothing written for `HAND_REST`, then each
    // taken hold of where it lies, its goal first. The arm is never
    // written torque, off or on.
    let tripped = secs(report.released[0].seconds);
    assert!((secs(2.5)..secs(2.8)).contains(&tripped), "{tripped:?}");
    let off: Vec<(u8, u8, Vec<u8>)> = COMMANDED.iter().map(|j| (j.id(), 40, vec![0])).collect();
    let at = lamp
        .registers
        .iter()
        .position(|(_, address, data)| *address == 40 && data == &vec![0])
        .unwrap();
    assert_eq!(lamp.registers[at..at + 3], off[..]);
    assert!(
        lamp.registers
            .iter()
            .all(|(id, address, _)| *address != 40 || ARM.iter().all(|j| j.id() != *id))
    );
    let rest = tripped..tripped + HAND_REST;
    assert!(lamp.goal_times.iter().all(|t| !rest.contains(t)));
    // And no longer: taken hold of within a second of it.
    assert!(
        lamp.register_times[at + 3..]
            .iter()
            .any(|t| *t < tripped + HAND_REST + secs(1.0)),
        "{:?}",
        &lamp.register_times[at + 3..]
    );
    assert!(
        lamp.register_times[at + 3..]
            .iter()
            .all(|t| !rest.contains(t))
    );
    assert_eq!(
        lamp.registers[at + 7],
        (1, 42, 2_045u16.to_le_bytes().to_vec())
    );
    assert_eq!(lamp.registers[at + 8], (1, 40, vec![1]));
    // The second, from the push once it was up.
    assert!(report.released[1].seconds > 20.0, "{:?}", report.released);

    // Pushed while it is brought up again: it lets go again at once.
    let (_, report) = ran(Some(GiveWay::Return), true, 40.0, 8.0);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released.len(), 2, "{:?}", report.released);
    assert!(report.released[1].seconds < 11.0, "{:?}", report.released);

    // Without `--limp`, `--give-way return` as it was: the same hands are
    // given way to, the run goes on, never a torque write, and every goal
    // written is the one `--give-way return` alone writes.
    let (with_limp_off, report) = ran(Some(GiveWay::Return), false, 40.0, 20.0);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.released.is_empty(), "{:?}", report.released);
    assert!(
        with_limp_off
            .registers
            .iter()
            .all(|(_, address, _)| *address != 40)
    );
    let (mut alone, mut clock) = folded(secs(40.0));
    alone.may_take_hold = true;
    alone.hand = Some((secs(1.5), secs(3.0), YAW, 2_045.0));
    alone.strains = vec![
        (secs(1.5), secs(3.0), YAW, 600),
        (secs(20.0), secs(22.0), YAW, 600),
    ];
    let baseline = run(
        &mut alone,
        &mut clock,
        giving_way(GiveWay::Return),
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(baseline.stop, report.stop);
    assert_eq!(alone.goals, with_limp_off.goals);
    assert_eq!(alone.registers, with_limp_off.registers);

    // Without either option the same hand ends the run, as before.
    let (lamp, report) = ran(None, false, 8.0, 20.0);
    assert!(
        matches!(report.stop, Stop::Load { joint: 1, .. }),
        "{report:?}"
    );
    // Torque is written only as the run ends: off, on all five.
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
    assert_eq!(
        lamp.registers
            .iter()
            .filter(|(_, address, _)| *address == 40)
            .count(),
        5
    );
}

/// As lamp-52e6 on 2026-10-15: after a slump the head lies low and lifts
/// itself home heavily (37 counts short at a load of 144). That is not a
/// hand: until the lamp has settled only V1's contact floor tells a hand,
/// so it does not slump again with nobody touching it.
#[test]
fn a_head_lifting_itself_after_a_slump_does_not_make_the_lamp_slump_again() {
    let secs = Duration::from_secs_f32;
    let (mut lamp, mut clock) = folded(secs(50.0));
    lamp.may_take_hold = true;
    lamp.hand = Some((secs(1.5), secs(3.0), YAW, 2_045.0));
    lamp.strains = vec![(secs(1.5), secs(3.0), YAW, 600)];
    // Slumped, the head sinks 60 counts.
    lamp.event = Some((secs(2.9), PITCH, Event::Push(60.0)));
    lamp.heavy = Some((PITCH, 1_850.0, 37.0, 144));
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() < secs(15.0) {
            (Mood::Resting, 0)
        } else {
            (Mood::Listening, 100)
        })
    };
    let limits = Limits {
        limp: true,
        ..giving_way(GiveWay::Return)
    };
    let report = run(&mut lamp, &mut clock, limits, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released.len(), 1, "{:?}", report.released);
}

/// After a slump a hand may leave the base far off. With `--limp on` the
/// next start takes hold of it where it lies, as V1 did, and runs from
/// there; without, it is refused as before.
#[test]
fn a_base_found_far_from_home_is_taken_hold_of_where_it_lies_only_with_limp() {
    let ran = |limp: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(3));
        let far = f32::from(HOME[2]) + 545.0;
        (lamp.servos[YAW].position, lamp.servos[YAW].goal) = (far, far as u16);
        let limits = Limits {
            give_way: Some(GiveWay::Return),
            limp,
            ..waking()
        };
        run(
            &mut lamp,
            &mut clock,
            limits,
            Some(HOME),
            || Some((Mood::Resting, 0)),
            |_| {},
        )
    };
    let report = ran(true);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.home.unwrap()[2], HOME[2] + 545);
    let report = ran(false);
    assert!(
        matches!(&report.stop, Stop::Refused { why } if why.contains("more than waking brings back")),
        "{report:?}"
    );
}

/// A restart with the roll far off (a run that ended mid-move, #9092) keeps
/// `--home`'s roll as the frame: with `--limp on` the roll is brought home,
/// never taken as the new home, as the base still is.
#[test]
fn a_roll_found_far_from_home_is_woken_home_never_taken_as_its_home() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(150));
    let far = f32::from(HOME[1]) - 1_100.0;
    (lamp.servos[ROLL].position, lamp.servos[ROLL].goal) = (far, far as u16);
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        limp: true,
        ..waking()
    };
    let report = run(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.home.map_or(HOME[1], |home| home[1]), HOME[1]);
    assert!((lamp.servos[ROLL].position.round() as u16).abs_diff(HOME[1]) <= 2);
}

/// A push under a second gives way and comes back with its torque on;
/// V1's contact floor stops a joint after three steps, before its own
/// bound's six; the shoulder and the elbow are never let go by a hand.
#[test]
fn a_short_push_a_contact_floor_and_the_arm_under_a_hand() {
    let ms = Duration::from_millis;
    for mode in [GiveWay::Stay, GiveWay::Return] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(6));
        lamp.may_take_hold = true;
        lamp.hand = Some((ms(1_500), ms(2_200), YAW, 2_045.0));
        lamp.strains = vec![(ms(1_500), ms(2_200), YAW, 300)];
        let report = run(
            &mut lamp,
            &mut clock,
            Limits {
                limp: true,
                ..giving_way(mode)
            },
            None,
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!((report.eased, report.released_by_hand), ([0, 0, 1], [0; 3]));
        assert!(lamp.registers.iter().all(|(_, address, _)| *address != 40));
        assert!((lamp.servos[YAW].position.round() as u16).abs_diff(HOME[2]) <= 2);
    }

    // 700 on the head's pitch for 80 ms: over V1's 650 for three steps, so
    // it gives way; its own bound (240) would want six.
    let contact = |give_way: Option<GiveWay>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(4));
        lamp.strains = vec![(ms(1_500), ms(1_580), PITCH, 700)];
        let limits = Limits {
            give_way,
            limp: give_way.is_some(),
            ..giving_way(GiveWay::Return)
        };
        let report = run(
            &mut lamp,
            &mut clock,
            limits,
            None,
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        report.eased
    };
    assert_eq!(contact(Some(GiveWay::Return)), [1, 0, 0]);
    assert_eq!(contact(None), [0; 3]);

    // A hand on the elbow at 900 for two seconds: never let go.
    let (mut lamp, mut clock) = folded(Duration::from_secs(5));
    lamp.may_take_hold = true;
    lamp.hand = Some((ms(1_000), ms(3_000), 2, 2_050.0));
    lamp.strains = vec![(ms(1_000), ms(3_000), 2, 900)];
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..giving_way(GiveWay::Stay)
        },
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released_by_hand, [0; 3]);
    assert!(lamp.registers.iter().all(|(_, address, _)| *address != 40));
}

/// A standing shoulder resting short of its goal under its own weight stops
/// pushing once and is counted once; each later goal that moves a little and
/// stops it at the same place again is held again (it still stops pushing,
/// which an overload rule relies on) but not counted. A hand that takes it
/// elsewhere and stops it there is counted, and so is a stall at the old
/// place after it has moved freely away for a while.
#[test]
fn a_shoulder_resting_short_at_the_same_place_is_counted_once() {
    let rest = Sample {
        position: 2_629,
        load: 124,
        temperature: 40,
        status: 0,
    };
    // (holds, counted) over one stall's worth of steps.
    let stop = |stall: &mut Stall, goal: u16, is: Sample| {
        let mut held = (0, 0);
        for _ in 0..=STALL_STEPS {
            if stall.step(goal, is, goal, None) {
                held.0 += 1;
                held.1 += usize::from(!stall.again);
            }
        }
        held
    };
    let mut stall = Stall::default();
    assert_eq!(stop(&mut stall, 2_659, rest), (1, 1));
    // A scene moves the goal 25 counts: let go, the same rest again: held,
    // so it stops pushing, but not counted.
    assert!(stall.holding(2_684, None).is_none());
    assert_eq!(stop(&mut stall, 2_684, rest), (1, 0));
    // It moves freely to 2,750 for 100 steps, unloaded, then stalls at the
    // old 2,629 again at a load of 500: a new stall, counted.
    assert!(stall.holding(2_800, None).is_none());
    let free = Sample {
        position: 2_750,
        load: 20,
        ..rest
    };
    for _ in 0..100 {
        assert!(!stall.step(2_750, free, 2_750, None));
    }
    let pushed = Sample { load: 500, ..rest };
    assert_eq!(stop(&mut stall, 2_659, pushed), (1, 1));
    // A hand lifts it 70 counts and holds it there: counted.
    assert!(stall.holding(2_720, None).is_none());
    let lifted = Sample {
        position: 2_699,
        ..rest
    };
    assert_eq!(stop(&mut stall, 2_740, lifted), (1, 1));
}

#[test]
fn a_standing_arm_carrying_its_own_weight_counts_no_stall_and_a_push_well_over_it_counts_one() {
    // lamp-4ace's shoulder at rest: 30 counts short of its goal at load 112.
    let mut stall = Stall {
        carries: Some(112),
        ..Stall::default()
    };
    let standing = Sample {
        position: 2_000,
        load: 112,
        temperature: 40,
        status: 0,
    };
    // An hour of steps, the goal moved a little now and then as a scene does.
    for step in 0..180_000u32 {
        let goal = 2_030 + (step / 3_000 % 5) as u16 * 10;
        assert!(!stall.step(goal, standing, goal, None), "step {step}");
    }
    // A hand holding it at a load well over what it stands with.
    let pushed = Sample {
        load: 400,
        ..standing
    };
    let counted = (0..u32::from(STALL_STEPS))
        .filter(|_| stall.step(2_030, pushed, 2_030, None) && !stall.again)
        .count();
    assert_eq!(counted, 1);
    // The head keeps 100: the same push of 112 counts there.
    let mut head = Stall::default();
    let counted = (0..u32::from(STALL_STEPS))
        .filter(|_| head.step(2_030, standing, 2_030, None) && !head.again)
        .count();
    assert_eq!(counted, 1);
}

/// What a run with a gesture asked from outside said of it, and each step:
/// when, how far up it stood, the gesture being made.
type Fates = (
    BodyReport,
    Vec<(&'static str, &'static str)>,
    Vec<(Duration, f32, Option<&'static str>)>,
);

/// A folded lamp that may stand, asked by `ask` at each step, in the mood
/// `news` says. `prepare` sets up the servos.
fn skill_run(
    seconds: u64,
    up: Standing,
    limits: Limits,
    prepare: impl FnOnce(&mut Lamp),
    news: impl FnMut() -> Option<(Mood, u8)>,
    mut ask: impl FnMut(Duration) -> Asked,
) -> Fates {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut fates = Vec::new();
    let mut steps = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(up),
        None,
        news,
        move || ask(time.get()),
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            steps.push((seen_at.get(), glimpse.stand, glimpse.gesture));
        },
    );
    (report, fates, steps)
}

/// A gesture asked once, at `at`.
fn once(at: Duration, paused: bool) -> impl FnMut(Duration) -> Asked {
    let mut asked = false;
    move |now| {
        let due = !asked && now >= at;
        asked |= due;
        Asked {
            gesture: due.then_some(&crate::clips::NOD),
            ..if paused {
                Asked::PAUSED
            } else {
                Asked::default()
            }
        }
    }
}

fn gesture_limits() -> Limits {
    Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap()
}

/// Under the energy level, as the product runs, a move asked again does not
/// play as it just did (`crate::vary`).
#[test]
fn a_nod_asked_twice_does_not_play_the_same_way_twice() {
    let mut asked = [false; 2];
    let (report, fates, steps) = skill_run(
        30,
        standing(100, 90),
        Limits {
            energy: true,
            ..gesture_limits()
        },
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            let mut due = false;
            for (at, asked) in [1, 15].into_iter().zip(&mut asked) {
                let this = !*asked && now >= Duration::from_secs(at);
                *asked |= this;
                due |= this;
            }
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.gestures, 2, "{report:?} {fates:?}");
    let played = |from: u64, until: u64| {
        let at: Vec<Duration> = steps
            .iter()
            .filter(|(now, _, gesture)| {
                (Duration::from_secs(from)..Duration::from_secs(until)).contains(now)
                    && *gesture == Some("nod")
            })
            .map(|(now, _, _)| *now)
            .collect();
        *at.last().unwrap() - at[0]
    };
    let (first, second) = (played(1, 15), played(15, 30));
    assert!(first.abs_diff(second) >= TICK * 4, "{first:?} {second:?}");
}

/// A nod asked at 1 s of a folded lamp at rest, with the wire silent over
/// `silent` (from, until) when given; and when the nod played, first and last.
fn nod_with_silence(silent: Option<(Duration, Duration)>) -> (Fates, Duration, Duration) {
    let run = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |lamp| {
            if let Some((from, until)) = silent {
                lamp.silent_from = Some(from);
                lamp.silent_until = Some(until);
            }
        },
        || Some((Mood::Resting, 0)),
        once(Duration::from_secs(1), false),
    );
    let mut played = run.2.iter().filter(|s| s.2 == Some("nod")).map(|s| s.0);
    let first = played.next().unwrap();
    let last = played.next_back().unwrap();
    (run, first, last)
}

/// #8266, lamp-52e6 at 04:11 on 22 Nov: a level 5 waltz with one servo read
/// missed in the middle ended as a plain `over` at 4.78 s of its 8.40 s. One
/// missed read holds the frame for that step and the gesture plays to its end.
#[test]
fn one_missed_read_in_the_middle_of_a_gesture_leaves_it_playing_to_its_end() {
    let (_, began, ended) = nod_with_silence(None);
    let middle = began + (ended - began) / 2;
    let ((report, fates, _), first, last) =
        nod_with_silence(Some((middle, middle + Duration::from_millis(20))));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.missed_reads > 0, "the fixture must miss a read");
    assert!(report.missed_reads < 3, "{report:?}");
    assert_eq!(first, began);
    assert!(
        last + Duration::from_millis(60) >= ended,
        "cut at {:?} of {:?}",
        last - first,
        ended - began
    );
    assert_eq!((report.gestures, report.gestures_dropped), (1, 0));
    assert_eq!(fates, [("nod", "taken: it was folded and stood up for it")]);
}

/// A miss that lasts (a third of a second, short of the run's own half
/// second on a silent wire) still ends the gesture, and says why.
#[test]
fn a_lasting_miss_ends_a_playing_gesture_and_says_so() {
    let (_, began, ended) = nod_with_silence(None);
    let middle = began + (ended - began) / 2;
    let ((report, fates, _), _, last) =
        nod_with_silence(Some((middle, middle + Duration::from_millis(300))));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(last < middle + Duration::from_millis(300), "{last:?}");
    assert_eq!((report.gestures, report.gestures_dropped), (1, 1));
    assert_eq!(
        fates,
        [
            ("nod", "taken: it was folded and stood up for it"),
            ("nod", "ended: 5 servo reads in a row were missed"),
        ]
    );
}

/// A nod asked at 1 s of a folded lamp at rest, with `count` servo reads
/// missed on purpose (`Asked::missed_by_test`, what `pai-body --miss-from`
/// asks) asked once, at `at`; and when the nod played, first and last.
fn nod_with_test_misses(count: u8, at: Duration) -> (Fates, Duration, Duration) {
    let mut nod = once(Duration::from_secs(1), false);
    let mut asked = false;
    let run = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            let due = !asked && now >= at;
            asked |= due;
            Asked {
                missed_by_test: if due { count } else { 0 },
                ..nod(now)
            }
        },
    );
    let mut played = run.2.iter().filter(|s| s.2 == Some("nod")).map(|s| s.0);
    let first = played.next().unwrap();
    let last = played.next_back().unwrap();
    (run, first, last)
}

/// #8266: one or three reads missed on purpose in the middle of a gesture
/// (`--miss-from`, so that a lamp's row need not wait for the wire) run the
/// wire's own miss path, and the gesture plays to its length and is over
/// with no fate but its taking.
#[test]
fn one_or_three_reads_missed_on_purpose_leave_a_gesture_playing_to_its_end() {
    let (_, began, ended) = nod_with_silence(None);
    let middle = began + (ended - began) / 2;
    for count in [1, 3] {
        let ((report, fates, _), first, last) = nod_with_test_misses(count, middle);
        assert_eq!(report.stop, Stop::Cancelled, "{count}: {report:?}");
        assert_eq!(report.missed_reads, u64::from(count), "{report:?}");
        assert_eq!(first, began, "{count}");
        assert!(
            last + Duration::from_millis(60) >= ended,
            "{count}: cut at {:?} of {:?}",
            last - first,
            ended - began
        );
        assert_eq!(
            (report.gestures, report.gestures_dropped),
            (1, 0),
            "{count}"
        );
        assert_eq!(fates, [("nod", "taken: it was folded and stood up for it")]);
    }
}

/// #8266: five reads missed on purpose in a row end the gesture playing,
/// and say so, as five missed on the wire do.
#[test]
fn five_reads_missed_on_purpose_end_a_playing_gesture_and_say_so() {
    let (_, began, ended) = nod_with_silence(None);
    let middle = began + (ended - began) / 2;
    let ((report, fates, _), _, last) = nod_with_test_misses(5, middle);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.missed_reads, 5, "{report:?}");
    assert!(last < ended, "{last:?} of {ended:?}");
    assert_eq!((report.gestures, report.gestures_dropped), (1, 1));
    assert_eq!(
        fates,
        [
            ("nod", "taken: it was folded and stood up for it"),
            ("nod", GESTURE_BLIND_FATE),
        ]
    );
}

/// Asked nothing (every product unit: no `--miss-from`), a run is the same
/// step for step as one whose test input never asks a miss.
#[test]
fn no_reads_missed_on_purpose_unless_asked() {
    let (baseline, began, ended) = nod_with_silence(None);
    let (asked_none, first, last) = nod_with_test_misses(0, began);
    assert_eq!((first, last), (began, ended));
    assert_eq!(asked_none.0.missed_reads, 0);
    assert_eq!(asked_none.1, baseline.1);
    assert_eq!(asked_none.2, baseline.2);
}

/// A skill's gesture asked of a folded lamp at rest (lamp-4ace, 15:16 on
/// 2026-10-16: `stretching` asked at `stand 0.00`, and nothing): it stands
/// up for it as for any mood but rest, then plays it, and says so once.
#[test]
fn a_gesture_asked_of_a_folded_lamp_stands_it_up_and_then_plays() {
    let (report, fates, steps) = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        once(Duration::from_secs(1), false),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood);
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(fates, [("nod", "taken: it was folded and stood up for it")]);
    // Folded when asked; it played only once it stood at its full height.
    let asked = steps
        .iter()
        .rfind(|s| s.0 < Duration::from_secs(1))
        .unwrap();
    assert_eq!(asked.1, 0.0);
    let began = steps.iter().find(|s| s.2.is_some()).unwrap();
    assert_eq!(began.1, 1.0);
    assert!(began.0 > Duration::from_secs(4), "{:?}", began.0);
    assert!(steps.iter().filter(|s| s.1 < 1.0).all(|s| s.2.is_none()));
}

/// Paused (`robot/pause`), the same gesture is dropped and said, and the
/// lamp stays folded.
#[test]
fn a_paused_lamp_drops_a_gesture_and_says_so() {
    let (report, fates, steps) = skill_run(
        8,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        once(Duration::from_secs(1), true),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(!report.stood);
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("nod", "dropped: paused")]);
    assert!(steps.iter().all(|s| s.1 == 0.0 && s.2.is_none()));
}

/// A lamp a hand put to sleep (#1362) is not stood up for a gesture: it is
/// dropped and said as asleep.
#[test]
fn a_lamp_put_to_sleep_drops_a_gesture_and_says_so() {
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        8,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            let due = !asked && now >= Duration::from_secs(1);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::ASLEEP
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(!report.stood);
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("nod", "dropped: asleep")]);
    assert!(steps.iter().all(|s| s.1 == 0.0 && s.2.is_none()));
}

/// Nor does a standing lamp a hand put to sleep nod as it folds: a gesture
/// asked then is dropped as it is asked, never begun.
#[test]
fn a_standing_lamp_put_to_sleep_drops_a_gesture_as_it_folds() {
    let mut steps_heard = 0u32;
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        14,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        // Spoken to for six seconds: it stands.
        move || {
            steps_heard += 1;
            Some(if TICK * steps_heard < Duration::from_secs(6) {
                (Mood::Listening, 0)
            } else {
                (Mood::Resting, 0)
            })
        },
        // Asleep from eight seconds; a nod asked half a second later.
        move |now| {
            if now < Duration::from_secs(8) {
                return Asked::default();
            }
            let due = !asked && now >= Duration::from_millis(8_500);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::ASLEEP
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood);
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("nod", "dropped: asleep")]);
    assert!(steps.iter().all(|s| s.2.is_none()));
    let at = |seconds: u64| {
        steps
            .iter()
            .rfind(|step| step.0 <= Duration::from_secs(seconds))
            .unwrap()
            .1
    };
    assert_eq!(at(7), 1.0);
    assert_eq!(at(13), 0.0);
}

/// Woken by a tap (#1362), a lamp a hand put to sleep stands up at once,
/// the lift, though the voice has said no mood yet.
#[test]
fn woken_after_a_hands_sleep_it_stands_at_once() {
    let mut steps_heard = 0u32;
    let mut woken = false;
    let (report, _, steps) = skill_run(
        24,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        // Spoken to for six seconds, and never again.
        move || {
            steps_heard += 1;
            Some(if TICK * steps_heard < Duration::from_secs(6) {
                (Mood::Listening, 0)
            } else {
                (Mood::Resting, 0)
            })
        },
        // Asleep from eight seconds to fourteen, then woken.
        move |now| {
            if (Duration::from_secs(8)..Duration::from_secs(14)).contains(&now) {
                return Asked::ASLEEP;
            }
            let wakes = !woken && now >= Duration::from_secs(14);
            woken |= wakes;
            Asked {
                woken: wakes,
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |at: Duration| steps.iter().rfind(|step| step.0 <= at).unwrap().1;
    let secs = Duration::from_secs;
    assert_eq!(at(secs(7)), 1.0);
    assert_eq!(at(secs(13)), 0.0);
    // Rising within a fifth of a second of the wake, and up by six.
    assert!(at(secs(14) + Duration::from_millis(200)) > 0.0);
    assert_eq!(at(secs(20)), 1.0);
    assert_eq!(at(secs(23)), 1.0);
}

/// A gesture a folded lamp was rising for when a hand put it to sleep is
/// dropped then, and the lamp goes back down.
#[test]
fn a_gesture_waiting_when_the_lamp_is_put_to_sleep_is_dropped() {
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        12,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            if now >= Duration::from_millis(1_500) {
                return Asked::ASLEEP;
            }
            let due = !asked && now >= Duration::from_secs(1);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("nod", "dropped: asleep")]);
    assert!(steps.iter().all(|s| s.2.is_none()));
    assert_eq!(steps.last().unwrap().1, 0.0);
}

/// Held by a hand where it gave way, a folded lamp that may stand is asked
/// nothing new: it is not stood up, and the gesture is dropped and said.
#[test]
fn a_lamp_held_by_a_hand_drops_a_gesture_and_says_so() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.hand = Some((ms(1_500), ms(4_500), YAW, f32::from(HOME[2]) + 40.0));
    lamp.strains = vec![(ms(1_500), ms(4_500), YAW, 120)];
    let held = Rc::new(Cell::new(false));
    let told = held.clone();
    let mut asked = false;
    let mut fates = Vec::new();
    let mut stood = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        giving_way(GiveWay::Return),
        Some(HOME),
        Some(standing(100, 5)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let due = !asked && held.get();
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
        |glimpse| {
            told.set(glimpse.hand);
            fates.extend(glimpse.gesture_fates);
            stood.push(glimpse.stand);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("nod", "dropped: a hand holds it")]);
    assert!(!report.stood);
    assert!(stood.iter().all(|stand| *stand == 0.0));
}

/// A gesture asked just before the lamp would fold keeps it up for the
/// whole of it (fifth's review of #1080): spoken to until five seconds,
/// awake five more, a nod asked at 9.5 s plays to its end, and then the
/// lamp folds.
#[test]
fn a_gesture_asked_as_the_lamp_would_fold_keeps_it_up_until_it_ends() {
    let (report, fates, steps) = skill_run(
        24,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        {
            let mut step = 0u32;
            move || {
                step += 1;
                Some(if step * 20 < 5_000 {
                    (Mood::Listening, 100)
                } else {
                    (Mood::Resting, 0)
                })
            }
        },
        once(Duration::from_millis(9_500), false),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(fates, [("nod", "taken: it plays")]);
    let during: Vec<_> = steps.iter().filter(|s| s.2 == Some("nod")).collect();
    let lasted = during.last().unwrap().0 - during[0].0;
    let clip = Duration::from_micros(crate::clips::NOD.duration_us());
    assert!(lasted + Duration::from_millis(100) >= clip, "{lasted:?}");
    assert!(during.iter().all(|s| s.1 == 1.0));
    // And it folds afterwards.
    assert_eq!(steps.last().unwrap().1, 0.0);
}

/// Paused after a gesture was taken, before it began (the reviewer's probe
/// on #1080): the gesture is dropped and said, the window it opened is
/// given back, and the lamp folds instead of rising and playing it.
#[test]
fn a_pause_after_a_gesture_was_taken_drops_it_and_the_lamp_folds() {
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        16,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            if now >= Duration::from_millis(1_500) {
                return Asked::PAUSED;
            }
            let due = !asked && now >= Duration::from_secs(1);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 0, "{report:?}");
    assert_eq!(fates, [("nod", "dropped: paused")]);
    assert!(steps.iter().all(|s| s.2.is_none()));
    // It began to rise for half a second, and is folded again well before
    // the five seconds' window would have run out.
    assert!(
        steps
            .iter()
            .filter(|s| s.0 >= Duration::from_secs(4))
            .all(|s| s.1 == 0.0)
    );
}

/// Two gestures in a row while the lamp rises for the first (the
/// reviewer's probe 1 on #1080): the second waits for the rise to end, and
/// plays.
#[test]
fn a_second_gesture_asked_while_the_lamp_rises_for_the_first_plays() {
    let mut asked = [false; 2];
    let (report, fates, steps) = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            let at = [Duration::from_secs(1), Duration::from_millis(1_500)];
            let due = (0..2).find(|i| !asked[*i] && now >= at[*i]);
            if let Some(i) = due {
                asked[i] = true;
            }
            Asked {
                gesture: due.map(|i| [&crate::clips::NOD, &crate::clips::SHY][i]),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(
        fates,
        [
            ("nod", "dropped: another was asked after it"),
            ("shy", "taken: it was folded and stood up for it"),
        ]
    );
    assert!(steps.iter().any(|s| s.2 == Some("shy")));
}

/// A gesture asked just after a spoken turn begins, while the lamp rises
/// for the mood (the reviewer's probe 2 on #1080): it waits for the rise
/// to end, and plays.
#[test]
fn a_gesture_asked_while_the_lamp_rises_for_a_turn_plays() {
    let (report, fates, steps) = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        {
            let mut step = 0u32;
            move || {
                step += 1;
                Some(if step * 20 >= 1_000 {
                    (Mood::Listening, 100)
                } else {
                    (Mood::Resting, 0)
                })
            }
        },
        once(Duration::from_millis(1_500), false),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(fates, [("nod", "taken: it plays")]);
    assert!(steps.iter().any(|s| s.2 == Some("nod")));
}

/// A lamp that never stands at its full height (`--stand` at half) drops
/// a gesture it woke for once it has waited, and says it went stale.
#[test]
fn a_gesture_the_lamp_never_stands_up_for_goes_stale_and_is_said() {
    let (report, fates, steps) = skill_run(
        14,
        standing(50, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        once(Duration::from_secs(1), false),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood);
    assert_eq!(report.gestures, 0, "{report:?}");
    assert_eq!(
        fates,
        [(
            "nod",
            "dropped: stale, it was not standing 3 s after it could have been"
        )]
    );
    assert!(steps.iter().all(|s| s.2.is_none()));
}

/// Why a face is not looked at, each step, for a body with eyes: folded,
/// neither listening nor speaking, or paused; nothing while it would be.
#[test]
fn a_body_with_eyes_says_why_it_does_not_look() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(16));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mut said: Vec<(Duration, Option<&'static str>)> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 5)),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        spoken_to(&time),
        {
            let time = time.clone();
            move || {
                if time.get() >= Duration::from_secs(14) {
                    Asked::PAUSED
                } else {
                    Asked {
                        seen: Some(Seen { face: None }),
                        ..Asked::default()
                    }
                }
            }
        },
        |glimpse| said.push((watched.get(), glimpse.looks_dropped)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |millis: u64| {
        said.iter()
            .rfind(|step| step.0 <= Duration::from_millis(millis))
            .unwrap()
            .1
    };
    assert_eq!(at(800), Some("folded or folding"));
    assert_eq!(at(2_000), None);
    assert_eq!(at(3_500), Some("neither listening nor speaking"));
    assert_eq!(at(5_000), None);
    assert_eq!(at(9_000), Some("neither listening nor speaking"));
    assert_eq!(at(15_000), Some("paused"));
}

/// Paused once the gesture it stood up for plays (the reviewer's 21:50 on #1080 had it play to its end, then fold): since the first
/// builder's yes of 29 Nov (sim-1's pause-gap note on #7814) the pause ends it there, eased and said, and the lamp folds.
#[test]
fn a_pause_while_the_gesture_it_stood_up_for_plays_ends_it_and_folds() {
    let pause_at = Duration::from_secs(6);
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        30,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            if now >= pause_at {
                return Asked::PAUSED;
            }
            let due = !asked && now >= Duration::from_secs(1);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(
        fates,
        [
            ("nod", "taken: it was folded and stood up for it"),
            ("nod", "ended: paused")
        ]
    );
    let nod: Vec<_> = steps.iter().filter(|s| s.2 == Some("nod")).collect();
    assert!(nod[0].0 < pause_at, "{:?}", nod[0].0);
    assert!(
        nod.last().unwrap().0 < pause_at + Duration::from_millis(100),
        "it played on past the pause"
    );
    assert!(nod.iter().all(|s| s.1 == 1.0));
    assert!(
        steps
            .iter()
            .filter(|s| s.0 >= Duration::from_secs(20))
            .all(|s| s.1 == 0.0)
    );
}

/// The first builder's yes of 29 Nov to sim-1's pause-gap note on #7814 (lamp-75c9, 01:19: a pause published while a move played, the
/// move played on to its end and the standing lamp stayed up): a keeper pause ends a gesture already playing, eased out, and says so.
#[test]
fn a_keeper_pause_ends_a_playing_gesture_eased_and_says_so() {
    // Eight seconds of a small sway of the head, from outside: still playing when the pause comes.
    static LONG: Clip = Clip {
        name: "long",
        step_ms: 500,
        frames: &[
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [30, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let pause_at = Duration::from_secs(9);
    let mut asked = false;
    let (report, fates, steps) = skill_run(
        20,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            if now >= pause_at {
                return Asked::PAUSED;
            }
            let due = !asked && now >= Duration::from_secs(1);
            asked |= due;
            Asked {
                gesture: due.then_some(&LONG),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let first = steps
        .iter()
        .find(|s| s.2 == Some("long"))
        .expect("it played")
        .0;
    assert!(first < pause_at, "it began at {first:?}, after the pause");
    assert!(
        format!("{fates:?}").contains("ended: paused"),
        "the pause did not end it: {fates:?}"
    );
    let last = steps
        .iter()
        .filter(|s| s.2 == Some("long"))
        .map(|s| s.0)
        .max()
        .unwrap();
    assert!(
        last < pause_at + Duration::from_millis(500),
        "it played on to {last:?} past the pause at {pause_at:?}"
    );
}

/// The same yes: a keeper pause clears the awake window, so a standing lamp goes to rest (folds) at once, not when its window ends
/// (before, it stayed up, paused, for up to its 90 s, or presence's 15 min).
#[test]
fn a_keeper_pause_folds_a_standing_lamp_at_once_not_when_its_awake_window_ends() {
    let pause_at = Duration::from_secs(10);
    // Spoken to from one second to three (the voice listening): up for its 90 s awake window, as 75c9 stood, with no
    // gesture's window for the pause to give back. The moods are read once a 20 ms step.
    let mut step = 0u32;
    let (report, _, steps) = skill_run(
        24,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        move || {
            step += 1;
            Some(if (50..150).contains(&step) {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            })
        },
        move |now| {
            if now >= pause_at {
                return Asked::PAUSED;
            }
            Asked::default()
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        steps.iter().any(|s| s.0 < pause_at && s.1 == 1.0),
        "it never stood before the pause"
    );
    // Its fold takes the stand's 4 s; by 4 s more it is down.
    let late: Vec<_> = steps
        .iter()
        .filter(|s| s.0 >= pause_at + Duration::from_secs(8))
        .collect();
    assert!(
        late.iter().all(|s| s.1 == 0.0),
        "still up {:?} after the pause (stand {})",
        late[0].0 - pause_at,
        late[0].1
    );
}

/// The body's own moves are never journalled as a gesture taken or dropped.
#[test]
fn shifts_at_rest_and_the_call_are_not_from_outside() {
    assert!(idle::MOVES.iter().all(|clip| !from_outside(clip)));
    assert!(!from_outside(&clips::CALLED));
    assert!(from_outside(&clips::NOD));
}

/// A second gesture taken after the first has ended (fifth's P3 on #1080):
/// a pause while it plays still folds the lamp, not after the nod's window;
/// since the first builder's yes of 29 Nov the pause also ends the shy, eased.
#[test]
fn a_pause_during_a_second_gesture_after_the_first_ended_still_folds() {
    let mut asked = (false, false);
    let (report, fates, steps) = skill_run(
        30,
        standing(100, 90),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        move |now| {
            if now >= Duration::from_secs(14) {
                return Asked::PAUSED;
            }
            let nod = !asked.0 && now >= Duration::from_secs(1);
            asked.0 |= nod;
            let shy = !asked.1 && now >= Duration::from_secs(11);
            asked.1 |= shy;
            Asked {
                gesture: if nod {
                    Some(&crate::clips::NOD)
                } else {
                    shy.then_some(&crate::clips::SHY)
                },
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 2, "{report:?}");
    assert_eq!(
        fates,
        [
            ("nod", "taken: it was folded and stood up for it"),
            ("shy", "taken: it plays"),
            ("shy", "ended: paused"),
        ]
    );
    // Since the first builder's yes of 29 Nov the pause ends the shy at once (it played on to its end before).
    let shy: Vec<_> = steps.iter().filter(|s| s.2 == Some("shy")).collect();
    assert!(
        shy.iter()
            .all(|s| s.0 < Duration::from_secs(14) + Duration::from_millis(100)),
        "{shy:?}"
    );
    assert!(
        steps
            .iter()
            .filter(|s| s.0 >= Duration::from_secs(22))
            .all(|s| s.1 == 0.0)
    );
}

/// lamp-4ace's standing pose and folded arm (`deploy/lamp-4ace/pai-body.service`).
fn lamp_4ace_standing() -> Standing {
    Standing::new(
        [2_048, 2_047],
        [1_772, 2_043, 2_015, 2_657, 2_602],
        100,
        6,
        90,
        [950, 950],
    )
    .unwrap()
}

/// lamp-4ace, 2026-10-17 01:58: the elbow's goal register held 37,639 at
/// start. The body took it as the arm's goal, the anti-tip cut clamped it
/// to 4,095 and wrote it, and the elbow was driven past the seam. A
/// register that is not a count near where the joint is found is not
/// taken: the goal is where the joint is.
#[test]
fn a_goal_register_far_from_the_arm_is_not_taken_as_its_goal() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.arm_moves = true;
    // Its elbow without the old flag, and its goal register far off.
    lamp.servos[2].status = 0;
    lamp.servos[2].goal = 4_200;
    // The head a little under home, so that it steps up to it.
    lamp.servos[PITCH].position = 1_980.0;
    lamp.servos[PITCH].goal = 1_980;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        gesture_limits(),
        Some(HOME),
        Some(lamp_4ace_standing()),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == Joint::ElbowPitch.id())
        .map(|(_, goal)| *goal)
        .collect();
    // Its first goal is where it is, not the register.
    assert_eq!(elbow.first(), Some(&2_047), "{report:?}");
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        elbow.iter().all(|goal| (1_627..=3_022).contains(goal)),
        "{elbow:?}"
    );
}

/// The guard where every arm goal goes to the wire: a goal outside its
/// joint's window, or more than a step from the last, is refused before it
/// is written, and says which joint, which goal and which window.
#[test]
fn an_arm_goal_outside_its_window_never_reaches_the_wire() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[2].status = 0;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        // Where it is, and a step from there: written.
        bus.send_goals(HOME, Some([2_050, 2_047])).unwrap();
        bus.send_goals(HOME, Some([2_050, 2_090])).unwrap();
        // The seam, as lamp-4ace's elbow was sent: refused.
        assert!(bus.send_goals(HOME, Some([2_050, 4_095])).is_err());
        assert_eq!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 4_095,
                window: (1_627, 3_022),
                from: 2_090,
            })
        );
        // Inside the window, but a jump of 310 counts in one step, 353 from
        // where the elbow is: refused.
        assert!(bus.send_goals(HOME, Some([2_050, 2_400])).is_err());
        assert!(matches!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 2_400,
                ..
            })
        ));
    }
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == Joint::ElbowPitch.id())
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_047, 2_090]);
}

/// lamp-4ace at 01:58:42 on 2026-10-17 (#705, the 02:05 P1): folded, at
/// rest, its joints found at [2028, 2054, 2049, 2047, 1948], started as its
/// unit starts it (`--stand 1772,2043,2015,2657,2602 --folded-arm
/// 2048,2047 --stand-seconds 6 --awake-seconds 90 --idle on --wake on
/// --rest-glance on --look-at-name on --home 1950,2043,2015`), with the
/// elbow's goal register (42) reading 37639 (0x9307, as its journal
/// showed) while the elbow sits at 2049. The body takes that register as the arm's last goal; folded, it is
/// carried as the arm's goal; V1's anti-tip rule sees the lamp 47 mm back
/// and cuts the head's first step home, and the cut's rounding clamps the
/// elbow to 4095 and writes it: the lamp's own report, `cuts 1 ... 47.1 mm`,
/// `stop: tracking, joint 3, goal 4095`. No goal outside a joint's own
/// window (0..=4095, and here the way between folded and stood) may be
/// written, whatever a register reads.
#[test]
fn an_elbow_goal_register_past_its_range_is_never_written_as_a_goal() {
    for register in [37_639u16, 4_096] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        for (servo, at) in lamp
            .servos
            .iter_mut()
            .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
        {
            servo.position = at;
            servo.goal = at as u16;
            servo.status = 0;
        }
        lamp.servos[2].goal = register;
        let limits = Limits {
            wake: true,
            rest_glance: true,
            look_at_name: true,
            ..Limits::folded_with(Tuning {
                reach: [150, 15, 1, 250],
                speed: 120,
                servo_speed: 1_000,
                servo_acceleration: 60,
            })
            .unwrap()
        };
        let up = Standing::new(
            [2_048, 2_047],
            [1_772, 2_043, 2_015, 2_657, 2_602],
            100,
            6,
            90,
            [950, 950],
        )
        .unwrap()
        .idling(true);
        let report = run_alive(
            &mut lamp,
            &mut clock,
            limits,
            Some([1_950, 2_043, 2_015]),
            Some(up),
            None,
            || Some((Mood::Resting, 0)),
            Asked::default,
            |_| {},
        );
        let elbow: Vec<u16> = lamp
            .goals
            .iter()
            .flatten()
            .filter(|(id, _)| *id == 3)
            .map(|(_, goal)| *goal)
            .collect();
        // Its first goal is where it is, not the register.
        assert_eq!(elbow.first(), Some(&2_049), "register {register}");
        assert!(
            elbow.iter().all(|goal| (2_040..=2_610).contains(goal)),
            "register {register}: elbow asked {elbow:?}, {:?}, {:?}",
            report.stop,
            report.tipping
        );
        assert_eq!(report.stop, Stop::Cancelled, "register {register}");
    }
}

/// lamp-4ace standing and folded as the seventh's test above has it, its
/// goal registers where it is, with `misreads` of its positions: the run
/// until it is asked to stop at ten seconds, and every elbow goal written.
fn misread_4ace(misreads: Vec<(Duration, usize, u16, u8)>) -> (BodyReport, Vec<u16>, Lamp) {
    misread_4ace_with(misreads, |_| {})
}

/// The same, with the lamp first changed by `prepare`.
fn misread_4ace_with(
    misreads: Vec<(Duration, usize, u16, u8)>,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Vec<u16>, Lamp) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    prepare(&mut lamp);
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
    {
        servo.position = at;
        servo.goal = at as u16;
        servo.status = 0;
    }
    lamp.misreads = misreads;
    let limits = Limits {
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_048, 2_047],
        [1_772, 2_043, 2_015, 2_657, 2_602],
        100,
        6,
        90,
        [950, 950],
    )
    .unwrap()
    .idling(true);
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(up),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    let elbow = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    (report, elbow, lamp)
}

/// lamp-4ace, 01:58:39: the body ended on `Cancelled`, and its exit sent
/// the arm's last positions back as goals. One elbow reading of 37639 went
/// out as the elbow's goal. A reading outside 0..=4095 is not where the
/// joint is: it is counted, never written, and the run ends as asked.
#[test]
fn an_elbow_read_past_its_range_just_before_cancelled_is_never_written_as_a_goal() {
    let (report, _, lamp) = misread_4ace(Vec::new());
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let last = *lamp.read_times.last().unwrap();
    let (report, elbow, lamp) = misread_4ace(vec![(last, 2, 37_639, 1)]);
    assert!(lamp.misreads.iter().all(|misread| misread.3 == 0));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.bad_reads, [0, 0, 1, 0, 0]);
    assert_eq!(report.last.unwrap()[2].position, 2_049);
    assert!(
        elbow.iter().all(|goal| (2_040..=2_610).contains(goal)),
        "elbow asked {elbow:?}"
    );
}

/// One bad read, out of range or too far from the step before, is counted
/// and skipped: the run goes on as if the joint read where it was.
#[test]
fn one_bad_read_of_a_joint_is_counted_and_skipped() {
    for reading in [37_639, 3_100] {
        let (report, elbow, _) = misread_4ace(vec![(Duration::from_secs(4), 2, reading, 1)]);
        assert_eq!(report.stop, Stop::Cancelled, "{reading}: {report:?}");
        assert_eq!(report.bad_reads, [0, 0, 1, 0, 0], "{reading}");
        assert!(
            elbow.iter().all(|goal| (2_040..=2_610).contains(goal)),
            "{reading}: elbow asked {elbow:?}"
        );
    }
}

/// Three bad reads of one joint in a row are a servo or a wire that cannot
/// be trusted: the body stops, naming the joint, and writes none of them.
#[test]
fn three_bad_reads_of_a_joint_in_a_row_stop_the_body_naming_it() {
    let (report, elbow, lamp) = misread_4ace(vec![(Duration::from_secs(4), 2, 37_639, 3)]);
    // It stops on the third, not after more steps tried as a failed read.
    let reads = lamp
        .read_times
        .iter()
        .filter(|at| **at >= Duration::from_secs(4));
    assert_eq!(reads.count(), 3, "{report:?}");
    assert!(
        matches!(
            report.stop,
            Stop::BadRead {
                joint: 3,
                position: 37_639,
                from: 2_040..=2_610,
            }
        ),
        "{report:?}"
    );
    assert_eq!(report.bad_reads, [0, 0, 3, 0, 0]);
    assert!(
        elbow.iter().all(|goal| (2_040..=2_610).contains(goal)),
        "elbow asked {elbow:?}"
    );
}

/// lamp-52e6, 2026-10-17: every run that stood ended on
/// `arm_peak_temperature [150,150]` while its logged steps read 43 to 54,
/// and single steps between them read 60 to 150 in replies whose positions
/// and loads were good. One reading of 150 is a bad temperature: counted,
/// never a peak, and the run goes on.
#[test]
fn a_shoulder_reading_150_degrees_once_is_counted_and_never_a_peak() {
    let (report, _, _) = misread_4ace_with(Vec::new(), |lamp| {
        lamp.event = Some((Duration::from_secs(4), 1, Event::HeatOnce(150)));
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.arm_peak_temperature, [45, 45]);
    assert_eq!(report.bad_temperatures, [0, 1, 0, 0, 0]);
    assert_eq!(report.bad_reads, [0; 5]);
}

/// Bad temperatures in a row, fewer than `temperature_steps`, are not heat
/// and do not stop the run: a shoulder reading 150 for 0.2 s is counted on
/// each read, never the peak, and the run ends as asked.
#[test]
fn bad_temperatures_in_a_row_do_not_stop_the_run() {
    let (report, _, lamp) = misread_4ace_with(Vec::new(), |lamp| {
        lamp.heats = vec![
            (Duration::from_secs(4), 1, 150),
            (Duration::from_millis(4_200), 1, 45),
        ];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let reads = lamp
        .read_times
        .iter()
        .filter(|at| (Duration::from_secs(4)..Duration::from_millis(4_200)).contains(*at))
        .count();
    assert!(reads >= 3, "{reads}");
    assert_eq!(usize::from(report.bad_temperatures[1]), reads);
    assert_eq!(report.arm_peak_temperature, [45, 45]);
}

/// Folded, the head pitch at `start`, with `heats` of it: how the run
/// ended and what it counted.
fn heated_pitch(start: u8, glitch: Option<u8>, heats: Vec<(Duration, usize, u8)>) -> BodyReport {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].temperature = start;
    lamp.event = glitch.map(|to| (Duration::from_millis(1_500), PITCH, Event::HeatOnce(to)));
    lamp.heats = heats;
    let news = script(&clock.time);
    run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {})
}

/// Real heat still stops it: a head that warms from 65 to 70 a degree
/// each 0.1 s, a rise `judge_temperatures` lets in, ends the run after `temperature_steps`
/// hot steps.
#[test]
fn a_joint_that_really_warms_still_stops_after_its_hot_steps() {
    let ramp = (66..=70)
        .zip(0..)
        .map(|(to, n)| (Duration::from_millis(1_500 + 100 * n), PITCH, to))
        .collect();
    let report = heated_pitch(65, None, ramp);
    let hot = Stop::Temperature {
        joint: 5,
        temperature: 70,
    };
    assert_eq!(report.stop, hot, "{report:?}");
    assert_eq!(report.bad_temperatures, [0; 5]);
}

/// A low first read does not hide real heat: the servo really at 70, only
/// its first read 40. 70 stays, so after `temperature_steps` reads it is
/// the good reading, and heat stops the run as on pai-voice.
#[test]
fn a_joint_really_at_70_after_a_first_read_of_40_still_stops_on_heat() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].temperature = 70;
    lamp.event = Some((Duration::ZERO, PITCH, Event::HeatOnce(40)));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    let hot = Stop::Temperature {
        joint: 5,
        temperature: 70,
    };
    assert_eq!(report.stop, hot, "{report:?}");
}

/// A jump that stays is not dropped for ever: 45, then 70 from 1.5 s, and
/// a steady 150, each end on heat as on pai-voice.
#[test]
fn a_jump_that_stays_becomes_the_reading_and_stops_on_heat() {
    for to in [70, 150] {
        let report = heated_pitch(45, None, vec![(Duration::from_millis(1_500), PITCH, to)]);
        let hot = Stop::Temperature {
            joint: 5,
            temperature: to,
        };
        assert_eq!(report.stop, hot, "{to}: {report:?}");
        assert_eq!(report.temperature_settles, vec![(5, 45, to)], "{to}");
        assert_eq!(
            report.bad_temperatures[4],
            // It settles on the read half of `temperature_steps` in.
            u16::from(Limits::FOLDED.temperature_steps / 2) - 1,
            "{to}"
        );
    }
}

/// One glitch within the old 15 is not let in to walk the reading: 47, one
/// read of 32, then 48. The run judges 48, not 32.
#[test]
fn a_glitch_of_32_between_47_and_48_is_dropped() {
    let report = heated_pitch(
        47,
        Some(32),
        vec![(Duration::from_millis(1_600), PITCH, 48)],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.bad_temperatures, [0, 0, 0, 0, 1]);
    assert_eq!(report.peak_temperature[0], 48);
}

/// The seventh's case (a): the servo at 60, one read of 63 let in, and its
/// register a degree down to 59 from the next read. The 59s are replaced
/// by 63 until they settle; a replaced read holds the heat streak, so the
/// one 63 never becomes 50 hot steps and nothing is let go.
#[test]
fn a_small_glitch_near_the_limit_then_a_flicker_down_is_not_heat() {
    let report = heated_pitch(
        60,
        Some(63),
        vec![(Duration::from_millis(1_510), PITCH, 59)],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.bad_temperatures[4] > 0, "{report:?}");
}

/// The seventh's 5 degrees a second row: the first read 5, the servo
/// rising from 45 at once. The rise settles a read at a time, so it is
/// judged on it within a second and stops on heat near the stop (69), not
/// at 120.
#[test]
fn a_fast_rise_after_a_low_first_read_still_stops_near_the_limit() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].temperature = 45;
    lamp.event = Some((Duration::ZERO, PITCH, Event::HeatOnce(5)));
    lamp.heats = (0..100)
        .map(|n| (Duration::from_millis(200 * (n + 1)), PITCH, 46 + n as u8))
        .collect();
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(
            report.stop,
            Stop::Temperature {
                joint: 5,
                temperature: 69..=75
            }
        ),
        "{report:?}"
    );
}

/// Folded until `until`, the head pitch at `start`, warmed by `heats`, its
/// temperature reading `readings` read by read from `from`.
fn scripted_pitch(
    start: u8,
    heats: Vec<(Duration, usize, u8)>,
    from: Duration,
    readings: Vec<Option<u8>>,
    until: Duration,
) -> (BodyReport, Lamp) {
    let (mut lamp, mut clock) = folded(until);
    lamp.servos[PITCH].temperature = start;
    lamp.heats = heats;
    lamp.flicker = Some((from, PITCH, readings, 0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    (report, lamp)
}

/// 150 and 5 by turns, `reads` reads.
fn by_turns(reads: usize) -> Vec<Option<u8>> {
    (0..reads)
        .map(|n| Some(if n % 2 == 0 { 150 } else { 5 }))
        .collect()
}

/// The seventh's 10:12 case: the last good 40, then the joint really
/// warming at 5 degrees a second behind 60 reads of 150 and 5 by turns,
/// then a 150 on one read in 27 (lamp-52e6's elbow rate). Its last good
/// one is cool, so no heat stop could see it: it ends as unreadable on the
/// 50th bad read in a row, within a second of the warming starting.
#[test]
fn a_joint_warming_behind_bad_reads_stops_as_unreadable_within_a_second() {
    let at = Duration::from_millis(1_500);
    let heats = (0..40)
        .map(|n| (at + Duration::from_millis(200 * n), PITCH, 41 + n as u8))
        .collect();
    let mut readings = by_turns(60);
    readings.extend((0..2_000).map(|n| (n % 27 == 0).then_some(150)));
    let (report, lamp) = scripted_pitch(40, heats, at, readings, Duration::from_secs(40));
    assert!(
        matches!(
            report.stop,
            Stop::BadTemperature {
                joint: 5,
                from: 40..=43,
                ..
            }
        ),
        "{report:?}"
    );
    let reads = lamp.read_times.iter().filter(|t| **t >= at).count();
    assert!(
        reads <= usize::from(Limits::FOLDED.temperature_steps) + 1,
        "{reads}"
    );
}

/// A joint already hot when its reads stop settling ends the same way.
#[test]
fn a_hot_joint_whose_reads_never_settle_stops_as_unreadable() {
    let ramp = (61..=70)
        .zip(0..)
        .map(|(to, n)| (Duration::from_millis(1_500 + 40 * n), PITCH, to))
        .collect();
    let at = Duration::from_millis(1_900);
    let (report, _) = scripted_pitch(60, ramp, at, by_turns(2_000), Duration::from_secs(8));
    assert!(
        matches!(report.stop, Stop::BadTemperature { joint: 5, .. }),
        "{report:?}"
    );
    assert_eq!(
        report.bad_temperatures[4],
        u16::from(Limits::FOLDED.temperature_steps)
    );
}

/// Glitches between good reads never end the run, however many: a cool
/// head with a 150 on one read in 27 runs its full 60 s. The stop counts
/// bad reads in a row only.
#[test]
fn a_cool_joint_glitching_one_read_in_27_runs_on_for_a_minute() {
    let readings = (0..3_100).map(|n| (n % 27 == 0).then_some(150)).collect();
    let (report, _) = scripted_pitch(
        45,
        Vec::new(),
        Duration::from_millis(1_500),
        readings,
        Duration::from_secs(60),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.bad_temperatures[4] > 100, "{report:?}");
    assert_eq!(report.peak_temperature[0], 45);
}

/// At lamp-52e6's measured rate, one read in 27 at random, a cool head runs
/// ten minutes and nothing stops it.
#[test]
fn a_cool_joint_glitching_at_random_one_read_in_27_runs_ten_minutes() {
    let mut seed: u32 = 0x5eed_1e57;
    let readings = (0..30_500)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8).is_multiple_of(27).then_some(150)
        })
        .collect();
    let (report, _) = scripted_pitch(
        45,
        Vec::new(),
        Duration::from_millis(1_500),
        readings,
        Duration::from_secs(600),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.bad_temperatures[4] > 900, "{report:?}");
    assert_eq!(report.peak_temperature[0], 45);
}

/// Garbage with one good read in 50 is still garbage: a head warmed to 70,
/// then 49 reads of 150 and 5 by turns and one true, again and again. A
/// good read takes one off the bad reads in a row instead of starting them
/// again, so it ends as unreadable within seconds (44.7 s before).
#[test]
fn garbage_with_one_good_read_in_50_still_stops_within_seconds() {
    let ramp = (61..=70)
        .zip(0..)
        .map(|(to, n)| (Duration::from_millis(1_500 + 40 * n), PITCH, to))
        .collect();
    let at = Duration::from_millis(1_900);
    let readings = (0..2_000)
        .map(|n| (n % 50 != 49).then_some(if n % 2 == 0 { 150 } else { 5 }))
        .collect();
    let (report, lamp) = scripted_pitch(60, ramp, at, readings, Duration::from_secs(8));
    assert!(
        matches!(report.stop, Stop::BadTemperature { joint: 5, .. }),
        "{report:?}"
    );
    let reads = lamp.read_times.iter().filter(|t| **t >= at).count();
    assert!(reads <= 150, "{reads}");
}

/// Every arm goal written, shoulder and elbow, in order.
fn arm_goal_writes(lamp: &Lamp) -> Vec<[u16; 2]> {
    lamp.goals
        .iter()
        .filter(|write| write.iter().any(|(id, _)| *id == 2))
        .map(|write| {
            [
                goal_of(write, Joint::BasePitch),
                goal_of(write, Joint::ElbowPitch),
            ]
        })
        .collect()
}

/// The arm folded down by steps of at most `ARM_GOAL_STEP` to the folded
/// pose (2,050 and 2,047), and then the whole lamp let go.
fn assert_folded_then_let_go(lamp: &Lamp) {
    let arm = arm_goal_writes(lamp);
    assert!(
        arm.windows(2).all(
            |pair| (0..2).all(|index| pair[0][index].abs_diff(pair[1][index]) <= ARM_GOAL_STEP)
        ),
        "{arm:?}"
    );
    assert_eq!(arm.last(), Some(&[2_050, 2_047]), "{arm:?}");
    assert!(
        (lamp.servos[1].position - 2_050.0).abs() <= 3.0,
        "{}",
        lamp.servos[1].position
    );
    assert!(let_go_of_the_whole_lamp(lamp), "{:?}", lamp.registers);
}

/// The reviewer's 11:50 and 12:15 cases on #1281: standing, an elbow whose
/// temperature reads 150 and 5 by turns from 8 s. Let go up, the lamp would
/// fall; held up, it may be heating with nothing to end it. It folds down
/// at its own pace, its arm goals a step at a time, is let go once folded,
/// and ends on `BadTemperature`. Started again 15 s later (the unit's
/// restart) with the elbow still unreadable, no arm is left up with torque
/// on.
#[test]
fn a_standing_lamp_whose_elbow_temperature_is_unreadable_folds_then_lets_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.flicker = Some((Duration::from_secs(8), 2, by_turns(5_000), 0));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || Some((Mood::Listening, 100)),
        |_| {},
    );
    assert!(report.stood, "{report:?}");
    assert!(
        matches!(report.stop, Stop::BadTemperature { joint: 3, .. }),
        "{report:?}"
    );
    let up = arm_goal_writes(&lamp);
    assert!(up.iter().any(|arm| arm[0] > 2_600), "{up:?}");
    assert_folded_then_let_go(&lamp);

    let again = lamp.time.get() + Duration::from_secs(15);
    lamp.time.set(again);
    let mut clock = Clock {
        time: lamp.time.clone(),
        cancel_at: again + Duration::from_secs(20),
        inhibit_at: None,
        extends: Rc::default(),
    };
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || Some((Mood::Listening, 100)),
        |_| {},
    );
    assert_ne!(report.stop, Stop::Cancelled, "{report:?}");
    for index in [1, 2] {
        let servo = lamp.servos[index];
        assert!(
            servo.torque == 0 || servo.position < 2_100.0,
            "{index}: {report:?}"
        );
    }
}

/// The seventh's 12:52 P3 on #1281: another surprise while a standing lamp
/// folds down let go of it mid-air. Stood up and asked to stop at 12 s, the
/// head turning hot, or unreadable, as it folds: it keeps folding, a step
/// at a time, and is let go folded, ending on that surprise.
#[test]
fn a_surprise_while_a_standing_lamp_folds_keeps_it_folding_then_lets_go() {
    for hot in [true, false] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let from = Duration::from_millis(12_300);
        if hot {
            lamp.heats = vec![(from, PITCH, 70)];
        } else {
            lamp.flicker = Some((from, PITCH, by_turns(5_000), 0));
        }
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Listening, 100)),
            |_| {},
        );
        assert!(report.stood, "{report:?}");
        if hot {
            assert!(
                matches!(report.stop, Stop::Temperature { joint: 5, .. }),
                "{report:?}"
            );
        } else {
            assert!(
                matches!(report.stop, Stop::BadTemperature { joint: 5, .. }),
                "{report:?}"
            );
        }
        assert_folded_then_let_go(&lamp);
    }
}
/// Folded, the same ends at once, let go: it is down already.
#[test]
fn a_folded_lamp_whose_elbow_temperature_is_unreadable_lets_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.flicker = Some((Duration::from_millis(1_500), 2, by_turns(2_000), 0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(report.stop, Stop::BadTemperature { joint: 3, .. }),
        "{report:?}"
    );
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
}

/// Found standing with an elbow too warm, or reading over 100 on every
/// read: it is not let go up nor left up held. It folds down first and is
/// let go folded, on `Temperature`.
#[test]
fn a_lamp_found_standing_with_a_warm_or_unreadable_elbow_folds_then_lets_go() {
    for (reads, temperature) in [(vec![], 70), (vec![Some(150); 6], 45)] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
            lamp.servos[index].position = at;
            lamp.servos[index].goal = at as u16;
            lamp.servos[index].status = 0;
        }
        lamp.servos[2].temperature = temperature;
        lamp.flicker = Some((Duration::ZERO, 2, reads, 0));
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        assert!(
            matches!(report.stop, Stop::Temperature { joint: 3, .. }),
            "{temperature}: {report:?}"
        );
        assert_folded_then_let_go(&lamp);
    }
}

/// A low first read, then the true value rising 5 degrees a second with a
/// 150 every 20 reads: each glitch is skipped by the settle, not a reason to
/// start it again, so the true value settles and heat stops it near the
/// limit (it ended as unreadable on a cool lamp before).
#[test]
fn a_true_value_settles_through_glitches_after_a_low_first_read() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.servos[PITCH].temperature = 45;
    lamp.event = Some((Duration::ZERO, PITCH, Event::HeatOnce(5)));
    lamp.heats = (0..100)
        .map(|n| (Duration::from_millis(200 * (n + 1)), PITCH, 46 + n as u8))
        .collect();
    let readings = (0..400).map(|n| (n % 20 == 19).then_some(150)).collect();
    lamp.flicker = Some((Duration::from_millis(20), PITCH, readings, 0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(
            report.stop,
            Stop::Temperature {
                joint: 5,
                temperature: 69..=79
            }
        ),
        "{report:?}"
    );
    assert_eq!(report.temperature_settles.first().map(|s| s.0), Some(5));
}

/// One glitch on the first read is read again before it is acted on: a
/// first read of 150 and then 45 twice, agreeing, starts as usual, nothing
/// let go.
#[test]
fn a_hot_first_read_that_does_not_repeat_starts_as_usual() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.event = Some((Duration::ZERO, PITCH, Event::HeatOnce(150)));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.hot_rereads, vec![[45; 5]; 2]);
    assert!(report.moved, "{report:?}");
}

/// Heat that repeats on the read again is acted on as before: refused, and
/// the whole lamp let go.
#[test]
fn a_hot_first_read_that_repeats_is_refused_as_before() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.servos[PITCH].temperature = 70;
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(&report.stop, Stop::Refused { why } if why.contains("70 already")),
        "{report:?}"
    );
    assert_eq!(report.hot_rereads, vec![[45, 45, 45, 45, 70]]);
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
}

/// A real heat found on the first read is not let in by one low glitch on
/// a read again: the head pitch truly at 70 reads 70, 5, 70, 70. Only the
/// last two agree, hot, so it is refused with nothing moved.
#[test]
fn a_hot_first_read_with_one_low_glitch_read_again_is_still_refused() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.servos[PITCH].temperature = 70;
    lamp.flicker = Some((Duration::ZERO, PITCH, vec![Some(70), Some(5)], 0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(&report.stop, Stop::Refused { why } if why.contains("70 already")),
        "{report:?}"
    );
    assert_eq!(report.hot_rereads.len(), 3, "{report:?}");
    assert_eq!(report.goal_writes, 0, "{report:?}");
    assert!(!report.moved, "{report:?}");
}

/// A read again that fails after a read found the joint hot is acted on
/// with the hottest read: refused and let go, not left held on a hot joint.
#[test]
fn a_failed_read_again_after_a_hot_first_read_is_refused_and_let_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.servos[PITCH].temperature = 70;
    lamp.silent_from = Some(Duration::from_micros(100));
    lamp.silent_until = Some(Duration::from_micros(400));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert!(
        matches!(&report.stop, Stop::Refused { why } if why.contains("70 already")),
        "{report:?}"
    );
    assert!(report.hot_rereads.is_empty(), "{report:?}");
    assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
}

/// A lamp found standing, its head pitch's first reads `reads` and then
/// what it is (45): run until asked to stop at 1 s.
fn found_standing_with_first_reads(reads: Vec<Option<u8>>) -> (BodyReport, Lamp) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.arm_moves = true;
    for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
        lamp.servos[index].position = at;
        lamp.servos[index].goal = at as u16;
        lamp.servos[index].status = 0;
    }
    lamp.flicker = Some((Duration::ZERO, PITCH, reads, 0));
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 60)),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    (report, lamp)
}

/// No torque off was written to the shoulder or the elbow.
fn arm_never_let_go(lamp: &Lamp) -> bool {
    !lamp
        .registers
        .iter()
        .any(|(id, address, data)| (*id == 2 || *id == 3) && *address == 40 && data == &[0])
}

/// Two glitches of 150 in a row on the first reads are not heat: a read
/// over 100 never agrees hot. 150, 150, then 45 and 45 starts as usual,
/// and a lamp found standing is not let go.
#[test]
fn two_first_reads_of_150_then_45_start_as_usual_standing() {
    let (report, lamp) = found_standing_with_first_reads(vec![Some(150), Some(150)]);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.hot_rereads.len(), 3, "{report:?}");
    assert!(arm_never_let_go(&lamp), "{:?}", lamp.registers);
    assert_eq!((lamp.servos[1].torque, lamp.servos[2].torque), (1, 1));
}

/// Goal writes that name servo `id` after `after`.
fn goals_to_after(lamp: &Lamp, id: u8, after: Duration) -> usize {
    lamp.goals
        .iter()
        .zip(&lamp.goal_times)
        .filter(|(write, at)| **at > after && write.iter().any(|(to, _)| *to == id))
        .count()
}

/// The reviewer's 13:14 P2 on #1296: a status flag is the servo's own
/// protection, and a goal turns a servo that cut itself out back on. Stood
/// up and asked to stop at 12 s, a joint raising 0x20 at 12.5 s is written
/// no goal after that. The elbow, without which the arm cannot fold, lets
/// go at once; the head's pitch is left as it is while the arm folds.
#[test]
fn a_flag_while_a_standing_lamp_folds_writes_that_joint_nothing_more() {
    for (index, id) in [(2usize, 3u8), (PITCH, 5)] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(12));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let at = Duration::from_millis(12_500);
        lamp.event = Some((at, index, Event::Flag(0x20)));
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Listening, 100)),
            |_| {},
        );
        assert!(report.stood, "{report:?}");
        assert!(
            matches!(report.stop, Stop::Status { joint, now: 0x20, .. } if joint == id),
            "{report:?}"
        );
        assert_eq!(
            goals_to_after(&lamp, id, at + Duration::from_millis(40)),
            0,
            "{id}"
        );
        if id == 5 {
            assert_folded_then_let_go(&lamp);
        } else {
            assert!(lamp.servos[1].position > 2_100.0, "{report:?}");
            assert!(let_go_of_the_whole_lamp(&lamp), "{:?}", lamp.registers);
        }
    }
}

/// The reviewer's 13:14 P3 on #1296: found standing, a head joint with
/// torque off and over 100 on every read may be the servo's own heat
/// cut-out. It is not taken hold of nor written a goal: the arm folds
/// without it, then all five are let go. The 13:31 P3: the same with
/// `--torque on`, whose start takes hold of a joint found without torque.
#[test]
fn a_head_found_without_torque_and_unreadable_is_left_while_the_arm_folds() {
    for torque_on in [false, true] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
            lamp.servos[index].position = at;
            lamp.servos[index].goal = at as u16;
            lamp.servos[index].status = 0;
        }
        lamp.servos[PITCH].torque = 0;
        // A take-hold would be let through, as on lamp-52e6.
        lamp.may_take_hold = torque_on;
        lamp.flicker = Some((Duration::ZERO, PITCH, vec![Some(150); 100_000], 0));
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits {
                torque_on,
                ..Limits::FOLDED
            },
            Some(HOME),
            Some(standing(100, 60)),
            || Some((Mood::Resting, 0)),
            |_| {},
        );
        assert!(
            matches!(&report.stop, Stop::Refused { why }
                if why == "temperature unreadable at start: wrist_pitch reads 150"),
            "{report:?}"
        );
        assert!(report.torque_given.is_empty(), "{report:?}");
        assert!(
            !lamp
                .registers
                .iter()
                .any(|(id, address, data)| *id == 5 && *address == 40 && data.first() == Some(&1)),
            "{:?}",
            lamp.registers
        );
        assert_eq!(goals_to_after(&lamp, 5, Duration::ZERO), 0);
        assert!(
            !lamp
                .registers
                .iter()
                .any(|(id, address, _)| *id == 5 && *address != 40),
            "{:?}",
            lamp.registers
        );
        assert_folded_then_let_go(&lamp);
    }
}

/// The reviewer's 12:36 P3 on #1281: a lamp found standing whose start is
/// refused with nothing written (head pitch 150 on every read, or its torque
/// off) was left up, held, by every restart. It folds down first, a step at
/// a time, then is let go and the run ends on the refusal. Started again
/// 15 s later, it is refused folded and nothing is left powered.
#[test]
fn a_lamp_found_standing_whose_start_is_refused_folds_then_lets_go() {
    let cases: [(Option<u8>, u8, &str); 2] = [
        (
            Some(150),
            1,
            "temperature unreadable at start: wrist_pitch reads 150",
        ),
        (None, 0, "wrist_pitch torque is not on"),
    ];
    for (read, torque, why_wanted) in cases {
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 1_900.0)] {
            lamp.servos[index].position = at;
            lamp.servos[index].goal = at as u16;
            lamp.servos[index].status = 0;
        }
        lamp.servos[PITCH].torque = torque;
        lamp.may_take_hold = torque == 0;
        lamp.flicker = Some((Duration::ZERO, PITCH, vec![read; 100_000], 0));
        let run = |lamp: &mut Lamp, clock: &mut Clock| {
            run_standing(
                lamp,
                clock,
                Limits::FOLDED,
                Some(HOME),
                Some(standing(100, 60)),
                || Some((Mood::Resting, 0)),
                |_| {},
            )
        };
        let report = run(&mut lamp, &mut clock);
        assert!(
            matches!(&report.stop, Stop::Refused { why } if why == why_wanted),
            "{report:?}"
        );
        assert_folded_then_let_go(&lamp);

        let again = lamp.time.get() + Duration::from_secs(15);
        lamp.time.set(again);
        let mut clock = Clock {
            time: lamp.time.clone(),
            cancel_at: again + Duration::from_secs(20),
            inhibit_at: None,
            extends: Rc::default(),
        };
        let report = run(&mut lamp, &mut clock);
        assert!(matches!(report.stop, Stop::Refused { .. }), "{report:?}");
        assert!(lamp.servos.iter().all(|servo| servo.torque == 0));
    }
}

/// A first read at the limit with a cool read agreeing after it is not
/// heat: both agreeing reads must be hot. 69, then 68, starts as usual
/// (70 and 70: `a_hot_first_read_that_repeats_is_refused_as_before`).
#[test]
fn a_first_read_at_the_limit_then_one_below_starts_as_usual() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.servos[PITCH].temperature = 68;
    lamp.flicker = Some((Duration::ZERO, PITCH, vec![Some(69)], 0));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.hot_rereads, vec![[45, 45, 45, 45, 68]]);
    assert!(report.moved, "{report:?}");
}

/// A folded lamp's arm is not judged on heat at the start, so a warm
/// shoulder is not read again: folded, the shoulder at 65 starts as usual.
#[test]
fn a_folded_lamps_warm_shoulder_is_not_read_again() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    lamp.servos[1].temperature = 65;
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.hot_rereads.is_empty(), "{report:?}");
    assert!(report.moved, "{report:?}");
}

/// A replaced read holds the heat streak, neither adding to it nor
/// resetting it: 30 hot reads at a true 62, one 65 let in, then 24 reads at
/// a true 61 replaced by 65 until they settle. Counted as hot, the streak
/// would reach 55 and stop on heat.
fn hot_streak_then_held_reads() -> Vec<Option<u8>> {
    let mut readings = vec![Some(62); 30];
    readings.push(Some(65));
    readings.extend([Some(61); 24]);
    readings
}

/// The hold on the head: the streak of 30 then the 24 held reads never
/// reach 50 hot steps.
#[test]
fn held_reads_after_a_hot_streak_do_not_add_to_the_head_heat_streak() {
    let (report, _) = scripted_pitch(
        61,
        Vec::new(),
        Duration::from_millis(1_500),
        hot_streak_then_held_reads(),
        Duration::from_secs(4),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.temperature_settles, vec![(5, 65, 61)], "{report:?}");
}

/// The hold on a standing arm: the same reads on the shoulder of a lamp
/// that has stood up never make it sit down for heat.
#[test]
fn held_reads_after_a_hot_streak_do_not_add_to_the_arm_heat_streak() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.servos[1].temperature = 61;
    lamp.flicker = Some((
        Duration::from_millis(7_500),
        1,
        hot_streak_then_held_reads(),
        0,
    ));
    let news = spoken_to(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 5)),
        news,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.stood && report.retreats.is_empty(), "{report:?}");
    assert_eq!(report.temperature_settles, vec![(2, 65, 61)], "{report:?}");
}

/// lamp-4ace's shoulder on 2026-10-17, which ended at 15:25:38 on
/// `BadTemperature` after 618,587 steps though every read was under 62: its
/// register read about 55 and 59 to 61 by turns. Here, a minute at a time,
/// 60 and 61 with a 55 one read in 66 (its 9,354 bad of 618,587), then 55
/// with a 59 to 61 one read in 8, which ended it.
fn flapping_4ace_shoulder(reads: usize, low: u8, high: u8) -> Vec<Option<u8>> {
    (0..reads)
        .map(|n| {
            let minute = (n / 3_000) % 2 == 0;
            Some(match (minute, n % 66 == 65, n % 8 == 7) {
                (true, true, _) => low,
                (true, false, _) => high - u8::from(n % 2 == 0),
                (false, _, true) => high - (n % 3) as u8,
                (false, _, false) => low,
            })
        })
        .collect()
}

/// That shoulder, standing for 20 minutes (awake the whole run, so an arm
/// heat retreat would show): never ended as unreadable, and
/// judged on its higher values, 61.
#[test]
fn a_shoulder_flapping_between_55_and_61_runs_20_minutes_judged_at_61() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1_210));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.servos[1].temperature = 60;
    lamp.flicker = Some((
        Duration::from_millis(7_500),
        1,
        flapping_4ace_shoulder(62_000, 55, 61),
        0,
    ));
    let news = spoken_to(&clock.time);
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 1_300)),
        news,
        |_| {},
    );
    assert_eq!(
        report.stop,
        Stop::Cancelled,
        "{:?} {:?}",
        report.stop,
        report.bad_temperatures
    );
    assert!(
        report.stood && report.retreats.is_empty(),
        "{:?}",
        report.retreats
    );
    assert!(
        report.arm_peak_temperature[0] >= 61,
        "{:?}",
        report.arm_peak_temperature
    );
    assert!(
        report.temperature_flaps[1] > 0
            && report.temperature_flaps[1] <= report.bad_temperatures[1],
        "{:?}",
        report.temperature_flaps
    );
    assert!(
        report.bad_temperatures[1] > 1_000,
        "{:?}",
        report.bad_temperatures
    );
}

/// The same flap two degrees over the limit, 67 and 71 by turns, is heat:
/// judged on 71, it stops on `Temperature`, not as unreadable.
#[test]
fn a_joint_flapping_between_67_and_71_stops_on_heat() {
    let readings = (0..3_000)
        .map(|n| Some(if n % 2 == 0 { 71 } else { 67 }))
        .collect();
    let (report, _) = scripted_pitch(
        67,
        Vec::new(),
        Duration::from_millis(1_500),
        readings,
        Duration::from_secs(60),
    );
    assert!(
        matches!(
            report.stop,
            Stop::Temperature {
                joint: 5,
                temperature: 69..
            }
        ),
        "{report:?}"
    );
    // The exit report as the body prints it reads back through
    // `pai-body exit-report`: a renamed field fails here.
    let line = format!(
        "pai-body[1]: {{\"port\":{{}},\"body\":{}}}",
        serde_json::to_string(&report).unwrap()
    );
    let Some(crate::exit_report::Found::Read(summary)) = crate::exit_report::summary(&line) else {
        panic!("no readable exit report in {line}");
    };
    assert!(
        summary.contains("\nstop: wrist_pitch (joint 5): too hot at "),
        "{summary}"
    );
    // Every field is read by its name: one renamed would say "not in this
    // report" here.
    assert!(!summary.contains("not in this report"), "{summary}");
    assert!(
        summary.contains("\ntemperature_flaps: base_yaw "),
        "{summary}"
    );
}

/// eighth's probe on #1347: a cool head at 56 whose register reads 57 to
/// 66 on one read in 27 at random (lamp-52e6's rate) runs ten minutes. Lone
/// glitches inside the flap window hold; none adds up to heat.
#[test]
fn a_cool_joint_glitching_within_the_flap_window_runs_ten_minutes() {
    let mut seed: u32 = 0x5eed_1e57;
    let readings = (0..30_500)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Some(if (seed >> 8).is_multiple_of(27) {
                57 + ((seed >> 20) % 10) as u8
            } else {
                56
            })
        })
        .collect();
    let (report, _) = scripted_pitch(
        56,
        Vec::new(),
        Duration::from_millis(1_500),
        readings,
        Duration::from_secs(600),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
}

/// A sensor whose reads are all 4 to 10 from a stale good one is still
/// unreadable: last good 60, then 64 and 70 by turns (a joint really at
/// 70), ends on `BadTemperature` within about a second, as on pai-voice;
/// a flap holds only next to its good value. So does the 60/64 flap after
/// a last good 55, which never reads 55 again.
#[test]
fn reads_within_the_flap_window_of_a_stale_good_one_still_stop() {
    for (good, low, high) in [(60, 64, 70), (55, 60, 64)] {
        let at = Duration::from_millis(1_500);
        let readings = (0..3_000)
            .map(|n| Some(if n % 2 == 0 { low } else { high }))
            .collect();
        let (report, lamp) =
            scripted_pitch(good, Vec::new(), at, readings, Duration::from_secs(60));
        assert!(
            matches!(
                report.stop,
                Stop::BadTemperature { joint: 5, .. } | Stop::Temperature { joint: 5, .. }
            ),
            "{good}: {report:?}"
        );
        if good == 60 {
            assert!(
                matches!(report.stop, Stop::BadTemperature { from: 60, .. }),
                "{report:?}"
            );
        }
        let reads = lamp.read_times.iter().filter(|t| **t >= at).count();
        assert!(reads <= 75, "{good}: {reads}");
    }
}

/// The reviewer's noise probes on #1347: reads 4 to 10 from a good 60 that
/// never repeat within 2 are bad reads, though the 60 comes back. A joint
/// really near 70 read as 64 to 70 at random with its last good 60 again
/// one read in 8, or as 64 and 70 by turns with 60 once in 3, 6, 8, 11 or
/// 12, ends on `BadTemperature` within about 3 s, as on pai-voice.
#[test]
fn lone_flaps_around_a_good_value_that_returns_still_stop() {
    let mut seed: u32 = 0x5eed_1e57;
    let random = (0..3_000)
        .map(|n| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Some(if n % 8 == 7 {
                60
            } else {
                64 + ((seed >> 20) % 7) as u8
            })
        })
        .collect::<Vec<_>>();
    let mut cases = vec![(8, random)];
    for every in [3, 6, 8, 11, 12] {
        let turns = (0..3_000)
            .map(|n| {
                Some(if n % every == every - 1 {
                    60
                } else if n % 2 == 0 {
                    64
                } else {
                    70
                })
            })
            .collect();
        cases.push((every, turns));
    }
    for (every, readings) in cases {
        let at = Duration::from_millis(1_500);
        let (report, lamp) = scripted_pitch(60, Vec::new(), at, readings, Duration::from_secs(60));
        assert!(
            matches!(report.stop, Stop::BadTemperature { joint: 5, .. }),
            "{every}: {report:?}"
        );
        let last = lamp.read_times.last().copied().unwrap_or_default();
        assert!(last <= at + Duration::from_secs(3), "{every}: {last:?}");
    }
}

/// Taking hold of an arm joint writes its goal by itself, and that write is
/// checked as every other arm goal is: an elbow found without torque
/// outside its window is not given that as its goal.
#[test]
fn an_arm_joint_taken_hold_of_outside_its_window_is_not_given_that_goal() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.servos[2].torque = 0;
    lamp.servos[2].position = 3_900.0;
    lamp.servos[2].goal = 3_900;
    let report = run_standing(
        &mut lamp,
        &mut clock,
        Limits {
            torque_on: true,
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 5)),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert!(
        lamp.registers
            .iter()
            .all(|(id, address, _)| (*id, *address) != (3, 42)),
        "{:?}",
        lamp.registers
    );
    assert!(
        matches!(
            report.stop,
            Stop::Window {
                joint: 3,
                goal: 3_900,
                ..
            }
        ),
        "{report:?}"
    );
}

/// #6834: an elbow left limp outside its window (a customer lamp's at
/// 3,226, its window 1,740..=2,991) made every `--torque on` start end on
/// `Stop::Window` within a second, and systemd gave up. With
/// `--refused-let-go` the start is not a silent stop: the arm is let go
/// as it was found, never given that goal, the lamp asks a person to fold
/// it (`ARM_FOLD`, what the voice says), and it starts by itself once the
/// arm is folded inside its window.
#[test]
fn an_arm_joint_found_limp_outside_its_window_asks_to_be_folded_and_starts_once_it_is() {
    let start = |cancel_at: Duration, hands: Vec<(Duration, Duration, usize, f32)>| {
        let (mut lamp, mut clock) = folded(cancel_at);
        lamp.may_take_hold = true;
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        lamp.servos[2].torque = 0;
        lamp.servos[2].position = 3_900.0;
        lamp.servos[2].goal = 3_900;
        lamp.hands = hands;
        let mut said = Vec::new();
        let report = run_standing(
            &mut lamp,
            &mut clock,
            Limits {
                torque_on: true,
                refused_let_go: true,
                ..Limits::FOLDED
            },
            Some(HOME),
            Some(standing(100, 5)),
            || Some((Mood::Resting, 0)),
            |glimpse: &Glimpse| said.push(glimpse.waiting),
        );
        (report, lamp, said)
    };
    // Nobody folds it: it asks until asked to stop, the elbow let go and
    // never given its goal where it lies.
    let (report, lamp, said) = start(Duration::from_secs(30), Vec::new());
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_FOLD), "{report:?}");
    assert!(said.contains(&Some(ARM_FOLD)), "{said:?}");
    assert_eq!(lamp.servos[2].torque, 0);
    assert!(
        !lamp
            .goals
            .iter()
            .flatten()
            .any(|(id, goal)| *id == 3 && *goal > 3_000),
        "{:?}",
        lamp.goals
    );
    // A hand folds it at 10 s: it takes hold and starts as it would have.
    let (report, lamp, said) = start(
        Duration::from_secs(40),
        vec![(Duration::from_secs(10), Duration::from_secs(14), 2, 2_047.0)],
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_FOLD), "{report:?}");
    assert!(
        said.last().is_some_and(Option::is_none),
        "started again: {:?}",
        said.last()
    );
    assert_eq!(lamp.servos[2].torque, 1);
}

/// An arm goal moves at most `ARM_GOAL_STEP` a step from the last one
/// written, however near the arm reads: 240 counts from a goal and a
/// reading both at 2047 is refused, and a hold may only lie between the
/// last goal and where the arm steadily reads.
#[test]
fn an_arm_goal_is_never_more_than_a_step_from_the_last_unless_it_holds_where_the_arm_is() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[2].status = 0;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        bus.send_goals(HOME, Some([2_050, 2_047])).unwrap();
        assert!(bus.send_goals(HOME, Some([2_050, 2_287])).is_err());
        assert!(matches!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 2_287,
                from: 2_047,
                ..
            })
        ));
    }
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == Joint::ElbowPitch.id())
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_047]);
}

/// The seventh's probe on #1192: lamp-4ace folded at rest, the elbow truly
/// at 2049, reads 900 counts off from the last step before it is asked to
/// stop on. That reading is never written back as the elbow's goal at the
/// exit, however long it stays.
#[test]
fn an_elbow_read_far_off_in_the_last_step_is_not_written_back_at_the_exit() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
    {
        servo.position = at;
        servo.goal = at as u16;
        servo.status = 0;
    }
    lamp.event = Some((Duration::from_millis(9_980), 2, Event::Push(900.0)));
    let limits = Limits {
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..gesture_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(lamp_4ace_standing().idling(true)),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert!(
        elbow.iter().all(|goal| goal.abs_diff(2_049) <= 50),
        "{elbow:?} {:?}",
        report.stop
    );
    // It stays there, so three reads in a row are bad: the body stops on it.
    assert!(
        matches!(
            report.stop,
            Stop::BadRead {
                joint: 3,
                position: 2_949,
                from: 2_049,
            }
        ),
        "{report:?}"
    );
}

/// Head and base goals are checked at the wire too: one past 4095, in the
/// sync write or by itself, is never written.
#[test]
fn a_head_goal_past_the_servos_range_never_reaches_the_wire() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.may_take_hold = true;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, None);
        bus.samples().unwrap();
        bus.send_goals(HOME, None).unwrap();
        assert!(bus.send_goals([2_000, 2_044, 37_639], None).is_err());
        assert!(matches!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 1,
                goal: 37_639,
                window: (0, 4_095),
                from: 2_015,
            })
        ));
        assert!(bus.write_goal(Joint::WristRoll, 4_096, false).is_err());
        assert!(matches!(
            bus.refused.take(),
            Some(Stop::Window { joint: 4, .. })
        ));
    }
    assert_eq!(lamp.goals, [vec![(5, 2_000), (4, 2_044), (1, 2_015)]]);
    assert!(lamp.registers.is_empty(), "{:?}", lamp.registers);
}

/// Part 4 of #1192: the hold at the end of a run that ended on a surprise
/// writes the arm where it was last read, not the goal last written to it,
/// which may be the one that ended the run. The elbow pushed 200 counts off
/// its goal ends the run on `Tracking`, and is held where it was pushed.
#[test]
fn the_hold_after_a_surprise_writes_the_arm_where_it_was_last_read() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
    {
        servo.position = at;
        servo.goal = at as u16;
        servo.status = 0;
    }
    lamp.event = Some((Duration::from_millis(4_000), 2, Event::Push(200.0)));
    let limits = Limits {
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..gesture_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(lamp_4ace_standing().idling(true)),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    assert_eq!(
        report.stop,
        Stop::Tracking {
            joint: 3,
            goal: 2_049,
            position: 2_249,
        },
        "{report:?}"
    );
    assert!(report.held_at.is_some(), "{report:?}");
    let last = lamp.goals.last().unwrap();
    assert!(last.contains(&(3, 2_249)), "{last:?}");
}

/// The seventh's 03:33 probe on #1192: the elbow truly at 2049 reads 2289
/// or 2349 (under `READ_JUMP`, steady) from the last steps before it is
/// asked to stop. The exit, the one write that keeps torque on, never
/// writes it: the run ends on `Window` and lets go.
#[test]
fn a_steady_wrong_elbow_reading_before_cancelled_is_not_written_at_the_exit() {
    for (from, reading) in [(9_900, 2_289), (9_960, 2_289), (9_900, 2_349)] {
        let (report, elbow, _) =
            misread_4ace(vec![(Duration::from_millis(from), 2, reading, u8::MAX)]);
        assert!(
            elbow.iter().all(|goal| goal.abs_diff(2_049) <= 50),
            "{from} {reading}: {elbow:?} {:?}",
            report.stop
        );
        assert!(
            matches!(
                report.stop,
                Stop::Window {
                    joint: 3,
                    goal,
                    from: 2_049,
                    ..
                } if goal == reading
            ),
            "{from} {reading}: {report:?}"
        );
    }
}

/// A hold where the arm is asks only for a reading the arm has held for a
/// step: the elbow reads 200 counts off in the very step its servo flags a
/// fault. The hold does not write that reading, and the run ends on the
/// fault, not on the refused hold.
#[test]
fn a_hold_at_a_reading_that_just_jumped_is_not_written_and_the_fault_stands() {
    let at = Duration::from_secs(4);
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, position) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
    {
        servo.position = position;
        servo.goal = position as u16;
        servo.status = 0;
    }
    lamp.misreads = vec![(at, 2, 2_249, u8::MAX)];
    lamp.event = Some((at, 2, Event::Flag(0x20)));
    let limits = Limits {
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..gesture_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(lamp_4ace_standing().idling(true)),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert!(
        elbow.iter().all(|goal| goal.abs_diff(2_049) <= 50),
        "{elbow:?} {:?}",
        report.stop
    );
    assert!(
        matches!(report.stop, Stop::Status { joint: 3, .. }),
        "{report:?}"
    );
}

/// Three bad reads in a row end the run on the third, whatever it is doing:
/// the reads made from when they begin.
fn reads_from(lamp: &Lamp, from: Duration) -> usize {
    lamp.read_times.iter().filter(|at| **at >= from).count()
}

/// While the head wakes out of the base, three bad reads of the elbow stop
/// the body on the third.
#[test]
fn three_bad_reads_while_waking_stop_the_body_on_the_third() {
    let from = Duration::from_secs(2);
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.servos[PITCH].position = 2_095.0;
    lamp.servos[PITCH].goal = 2_095;
    lamp.misreads = vec![(from, 2, 37_639, 3)];
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert!(
        matches!(report.stop, Stop::BadRead { joint: 3, .. }),
        "{report:?}"
    );
    assert_eq!(reads_from(&lamp, from), 3, "{report:?}");
}

/// While a shoulder left up is lowered, three bad reads of the base stop
/// the body on the third.
#[test]
fn three_bad_reads_while_lowering_the_shoulder_stop_the_body_on_the_third() {
    let from = Duration::from_secs(10);
    let (mut lamp, mut clock) = folded(Duration::from_secs(70));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [
        (YAW, 1_979.0),
        (1, 2_633.0),
        (2, 2_074.0),
        (ROLL, 2_101.0),
        (PITCH, 2_029.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    lamp.misreads = vec![(from, YAW, 37_639, 3)];
    lamp.heavy = Some((PITCH, 1_850.0, 37.0, 232));
    let limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    // Spoken to once it is awake.
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() > Duration::from_secs(50) {
            (Mood::Listening, 120)
        } else {
            (Mood::Resting, 0)
        })
    };
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        news,
        |_| {},
    );
    // Three bad reads stop the fold; the lamp then stays up, held where it
    // stopped, asking for a hand (#5693), and the run ends only when asked.
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.kept_holding, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_HELD), "{report:?}");
    assert!(report.lowered.is_some(), "{report:?}");
    // It stops on the third, and then stays up reading while it holds.
    assert!(reads_from(&lamp, from) >= 3, "{report:?}");
}

/// While a shoulder left up is lowered, its servo flags a fault in the
/// step it reads 200 counts off. The hold where it is asks only for a
/// reading the arm has held for a step, so it does not write that one, and
/// the run ends on the fault.
#[test]
fn a_fault_while_lowering_the_shoulder_stands_whatever_its_hold() {
    let at = Duration::from_secs(10);
    let (mut lamp, mut clock) = folded(Duration::from_secs(70));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [
        (YAW, 1_979.0),
        (1, 2_633.0),
        (2, 2_074.0),
        (ROLL, 2_101.0),
        (PITCH, 2_029.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    lamp.misreads = vec![(at, 1, 2_200, u8::MAX)];
    lamp.event = Some((at, 1, Event::Flag(0x20)));
    lamp.heavy = Some((PITCH, 1_850.0, 37.0, 232));
    let limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    // Spoken to once it is awake.
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() > Duration::from_secs(50) {
            (Mood::Listening, 120)
        } else {
            (Mood::Resting, 0)
        })
    };
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        news,
        |_| {},
    );
    let shoulder = goals_of(&lamp, Joint::BasePitch);
    assert!(!shoulder.contains(&2_200), "{shoulder:?}");
    // The fault stops the fold; the lamp stays up, held where it stopped,
    // asking for a hand (#5693), the flagged joint never followed.
    assert!(
        matches!(report.stop, Stop::Cancelled | Stop::Status { joint: 2, .. }),
        "{report:?}"
    );
    assert!(report.kept_holding, "{report:?}");
}

/// The seventh's 04:03 probe on #1192: the elbow, truly at 2049 with its
/// goal register there, reads 2117 from the very first read. Its first goal
/// is that reading; the next step asks it back to the register, 68 counts
/// at once, and is refused. That ends the run at that step on `Window`,
/// not tried again as a failed write.
#[test]
fn an_arm_goal_refused_in_a_step_ends_the_run_at_that_step() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_049.0, 2_047.0, 1_948.0])
    {
        servo.position = at;
        servo.goal = at as u16;
        servo.status = 0;
    }
    // Wrong for the whole run: more reads than one entry gives.
    lamp.misreads = vec![(Duration::ZERO, 2, 2_117, u8::MAX); 4];
    let limits = Limits {
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..gesture_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(lamp_4ace_standing().idling(true)),
        None,
        || Some((Mood::Resting, 0)),
        Asked::default,
        |_| {},
    );
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_117], "{report:?}");
    assert_eq!(
        report.stop,
        Stop::Window {
            joint: 3,
            goal: 2_049,
            window: (1_627, 3_022),
            from: 2_117,
        },
        "{report:?}"
    );
    assert_eq!(report.missed_reads, 0, "{report:?}");
}

/// The reviewer's 04:14 probe on #1192: lamp-4ace talked to from 1 to 3 s,
/// awake 5 s, so it stands, folds and comes to rest. The elbow, truly at
/// 2047, reads 2189 from somewhere between 13 and 15.5 s on. Coming to
/// rest takes the arm's resting goal from where it reads only within a
/// step of the goal it had: that reading is never written.
#[test]
fn a_steady_wrong_elbow_reading_as_the_arm_comes_to_rest_is_not_its_resting_goal() {
    for start in [13_000, 14_000, 15_000, 15_500] {
        let start = Duration::from_millis(start);
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        for (servo, at) in lamp
            .servos
            .iter_mut()
            .zip([2_028.0, 2_054.0, 2_047.0, 2_047.0, 1_948.0])
        {
            servo.position = at;
            servo.goal = at as u16;
            servo.status = 0;
        }
        lamp.misreads = vec![(start, 2, 2_189, u8::MAX); 4];
        let up = Standing::new(
            [2_048, 2_047],
            [1_772, 2_043, 2_015, 2_657, 2_602],
            100,
            6,
            5,
            [950, 950],
        )
        .unwrap();
        let time = clock.time.clone();
        let news = move || {
            Some(
                if (Duration::from_secs(1)..Duration::from_secs(3)).contains(&time.get()) {
                    (Mood::Listening, 100)
                } else {
                    (Mood::Resting, 0)
                },
            )
        };
        let report = run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some([1_950, 2_043, 2_015]),
            Some(up),
            None,
            news,
            Asked::default,
            |_| {},
        );
        assert!(report.stood, "{report:?}");
        let late: Vec<u16> = lamp
            .goals
            .iter()
            .zip(&lamp.goal_times)
            .filter(|(_, at)| **at >= start)
            .flat_map(|(write, _)| write.iter())
            .filter(|(id, _)| *id == 3)
            .map(|(_, goal)| *goal)
            .collect();
        // Still folding at the start or already down: from then on the
        // elbow is only ever asked down, to its rest at 2047.
        assert!(
            late.windows(2).all(|pair| pair[1] <= pair[0])
                && late.last().is_none_or(|goal| goal.abs_diff(2_047) <= 50),
            "{start:?}: {late:?} {:?}",
            report.stop
        );
    }
}

/// An arm pose whose window (420 either side) would reach past 0 or 4095
/// is refused, so no window is ever cut at the seam.
#[test]
fn an_arm_pose_whose_window_would_reach_the_seam_is_refused() {
    let pose = |folded: [u16; 2], shoulder: u16, elbow: u16| {
        Standing::new(
            folded,
            [1_772, 2_043, 2_015, shoulder, elbow],
            100,
            6,
            90,
            [950, 950],
        )
    };
    assert!(pose([2_048, 2_047], 2_657, 2_602).is_ok());
    assert!(pose([2_048, 3_400], 2_657, 3_675).is_ok());
    assert!(pose([2_048, 3_400], 2_657, 3_676).is_err());
    assert!(pose([420, 2_047], 600, 2_602).is_ok());
    assert!(pose([419, 2_047], 600, 2_602).is_err());
}

/// One lamp's standing flags: `--stand`, `--folded-arm`, `--home` and
/// `--arm-load`.
struct Flags {
    stand: [u16; 5],
    folded: [u16; 2],
    home: [u16; 3],
    load: [u16; 2],
}

const PAI_4ACE: Flags = Flags {
    stand: [1_772, 2_043, 2_015, 2_657, 2_602],
    folded: [2_048, 2_047],
    home: [1_950, 2_043, 2_015],
    load: [950, 950],
};

const PAI_52E6: Flags = Flags {
    stand: [1_772, 2_035, 2_035, 2_657, 2_602],
    folded: [2_053, 2_069],
    home: [1_771, 2_035, 2_035],
    load: [560, 560],
};

/// A lamp with these flags, found folded, run for `seconds` as its unit
/// runs it (give way, limp, wake, rest glance, idle), awake `awake` s after
/// it is talked to from 1 to 3 s and in each of `talks`, `prepare`d, asked
/// to nod at each of `nods`. The run's end and every arm goal write,
/// shoulder and elbow.
fn standing_session(
    flags: &Flags,
    seconds: u64,
    awake: u16,
    talks: &[(Duration, Duration)],
    nods: &[Duration],
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Vec<[u16; 2]>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let found = [
        flags.home[2],
        flags.folded[0],
        flags.folded[1],
        flags.home[1],
        flags.home[0],
    ];
    for (servo, at) in lamp.servos.iter_mut().zip(found) {
        servo.position = f32::from(at);
        servo.goal = at;
        servo.status = 0;
    }
    prepare(&mut lamp);
    let up = Standing::new(flags.folded, flags.stand, 100, 6, awake, flags.load)
        .unwrap()
        .idling(true);
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        limp: true,
        wake: true,
        rest_glance: true,
        look_at_name: true,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let mut talks = talks.to_vec();
    talks.push((Duration::from_secs(1), Duration::from_secs(3)));
    let news = move || {
        let now = time.get();
        Some(
            if talks
                .iter()
                .any(|(from, until)| (*from..*until).contains(&now))
            {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            },
        )
    };
    let asked_at = clock.time.clone();
    let mut due: Vec<Duration> = nods.to_vec();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(flags.home),
        Some(up),
        None,
        news,
        move || {
            let now = asked_at.get();
            let nod = due.first().is_some_and(|at| now >= *at);
            if nod {
                due.remove(0);
            }
            Asked {
                gesture: nod.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
        |_| {},
    );
    let arm = lamp
        .goals
        .iter()
        .filter_map(|write| {
            let of = |id: u8| {
                write
                    .iter()
                    .find(|(at, _)| *at == id)
                    .map(|(_, goal)| *goal)
            };
            Some([of(2)?, of(3)?])
        })
        .collect();
    (report, arm)
}

/// The largest move of an arm goal from one write to the next.
fn largest_arm_step(arm: &[[u16; 2]]) -> u16 {
    arm.windows(2)
        .flat_map(|pair| (0..2).map(move |index| pair[0][index].abs_diff(pair[1][index])))
        .max()
        .unwrap_or(0)
}

/// lamp-52e6 on 2026-10-17 at 04:26 (#1192): stood up, its shoulder short
/// of its pose at 2609 and told to stop pushing there, then asked to nod.
/// The nod's first goal was 2683, 74 counts from the hold in one step, and
/// the guard let the standing lamp go (`window`, joint 2). With each lamp's
/// flags: stand, a nod while held short, rest, idle shifts (awake five
/// minutes, so that some come), fold. No arm goal moves more than
/// `ARM_GOAL_STEP` a write, and the run ends as asked.
#[test]
fn a_standing_session_never_moves_an_arm_goal_more_than_a_step_a_write() {
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let nod = [Duration::from_secs(8)];
        let (report, arm) = standing_session(flags, 400, 300, &[], &nod, |lamp| {
            lamp.wall = Some((1, 2_609.0));
        });
        assert!(report.stalls[3] >= 1, "{name}: {report:?}");
        assert!(report.idles >= 1, "{name}: {report:?}");
        assert!(report.gestures >= 1, "{name}: {report:?}");
        assert_eq!(report.stop, Stop::Cancelled, "{name}: {report:?}");
        assert!(
            largest_arm_step(&arm) <= ARM_GOAL_STEP,
            "{name}: {}",
            largest_arm_step(&arm)
        );
    }
}

/// A nod asked right after a hand lets go of the folded elbow it lifted
/// 150 counts and held: the arm is still on its way back down, and the lamp
/// stands up for the nod from there. With each lamp's flags (awake 5 s, so
/// it is folded at rest by then), no arm goal moves more than a step a
/// write except the hold where the hand put it, and no `Window` stop.
#[test]
fn a_nod_right_after_a_hand_lets_go_of_the_arm_does_not_stop_the_lamp() {
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let ms = Duration::from_millis;
        let nod = [ms(25_200)];
        let (report, _) = standing_session(flags, 45, 5, &[], &nod, |lamp| {
            let rest = f32::from(flags.folded[1]);
            lamp.hand = Some((ms(20_000), ms(24_000), 2, rest + 150.0));
            lamp.strains = vec![(ms(20_000), ms(24_000), 2, 200)];
        });
        assert!(report.stalls[4] >= 1, "{name}: {report:?}");
        assert!(report.gestures >= 1, "{name}: {report:?}");
        assert_eq!(report.stop, Stop::Cancelled, "{name}: {report:?}");
    }
}

/// A give-way hold on the arm let go by the rise: the folded elbow pushed
/// 80 counts down by a hand and held there, then the lamp is talked to and
/// rises, which lets the hold go 100 counts from where the rise wants the
/// elbow. With each lamp's flags it eases there, and no `Window` stop.
#[test]
fn a_hold_let_go_by_the_rise_eases_and_does_not_stop_the_lamp() {
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let ms = Duration::from_millis;
        let talk = [(ms(23_500), ms(26_000))];
        let (report, _) = standing_session(flags, 45, 5, &talk, &[], |lamp| {
            let rest = f32::from(flags.folded[1]);
            lamp.hand = Some((ms(20_000), ms(24_000), 2, rest - 80.0));
            lamp.strains = vec![(ms(20_000), ms(24_000), 2, 200)];
        });
        assert!(report.stalls[4] >= 1, "{name}: {report:?}");
        assert!(
            !matches!(report.stop, Stop::Window { .. }),
            "{name}: {report:?}"
        );
    }
}

/// The same let go by the fold: the standing elbow pushed 80 counts up by
/// a hand and held there, then the lamp's awake time (20 s) runs out and it
/// folds.
#[test]
fn a_hold_let_go_by_the_fold_eases_and_does_not_stop_the_lamp() {
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let ms = Duration::from_millis;
        let (report, _) = standing_session(flags, 45, 20, &[], &[], |lamp| {
            let pose = f32::from(flags.stand[4]);
            lamp.hand = Some((ms(12_000), ms(20_000), 2, pose + 80.0));
            lamp.strains = vec![(ms(12_000), ms(20_000), 2, 450)];
        });
        assert!(report.stalls[4] >= 1, "{name}: {report:?}");
        assert!(
            !matches!(report.stop, Stop::Window { .. }),
            "{name}: {report:?}"
        );
    }
}

/// The reviewer's 04:39 probe on #1192: the folded elbow truly rests 60
/// counts short of its fold (on a mat, a stiff joint) and pushes there. As
/// it comes to rest it is left where it lies, at 2107, not walked back to
/// 2047 to push again, and the run ends as asked rather than on `Window` at
/// the exit; a misread with nothing pushing keeps its goal (the test above).
#[test]
fn an_arm_resting_short_of_its_fold_and_pushing_is_left_where_it_lies() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, at) in lamp
        .servos
        .iter_mut()
        .zip([2_028.0, 2_054.0, 2_047.0, 2_047.0, 1_948.0])
    {
        servo.position = at;
        servo.goal = at as u16;
        servo.status = 0;
    }
    lamp.short = Some((2, 60.0));
    lamp.strains = vec![(
        Duration::from_millis(14_700),
        Duration::from_secs(20),
        2,
        160,
    )];
    let up = Standing::new(
        [2_048, 2_047],
        [1_772, 2_043, 2_015, 2_657, 2_602],
        100,
        6,
        5,
        [950, 950],
    )
    .unwrap();
    let time = clock.time.clone();
    let news = move || {
        Some(
            if (Duration::from_secs(1)..Duration::from_secs(3)).contains(&time.get()) {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            },
        )
    };
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        ..gesture_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_950, 2_043, 2_015]),
        Some(up),
        None,
        news,
        Asked::default,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow.last(), Some(&2_107), "{elbow:?}");
}

/// The reviewer's 04:53 probe on #1192: an elbow goal outside its window
/// (4095 on lamp-4ace) is not eased toward, 50 counts a step, to the edge:
/// it is left for the guard, which refuses it at once, nothing written.
#[test]
fn an_arm_goal_outside_its_window_is_not_eased_toward() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[2].status = 0;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        bus.send_goals(HOME, Some([2_050, 2_047])).unwrap();
        let goal = bus.eased(Joint::ElbowPitch, 2_047, 4_095, false);
        assert_eq!(goal, 4_095);
        assert!(bus.send_goals(HOME, Some([2_050, goal])).is_err());
        assert_eq!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 4_095,
                window: (1_627, 3_022),
                from: 2_047,
            })
        );
        // Inside the window it still eases.
        assert_eq!(bus.eased(Joint::ElbowPitch, 2_047, 2_400, false), 2_097);
    }
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_047]);
}

/// The seventh's 05:12 probe on #1192: the same misread of 2189 while the
/// elbow also reads a load of 160. It reached that reading by a jump, not
/// by coming down, so it is still not its resting goal.
#[test]
fn a_steady_wrong_elbow_reading_under_load_as_the_arm_comes_to_rest_is_not_its_resting_goal() {
    for start in [13_000, 14_000, 15_000, 15_500] {
        let start = Duration::from_millis(start);
        let (mut lamp, mut clock) = folded(Duration::from_secs(20));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        for (servo, at) in lamp
            .servos
            .iter_mut()
            .zip([2_028.0, 2_054.0, 2_047.0, 2_047.0, 1_948.0])
        {
            servo.position = at;
            servo.goal = at as u16;
            servo.status = 0;
        }
        lamp.misreads = vec![(start, 2, 2_189, u8::MAX); 4];
        lamp.strains = vec![(start, Duration::from_secs(20), 2, 160)];
        let up = Standing::new(
            [2_048, 2_047],
            [1_772, 2_043, 2_015, 2_657, 2_602],
            100,
            6,
            5,
            [950, 950],
        )
        .unwrap();
        let time = clock.time.clone();
        let news = move || {
            Some(
                if (Duration::from_secs(1)..Duration::from_secs(3)).contains(&time.get()) {
                    (Mood::Listening, 100)
                } else {
                    (Mood::Resting, 0)
                },
            )
        };
        let report = run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some([1_950, 2_043, 2_015]),
            Some(up),
            None,
            news,
            Asked::default,
            |_| {},
        );
        assert!(report.stood, "{report:?}");
        let late: Vec<u16> = lamp
            .goals
            .iter()
            .zip(&lamp.goal_times)
            .filter(|(_, at)| **at >= start)
            .flat_map(|(write, _)| write.iter())
            .filter(|(id, _)| *id == 3)
            .map(|(_, goal)| *goal)
            .collect();
        // Still folding at the start or already down: from then on the
        // elbow is only ever asked down, to its rest at 2047.
        assert!(
            late.windows(2).all(|pair| pair[1] <= pair[0])
                && late.last().is_none_or(|goal| goal.abs_diff(2_047) <= 50),
            "{start:?}: {late:?} {:?}",
            report.stop
        );
    }
}

/// The reviewer's 05:32 probe on #1192: lamp-4ace folded at rest, its
/// elbow asked 2900 at once, inside its window but 851 from its goal. It is
/// not walked there 50 a step: it is refused at once, nothing written.
#[test]
fn an_arm_goal_farther_than_a_hold_release_is_refused_not_eased_toward() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[2].status = 0;
    lamp.servos[2].position = 2_049.0;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        bus.send_goals(HOME, Some([2_050, 2_049])).unwrap();
        let goal = bus.eased(Joint::ElbowPitch, 2_049, 2_900, false);
        assert_eq!(goal, 2_900);
        assert!(bus.send_goals(HOME, Some([2_050, goal])).is_err());
        assert_eq!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 2_900,
                window: (1_627, 3_022),
                from: 2_049,
            })
        );
        // A hold let go, 318 off at most in the runs measured, still eases.
        assert_eq!(bus.eased(Joint::ElbowPitch, 2_049, 2_367, false), 2_099);
    }
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_049]);
}

/// The reviewer's 05:51 probe on #1192: a folded elbow at rest asked 2449,
/// 400 from its goal and inside both its window and `ARM_EASE_REACH`. A
/// resting arm has no hold to let go, so nothing eases it there: the guard
/// refuses it at once, nothing written.
#[test]
fn a_resting_arm_goal_more_than_a_step_away_is_refused_not_eased_toward() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    lamp.servos[2].status = 0;
    lamp.servos[2].position = 2_049.0;
    {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(lamp_4ace_standing()));
        bus.samples().unwrap();
        bus.send_goals(HOME, Some([2_050, 2_049])).unwrap();
        assert_eq!(bus.eased(Joint::ElbowPitch, 2_049, 2_449, false), 2_099);
        let goal = bus.eased(Joint::ElbowPitch, 2_049, 2_449, true);
        assert_eq!(goal, 2_449);
        assert!(bus.send_goals(HOME, Some([2_050, goal])).is_err());
        assert!(matches!(
            bus.refused.take(),
            Some(Stop::Window {
                joint: 3,
                goal: 2_449,
                from: 2_049,
                ..
            })
        ));
    }
    let elbow: Vec<u16> = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 3)
        .map(|(_, goal)| *goal)
        .collect();
    assert_eq!(elbow, [2_049]);
}

/// Under `Limits::arbitration` (#940) or not, a lamp that stands at once
/// and is spoken to throughout, asked for each gesture at its moment and
/// priority. What was said of each gesture, and each step: when, the
/// gesture being made, the head's goals and the arm's.
fn arbitrated_run(
    arbitration: bool,
    asks: Vec<(Duration, &'static Clip, Priority)>,
    seconds: u64,
) -> (BodyReport, Vec<(&'static str, &'static str)>, Vec<Step>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || match asks.front() {
            Some((at, clip, by)) if time.get() >= *at => {
                let asked = Asked {
                    gesture: Some(*clip),
                    ..Asked::default()
                };
                let by = *by;
                asks.pop_front();
                (asked, by)
            }
            _ => (Asked::default(), Priority::Conversation),
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (report, fates, seen)
}

const PRIORITIES: [Priority; 5] = [
    Priority::Idle,
    Priority::Skill,
    Priority::Conversation,
    Priority::Safety,
    Priority::Person,
];

/// Every pair: a nod asked while a stretch plays ends it when asked
/// higher and plays, and is dropped, naming who holds the body, when
/// asked as high or lower. Without the switch, whoever asks, it is
/// dropped as before.
#[test]
fn a_gesture_asked_higher_ends_the_one_playing_and_one_asked_no_higher_is_dropped() {
    let secs = Duration::from_secs;
    for holder in PRIORITIES {
        for asker in PRIORITIES {
            let asks = vec![
                (secs(8), &crate::clips::STRETCHING, holder),
                (secs(10), &crate::clips::NOD, asker),
            ];
            let (report, fates, _) = arbitrated_run(true, asks, 12);
            assert_eq!(report.stop, Stop::Cancelled, "{holder:?} {asker:?}");
            if asker > holder {
                assert_eq!(
                    fates,
                    [
                        ("stretching", "taken: it plays"),
                        ("stretching", crate::moves::ended(asker)),
                        ("nod", "taken: it plays"),
                    ],
                    "{holder:?} {asker:?}"
                );
                assert_eq!(report.gestures, 2);
            } else {
                assert_eq!(
                    fates,
                    [
                        ("stretching", "taken: it plays"),
                        ("nod", crate::moves::busy(holder))
                    ],
                    "{holder:?} {asker:?}"
                );
                assert_eq!(report.gestures, 1);
            }
        }
    }
    let asks = vec![
        (secs(8), &crate::clips::STRETCHING, Priority::Skill),
        (secs(10), &crate::clips::NOD, Priority::Person),
    ];
    let (_, fates, _) = arbitrated_run(false, asks, 12);
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it plays"),
            ("nod", "dropped: another gesture plays"),
        ]
    );
}

/// #8640 (lamp-52e6, 26 Nov 07:5x, no `--arbitration` as in the product): a
/// dance a person asked for was dropped, "another gesture plays", for the
/// conversation's curious fill. A fill gives way to any other gesture, and
/// never takes the body from one: a dance asked over a curious ends it and
/// plays; a curious asked over a dance is dropped.
#[test]
fn an_asked_dance_ends_a_fill_and_a_fill_never_ends_an_asked_gesture() {
    let secs = Duration::from_secs;
    let asks = vec![
        (secs(8), &crate::clips::CURIOUS, Priority::Conversation),
        (secs(9), &crate::clips::DANCE_GROOVE, Priority::Skill),
    ];
    let (_, fates, _) = arbitrated_run(false, asks, 14);
    assert_eq!(
        &fates[..3],
        [
            ("curious", "taken: it plays"),
            ("curious", crate::moves::ended(Priority::Skill)),
            ("dance_groove", "taken: it plays"),
        ],
        "{fates:?}"
    );
    // A nod asked while the curious eases out and the dance waits for it
    // (Sixth's P2 on #8711): the dance still plays, the nod is dropped.
    let asks = vec![
        (secs(8), &crate::clips::CURIOUS, Priority::Conversation),
        (secs(9), &crate::clips::DANCE_GROOVE, Priority::Skill),
        (
            secs(9) + Duration::from_millis(20),
            &crate::clips::NOD,
            Priority::Conversation,
        ),
    ];
    let (_, fates, _) = arbitrated_run(false, asks, 14);
    assert!(
        fates.contains(&("dance_groove", "taken: it plays"))
            && fates.contains(&("nod", "dropped: another gesture plays")),
        "{fates:?}"
    );
    let asks = vec![
        (secs(8), &crate::clips::DANCE_GROOVE, Priority::Skill),
        (secs(9), &crate::clips::CURIOUS, Priority::Conversation),
    ];
    let (_, fates, _) = arbitrated_run(false, asks, 14);
    assert_eq!(
        &fates[..2],
        [
            ("dance_groove", "taken: it plays"),
            ("curious", "dropped: another gesture plays"),
        ],
        "{fates:?}"
    );
}

/// Under arbitration, a gesture asked of a lamp a hand put to sleep (#1362)
/// is dropped as asleep however high it is asked: it does not end the one
/// already playing and play on a sleeping lamp.
#[test]
fn asleep_a_gesture_asked_higher_does_not_end_the_one_playing() {
    let secs = Duration::from_secs;
    let (mut lamp, mut clock) = folded(secs(14));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration: true,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let moods = clock.time.clone();
    let mut asks = VecDeque::from([
        (secs(8), &crate::clips::STRETCHING, Priority::Skill),
        (
            Duration::from_millis(9_500),
            &crate::clips::NOD,
            Priority::Person,
        ),
    ]);
    let mut fates = Vec::new();
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        // Speaking until the hand puts it to sleep at nine seconds.
        move || {
            Some(if moods.get() < secs(9) {
                (Mood::Speaking, 60)
            } else {
                (Mood::Resting, 0)
            })
        },
        move || {
            let now = time.get();
            let base = if now >= secs(9) {
                Asked::ASLEEP
            } else {
                Asked::default()
            };
            match asks.front() {
                Some((at, clip, by)) if now >= *at => {
                    let by = *by;
                    let asked = Asked {
                        gesture: Some(*clip),
                        ..base
                    };
                    asks.pop_front();
                    (asked, by)
                }
                _ => (base, Priority::Conversation),
            }
        },
        |glimpse| fates.extend(glimpse.gesture_fates),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it plays"),
            ("nod", "dropped: asleep"),
        ]
    );
    assert_eq!(report.gestures, 1);
}

/// An ask at a time, of a clip, at a priority, naming its asker or nobody.
type NamedAsk = (Duration, &'static Clip, Priority, Option<&'static str>);
/// A fate with whom it is told of.
type ToldFate = ((&'static str, &'static str), Told);

/// [`arbitrated_run`]'s run with arbitration, each ask naming its asker or
/// nobody, through [`run_told`]: each fate with whom it is told of, and
/// each step's gesture and goals.
fn told_run(asks: Vec<NamedAsk>, seconds: u64) -> (Vec<ToldFate>, Vec<Step>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration: true,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    run_told(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || match asks.front() {
            Some((at, clip, by, source)) if time.get() >= *at => {
                let asked = Asked {
                    gesture: Some(*clip),
                    ..Asked::default()
                };
                let told = (asked, *by, source.and_then(Source::new));
                asks.pop_front();
                told
            }
            _ => (Asked::default(), Priority::Conversation, None),
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates.iter_told());
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (fates, seen)
}

/// #940, the fifth's conditions: a gesture dropped or ended says whose it
/// was and who holds the body, as their datagrams named them; a holder
/// that named nobody is not named. Who wins, and every goal written, is
/// exactly as without names.
#[test]
fn a_gesture_dropped_or_ended_is_told_whose_it_was_and_who_holds_the_body() {
    let (secs, ms) = (Duration::from_secs, Duration::from_millis);
    let named = |text| Source::new(text);
    let taken = |name| ((name, "taken: it plays"), Told::default());
    let stretch = &crate::clips::STRETCHING;
    let nod = &crate::clips::NOD;
    let cases: [(Vec<NamedAsk>, _); 3] = [
        // Two skills: the second is dropped, and told which holds the body.
        (
            vec![
                (
                    secs(8),
                    stretch,
                    Priority::Skill,
                    Some("skill:stretch-break"),
                ),
                (secs(10), nod, Priority::Skill, Some("skill:dance")),
            ],
            vec![
                taken("stretching"),
                (
                    ("nod", "dropped: busy, skill"),
                    Told {
                        source: named("skill:dance"),
                        by: named("skill:stretch-break"),
                    },
                ),
            ],
        ),
        // The conversation ends a skill's move: the skill is told by whom.
        (
            vec![
                (
                    secs(8),
                    stretch,
                    Priority::Skill,
                    Some("skill:stretch-break"),
                ),
                (ms(11_200), nod, Priority::Conversation, Some("voice")),
            ],
            vec![
                taken("stretching"),
                (
                    ("stretching", "ended: by conversation"),
                    Told {
                        source: named("skill:stretch-break"),
                        by: named("voice"),
                    },
                ),
                taken("nod"),
            ],
        ),
        // A gesture of the conversation's that named nobody holds it.
        (
            vec![
                (ms(500), nod, Priority::Conversation, None),
                (ms(1_500), stretch, Priority::Skill, Some("skill:dance")),
            ],
            vec![
                (
                    ("stretching", "dropped: busy, conversation"),
                    Told {
                        source: named("skill:dance"),
                        by: None,
                    },
                ),
                taken("nod"),
            ],
        ),
    ];
    for (asks, told) in cases {
        let unnamed = asks
            .iter()
            .map(|(at, clip, by, _)| (*at, *clip, *by))
            .collect();
        let (_, fates, moved) = arbitrated_run(true, unnamed, 16);
        let (got, seen) = told_run(asks, 16);
        assert_eq!(got, told);
        assert_eq!(
            got.iter().map(|(fate, _)| *fate).collect::<Vec<_>>(),
            fates,
            "the same fates as without names"
        );
        // And the same motion, step by step: the names only report (the
        // fifth's first condition, the reviewer on #1473).
        assert_eq!(seen, moved, "the same gestures and goals as without names");
    }
}

/// A skill's move asked while a conversation's gesture waits for the lamp
/// to stand does not take its place; one asked higher would.
#[test]
fn a_skill_asked_while_a_conversation_gesture_waits_is_dropped() {
    let ms = Duration::from_millis;
    let asks = vec![
        (ms(500), &crate::clips::NOD, Priority::Conversation),
        (ms(1_500), &crate::clips::STRETCHING, Priority::Skill),
    ];
    let (report, fates, _) = arbitrated_run(true, asks.clone(), 10);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        fates,
        [
            ("stretching", "dropped: busy, conversation"),
            ("nod", "taken: it plays"),
        ]
    );
    let (_, fates, _) = arbitrated_run(false, asks, 10);
    assert_eq!(
        fates,
        [
            ("nod", "dropped: another was asked after it"),
            ("stretching", "taken: it plays"),
        ]
    );
}

/// A skill's stretch ended by the conversation's nod at its widest eases
/// out at the gesture's own step, under the arm's 50 counts a step and
/// with nothing refused at the wire, and the nod begins once it has.
#[test]
fn a_skill_move_ended_for_a_conversation_gesture_eases_out_and_then_it_plays() {
    let secs = Duration::from_secs;
    let asks = vec![
        (secs(8), &crate::clips::STRETCHING, Priority::Skill),
        (
            Duration::from_millis(11_200),
            &crate::clips::NOD,
            Priority::Conversation,
        ),
    ];
    let (report, fates, seen) = arbitrated_run(true, asks, 16);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 2);
    assert!(
        fates.contains(&("stretching", "ended: by conversation")),
        "{fates:?}"
    );
    let ended = seen
        .iter()
        .position(|step| step.0 >= Duration::from_millis(11_200))
        .unwrap();
    let nod = seen.iter().position(|step| step.1 == Some("nod")).unwrap();
    // The stretch had the arm far out: easing it back took a while, with
    // no gesture made meanwhile.
    assert!(nod - ended >= 5, "{ended} {nod}");
    assert!(seen[ended..nod].iter().all(|step| step.1.is_none()));
    for pair in seen[ended - 1..].windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        for joint in 0..3 {
            assert!(after.2[joint].abs_diff(before.2[joint]) <= 50, "{pair:?}");
        }
        for joint in 0..2 {
            assert!(after.3[joint].abs_diff(before.3[joint]) <= 50, "{pair:?}");
        }
    }
    // A real ease, not a snap back: from the step before it ended until the
    // nod begins, each joint's change a step differs from the one before by
    // a few counts at most, and the last step into nothing is a small one.
    // The arm, the head's roll and the base's turn carry nothing else; the
    // head's pitch also nods with the voice.
    let moves = |pick: &dyn Fn(&Step) -> f32| -> Vec<f32> {
        seen[ended - 2..nod]
            .windows(2)
            .map(|pair| pick(&pair[1]) - pick(&pair[0]))
            .collect()
    };
    for (joint, change) in [
        moves(&|step| f32::from(step.3[0])),
        moves(&|step| f32::from(step.3[1])),
        moves(&|step| f32::from(step.2[0])),
    ]
    .into_iter()
    .enumerate()
    {
        for pair in change.windows(2) {
            assert!((pair[1] - pair[0]).abs() <= 4.0, "{joint}: {change:?}");
        }
        assert!(change.last().unwrap().abs() <= 4.0, "{joint}: {change:?}");
    }
}

/// A speaking lamp leaned in when a skill's stretch begins: the lean
/// eases out under the stretch, the stretch ended by the conversation's
/// nod eases back on top of it, and the lean comes back after the nod.
/// Every step of the arm stays within the 50 counts the wire takes, so
/// the run ends as asked and not on the wire.
#[test]
fn a_speaking_lean_and_an_arbitration_ease_out_never_step_past_the_arm() {
    let ms = Duration::from_millis;
    let asks = vec![
        (ms(8_000), &crate::clips::STRETCHING, Priority::Skill),
        (ms(11_200), &crate::clips::NOD, Priority::Conversation),
    ];
    let (report, fates, seen) = arbitrated_run(true, asks, 18);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        fates.contains(&("stretching", "ended: by conversation")),
        "{fates:?}"
    );
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().3;
    let stood = at(ms(5_000));
    for (when, share) in [(ms(7_900), 1.0), (ms(11_900), 0.0), (ms(16_900), 1.0)] {
        for (index, lean) in LEAN.iter().enumerate() {
            let by = f32::from(at(when)[index]) - f32::from(stood[index]);
            assert!((by - lean * share).abs() <= 2.0, "{when:?} {:?}", at(when));
        }
    }
    for pair in seen.windows(2) {
        for joint in 0..2 {
            assert!(
                pair[1].3[joint].abs_diff(pair[0].3[joint]) <= 50,
                "{pair:?}"
            );
        }
    }
}

/// A lamp at rest asked for one gesture at 1 s, at this priority, and
/// spoken to (`listening`) from `spoken_at` on, if ever: what was said
/// of the gesture, and each step.
fn spoken_to_run(
    arbitration: bool,
    clip: &'static Clip,
    by: Priority,
    spoken_at: Option<Duration>,
) -> (BodyReport, Vec<(&'static str, &'static str)>, Vec<Step>) {
    let moods: Vec<(Duration, Mood)> = spoken_at
        .map(|at| (at, Mood::Listening))
        .into_iter()
        .collect();
    moods_run(arbitration, false, clip, by, moods)
}

/// The same under `PAI_GESTURE_PAUSE=on` (#2602).
fn paused_run(
    arbitration: bool,
    clip: &'static Clip,
    by: Priority,
    spoken_at: Option<Duration>,
) -> (BodyReport, Vec<(&'static str, &'static str)>, Vec<Step>) {
    let moods: Vec<(Duration, Mood)> = spoken_at
        .map(|at| (at, Mood::Listening))
        .into_iter()
        .collect();
    moods_run(arbitration, true, clip, by, moods)
}

/// The same, the voice's mood each from its time on (resting before the
/// first), with the pause on or off: `listening` then `thinking` is a line
/// the lamp answers, `listening` then `resting` one it left alone (#2602).
fn moods_run(
    arbitration: bool,
    pause: bool,
    clip: &'static Clip,
    by: Priority,
    moods: Vec<(Duration, Mood)>,
) -> (BodyReport, Vec<(&'static str, &'static str)>, Vec<Step>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(16));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration,
        gesture_pause: pause,
        ..gesture_limits()
    };
    let (time, mood_time, seen_at) = (clock.time.clone(), clock.time.clone(), clock.time.clone());
    let mut asked = false;
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let now = mood_time.get();
            match moods.iter().rev().find(|(at, _)| now >= *at) {
                Some((_, Mood::Resting)) | None => Some((Mood::Resting, 0)),
                Some((_, mood)) => Some((*mood, 60)),
            }
        },
        move || {
            let due = !asked && time.get() >= Duration::from_secs(1);
            asked |= due;
            let asked = Asked {
                gesture: due.then_some(clip),
                ..Asked::default()
            };
            (asked, by)
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (report, fates, seen)
}

/// The joys' stretch (lamp-4ace, 21 October): a skill's `stretching`
/// played on for 3 s after the person spoke. An unprompted gesture, a
/// skill's or idle life's, ends the moment a conversation begins, with
/// the switch on or off, and eases out as one ended for a higher ask
/// does; the conversation's own gesture plays on.
#[test]
fn a_skill_or_idle_gesture_playing_ends_when_a_conversation_begins_and_eases_out() {
    let spoken = Duration::from_secs(8);
    for arbitration in [true, false] {
        for by in [Priority::Skill, Priority::Idle] {
            let stretch = &crate::clips::STRETCHING;
            let (report, fates, seen) = spoken_to_run(arbitration, stretch, by, Some(spoken));
            assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
            assert_eq!(
                fates,
                [
                    ("stretching", "taken: it was folded and stood up for it"),
                    ("stretching", "ended: by conversation"),
                ],
                "{arbitration} {by:?}"
            );
            // It played until the word and not a step after.
            let ended = seen.iter().position(|step| step.0 >= spoken).unwrap();
            assert_eq!(seen[ended - 1].1, Some("stretching"));
            assert!(seen[ended..].iter().all(|step| step.1.is_none()));
            // Eased out, not snapped back: the arm's change a step grows and
            // shrinks by a few counts and never jumps.
            for joint in 0..2 {
                let change: Vec<f32> = seen[ended - 2..ended + 20]
                    .windows(2)
                    .map(|pair| f32::from(pair[1].3[joint]) - f32::from(pair[0].3[joint]))
                    .collect();
                for pair in change.windows(2) {
                    assert!((pair[1] - pair[0]).abs() <= 4.0, "{joint}: {change:?}");
                }
            }
            // Never spoken to, it plays out.
            let (_, fates, _) = spoken_to_run(arbitration, stretch, by, None);
            assert_eq!(
                fates,
                [("stretching", "taken: it was folded and stood up for it")],
                "{arbitration} {by:?}"
            );
        }
        // The conversation's own nod, a person's or safety's, plays on.
        for by in [Priority::Conversation, Priority::Safety, Priority::Person] {
            let stretch = &crate::clips::STRETCHING;
            let (_, fates, seen) = spoken_to_run(arbitration, stretch, by, Some(spoken));
            assert_eq!(
                fates,
                [("stretching", "taken: it was folded and stood up for it")],
                "{arbitration} {by:?}"
            );
            assert!(seen.iter().any(|step| step.0 > spoken && step.1.is_some()));
        }
    }
}

/// No wait between the word and the ease: the step that reads `listening`
/// is the stretch's first eased one, so the lamp stops within a motor step
/// of the mood (the owner's 300 ms from "Lamp," to the stretch giving way).
#[test]
fn a_skill_gesture_eases_out_on_the_very_step_the_listening_mood_is_read() {
    let spoken = Duration::from_secs(8);
    let stretch = &crate::clips::STRETCHING;
    let (_, _, played) = spoken_to_run(false, stretch, Priority::Skill, None);
    let (_, _, seen) = spoken_to_run(false, stretch, Priority::Skill, Some(spoken));
    let read = seen.iter().position(|step| step.0 >= spoken).unwrap();
    assert_eq!(seen[..read], played[..read], "the same until the word");
    assert_eq!((seen[read - 1].1, seen[read].1), (Some("stretching"), None));
    // The arm, which only the stretch moves, already leaves the stretch's
    // path on that step.
    assert_ne!(seen[read].3, played[read].3);
}

/// Under `PAI_GESTURE_PAUSE=on` (#2602), the same stretch pauses as the
/// lamp listens and ends the moment it answers (`thinking`), with the
/// arbitration switch on or off, eased out as above; the conversation's
/// own gesture plays on.
#[test]
fn a_paused_skill_or_idle_gesture_ends_when_the_lamp_answers_and_eases_out() {
    let (heard, answers) = (Duration::from_secs(8), Duration::from_millis(9_200));
    let spoken = answers;
    for arbitration in [true, false] {
        for by in [Priority::Skill, Priority::Idle] {
            let stretch = &crate::clips::STRETCHING;
            let moods = vec![(heard, Mood::Listening), (answers, Mood::Thinking)];
            let (report, fates, seen) = moods_run(arbitration, true, stretch, by, moods);
            assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
            assert_eq!(
                fates,
                [
                    ("stretching", "taken: it was folded and stood up for it"),
                    ("stretching", "ended: by conversation"),
                ],
                "{arbitration} {by:?}"
            );
            // It held, paused, until the answer, and not a step after.
            let ended = seen.iter().position(|step| step.0 >= spoken).unwrap();
            assert_eq!(seen[ended - 1].1, Some("stretching"));
            assert!(seen[ended..].iter().all(|step| step.1.is_none()));
            // Eased out, not snapped back: the arm's change a step grows and
            // shrinks by a few counts and never jumps.
            for joint in 0..2 {
                let change: Vec<f32> = seen[ended - 2..ended + 20]
                    .windows(2)
                    .map(|pair| f32::from(pair[1].3[joint]) - f32::from(pair[0].3[joint]))
                    .collect();
                for pair in change.windows(2) {
                    assert!((pair[1] - pair[0]).abs() <= 4.0, "{joint}: {change:?}");
                }
            }
            // Never spoken to, it plays out.
            let (_, fates, _) = paused_run(arbitration, stretch, by, None);
            assert_eq!(
                fates,
                [("stretching", "taken: it was folded and stood up for it")],
                "{arbitration} {by:?}"
            );
        }
        // The conversation's own nod, a person's or safety's, plays on.
        for by in [Priority::Conversation, Priority::Safety, Priority::Person] {
            let stretch = &crate::clips::STRETCHING;
            let (_, fates, seen) = paused_run(arbitration, stretch, by, Some(spoken));
            assert_eq!(
                fates,
                [("stretching", "taken: it was folded and stood up for it")],
                "{arbitration} {by:?}"
            );
            assert!(seen.iter().any(|step| step.0 > spoken && step.1.is_some()));
        }
    }
}

/// No wait between the word and the pause: the step that reads `listening`
/// is the stretch's first eased one, so the lamp stops within a motor step
/// of the mood (the owner's 300 ms from "Lamp," to the stretch giving way),
/// as before the pause (#2602). It is still the stretch's, paused.
#[test]
fn a_skill_gesture_pauses_on_the_very_step_the_listening_mood_is_read() {
    let spoken = Duration::from_secs(8);
    let stretch = &crate::clips::STRETCHING;
    let (_, _, played) = paused_run(false, stretch, Priority::Skill, None);
    let (_, _, seen) = paused_run(false, stretch, Priority::Skill, Some(spoken));
    let read = seen.iter().position(|step| step.0 >= spoken).unwrap();
    assert_eq!(seen[..read], played[..read], "the same until the word");
    assert_eq!(
        (seen[read - 1].1, seen[read].1),
        (Some("stretching"), Some("stretching"))
    );
    // The arm, which only the stretch moves, already leaves the stretch's
    // path on that step.
    assert_ne!(seen[read].3, played[read].3);
}

/// #2602: a line the lamp leaves alone (music, a cough, not said to it)
/// pauses the stretch, and it goes on from where it was once the voice is
/// resting again: never ended, played out later by the pause. While
/// paused the arm comes to a hold and stays there, never snapping.
#[test]
fn a_skill_gesture_paused_for_a_line_left_alone_goes_on_where_it_was() {
    let ms = Duration::from_millis;
    let stretch = &crate::clips::STRETCHING;
    for arbitration in [true, false] {
        let (_, played_fates, played) = paused_run(arbitration, stretch, Priority::Skill, None);
        let moods = vec![(ms(8_000), Mood::Listening), (ms(9_500), Mood::Resting)];
        let (report, fates, seen) = moods_run(arbitration, true, stretch, Priority::Skill, moods);
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(fates, played_fates, "{arbitration}: not ended");
        // It played out the hold later than unpaused, less the third of the
        // ease the hold carried it on (`EASE_OUT` / 3), give or take a
        // step: it goes on from where it was held.
        let over = |steps: &[Step]| {
            steps
                .iter()
                .rposition(|step| step.1 == Some("stretching"))
                .map(|at| steps[at].0)
                .unwrap()
        };
        let late = over(&seen).saturating_sub(over(&played));
        assert!(
            late >= ms(1_167) && late <= ms(1_367),
            "{arbitration}: {late:?}"
        );
        // Held: from 0.7 s into the pause to its end the arm is still.
        let held: Vec<_> = seen
            .iter()
            .filter(|step| step.0 >= ms(8_750) && step.0 < ms(9_500))
            .map(|step| step.3)
            .collect();
        assert!(
            held.windows(2).all(|pair| pair[0] == pair[1]),
            "{arbitration}: {held:?}"
        );
        // Into the hold and out of it again, the arm's change a step never
        // jumps (the hold begins at 8 s and goes on at 9.5 s).
        let at = seen.iter().position(|step| step.0 >= ms(8_000)).unwrap();
        let on = seen.iter().position(|step| step.0 >= ms(9_500)).unwrap();
        for joint in 0..2 {
            // Going on, it never swings back: the arm moves on the way it
            // was moving as it paused, not back toward where it paused.
            let way = f32::from(seen[at].3[joint]) - f32::from(seen[at - 1].3[joint]);
            for pair in seen[on..on + 18].windows(2) {
                let step = f32::from(pair[1].3[joint]) - f32::from(pair[0].3[joint]);
                assert!(
                    step * way >= 0.0,
                    "{arbitration} {joint}: back {step} against {way}"
                );
            }
            let change: Vec<f32> = seen[at - 2..on + 60]
                .windows(2)
                .map(|pair| f32::from(pair[1].3[joint]) - f32::from(pair[0].3[joint]))
                .collect();
            for pair in change.windows(2) {
                assert!(
                    (pair[1] - pair[0]).abs() <= 4.0,
                    "{arbitration} {joint}: {change:?}"
                );
            }
        }
    }
}

/// #2602: listening that goes on 3 s or more ends the paused stretch, eased
/// out, so it never picks a move back up long after the moment.
#[test]
fn a_skill_gesture_paused_three_seconds_or_more_ends() {
    let ms = Duration::from_millis;
    let stretch = &crate::clips::STRETCHING;
    let (_, fates, seen) = paused_run(false, stretch, Priority::Skill, Some(ms(8_000)));
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it was folded and stood up for it"),
            ("stretching", "ended: by conversation"),
        ]
    );
    let ended = seen
        .iter()
        .position(|step| step.1.is_none() && step.0 > ms(8_000))
        .unwrap();
    assert!(
        seen[ended].0 >= ms(11_000) && seen[ended].0 < ms(11_100),
        "{:?}",
        seen[ended].0
    );
    // Back to resting after that, nothing resumes.
    let moods = vec![(ms(8_000), Mood::Listening), (ms(11_500), Mood::Resting)];
    let (_, fates, seen) = moods_run(false, true, stretch, Priority::Skill, moods);
    assert_eq!(
        fates.last(),
        Some(&("stretching", "ended: by conversation"))
    );
    assert!(
        seen.iter()
            .all(|step| step.0 < ms(11_100) || step.1.is_none())
    );
}

/// A conversation's nod playing when the person speaks is not ended.
#[test]
fn a_conversation_nod_playing_when_a_conversation_begins_plays_on() {
    let nod = &crate::clips::NOD;
    let (_, played, _) = spoken_to_run(true, nod, Priority::Conversation, None);
    let (_, fates, seen) = spoken_to_run(
        true,
        nod,
        Priority::Conversation,
        Some(Duration::from_millis(5_500)),
    );
    assert_eq!(fates, played);
    assert!(!fates.iter().any(|(_, why)| why.starts_with("ended")));
    assert!(
        seen.iter()
            .any(|step| step.0 > Duration::from_millis(5_500) && step.1 == Some("nod"))
    );
}

/// A skill's stretch playing when a hand comes on the head ends, named for
/// the hand, with the switch on or off; one of the conversation's plays on.
#[test]
fn a_skill_gesture_playing_ends_when_a_hand_comes_on_the_lamp() {
    let ms = Duration::from_millis;
    let cases = [true, false].into_iter().flat_map(|arbitration| {
        [(Priority::Skill, true), (Priority::Conversation, false)]
            .map(|(by, ended)| (arbitration, by, ended))
    });
    for (arbitration, by, ended) in cases {
        let (mut lamp, mut clock) = folded(Duration::from_secs(14));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        // A hand takes the head a second into the stretch and holds it.
        lamp.hand = Some((ms(6_000), ms(10_000), PITCH, 1_950.0));
        lamp.strains = vec![(ms(6_000), ms(10_000), PITCH, 400)];
        let time = clock.time.clone();
        let mut asked = false;
        let mut fates = Vec::new();
        let report = run_arbitrated(
            &mut lamp,
            &mut clock,
            Limits {
                give_way: Some(GiveWay::Return),
                arbitration,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Resting, 0)),
            move || {
                let due = !asked && time.get() >= ms(1_000);
                asked |= due;
                let asked = Asked {
                    gesture: due.then_some(&crate::clips::STRETCHING),
                    ..Asked::default()
                };
                (asked, by)
            },
            |glimpse| fates.extend(glimpse.gesture_fates),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(report.gestures, 1, "{fates:?}");
        assert_eq!(
            fates.contains(&("stretching", crate::moves::ENDED_BY_HAND)),
            ended,
            "{arbitration} {by:?} {fates:?}"
        );
    }
}

/// A skill's stretch still waiting for the lamp to stand when a hand comes
/// on the head is dropped for the hand, with the switch on or off.
#[test]
fn a_skill_gesture_still_waiting_is_dropped_when_a_hand_comes_on_the_lamp() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(14));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        // Asked of the folded lamp at a second, the stretch waits the 4 s
        // rise; a hand takes the head halfway up and holds it.
        lamp.hand = Some((ms(3_000), ms(10_000), PITCH, 1_950.0));
        lamp.strains = vec![(ms(3_000), ms(10_000), PITCH, 400)];
        let time = clock.time.clone();
        let mut asked = false;
        let mut fates = Vec::new();
        let report = run_arbitrated(
            &mut lamp,
            &mut clock,
            Limits {
                give_way: Some(GiveWay::Return),
                arbitration,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Resting, 0)),
            move || {
                let due = !asked && time.get() >= ms(1_000);
                asked |= due;
                let asked = Asked {
                    gesture: due.then_some(&crate::clips::STRETCHING),
                    ..Asked::default()
                };
                (asked, Priority::Skill)
            },
            |glimpse| fates.extend(glimpse.gesture_fates),
        );
        let dropped = if arbitration {
            "dropped: held by a hand"
        } else {
            "dropped: a hand holds it"
        };
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        // It never begins, even once the hand has gone.
        assert_eq!(report.gestures, 0, "{arbitration} {fates:?}");
        assert_eq!(fates, [("stretching", dropped)], "{arbitration}");
    }
}

/// One step of a run under the test input's hand (`--hold-from`): whether
/// it held the head, the gesture, the three goals and the arm's.
type HeldStep = (bool, Option<&'static str>, [u16; 3], [u16; 2], bool);

/// A folded lamp asked a skill's stretch at a second; the test input
/// (`Asked::held_by_test`) holds the head over `held`, no hand on any servo.
fn held_from_test_input_run(
    held: Option<(Duration, Duration)>,
    ask_at: Duration,
) -> (
    BodyReport,
    Vec<(&'static str, &'static str)>,
    Vec<HeldStep>,
    Lamp,
) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let holding = Rc::new(Cell::new(false));
    let told = holding.clone();
    let mut asked = false;
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        Limits {
            give_way: Some(GiveWay::Return),
            arbitration: true,
            ..gesture_limits()
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let now = time.get();
            let due = !asked && now >= ask_at;
            asked |= due;
            let held = held.is_some_and(|(from, until)| now >= from && now < until);
            holding.set(held);
            let asked = Asked {
                gesture: due.then_some(&crate::clips::STRETCHING),
                held_by_test: held,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                aim_from_home: false,
                ..Asked::default()
            };
            (asked, Priority::Skill)
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            seen.push((
                told.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
                glimpse.hand,
            ));
        },
    );
    (report, fates, seen, lamp)
}

/// `--hold-from` (#2904): each step the test input holds says a hand
/// (`body/hand`), as a push does, so a search a push ends can be run from
/// it; before it and once it lets go, never.
#[test]
fn a_hand_from_the_test_input_is_said_as_a_push() {
    let ms = Duration::from_millis;
    let (_, _, seen, _) = held_from_test_input_run(Some((ms(6_000), ms(10_000))), ms(1_000));
    assert!(seen.iter().any(|step| step.0));
    assert!(seen.iter().all(|step| step.4 == step.0), "{seen:?}");
    let (_, _, free, _) = held_from_test_input_run(None, ms(1_000));
    assert!(free.iter().all(|step| !step.4));
}

/// `--hold-from` (#2668): the test input's hand coming mid-stretch ends it
/// as a hand on the head does, `ended: by a hand`, eased out, the head's
/// pitch kept where it was and moved on from there once it lets go, and no
/// torque written or servo given way; without the input the stretch plays
/// out the same as ever.
#[test]
fn a_skill_gesture_playing_ends_by_a_hand_from_the_test_input_eased_out() {
    let ms = Duration::from_millis;
    let (free, free_fates, played, free_lamp) = held_from_test_input_run(None, ms(1_000));
    assert_eq!(
        free_fates,
        [("stretching", "taken: it was folded and stood up for it")]
    );
    let (report, fates, seen, lamp) =
        held_from_test_input_run(Some((ms(6_000), ms(10_000))), ms(1_000));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it was folded and stood up for it"),
            ("stretching", crate::moves::ENDED_BY_HAND),
        ]
    );
    let first = seen.iter().position(|step| step.0).unwrap();
    let last = seen.iter().rposition(|step| step.0).unwrap();
    // The same as without it until the hand, and played until then.
    assert_eq!(seen[..first], played[..first]);
    assert_eq!(seen[first - 1].1, Some("stretching"));
    assert!(seen[first..].iter().all(|step| step.1.is_none()));
    // The head's pitch held where it was, all the hold.
    let pitch = seen[first - 1].2[0];
    assert!(seen[first..=last].iter().all(|step| step.2[0] == pitch));
    // Eased out, not snapped back: the arm's change a step grows and
    // shrinks by a few counts; the head moves on from where it was held.
    for joint in 0..2 {
        let change: Vec<f32> = seen[first - 2..first + 20]
            .windows(2)
            .map(|pair| f32::from(pair[1].3[joint]) - f32::from(pair[0].3[joint]))
            .collect();
        for pair in change.windows(2) {
            assert!((pair[1] - pair[0]).abs() <= 4.0, "{joint}: {change:?}");
        }
    }
    for pair in seen[last - 1..last + 20].windows(2) {
        assert!(pair[1].2[0].abs_diff(pair[0].2[0]) <= 4, "{seen:?}");
    }
    // No servo gave way and no torque was written for it.
    assert_eq!(report.released_by_hand, [0; 3]);
    assert_eq!(report.torque_writes, free.torque_writes);
    let torque = |lamp: &Lamp| {
        lamp.registers
            .iter()
            .filter(|(_, address, _)| *address == 40)
            .count()
    };
    assert_eq!(torque(&lamp), torque(&free_lamp));
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// The test input's hand on the head while the stretch still waits for the
/// lamp to stand drops it as held, and it never begins.
#[test]
fn a_skill_gesture_still_waiting_is_dropped_by_a_hand_from_the_test_input() {
    let ms = Duration::from_millis;
    let (report, fates, _, _) = held_from_test_input_run(Some((ms(3_000), ms(10_000))), ms(1_000));
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 0, "{fates:?}");
    assert_eq!(fates, [("stretching", "dropped: held by a hand")]);
}

/// A skill's move asked while a hand holds the lamp is dropped, naming
/// the hand.
#[test]
fn a_skill_move_asked_while_a_hand_holds_the_lamp_is_dropped_by_the_hand() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.hand = Some((ms(1_500), ms(4_500), YAW, f32::from(HOME[2]) + 40.0));
    lamp.strains = vec![(ms(1_500), ms(4_500), YAW, 120)];
    let held = Rc::new(Cell::new(false));
    let told = held.clone();
    let mut asked = false;
    let mut fates = Vec::new();
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        Limits {
            arbitration: true,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        Some(standing(100, 5)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let due = !asked && held.get();
            asked |= due;
            let asked = Asked {
                gesture: due.then_some(&crate::clips::STRETCHING),
                ..Asked::default()
            };
            (asked, Priority::Skill)
        },
        |glimpse| {
            told.set(glimpse.hand);
            fates.extend(glimpse.gesture_fates);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 0);
    assert_eq!(fates, [("stretching", "dropped: held by a hand")]);
}

/// One step of a reading session: when, the gesture playing, the head's
/// goals and the arm's.
type ReadingStep = (Duration, Option<&'static str>, [u16; 3], [u16; 2]);

/// A lamp with these flags, found folded, talked to from 1 to 3 s and
/// in `mood` from then on (a skill saying it again and again), as its unit
/// runs it, asked `clip` at `ask_at`. The run's report, each step, and
/// every arm goal write, shoulder and elbow.
fn reading_session(
    flags: &Flags,
    seconds: u64,
    mood: Mood,
    clip: &'static Clip,
    ask_at: Duration,
) -> (BodyReport, Vec<ReadingStep>, Vec<[u16; 2]>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let found = [
        flags.home[2],
        flags.folded[0],
        flags.folded[1],
        flags.home[1],
        flags.home[0],
    ];
    for (servo, at) in lamp.servos.iter_mut().zip(found) {
        servo.position = f32::from(at);
        servo.goal = at;
        servo.status = 0;
    }
    let up = Standing::new(flags.folded, flags.stand, 100, 6, 60, flags.load).unwrap();
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        limp: true,
        wake: true,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() < Duration::from_secs(3) {
            (Mood::Listening, 100)
        } else {
            (mood, 100)
        })
    };
    let asked_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asked = false;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(flags.home),
        Some(up),
        None,
        news,
        move || {
            let due = !asked && asked_at.get() >= ask_at;
            asked |= due;
            Asked {
                gesture: due.then_some(clip),
                ..Asked::default()
            }
        },
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ))
        },
    );
    let arm = lamp
        .goals
        .iter()
        .filter_map(|write| {
            let of = |id: u8| {
                write
                    .iter()
                    .find(|(at, _)| *at == id)
                    .map(|(_, goal)| *goal)
            };
            Some([of(2)?, of(3)?])
        })
        .collect();
    (report, seen, arm)
}

/// What every reading session with a gesture must keep, on each lamp's
/// flags: it plays, the run ends as asked (no `Window` stop), no arm goal
/// moves more than `ARM_GOAL_STEP` a write, the anti-tip rule neither
/// refused nor cut anything, and no pose written is past its 22 mm.
fn assert_reading_gesture_safe(
    name: &str,
    report: &BodyReport,
    steps: &[ReadingStep],
    arm: &[[u16; 2]],
) {
    assert_eq!(report.gestures, 1, "{name}: {report:?}");
    assert_eq!(report.stop, Stop::Cancelled, "{name}: {report:?}");
    assert!(
        largest_arm_step(arm) <= ARM_GOAL_STEP,
        "{name}: {}",
        largest_arm_step(arm)
    );
    assert_eq!(
        (report.tipping.refused, report.tipping.cuts),
        (0, 0),
        "{name}: {:?}",
        report.tipping
    );
    for (at, _, head, arm) in steps {
        let mm = cog::off_axis_mm([head[2], arm[0], arm[1], head[1], head[0]].map(f32::from));
        assert!(mm <= cog::CLIP_MM, "{name}: {mm} mm at {at:?}");
    }
}

/// #1260 review, 09:19: reading, `acknowledge` (a skill's "right" at the
/// page) is laid over the lean and leaves it where it was. The arm never
/// rises above the reading lean, its dip is the gesture's on top of the
/// lean, and once it is over the arm is at the lean on every step, with no
/// easing out and back in. With each lamp's flags.
#[test]
fn a_reading_lamp_keeps_its_lean_through_a_gesture() {
    let ms = Duration::from_millis;
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let (report, steps, arm) = reading_session(
            flags,
            20,
            Mood::Reading,
            &crate::clips::ACKNOWLEDGE,
            ms(12_000),
        );
        assert_reading_gesture_safe(name, &report, &steps, &arm);
        let lean: [u16; 2] = std::array::from_fn(|index| {
            (f32::from(flags.stand[3 + index]) + LEAN[index]).round() as u16
        });
        let at = |when: Duration| steps.iter().rfind(|step| step.0 < when).unwrap();
        assert_eq!(at(ms(11_900)).3, lean, "{name}");
        let after: Vec<_> = steps
            .iter()
            .filter(|step| (ms(12_000)..ms(19_900)).contains(&step.0))
            .collect();
        for index in 0..2 {
            let top = after.iter().map(|step| step.3[index]).max().unwrap();
            assert!(top <= lean[index] + 3, "{name}: {top} over {lean:?}");
        }
        // The elbow dips the gesture's 325 counts from the lean, not from
        // the pose without it.
        let low = after.iter().map(|step| step.3[1]).min().unwrap();
        assert!(low <= lean[1] - 300, "{name}: {low}");
        let over = after.iter().rfind(|step| step.1.is_some()).unwrap().0;
        for step in after.iter().filter(|step| step.0 > over + ms(400)) {
            for index in 0..2 {
                assert!(
                    step.3[index].abs_diff(lean[index]) <= 3,
                    "{name}: {step:?} against {lean:?}"
                );
            }
        }
    }
}

/// #1265 review, 10:13: speaking is unchanged. The same `acknowledge`
/// while it speaks lets the lean go: once the gesture is over the elbow is
/// back at its stand pose (the lean's 60 counts above where reading keeps
/// it) before it leans in again. With each lamp's flags.
#[test]
fn a_speaking_lamp_still_lets_its_lean_go_for_a_gesture() {
    let ms = Duration::from_millis;
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let (report, steps, arm) = reading_session(
            flags,
            20,
            Mood::Speaking,
            &crate::clips::ACKNOWLEDGE,
            ms(12_000),
        );
        assert_reading_gesture_safe(name, &report, &steps, &arm);
        let over = steps.iter().rfind(|step| step.1.is_some()).unwrap().0;
        let top = steps
            .iter()
            .filter(|step| (over..over + ms(500)).contains(&step.0))
            .map(|step| step.3[1])
            .max()
            .unwrap();
        assert!(
            top.abs_diff(flags.stand[4]) <= 3,
            "{name}: elbow at {top} after the gesture, stand pose {}",
            flags.stand[4]
        );
    }
}

/// Asked while the reading lean is still easing in, the gesture is laid
/// over the lean as it was then, which is held while it plays: the pose
/// the anti-tip rule checked it over is the pose it plays over, and it
/// ends with the arm where it began. The lean goes on easing in after.
#[test]
fn a_gesture_asked_as_the_reading_lean_eases_in_holds_it_where_it_was() {
    let ms = Duration::from_millis;
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        let (report, steps, arm) = reading_session(
            flags,
            16,
            Mood::Reading,
            &crate::clips::ACKNOWLEDGE,
            ms(7_300),
        );
        assert_reading_gesture_safe(name, &report, &steps, &arm);
        let first = steps.iter().position(|step| step.1.is_some()).unwrap();
        let began = steps[first - 1].3;
        let last = steps.iter().rposition(|step| step.1.is_some()).unwrap();
        // The gesture's last offsets are a few counts, eased off in a step.
        let ended = steps[last + 1].3;
        for index in 0..2 {
            assert!(
                ended[index].abs_diff(began[index]) <= 3,
                "{name}: began {began:?}, ended {ended:?}"
            );
        }
        let lean = (f32::from(flags.stand[4]) + LEAN[1]).round() as u16;
        assert!(
            began[1] > lean + 10,
            "{name}: {began:?} was not still easing in"
        );
        let before_end = steps.iter().rfind(|step| step.0 < ms(15_900)).unwrap();
        assert_eq!(before_end.3[1], lean, "{name}");
    }
}

/// #1260 review, 09:19, its second point: reading holds the head's pitch
/// at its reach, and a gesture's pitch is laid over that after the reach is
/// applied, kept only from the floor and the seam. So the whole of it is
/// made: `curious` looks up and then down past the reading pitch by what it
/// has of each, and `acknowledge` (whose pitch only lifts) lifts its 28.
#[test]
fn a_reading_lamp_makes_the_whole_of_a_gestures_pitch() {
    let ms = Duration::from_millis;
    for (name, flags) in [("lamp-4ace", &PAI_4ACE), ("lamp-52e6", &PAI_52E6)] {
        for (clip, up, down) in [
            (&crate::clips::CURIOUS, 50, 180),
            (&crate::clips::ACKNOWLEDGE, 24, 0),
        ] {
            let (report, steps, arm) = reading_session(flags, 20, Mood::Reading, clip, ms(12_000));
            assert_reading_gesture_safe(name, &report, &steps, &arm);
            let reading = steps.iter().rfind(|step| step.0 < ms(12_000)).unwrap().2[0];
            let during = steps.iter().filter(|step| step.1.is_some());
            let (low, high) = during.fold((u16::MAX, 0), |(low, high), step| {
                (low.min(step.2[0]), high.max(step.2[0]))
            });
            assert!(
                reading - low >= up,
                "{name} {}: {low} from {reading}",
                clip.name
            );
            assert!(
                high - reading >= down,
                "{name} {}: {high} from {reading}",
                clip.name
            );
        }
    }
}

/// What `body/gesture` says of a run of [`skill_run`]'s kind: each
/// gesture's name and what became of it, step by step, through the same
/// [`crate::bus_out::GestureSaid`] that pai-body's journal reads.
fn gestures_said(
    seconds: u64,
    mut ask: impl FnMut(Duration) -> Asked,
) -> Vec<(&'static str, pai_msgs::GestureState)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let mut said = crate::bus_out::GestureSaid::default();
    let mut gestures = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        gesture_limits(),
        Some(HOME),
        Some(standing(100, 5)),
        None,
        || Some((Mood::Resting, 0)),
        move || ask(time.get()),
        |glimpse| {
            gestures.extend(
                said.step(glimpse)
                    .into_iter()
                    .map(|(name, state, _)| (name, state)),
            );
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    gestures
}

/// A nod asked of a folded lamp: `body/gesture` says it began once the
/// lamp stood up, then that it was over, in that order, and nothing else.
#[test]
fn a_nod_says_began_and_then_over_on_body_gesture() {
    use pai_msgs::GestureState::{Began, Over};
    let said = gestures_said(14, once(Duration::from_secs(1), false));
    assert_eq!(said, [("nod", Began), ("nod", Over)]);
}

/// Paused while it rises for a nod: the nod is dropped, and `body/gesture`
/// says so; it never began, so no `over` follows.
#[test]
fn a_pause_during_the_rise_says_dropped_on_body_gesture() {
    use pai_msgs::GestureState::Dropped;
    let mut asked = false;
    let said = gestures_said(16, move |now| {
        if now >= Duration::from_millis(1_500) {
            return Asked::PAUSED;
        }
        let due = !asked && now >= Duration::from_secs(1);
        asked |= due;
        Asked {
            gesture: due.then_some(&crate::clips::NOD),
            ..Asked::default()
        }
    });
    assert_eq!(said, [("nod", Dropped)]);
}

/// A gesture past V1's tip-over line, asked from outside, is refused whole
/// before it moves anything: `body/gesture` says it `dropped` (Fifth on
/// #1230), and nothing began.
#[test]
fn a_gesture_the_anti_tip_rule_refuses_says_dropped_on_body_gesture() {
    use pai_msgs::GestureState::Dropped;
    let mut asked = false;
    let said = gestures_said(10, move |now| {
        let due = !asked && now >= Duration::from_secs(1);
        asked |= due;
        Asked {
            gesture: due.then_some(&PAST_THE_LINE),
            ..Asked::default()
        }
    });
    assert_eq!(said, [("past_the_line", Dropped)]);
}

/// A nod waiting for the lamp to stand, and a shy asked in the step it
/// stands, which begins then: the nod's `dropped` and the shy's `taken`
/// are both kept, in that one step's glimpse (Fifth and the reviewer on
/// #1230).
#[test]
fn two_fates_in_one_step_are_both_kept() {
    // When the nod alone begins: the step the lamp stands.
    let (_, _, steps) = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Resting, 0)),
        once(Duration::from_secs(1), false),
    );
    let stands = steps.iter().find(|s| s.2 == Some("nod")).unwrap().0;
    let mut both = false;
    for back_ms in [0u64, 20, 40, 60] {
        let at = stands - Duration::from_millis(back_ms);
        let (mut lamp, mut clock) = folded(Duration::from_secs(14));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let mut asked = [false; 2];
        let mut in_one = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some(HOME),
            Some(standing(100, 5)),
            None,
            || Some((Mood::Resting, 0)),
            move || {
                let now = time.get();
                let when = [Duration::from_secs(1), at];
                let due = (0..2).find(|i| !asked[*i] && now >= when[*i]);
                if let Some(i) = due {
                    asked[i] = true;
                }
                Asked {
                    gesture: due.map(|i| [&crate::clips::NOD, &crate::clips::SHY][i]),
                    ..Asked::default()
                }
            },
            |glimpse| {
                let fates: Vec<_> = glimpse.gesture_fates.iter().collect();
                if fates.len() > 1 {
                    in_one.push(fates);
                }
            },
        );
        both |= in_one.iter().any(|fates| {
            fates
                == &[
                    ("nod", "dropped: another was asked after it"),
                    ("shy", "taken: it was folded and stood up for it"),
                ]
        });
    }
    assert!(
        both,
        "no step's glimpse had the nod dropped and the shy taken"
    );
}

/// [`arbitrated_run`]'s lamp under `Limits::arbitration`, with what
/// `body/gesture` says of each gesture through [`crate::bus_out::GestureSaid`].
fn arbitrated_said(
    asks: Vec<(Duration, &'static Clip, Priority)>,
    seconds: u64,
) -> Vec<(&'static str, pai_msgs::GestureState)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration: true,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let mut said = crate::bus_out::GestureSaid::default();
    let mut gestures = Vec::new();
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || match asks.front() {
            Some((at, clip, by)) if time.get() >= *at => {
                let asked = Asked {
                    gesture: Some(*clip),
                    ..Asked::default()
                };
                let by = *by;
                asks.pop_front();
                (asked, by)
            }
            _ => (Asked::default(), Priority::Conversation),
        },
        |glimpse| {
            gestures.extend(
                said.step(glimpse)
                    .into_iter()
                    .map(|(name, state, _)| (name, state)),
            );
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    gestures
}

/// A skill's stretch ended for the conversation's nod (#1239, `ended: by
/// conversation`) did not play out: `body/gesture` says it `dropped`, with
/// no `over`, and the nod began after it (the fifth on #1230).
#[test]
fn a_gesture_ended_for_a_higher_ask_says_dropped_not_over() {
    use pai_msgs::GestureState::{Began, Dropped, Over};
    let said = arbitrated_said(
        vec![
            (
                Duration::from_secs(8),
                &crate::clips::STRETCHING,
                Priority::Skill,
            ),
            (
                Duration::from_millis(11_200),
                &crate::clips::NOD,
                Priority::Conversation,
            ),
        ],
        16,
    );
    let stretching: Vec<_> = said
        .iter()
        .filter(|(name, _)| *name == "stretching")
        .collect();
    assert_eq!(
        stretching,
        [&("stretching", Began), &("stretching", Dropped)],
        "{said:?}"
    );
    let nod = said
        .iter()
        .position(|news| *news == ("nod", Began))
        .unwrap();
    let dropped = said
        .iter()
        .position(|news| *news == ("stretching", Dropped))
        .unwrap();
    assert!(dropped < nod, "{said:?}");
    assert!(!said.contains(&("stretching", Over)), "{said:?}");
}

/// A skill's stretch asked while the conversation's nod plays (#1239,
/// `dropped: busy, conversation`): `body/gesture` says it `dropped`.
#[test]
fn an_ask_dropped_as_busy_says_dropped() {
    use pai_msgs::GestureState::Dropped;
    let ms = Duration::from_millis;
    let said = arbitrated_said(
        vec![
            (ms(500), &crate::clips::NOD, Priority::Conversation),
            (ms(1_500), &crate::clips::STRETCHING, Priority::Skill),
        ],
        10,
    );
    let stretching: Vec<_> = said
        .iter()
        .filter(|(name, _)| *name == "stretching")
        .collect();
    assert_eq!(stretching, [&("stretching", Dropped)], "{said:?}");
}

/// A skill's stretch asked while a hand holds the lamp (#1239, `dropped:
/// held by a hand`): `body/gesture` says it `dropped`.
#[test]
fn an_ask_dropped_as_held_by_a_hand_says_dropped() {
    use pai_msgs::GestureState::Dropped;
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.hand = Some((ms(1_500), ms(4_500), YAW, f32::from(HOME[2]) + 40.0));
    lamp.strains = vec![(ms(1_500), ms(4_500), YAW, 120)];
    let held = Rc::new(Cell::new(false));
    let told = held.clone();
    let mut asked = false;
    let mut said = crate::bus_out::GestureSaid::default();
    let mut gestures = Vec::new();
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        Limits {
            arbitration: true,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        Some(standing(100, 5)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let due = !asked && held.get();
            asked |= due;
            let asked = Asked {
                gesture: due.then_some(&crate::clips::STRETCHING),
                ..Asked::default()
            };
            (asked, Priority::Skill)
        },
        |glimpse| {
            told.set(glimpse.hand);
            gestures.extend(said.step(glimpse));
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(
        gestures,
        [("stretching", Dropped, Some("dropped: held by a hand"))]
    );
}

/// A hand that turns the base and keeps holding it, gently (lamp-52e6 on
/// 2026-10-19 read 172 to 196 on the base, under its bound of 220 and its
/// contact floor), is given way to once. It is not fought: the base is not
/// sent back home while the hand is still on it.
#[test]
fn a_base_held_gently_by_a_hand_is_not_sent_back_into_it() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.hand = Some((ms(1_500), ms(9_500), YAW, f32::from(HOME[2]) + 40.0));
    // Noisy: a hand holding still reads under the stall bound now and then
    // (a servo whose goal is where it is pushes at nothing).
    lamp.strains = (0..40u64)
        .flat_map(|k| {
            let at = 1_500 + k * 200;
            [
                (ms(at), ms(at + 160), YAW, 180),
                (ms(at + 160), ms(at + 200), YAW, 60),
            ]
        })
        .collect();
    let limits = Limits {
        limp: true,
        ..giving_way(GiveWay::Return)
    };
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        || Some((Mood::Listening, 100)),
        |glimpse| seen.push(*glimpse),
    );
    // Each step on which, the hand still there, the base's goal moved back
    // toward home: the lamp pushing into the hand.
    let pushed_back = seen
        .windows(2)
        .filter(|pair| (ms(2_500)..ms(9_500)).contains(&clock_of(&pair[1])))
        .filter(|pair| pair[1].goals[2] < pair[0].goals[2])
        .count();
    eprintln!(
        "eased {:?} released_by_hand {:?} pushed_back_steps {pushed_back}",
        report.eased, report.released_by_hand
    );
    assert_eq!(pushed_back, 0, "{report:?}");
}

/// An unplug request cancels the 90-second awake window and, while it is in
/// force (the adapter's latch, read every step), stays authoritative over
/// later speaking, directed reading holds, name, face, expression and skill
/// input.
#[test]
fn unplug_folds_now_and_latches_over_later_inputs() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(25));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.misreads = vec![(Duration::from_secs(21), Joint::BasePitch.index(), 4_000, 1)];
    let time = clock.time.clone();
    let watched = clock.time.clone();
    let mood_at = clock.time.clone();
    let mut frames = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 90)),
        Some(Looking::new([727, 553], [480, 120]).unwrap()),
        move || {
            Some((
                if mood_at.get() >= Duration::from_secs(16) {
                    Mood::Reading
                } else {
                    Mood::Speaking
                },
                80,
            ))
        },
        move || {
            let unplug = time.get() >= Duration::from_secs(8);
            Asked {
                unplug,
                called: true,
                toward: Some(-0.5),
                expression: Some([20.0, 0.0, 0.0]),
                gesture: (time.get() > Duration::from_secs(16)).then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
        |glimpse| frames.push((watched.get(), *glimpse)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(
        frames
            .iter()
            .any(|(at, frame)| *at < Duration::from_secs(8) && frame.stand > 0.9)
    );
    let later: Vec<_> = frames
        .iter()
        .filter(|(at, _)| *at >= Duration::from_secs(20) && *at < Duration::from_secs(25))
        .collect();
    assert!(!later.is_empty());
    assert!(later.iter().all(|(_, frame)| frame.stand == 0.0
        && frame.gesture.is_none()
        && frame.mood == Mood::Resting));
    let rejected = frames
        .windows(2)
        .find(|pair| pair[1].1.bad_reads != pair[0].1.bad_reads)
        .expect("injected read must be rejected");
    assert!(
        !rejected[1].1.unplug_safe,
        "substituting an old good position cannot prove physical readiness"
    );
    assert!(
        later.iter().any(|(_, frame)| frame.unplug_safe),
        "no fresh physically folded evidence: {:?}",
        later.last()
    );
}

/// Commanded stand=0 cannot attest that a blocked physical arm is folded.
#[test]
fn unplug_never_attests_an_arm_stuck_away_from_its_fold() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.servos[Joint::BasePitch.index()].position += 40.0;
    lamp.servos[Joint::BasePitch.index()].goal += 40;
    lamp.short = Some((Joint::BasePitch.index(), 40.0));
    let mut safe = false;
    let _ = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 90)),
        None,
        || Some((Mood::Resting, 0)),
        || Asked {
            unplug: true,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            aim_from_home: false,
            ..Asked::default()
        },
        |glimpse| safe |= glimpse.unplug_safe,
    );
    assert!(!safe);
}

/// lamp-52e6's elbow rests 13 counts past its folded goal every time it
/// folds; the fold the body itself reports is a fold it can attest.
#[test]
fn unplug_attests_a_fold_whose_elbow_rests_a_few_counts_off() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let elbow = Joint::ElbowPitch.index();
    lamp.servos[elbow].position += 13.0;
    lamp.short = Some((elbow, 13.0));
    let mut safe = false;
    let _ = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 90)),
        None,
        || Some((Mood::Resting, 0)),
        || Asked {
            unplug: true,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            aim_from_home: false,
            ..Asked::default()
        },
        |glimpse| safe |= glimpse.unplug_safe,
    );
    assert!(safe);
}

/// lamp-52e6 on 2026-10-20: asked to unplug with its base turned 60-odd
/// counts toward the person, it folded and rested there, so its proof never
/// came. The fold for unplugging brings the head and base to the configured
/// home, from wherever they were turned (here by Expression), and attests.
#[test]
fn unplug_brings_a_base_looking_aside_home_before_it_attests() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = lamp.time.clone();
    let asked_at = Duration::from_secs(8);
    let mut safe = false;
    let _ = run_alive(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        Some(standing(100, 90)),
        None,
        || Some((Mood::Resting, 0)),
        || {
            if time.get() < asked_at {
                Asked {
                    expression: Some([0.0, 0.0, 70.0]),
                    ..Asked::default()
                }
            } else {
                Asked {
                    unplug: true,
                    held_by_test: false,
                    missed_by_test: 0,
                    held: false,
                    aim: None,
                    limp: false,
                    aim_from_home: false,
                    ..Asked::default()
                }
            }
        },
        |glimpse| safe |= glimpse.unplug_safe,
    );
    let aside = lamp
        .goals
        .iter()
        .flatten()
        .filter(|(id, _)| *id == 1)
        .map(|(_, goal)| goal.abs_diff(HOME[2]))
        .max()
        .unwrap_or(0);
    assert!(
        aside > 24,
        "fixture must turn the base aside first ({aside})"
    );
    assert!(safe, "base at {}", lamp.servos[YAW].position);
    assert!((lamp.servos[YAW].position - f32::from(HOME[2])).abs() <= 24.0);
}

/// lamp-52e6 on 2026-10-20 (#2069 try 1): folded and Ready, a second voice
/// turn came while the readiness line played (listening, thinking,
/// speaking), and Ready was lost for good. Nothing a turn sends (moods, a
/// face to look at, Expression's offsets, a gesture) moves a latched lamp,
/// and reads missed meanwhile are a gap, never a step judged unsafe.
#[test]
fn unplug_ready_stays_ready_through_a_second_turn() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = lamp.time.clone();
    let turn = Duration::from_secs(15);
    // The serial line busy for a moment as the turn begins: reads missed.
    lamp.silent_from = Some(turn + Duration::from_millis(500));
    lamp.silent_until = Some(turn + Duration::from_millis(560));
    let mood_at = |at: Duration| match at.saturating_sub(turn).as_secs() {
        _ if at < turn => Mood::Resting,
        0..=1 => Mood::Listening,
        2..=3 => Mood::Thinking,
        _ => Mood::Speaking,
    };
    let looking = Looking::new([342, 200], [300, 120]).unwrap();
    let (news_time, asked_time) = (time.clone(), time.clone());
    let (mut ready_at, mut lost_at) = (None, None);
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 90)),
        Some(looking),
        move || Some((mood_at(news_time.get()), 100)),
        move || {
            let late = asked_time.get() >= turn;
            Asked {
                unplug: true,
                held_by_test: false,
                missed_by_test: 0,
                held: false,
                aim: None,
                limp: false,
                aim_from_home: false,
                seen: late.then_some(Seen {
                    face: Some(crate::gaze::Sight {
                        x: 0.8,
                        y: -0.3,
                        size: 0.2,
                        turned: 0.0,
                    }),
                }),
                expression: late.then_some([40.0, 15.0, 60.0]),
                gesture: late.then_some(&clips::DIP),
                called: late,
                ..Asked::default()
            }
        },
        |glimpse| {
            let now = time.get();
            if glimpse.unplug_safe {
                ready_at.get_or_insert(now);
            } else if ready_at.is_some() && glimpse.unplug_unsafe.is_some() {
                lost_at.get_or_insert((now, glimpse.unplug_unsafe));
            }
        },
    );
    assert!(report.missed_reads > 0, "fixture must miss reads");
    let ready_at = ready_at.expect("never Ready");
    assert!(ready_at < turn, "Ready only at {ready_at:?}");
    assert_eq!(lost_at, None, "Ready lost");
}

/// lamp-52e6 on 2026-10-20 09:46 (#2069 retry): Ready, then while the
/// readiness line played, "physical readiness was lost (a read was bad or a
/// goal unsent)". A bad read is a gap in the evidence: never a step judged
/// unsafe, and the next good read is folded evidence again.
#[test]
fn unplug_ready_survives_a_bad_read() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(25));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = lamp.time.clone();
    let at = Duration::from_secs(15);
    lamp.misreads = vec![(at, Joint::ElbowPitch.index(), 4_500, 1)];
    let (mut ready_at, mut unsafe_after, mut gaps, mut last_safe) = (None, None, 0, None);
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        Some(standing(100, 90)),
        None,
        || Some((Mood::Resting, 0)),
        || Asked {
            unplug: true,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            aim_from_home: false,
            ..Asked::default()
        },
        |glimpse| {
            let now = time.get();
            if glimpse.unplug_safe {
                ready_at.get_or_insert(now);
                last_safe = Some(now);
            } else if ready_at.is_some() {
                if glimpse.unplug_unsafe.is_some() {
                    unsafe_after.get_or_insert((now, glimpse.unplug_unsafe));
                }
                gaps += u32::from(glimpse.unplug_gap);
            }
        },
    );
    assert!(
        report.bad_reads.iter().any(|bad| *bad > 0),
        "fixture must read badly"
    );
    assert!(ready_at.expect("never Ready") < at);
    assert_eq!(unsafe_after, None, "a bad read judged unsafe");
    assert!(gaps > 0, "the bad read is a gap");
    assert!(last_safe.expect("never safe") > at + Duration::from_secs(1));
}

#[test]
fn unplug_during_startup_wake_stops_automatic_motion() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    let at = Duration::from_millis(500);
    clock.inhibit_at = Some(at);
    lamp.servos[YAW].position = 2_315.0;
    lamp.servos[YAW].goal = 2_315;
    let report = run(
        &mut lamp,
        &mut clock,
        waking(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.woke.as_ref().unwrap().seconds < 0.6);
    assert!(clock.time.get() < at + Duration::from_millis(100));
    assert!(
        lamp.servos[YAW].goal > 2_300,
        "the wake must not finish after unplug"
    );
}

#[test]
fn unplug_during_take_hold_retry_never_turns_torque_back_on() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    clock.inhibit_at = Some(Duration::from_millis(10));
    lamp.may_take_hold = true;
    lamp.servos[ROLL].torque = 0;
    lamp.servos[ROLL].goal = 2_074;
    lamp.deaf = Some((ROLL, 3));
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            torque_on: true,
            ..Limits::FOLDED
        },
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(lamp.servos[ROLL].torque, 0);
    assert!(
        !lamp
            .registers
            .iter()
            .any(|(_, address, bytes)| *address == 40 && bytes == &[1])
    );
}

#[test]
fn unplug_during_hand_recovery_wake_stops_before_it_finishes() {
    let secs = Duration::from_secs_f32;
    let (mut lamp, mut clock) = folded(secs(25.0));
    let inhibit = secs(8.2);
    clock.inhibit_at = Some(inhibit);
    lamp.may_take_hold = true;
    lamp.hand = Some((secs(1.5), secs(3.0), YAW, 2_045.0));
    lamp.strains = vec![(secs(1.5), secs(3.0), YAW, 600)];
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.released.len(), 1, "{report:?}");
    assert!(
        report.released[0].woke.is_some(),
        "inhibit must land during recovery wake"
    );
    assert!(
        clock.time.get() < inhibit + Duration::from_millis(100),
        "{:?}",
        clock.time.get()
    );
    assert!(
        lamp.servos[YAW].goal > HOME[2] + 10,
        "the wake must not finish"
    );
}

#[test]
fn unplug_never_attests_a_shifted_runtime_home_as_the_configured_fold() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.servos[YAW].position = 2_600.0;
    lamp.servos[YAW].goal = 2_600;
    let mut safe = false;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            limp: true,
            ..waking()
        },
        Some(HOME),
        Some(standing(100, 90)),
        None,
        || Some((Mood::Resting, 0)),
        || Asked {
            unplug: true,
            held_by_test: false,
            missed_by_test: 0,
            held: false,
            aim: None,
            limp: false,
            aim_from_home: false,
            ..Asked::default()
        },
        |glimpse| safe |= glimpse.unplug_safe,
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_ne!(
        report.home.unwrap()[2],
        HOME[2],
        "fixture must shift runtime home"
    );
    assert!(
        (lamp.servos[YAW].position - f32::from(HOME[2])).abs() <= 24.0,
        "the fold brings the base to the configured home, not the shifted one: {}",
        lamp.servos[YAW].position
    );
    assert!(
        !safe,
        "unplug target must remain the explicit calibrated home"
    );
}

/// A matching "never mind" clears the adapter's latch: the folded lamp stands
/// again through the ordinary rise, as when spoken to; a keeper pause wins.
#[test]
fn unplug_released_stands_through_the_ordinary_rise_unless_paused() {
    for paused in [false, true] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(40));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let mood_at = clock.time.clone();
        let watched = clock.time.clone();
        let mut frames = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            Some(standing(100, 90)),
            None,
            // Spoken to only before the request: standing again afterwards
            // is the release's own wake window, not a mood's.
            move || {
                Some(if mood_at.get() < Duration::from_secs(8) {
                    (Mood::Speaking, 80)
                } else {
                    (Mood::Resting, 0)
                })
            },
            move || {
                let at = time.get();
                let latched = at >= Duration::from_secs(8) && at < Duration::from_secs(16);
                Asked {
                    unplug: latched,
                    held_by_test: false,
                    missed_by_test: 0,
                    held: false,
                    aim: None,
                    limp: false,
                    aim_from_home: false,
                    paused: paused && at >= Duration::from_secs(16),
                    stand_share: None,
                    pose: None,
                    ..Asked::default()
                }
            },
            |glimpse| frames.push((watched.get(), *glimpse)),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        let between = |from: u64, to: u64| {
            frames
                .iter()
                .filter(move |(at, _)| {
                    *at >= Duration::from_secs(from) && *at < Duration::from_secs(to)
                })
                .map(|(_, frame)| frame.stand)
        };
        assert!(between(0, 8).any(|stand| stand > 0.9), "stood before");
        assert!(
            between(14, 16).all(|stand| stand == 0.0),
            "folded while latched"
        );
        if paused {
            assert!(
                between(16, 40).all(|stand| stand == 0.0),
                "a pause keeps it down"
            );
        } else {
            assert!(between(16, 40).any(|stand| stand > 0.9), "stood again");
        }
    }
}

/// `PAI_GESTURE_PAUSE` (#2602) is on for the exact value `on` only.
#[test]
fn the_gesture_pause_is_on_for_on_only() {
    assert!(super::gesture_pause_from(Some("on")));
    for value in [
        None,
        Some(""),
        Some("On"),
        Some("1"),
        Some("off"),
        Some("on "),
    ] {
        assert!(!super::gesture_pause_from(value), "{value:?}");
    }
}

/// #2602: waking and `refused_let_go`, as the product's body runs.
fn let_go_when_refused() -> Limits {
    Limits {
        refused_let_go: true,
        ..waking()
    }
}

/// A folded lamp whose head pitch a knock left at 2,500, 500 counts from
/// home, more than waking brings back (as lamp-e82d's was), and a hand
/// that moves it to `to` from `from` to `until` at 100 counts a second.
fn knocked(cancel_at: Duration, hand: Option<(Duration, Duration, f32)>) -> (Lamp, Clock) {
    let (mut lamp, clock) = folded(cancel_at);
    lamp.may_take_hold = true;
    lamp.servos[PITCH].position = 2_500.0;
    lamp.servos[PITCH].goal = 2_500;
    lamp.hand = hand.map(|(from, until, to)| (from, until, PITCH, to));
    (lamp, clock)
}

/// Refused for a pose a hand can set straight, the lamp lets go of the
/// three it commands (torque off, nothing else written, no goal), says
/// what it asks on every step it is let go, and stays so until asked to
/// stop while the pose stays out of range.
#[test]
fn refused_for_its_pose_it_lets_go_says_so_and_stays_let_go_while_out_of_range() {
    let (mut lamp, mut clock) = knocked(Duration::from_secs(5), None);
    let mut said = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        || None,
        |glimpse| said.push(glimpse.waiting),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(SET_STRAIGHT[0]));
    assert!(lamp.goals.is_empty(), "{:?}", lamp.goals);
    let off: Vec<_> = COMMANDED
        .iter()
        .map(|joint| (joint.id(), 40, vec![0]))
        .collect();
    assert_eq!(lamp.registers, off);
    for joint in COMMANDED {
        assert_eq!(lamp.servos[usize::from(joint.id()) - 1].torque, 0);
    }
    // Read ten times a second for the five seconds, each said.
    assert!((45..=51).contains(&said.len()), "{}", said.len());
    assert!(said.iter().all(|say| *say == Some(SET_STRAIGHT[0])));

    // Off, the same lamp is refused as before, nothing written.
    let (mut lamp, mut clock) = knocked(Duration::from_secs(5), None);
    let report = run(&mut lamp, &mut clock, waking(), Some(HOME), || None, |_| {});
    assert_eq!(
        report.stop,
        Stop::Refused {
            why: "wrist_pitch is 500 counts from its home, more than waking brings back (400)"
                .into()
        }
    );
    assert!(lamp.nothing_was_written() && report.refused_let_go.is_none());
}

/// #2938: a head found tipped up out of range, against its weight, is not
/// let go, or it would drop onto the base or a hand: its pitch keeps its
/// torque, the roll and the base are let go, and it says it holds the head.
#[test]
fn refused_with_its_head_tipped_up_it_keeps_holding_the_head() {
    let (mut lamp, mut clock) = knocked(Duration::from_secs(2), None);
    lamp.servos[PITCH].position = 1_500.0;
    lamp.servos[PITCH].goal = 1_500;
    let mut said = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        || None,
        |glimpse| said.push(glimpse.waiting),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(PROPPED));
    assert_eq!(lamp.servos[PITCH].torque, 1);
    let pitch = Joint::WristPitch.id();
    assert!(
        !lamp.registers.iter().any(|(id, _, _)| *id == pitch),
        "{:?}",
        lamp.registers
    );
    for joint in [Joint::WristRoll, Joint::BaseYaw] {
        assert_eq!(lamp.servos[usize::from(joint.id()) - 1].torque, 0);
    }
    assert!(!said.is_empty() && said.iter().all(|say| *say == Some(PROPPED)));
}

/// #2940, El's lamp-06c1 case (22 Oct 18:48–19:08): woken with the shoulder
/// left up, it was lowered but stopped short (settled 2,140 for 2,053, past
/// `Standing::FOUND_SLACK`), a `Stop::Tracking` before any pose was judged.
/// Each start exited and systemd gave up after three, so a hand folding the
/// arm started nothing. With `--refused-let-go` it lets go of all five, asks
/// for its arm to be folded, and starts once a hand has folded it.
#[test]
fn a_shoulder_that_stops_short_while_lowered_is_let_go_and_waited_for() {
    let start = |cancel_at: Duration, hand: Option<(Duration, Duration, usize, f32)>| {
        let (mut lamp, mut clock) = folded(cancel_at);
        lamp.may_take_hold = true;
        lamp.arm_moves = true;
        for (index, at) in [
            (YAW, 1_979.0),
            (1, 2_633.0),
            (2, 2_074.0),
            (ROLL, 2_101.0),
            (PITCH, 1_771.0),
        ] {
            let servo = &mut lamp.servos[index];
            (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
        }
        // The shoulder stops 87 counts short of any goal, so lowered to
        // 2,053 it settles at 2,140, as 06c1's did.
        lamp.short = Some((1, 87.0));
        lamp.hand = hand;
        let limits = Limits {
            force: Some(600),
            torque_on: true,
            wake: true,
            refused_let_go: true,
            ..Limits::folded_with(Tuning {
                reach: [150, 15, 1, 250],
                speed: 120,
                servo_speed: 1_000,
                servo_acceleration: 60,
            })
            .unwrap()
        };
        let up = Standing::new(
            [2_053, 2_069],
            [1_772, 2_035, 2_035, 2_657, 2_602],
            100,
            5,
            90,
            [560, 560],
        )
        .unwrap();
        let mut said = Vec::new();
        let report = run_standing(
            &mut lamp,
            &mut clock,
            limits,
            Some([1_771, 2_035, 2_035]),
            Some(up),
            || None,
            |glimpse: &Glimpse| said.push(glimpse.waiting),
        );
        (report, lamp, said)
    };
    // Nobody folds it: the arm let go, the head still held, asking, until
    // asked to stop.
    let (report, lamp, said) = start(Duration::from_secs(60), None);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_FOLD), "{report:?}");
    for joint in ARM {
        assert_eq!(
            lamp.servos[usize::from(joint.id()) - 1].torque,
            0,
            "{joint:?}"
        );
    }
    for joint in COMMANDED {
        assert_eq!(
            lamp.servos[usize::from(joint.id()) - 1].torque,
            1,
            "{joint:?}"
        );
    }
    assert!(said.contains(&Some(ARM_FOLD)));
    // A hand folds it at 40 s: the lamp takes hold again and starts.
    let (report, lamp, said) = start(
        Duration::from_secs(70),
        Some((Duration::from_secs(40), Duration::from_secs(42), 1, 2_053.0)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_FOLD), "{report:?}");
    assert!(said.contains(&Some(ARM_FOLD)));
    assert!(
        said.last().is_some_and(Option::is_none),
        "started again: {:?}",
        said.last()
    );
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// The Reviewer-lead's P2 on #3168: a start after a wait for a hand has
/// sent READY=1, so systemd's 5 s watchdog is armed. A shoulder lowered then
/// is watched each step, never 22 s unwatched (lamp-52e6's `Watchdog
/// timeout`). Here `run_on` starts as after a wait, the shoulder left up.
#[test]
fn a_shoulder_lowered_in_a_start_after_a_wait_is_watched_each_step() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(40));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [
        (YAW, 1_979.0),
        (1, 2_633.0),
        (2, 2_074.0),
        (ROLL, 2_035.0),
        (PITCH, 1_771.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.torque, servo.status) = (at, 0, 0, 0);
    }
    let limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        refused_let_go: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    let time = clock.time.clone();
    let mut watched = Vec::new();
    let report = {
        let mut bus = Bus::new(&mut lamp, &mut clock, Some(up));
        run_on(
            &mut bus,
            limits,
            Some([1_771, 2_035, 2_035]),
            Some(up),
            None,
            || None,
            || (Asked::default(), Priority::Conversation, None),
            |_: &Glimpse| watched.push(time.get()),
            10,
        )
    };
    let lowered = report.lowered.clone().unwrap();
    assert_eq!(lowered.from, vec![2_633], "{report:?}");
    assert!(lowered.seconds > 20.0, "{}", lowered.seconds);
    // Watched from the start, with no gap near the 5 s watchdog.
    assert!(
        watched
            .first()
            .is_some_and(|at| *at < Duration::from_secs(1)),
        "{watched:?}"
    );
    let (at, widest) = watched
        .windows(2)
        .map(|two| (two[0], two[1] - two[0]))
        .max_by_key(|(_, gap)| *gap)
        .unwrap();
    assert!(widest < Duration::from_secs(1), "{widest:?} from {at:?}");
}

/// El's P2 on #2940: a head tipped up keeps its pitch held while the rest
/// waits, so that pitch is judged by the run's own bounds. Pressed over its
/// load bound, or at its temperature bound, the wait ends on that stop as
/// the run's check would, never holding on unchecked.
#[test]
fn a_head_held_while_it_waits_is_judged_by_the_runs_load_and_heat() {
    let limits = let_go_when_refused();
    let pressed = |lamp: &mut Lamp| {
        lamp.strains = vec![(
            Duration::from_secs(3),
            Duration::from_secs(5),
            PITCH,
            limits.load[0] + 60,
        )];
    };
    let heated = |lamp: &mut Lamp| {
        lamp.heats = vec![(Duration::from_secs(3), PITCH, limits.temperature + 1)];
    };
    for (what, set, expect) in [
        ("load", &pressed as &dyn Fn(&mut Lamp), "load"),
        ("heat", &heated, "temperature"),
    ] {
        let (mut lamp, mut clock) = knocked(Duration::from_secs(60), None);
        lamp.servos[PITCH].position = 1_500.0;
        lamp.servos[PITCH].goal = 1_500;
        set(&mut lamp);
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), || None, |_| {});
        let pitch = Joint::WristPitch.id();
        match (&report.stop, expect) {
            (Stop::Load { joint, .. }, "load")
            | (Stop::Temperature { joint, .. }, "temperature") => {
                assert_eq!(*joint, pitch, "{what}");
            }
            (stop, _) => panic!("{what}: {stop:?}"),
        }
        assert_eq!(report.refused_let_go, Some(PROPPED), "{what}");
    }
}

/// #2938: nobody setting it straight, after `WAIT_ASKING` it stops asking,
/// stays let go and reads every `WAIT_READ_LATE` instead of `WAIT_READ`.
#[test]
fn nobody_setting_it_straight_it_stops_asking_and_reads_less() {
    let (mut lamp, mut clock) = knocked(WAIT_ASKING + Duration::from_secs(60), None);
    let mut said = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        || None,
        |glimpse| said.push(glimpse.waiting),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let asking = said
        .iter()
        .filter(|say| **say == Some(SET_STRAIGHT[0]))
        .count();
    let stopped = said
        .iter()
        .filter(|say| **say == Some(STOPPED_ASKING))
        .count();
    // Ten reads a second for ten minutes, then two a second for one.
    assert!((5_900..=6_001).contains(&asking), "{asking}");
    assert!((110..=121).contains(&stopped), "{stopped}");
    assert_eq!(asking + stopped, said.len());
    for joint in COMMANDED {
        assert_eq!(lamp.servos[usize::from(joint.id()) - 1].torque, 0);
    }
}

/// Once a hand has set the head in range and it has stayed there a second,
/// the lamp takes hold where it is and starts as it would have: the wake
/// brings it home slowly and it runs.
#[test]
fn after_a_wait_its_run_is_watched_without_a_gap() {
    // The Reviewer-lead's P2 on #3168: the run that starts after a wait
    // counts its schedule from the steps already taken, so its first step
    // is due a tick later, never the wait's steps later.
    let hand = (Duration::from_secs(1), Duration::from_secs(6), 2_150.0);
    let (mut lamp, mut clock) = knocked(Duration::from_secs(40), Some(hand));
    let time = clock.time.clone();
    let mut watched = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| watched.push(time.get()),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let (at, widest) = watched
        .windows(2)
        .map(|two| (two[0], two[1] - two[0]))
        .max_by_key(|(_, gap)| *gap)
        .unwrap();
    assert!(widest < Duration::from_secs(1), "{widest:?} from {at:?}");
}

#[test]
fn set_back_in_range_it_takes_hold_where_it_is_and_starts_by_itself() {
    let hand = (Duration::from_secs(1), Duration::from_secs(6), 2_150.0);
    let (mut lamp, mut clock) = knocked(Duration::from_secs(30), Some(hand));
    let mut waited = false;
    let mut running = false;
    let report = run(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |glimpse| {
            if glimpse.waiting.is_some() {
                assert!(!running, "let go again after it started");
                waited = true;
            } else if waited {
                running = true;
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(running && waited);
    assert_eq!(report.refused_let_go, Some(SET_STRAIGHT[0]));
    // Taken hold of where the hand left it, then woken home.
    let woke = report.woke.as_ref().unwrap();
    assert_eq!(woke.joints, vec!["wrist_pitch"]);
    assert_eq!(woke.to[0], 2_000);
    assert!((2_140..=2_160).contains(&woke.from[0]), "{woke:?}");
    assert!((lamp.servos[PITCH].position - 2_000.0).abs() < 15.0);
    for joint in COMMANDED {
        assert_eq!(lamp.servos[usize::from(joint.id()) - 1].torque, 1);
    }
    // No goal beyond where the hand left it, and none faster than waking.
    let pitch = goals_of(&lamp, Joint::WristPitch);
    assert!(pitch.iter().all(|goal| *goal <= 2_160), "{pitch:?}");
}

/// A lamp found standing is never let go for its pose: it would fall. With
/// its head drooped far it is folded instead (#5693), the head lifted
/// first; cancelled 3 s in, it is held where it got to.
#[test]
fn found_standing_out_of_range_it_folds_and_is_not_let_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(3));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    for (index, at) in [(1usize, 2_650.0f32), (2, 2_600.0), (PITCH, 2_500.0)] {
        lamp.servos[index].position = at;
        lamp.servos[index].goal = at as u16;
        lamp.servos[index].status = 0;
    }
    let report = run_standing(
        &mut lamp,
        &mut clock,
        let_go_when_refused(),
        Some(HOME),
        Some(standing(100, 60)),
        || None,
        |_| {},
    );
    assert!(
        matches!(report.stop, Stop::Refused { .. } | Stop::Cancelled),
        "{report:?}"
    );
    assert!(
        report.refused_let_go.is_none_or(|say| say == ARM_HELD),
        "{report:?}"
    );
    assert!(
        !lamp
            .registers
            .iter()
            .any(|(_, address, data)| *address == 40 && data == &[0]),
        "{:?}",
        lamp.registers
    );
}

/// The ranges waited for are the start's own: in range by them, the start
/// does not refuse for the pose; one count out, it does.
#[test]
fn the_ranges_waited_for_are_the_starts_own_bounds() {
    let home = [2_000, 2_044, 2_015];
    let at = home.map(f32::from);
    // Not waking, beside the base: the head inside its start window and
    // each joint within the start reach of home.
    let limits = Limits::FOLDED;
    let wait = pose_wait(
        &limits,
        home,
        at,
        [1_900, 2_044, 2_015],
        (true, false, WAKE_REACH),
        false,
    )
    .unwrap();
    assert_eq!(
        wait.ranges,
        [(1_940, 2_020), (1_984, 2_104), (1_955, 2_075)]
    );
    // Found under its window, the head is tipped up: it keeps its torque.
    assert_eq!(wait.joints, vec![Joint::WristRoll, Joint::BaseYaw]);
    assert_eq!(wait.say, PROPPED);
    let drooped = pose_wait(
        &limits,
        home,
        at,
        [2_030, 2_044, 2_015],
        (true, false, WAKE_REACH),
        false,
    )
    .unwrap();
    assert_eq!(drooped.joints, COMMANDED.to_vec());
    assert!(
        pose_wait(
            &limits,
            home,
            at,
            [2_020, 2_104, 1_955],
            (true, false, WAKE_REACH),
            false
        )
        .is_none()
    );
    // Waking: within WAKE_REACH, the window aside; the base said first
    // when it alone is out, and all five let go for a lamp that stands.
    let limits = waking();
    let wait = pose_wait(
        &limits,
        home,
        at,
        [2_000, 2_044, 2_416],
        (true, true, WAKE_REACH),
        true,
    )
    .unwrap();
    assert_eq!(wait.ranges[2], (1_615, 2_415));
    assert_eq!(wait.say, SET_STRAIGHT[2]);
    assert_eq!(wait.joints, Joint::ALL.to_vec());
    // A home given outside the window: no hand helps, so it is not waited for.
    let outside = [1_700, 2_044, 2_015];
    assert!(
        pose_wait(
            &limits,
            outside,
            at,
            [1_000, 2_044, 2_015],
            (true, true, WAKE_REACH),
            false
        )
        .is_none()
    );
}

/// lamp-52e6's own stored limits, read without moving (body.md's 52e6
/// table), by `Joint::index`: yaw, shoulder, elbow, roll, pitch.
const PAI_52E6_RANGES: [(u16, u16); 5] = [
    (809, 3_239),
    (2_047, 3_799),
    (0, 4_095),
    (1_065, 2_413),
    (1_451, 3_067),
];

fn own() -> Limits {
    Limits {
        own_ranges: true,
        ..Limits::FOLDED
    }
}

fn ranged(ranges: [(u16, u16); 5], cancel_at: Duration) -> (Lamp, Clock) {
    let (mut lamp, clock) = folded(cancel_at);
    for (servo, range) in lamp.servos.iter_mut().zip(ranges) {
        servo.range = range;
    }
    (lamp, clock)
}

/// #3558: off, the servos' own limits are not read, so a lamp whose servos
/// store anything at all runs exactly as before.
#[test]
fn without_own_ranges_the_servos_limits_change_nothing() {
    let writes = |ranges: [(u16, u16); 5]| {
        let (mut lamp, mut clock) = ranged(ranges, Duration::from_secs(8));
        let news = script(&clock.time);
        let report = run(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            Some(HOME),
            news,
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(report.own_ranges, None);
        (lamp.goals, lamp.registers)
    };
    assert_eq!(writes([(2_000, 2_001); 5]), writes([(0, 4_095); 5]));
}

/// #3558: on, all five are read at start and a lamp whose poses fit them,
/// as lamp-52e6's do, runs as it would without them.
#[test]
fn with_own_ranges_all_five_are_read_and_a_lamp_inside_them_runs_as_before() {
    let writes = |limits: Limits| {
        let (mut lamp, mut clock) = ranged(PAI_52E6_RANGES, Duration::from_secs(8));
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        (report.own_ranges, lamp.goals)
    };
    let (read, goals) = writes(own());
    assert_eq!(read, Some(PAI_52E6_RANGES));
    assert_eq!(goals, writes(Limits::FOLDED).1);
}

/// #3504: with a window of its own and own ranges, the head pitch servo's
/// limits are read once at start, not once for each.
#[test]
fn with_own_ranges_and_a_pitch_window_the_pitch_limits_are_read_once() {
    let limits = Limits {
        pitch_window: (1_740, 2_040),
        ..own()
    };
    let (mut lamp, mut clock) = ranged(PAI_52E6_RANGES, Duration::from_secs(2));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, limits, Some(HOME), news, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.own_ranges, Some(PAI_52E6_RANGES));
    let pitch = Joint::WristPitch.id();
    let reads = lamp.limit_reads.iter().filter(|id| **id == pitch).count();
    assert_eq!(reads, 1, "{:?}", lamp.limit_reads);
}

/// #3504: a stored limit past the encoder, or a range upside down, is a
/// failed read: the lamp does not start, writing nothing, and says which.
#[test]
fn with_own_ranges_a_stored_range_past_the_encoder_or_upside_down_is_refused() {
    for (joint, range) in [
        (Joint::BaseYaw, (809, 5_000)),
        (Joint::WristPitch, (3_000, 2_000)),
    ] {
        let mut ranges = PAI_52E6_RANGES;
        ranges[joint.index()] = range;
        let (mut lamp, mut clock) = ranged(ranges, Duration::from_secs(2));
        let news = script(&clock.time);
        let report = run(&mut lamp, &mut clock, own(), Some(HOME), news, |_| {});
        match &report.stop {
            Stop::Refused { why } => {
                assert!(why.starts_with("first read: "), "{why}");
                assert!(why.contains(joint.name()), "{why}");
            }
            stop => panic!("{stop:?}"),
        }
        assert_eq!(report.own_ranges, None);
        assert!(lamp.nothing_was_written());
    }
}

/// #3558: a home outside a joint's own limits (less the margin) does not
/// start, writing nothing, and says which.
#[test]
fn with_own_ranges_a_home_outside_them_is_refused() {
    let mut ranges = PAI_52E6_RANGES;
    // Home's yaw, 2015, is 10 inside this low end: inside the servo, not
    // inside its margin.
    ranges[Joint::BaseYaw.index()] = (2_005, 3_239);
    let (mut lamp, mut clock) = ranged(ranges, Duration::from_secs(2));
    let news = script(&clock.time);
    let report = run(&mut lamp, &mut clock, own(), Some(HOME), news, |_| {});
    match &report.stop {
        Stop::Refused { why } => assert!(why.contains("home base_yaw 2015"), "{why}"),
        stop => panic!("{stop:?}"),
    }
    assert!(lamp.nothing_was_written());
}

/// #3558: a head or base goal outside its joint's own limits (less the
/// margin) ends the run on `Stop::Window`, as an arm goal does.
#[test]
fn with_own_ranges_a_head_goal_outside_them_ends_the_run_on_the_window() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let mut bus = Bus::new(&mut lamp, &mut clock, None);
    // Without the bound, any goal in 0..=4095 is the guard's to take.
    for goal in [0, 828, 3_220, 4_095] {
        assert_eq!(bus.goal_refused(Joint::BaseYaw, goal), None, "{goal}");
    }
    bus.windows = PAI_52E6_RANGES.map(own_window);
    let (low, high) = (829, 3_219);
    for goal in [low, 2_015, high] {
        assert_eq!(bus.goal_refused(Joint::BaseYaw, goal), None, "{goal}");
    }
    for goal in [low - 1, high + 1] {
        assert_eq!(
            bus.goal_refused(Joint::BaseYaw, goal),
            Some(Stop::Window {
                joint: Joint::BaseYaw.id(),
                goal,
                window: (low, high),
                from: goal,
            })
        );
    }
    // lamp-52e6's elbow stores the full turn: its goals keep its arm window.
    assert_eq!(bus.window(Joint::ElbowPitch), (0, 4_095));
}

/// #3558: a hold where a head or base joint already is (take hold, its
/// write-back, stop pushing) is checked against the servo's own range, not
/// the inset window: lamp-52e6's roll resting at 2410, inside its stored
/// max 2413 but past max - 20, takes hold, while a motion goal there is
/// still refused.
#[test]
fn with_own_ranges_a_joint_resting_near_its_stop_still_takes_hold() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let mut bus = Bus::new(&mut lamp, &mut clock, None);
    bus.windows = PAI_52E6_RANGES.map(own_window);
    bus.ranges = PAI_52E6_RANGES;
    assert_eq!(bus.hold_refused(Joint::WristRoll, 2_410), None);
    assert!(matches!(
        bus.goal_refused(Joint::WristRoll, 2_410),
        Some(Stop::Window {
            goal: 2_410,
            window: (1_085, 2_393),
            ..
        })
    ));
    // Past the servo's own stop, a hold is refused too.
    assert!(matches!(
        bus.hold_refused(Joint::WristRoll, 2_414),
        Some(Stop::Window {
            goal: 2_414,
            window: (1_065, 2_413),
            ..
        })
    ));
}

/// #3558: with the bound on, a lamp whose roll rests at 2410 with torque
/// off is taken hold of where it is at start, as without the bound.
#[test]
fn with_own_ranges_a_roll_resting_near_its_stop_is_taken_hold_of_at_start() {
    let holding = Limits {
        torque_on: true,
        ..own()
    };
    let (mut lamp, mut clock) = ranged(PAI_52E6_RANGES, Duration::from_secs(1));
    lamp.may_take_hold = true;
    lamp.servos[ROLL].torque = 0;
    lamp.servos[ROLL].position = 2_410.0;
    let report = run(
        &mut lamp,
        &mut clock,
        holding,
        None,
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.torque_given, vec!["wrist_roll"]);
    assert_eq!(lamp.servos[ROLL].position, 2_410.0);
}

/// #3558: the head and base held where they are in one write (`send_holds`)
/// are checked against their own ranges, as a hold of one joint is; the same
/// goals sent as motion (`send_goals`) are still refused.
#[test]
fn with_own_ranges_a_hold_of_the_head_near_its_stop_is_written_and_motion_is_not() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let mut bus = Bus::new(&mut lamp, &mut clock, None);
    bus.windows = PAI_52E6_RANGES.map(own_window);
    bus.ranges = PAI_52E6_RANGES;
    let hold = [2_000, 2_410, 2_015];
    assert!(bus.send_goals(hold, None).is_err());
    assert!(matches!(
        bus.refused.take(),
        Some(Stop::Window { goal: 2_410, .. })
    ));
    assert_eq!(bus.send_holds(hold, None), Ok(()));
    assert_eq!(bus.goals[Joint::WristRoll.index()], Some(2_410));
    assert_eq!(bus.refused, None);
}

/// A roll whose own stored max is 2064, home's 2044 plus the margin, kept
/// at 2060 by a hand while its goal stays home: past the inset window,
/// inside the servo, and within `REST_SLACK` of its goal.
fn roll_near_its_stop(cancel_at: Duration) -> (Lamp, Clock) {
    let mut ranges = PAI_52E6_RANGES;
    ranges[Joint::WristRoll.index()] = (1_065, 2_064);
    let (mut lamp, clock) = ranged(ranges, cancel_at);
    lamp.servos[ROLL].position = 2_044.0;
    lamp.servos[ROLL].goal = 2_044;
    lamp.hand = Some((Duration::ZERO, cancel_at, ROLL, 2_060.0));
    (lamp, clock)
}

/// #3558: a joint that has arrived and rests near its goal is given where
/// it is, so nothing pushes; a roll resting inside its own range but past
/// the inset window is rested there, not refused, and the eased way home
/// at the end brings it back inside (#3504).
#[test]
fn with_own_ranges_a_joint_arrived_near_a_stop_rests_there() {
    let (mut lamp, mut clock) = roll_near_its_stop(Duration::from_secs(4));
    let report = run(
        &mut lamp,
        &mut clock,
        own(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert_eq!(
        lamp.goals
            .first()
            .map(|write| write.contains(&(Joint::WristRoll.id(), 2_060))),
        Some(true),
        "{:?}",
        lamp.goals
    );
    // It rested until the end, not stopped at once.
    assert!(lamp.goal_times[0] < Duration::from_secs(1));
    assert!(clock.time.get() >= Duration::from_secs(4));
    // At the end the eased way home walks it back in from where it rested
    // (#3504): each step nearer the window, none refused, the last inside.
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let rolls: Vec<u16> = lamp
        .goals
        .iter()
        .filter_map(|write| {
            write
                .iter()
                .find(|(id, _)| *id == Joint::WristRoll.id())
                .map(|(_, goal)| *goal)
        })
        .skip_while(|goal| *goal != 2_060)
        .collect();
    assert!(rolls.windows(2).all(|pair| pair[1] <= pair[0]), "{rolls:?}");
    assert_eq!(rolls.last(), Some(&2_044), "{rolls:?}");
}

/// #3504: a head or base joint lying past its inset window may be sent back
/// toward it, from where it lies to the window and inside its own stored
/// range; never farther out, past the stored range, or out the other side.
#[test]
fn with_own_ranges_a_goal_back_toward_the_window_is_taken() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let mut bus = Bus::new(&mut lamp, &mut clock, None);
    let mut ranges = PAI_52E6_RANGES;
    ranges[Joint::WristRoll.index()] = (1_065, 2_064);
    bus.windows = ranges.map(own_window);
    bus.ranges = ranges;
    let roll = Joint::WristRoll;
    bus.good[roll.index()] = Some(2_060);
    for goal in [2_060, 2_059, 2_050, 2_044, 1_085] {
        assert_eq!(bus.goal_refused(roll, goal), None, "{goal}");
    }
    for goal in [2_061, 2_065, 1_084] {
        assert!(
            matches!(
                bus.goal_refused(roll, goal),
                Some(Stop::Window {
                    window: (1_085, 2_044),
                    ..
                })
            ),
            "{goal}"
        );
    }
    // Read past its stored stop, it is still never sent past that stop.
    bus.good[roll.index()] = Some(2_070);
    assert_eq!(bus.goal_refused(roll, 2_064), None);
    assert!(bus.goal_refused(roll, 2_065).is_some());
    // The base on its low side: yaw stores 809..=3239, window 829..=3219.
    let yaw = Joint::BaseYaw;
    bus.good[yaw.index()] = Some(812);
    for goal in [812, 813, 820, 829] {
        assert_eq!(bus.goal_refused(yaw, goal), None, "{goal}");
    }
    for goal in [811, 808, 3_220] {
        assert!(bus.goal_refused(yaw, goal).is_some(), "{goal}");
    }
    // With no read, the goal last written is where it lies.
    bus.good[yaw.index()] = None;
    bus.goals[yaw.index()] = Some(815);
    assert_eq!(bus.goal_refused(yaw, 815), None);
    assert!(bus.goal_refused(yaw, 814).is_some());
}

/// #3558: a run that ends stops pushing where each joint is; a roll there,
/// inside its own range but past the inset window, is held there and the
/// run ends on what ended it, not on `Stop::Window`.
#[test]
fn with_own_ranges_a_stop_pushing_hold_near_a_stop_is_written() {
    let (mut lamp, mut clock) = roll_near_its_stop(Duration::from_secs(8));
    lamp.event = Some((Duration::from_millis(500), 1, Event::Flag(0x20)));
    let report = run(
        &mut lamp,
        &mut clock,
        own(),
        Some(HOME),
        || Some((Mood::Resting, 0)),
        |_| {},
    );
    assert!(matches!(report.stop, Stop::Status { .. }), "{report:?}");
    assert_eq!(report.held_at.map(|held| held[1]), Some(2_060));
}

/// #3558: the folded arm, the stand and the pitch window are each checked
/// against their joints' own limits; a joint storing 0..=4095 (lamp-52e6's
/// elbow) is never checked, and its goals keep 0..=4095.
#[test]
fn own_ranges_check_every_pose_and_leave_a_full_turn_alone() {
    assert_eq!(own_window((0, 4_095)), (0, 4_095));
    assert_eq!(own_window((809, 3_239)), (829, 3_219));
    let up = standing(1, 10);
    let window = Limits::FOLDED.pitch_window;
    assert_eq!(
        outside_own_ranges(&PAI_52E6_RANGES, Some(HOME), window, Some(up)),
        None
    );
    // A fold rests on its stop, which may lie past the stored limit: up to
    // `Standing::FOUND_SLACK` (80) under it is taken, as lamp-52e6's factory
    // fold at 2038 under its 2047 (#3504); one count more is refused.
    let mut ranges = PAI_52E6_RANGES;
    ranges[Joint::BasePitch.index()] = (2_130, 3_799);
    assert_eq!(
        outside_own_ranges(&ranges, Some(HOME), window, Some(up)),
        None
    );
    ranges[Joint::BasePitch.index()] = (2_131, 3_799);
    let why = outside_own_ranges(&ranges, Some(HOME), window, Some(up)).unwrap();
    assert!(why.starts_with("folded arm base_pitch 2050"), "{why}");
    let factory = Standing {
        folded: [2_038, 2_101],
        ..up
    };
    assert_eq!(
        outside_own_ranges(&PAI_52E6_RANGES, Some(HOME), window, Some(factory)),
        None
    );
    let mut ranges = PAI_52E6_RANGES;
    ranges[Joint::WristRoll.index()] = (1_065, 2_050);
    let why = outside_own_ranges(&ranges, None, window, Some(up)).unwrap();
    assert!(why.starts_with("stand wrist_roll 2044"), "{why}");
    let mut ranges = PAI_52E6_RANGES;
    ranges[Joint::WristPitch.index()] = (1_451, 2_040);
    let why = outside_own_ranges(&ranges, None, window, None).unwrap();
    assert!(why.starts_with("pitch window wrist_pitch 2030"), "{why}");
    // Any count at all of a joint storing the full turn.
    let full = [(0, 4_095); 5];
    let far = Standing {
        folded: [0, 4_095],
        ..up
    };
    assert_eq!(
        outside_own_ranges(&full, Some([0, 4_095, 0]), (0, 4_095), Some(far)),
        None
    );
}

/// A hand that turns the base 33 counts at a time, quickly, `turns` times:
/// each turn presses past the base's bound until it gives way where the hand
/// has it, and the hand then holds it there at 130, under the bound, over a
/// rest of 100. A turn every 2.6 s, each after the last hold has eased.
fn turned_in_steps(turns: u16, limp: bool) -> (BodyReport, Vec<Glimpse>) {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    let home = f32::from(HOME[2]);
    lamp.servos[YAW].load = 100;
    lamp.hands = (1..=turns)
        .map(|k| {
            let from = ms(1_000 + 2_600 * u64::from(k - 1));
            (from, from + ms(2_600), YAW, home - 33.0 * f32::from(k))
        })
        .collect();
    let gone = ms(1_000 + 2_600 * u64::from(turns));
    lamp.strains = lamp
        .hands
        .iter()
        .map(|(from, _, _, _)| (*from, *from + ms(120), YAW, 300))
        .chain([(ms(1_000), gone, YAW, 130)])
        .collect();
    let mut seen = Vec::new();
    let report = run(
        &mut lamp,
        &mut clock,
        Limits {
            limp,
            ..giving_way(GiveWay::Return)
        },
        Some(HOME),
        || Some((Mood::Listening, 100)),
        |glimpse| seen.push(*glimpse),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased[2], turns, "{report:?}");
    (report, seen)
}

/// lamp-52e6, 27 Oct, onboarding's "giving way": a hand turned the base
/// about 30 counts at a time, each turn a stop-pushing of its own, at loads
/// of 104 to 160 under the base's bound of 220, and `body/hand` never said
/// a push. Moved past `HAND_MOVED` from where it first gave, over two holds
/// of the same push, it is a hand, and released once the hand has gone.
#[test]
fn a_base_turned_by_hand_in_small_steps_under_its_bound_says_a_hand() {
    let ms = Duration::from_millis;
    for limp in [false, true] {
        let (report, seen) = turned_in_steps(2, limp);
        assert!(
            seen.iter()
                .any(|g| g.hand && (ms(3_600)..ms(6_200)).contains(&clock_of(g))),
            "limp {limp}: never a hand in the second hold; {report:?}"
        );
        assert!(
            seen.iter()
                .filter(|g| clock_of(g) > ms(10_000))
                .all(|g| !g.hand),
            "limp {limp}: still a hand after it let go"
        );
    }
}

/// One such turn, held still where it gave and pressed under its bound, is
/// not a hand: it never moved `HAND_MOVED` from where it gave.
#[test]
fn a_base_given_way_and_held_still_under_its_bound_is_not_a_hand() {
    for limp in [false, true] {
        let (report, seen) = turned_in_steps(1, limp);
        assert!(seen.iter().all(|g| !g.hand), "limp {limp}: {report:?}");
    }
}

/// The let-go before the power goes (#3697): a lamp found down, as the
/// stop left it, has torque off written to all five and reads each back.
#[test]
fn a_down_lamp_is_let_go_and_each_joint_reads_back_let_go() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(1));
    let out = let_go_stopped(&mut lamp, &mut clock, HOME, Some([2_050, 2_047]));
    assert!(out.down && out.let_go, "{out:?}");
    assert_eq!(out.error, None);
    assert!(let_go_of_the_whole_lamp(&lamp));
    let names: Vec<_> = out.joints.iter().map(|joint| joint.joint).collect();
    assert_eq!(names, Joint::ALL.map(Joint::name));
    assert!(out.joints.iter().all(|joint| joint.torque == Some(0)));
    assert_eq!(out.joints[PITCH].position, 2_000);
}

/// A lamp found up, its arm off its folded counts or its head off home,
/// keeps its torque: let go, it would fall. Nothing is written.
#[test]
fn a_lamp_found_up_keeps_its_torque() {
    for (servo, at) in [(1usize, 2_650.0f32), (PITCH, 1_900.0)] {
        let (mut lamp, mut clock) = folded(Duration::from_secs(1));
        lamp.servos[servo].position = at;
        let out = let_go_stopped(&mut lamp, &mut clock, HOME, Some([2_050, 2_047]));
        assert!(!out.down && !out.let_go, "{out:?}");
        assert!(lamp.registers.is_empty());
        assert!(out.joints.iter().all(|joint| joint.torque == Some(1)));
    }
}

/// lamp-52e6, 28 Oct, 09:39: a base following a goal that moves faster
/// than it turns stayed more than 30 off it for over 10 steps at a load of
/// 120. Following, it is not a hand (#3925), and not a stuck servo either:
/// it does not end the run on tracking, which lets go and dropped the
/// standing lamp with nobody near. Here the base lifts toward fewer counts
/// no faster than 60 counts a second, after a face 300 counts round.
#[test]
fn a_base_following_a_goal_that_outruns_it_does_not_end_on_tracking() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.climb = Some((YAW, 60.0));
    lamp.strains = vec![(Duration::ZERO, Duration::from_secs(8), YAW, 120)];
    let looking = Looking::new([342, 200], [400, 120]).unwrap();
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        ..Limits::folded_with(Tuning {
            reach: [100, 15, 30, 150],
            speed: 120,
            servo_speed: 300,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let tracking = usize::from(limits.tracking_steps);
    let seen_from = Rc::new(Cell::new((f32::from(HOME[2]), f32::from(HOME[0]))));
    let eyes = face_at(seen_from.clone(), &clock.time, (-300.0, 0.0));
    let (mut off, mut longest) = (0usize, 0usize);
    let report = run_looking(
        &mut lamp,
        &mut clock,
        limits,
        None,
        None,
        Some(looking),
        || Some((Mood::Listening, 100)),
        eyes,
        |glimpse| {
            seen_from.set((
                f32::from(glimpse.positions[2]),
                f32::from(glimpse.positions[0]),
            ));
            off = if glimpse.goals[2].abs_diff(glimpse.positions[2]) > 30 {
                off + 1
            } else {
                0
            };
            longest = longest.max(off);
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(longest > 2 * tracking, "off its goal {longest} steps only");
    assert_eq!(report.eased, [0; 3], "{report:?}");
}

/// A base stuck 100 counts short of any goal, not turning toward it, at a
/// load under `STALL_LOAD` (so not a hand): it still ends on tracking.
#[test]
fn a_base_stuck_short_of_its_goal_still_ends_on_tracking() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    lamp.short = Some((YAW, 100.0));
    lamp.strains = vec![(Duration::ZERO, Duration::from_secs(8), YAW, 90)];
    let looking = Looking::new([342, 200], [400, 120]).unwrap();
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        ..Limits::folded_with(Tuning {
            reach: [100, 15, 30, 150],
            speed: 120,
            servo_speed: 300,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let seen_from = Rc::new(Cell::new((f32::from(HOME[2]), f32::from(HOME[0]))));
    let eyes = face_at(seen_from.clone(), &clock.time, (300.0, 0.0));
    let report = run_looking(
        &mut lamp,
        &mut clock,
        limits,
        None,
        None,
        Some(looking),
        || Some((Mood::Listening, 100)),
        eyes,
        |glimpse| {
            seen_from.set((
                f32::from(glimpse.positions[2]),
                f32::from(glimpse.positions[0]),
            ));
        },
    );
    assert!(
        matches!(report.stop, Stop::Tracking { joint: 1, .. }),
        "{report:?}"
    );
}

/// A gentle hand turning the head of a standing lamp, under the load that
/// eases it, is followed by the stall rule alone: said as a hand all the
/// same, and only after it began (lamp-29e7 on 8080: the roll put 34 counts
/// over a minute at 100 to 144, its bound 150, and no hand was ever said,
/// so onboarding's giving_way failed with the base held). A joint stuck
/// short of its goal at the same load, never carried, is not a hand, nor is
/// a lamp nobody touches.
#[test]
fn a_head_joint_given_way_under_a_gentle_hand_is_said_as_a_hand() {
    let s = Duration::from_secs;
    let ran = |mood: Mood, prepare: &dyn Fn(&mut Lamp)| {
        let (mut lamp, mut clock) = folded(s(45));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        prepare(&mut lamp);
        let news = || Some((mood, 100));
        let time = clock.time.clone();
        let mut said = Vec::new();
        let report = run_standing(
            &mut lamp,
            &mut clock,
            giving_way(GiveWay::Return),
            Some(HOME),
            Some(standing(100, 60)),
            news,
            |glimpse| said.push((time.get(), glimpse.hand)),
        );
        let hand: Vec<Duration> = said
            .iter()
            .filter(|(_, hand)| *hand)
            .map(|(at, _)| *at)
            .collect();
        (report, hand)
    };
    // The tester's push on lamp-29e7 at 13:48:29, the normal case: the
    // roll turned 26 counts from its goal (2058 to 2032, under the 30 that
    // would ease it) at 112 to 120, and held there.
    // Resting, as 29e7 was in the try: no listening tilt on the roll.
    let (report, hand) = ran(Mood::Resting, &|lamp| {
        lamp.hand = Some((s(7), s(60), ROLL, 2_044.0 - 26.0));
        lamp.strains = vec![(s(7), s(60), ROLL, 116)];
    });
    assert_eq!(report.eased, [0; 3], "under its bound: {report:?}");
    assert!(report.stalls[1] >= 1, "{report:?}");
    assert!(!hand.is_empty(), "never said a hand: {report:?}");
    assert!(hand.iter().all(|at| *at >= s(7)), "{hand:?}");
    // The same push as slow as hers was over the minute, a count a second,
    // its load 120 for two seconds then 100 (not pressed) for half of one,
    // over and over.
    let (report, hand) = ran(Mood::Resting, &|lamp| {
        lamp.hands = (0..30u64)
            .map(|second| {
                let from = s(7 + second);
                (from, from + s(1), ROLL, 2_044.0 - second as f32)
            })
            .chain(std::iter::once((s(37), s(60), ROLL, 2_044.0 - 29.0)))
            .collect();
        lamp.strains = (0..106u64)
            .map(|half| {
                let from = Duration::from_millis(7_000 + half * 500);
                let load = if half % 5 == 4 { 100 } else { 120 };
                (from, from + Duration::from_millis(500), ROLL, load)
            })
            .collect();
    });
    assert_eq!(report.eased, [0; 3], "under its bound: {report:?}");
    assert!(report.stalls[1] >= 1, "{report:?}");
    assert!(!hand.is_empty(), "a slow hand never said: {report:?}");
    // A pitch stuck 30 counts short of every goal at 120 as the lamp
    // listens and looks, never moved by anything.
    let (report, hand) = ran(Mood::Listening, &|lamp| {
        lamp.short = Some((PITCH, 30.0));
        lamp.strains = vec![(Duration::ZERO, s(60), PITCH, 120)];
    });
    assert!(report.stalls[0] >= 1, "{report:?}");
    assert!(hand.is_empty(), "{hand:?}");
    let (report, hand) = ran(Mood::Listening, &|_| {});
    assert_eq!(report.stalls, [0; 5], "{report:?}");
    assert!(hand.is_empty(), "{hand:?}");
}

/// A pitch that rests a few counts short of each goal under its weight,
/// then stalls short of a lift, was never carried: no hand (the
/// Reviewer-lead's case on #4056). A hand that turns it away from where it
/// rests, however slowly, is.
#[test]
fn a_stall_is_carried_only_away_from_where_the_joint_last_rested() {
    let at = |position: u16, load: u16| Sample {
        position,
        load,
        temperature: 40,
        status: 0,
    };
    let stall_on = |stall: &mut Stall, goal: u16, is: Sample| {
        (0..u32::from(STALL_STEPS) + 1).any(|_| stall.step(goal, is, goal, None))
    };
    let mut stall = Stall::default();
    // Held at 1800, then a look to 1600 that trails it by 5 and rests at
    // 1605, unpressed (inside what counts as arrived, over the jitter).
    for _ in 0..50 {
        assert!(!stall.step(1_800, at(1_800, 30), 1_800, None));
    }
    for step in 0..50u16 {
        let goal = 1_800 - (step * 4).min(200);
        assert!(!stall.step(goal, at(goal + 5, 30), goal, None));
    }
    // Lifted to 2100, it comes up to 1700 and stalls there under its weight.
    for step in 0..24u16 {
        let goal = 1_600 + (step * 20).min(500);
        assert!(!stall.step(goal, at(1_605 + step * 4, 60), goal, None));
    }
    assert!(stall_on(&mut stall, 2_100, at(1_700, 150)));
    assert!(!stall.carried, "{stall:?}");
    // At rest at 2044, a hand turns it a count a second to 2030 and holds
    // it: a stop on the way is carried.
    let mut stall = Stall::default();
    for _ in 0..50 {
        assert!(!stall.step(2_044, at(2_044, 30), 2_044, None));
    }
    let mut carried = false;
    for count in 1..=14u16 {
        for _ in 0..50 {
            carried |= stall.step(2_044, at(2_044 - count, 120), 2_044, None) && stall.carried;
        }
    }
    assert!(carried, "{stall:?}");
}

/// A gesture that lifts the head 110 counts and holds it there for 2.4 s,
/// then brings it back, as glad's peak did on lamp-06c1 (#3691).
static HELD_LIFT: Clip = Clip {
    name: "held_lift",
    step_ms: 200,
    frames: &held(-110, 0),
};
/// The same, turning the base 60 counts as well.
static HELD_LIFT_TURN: Clip = Clip {
    name: "held_lift_turn",
    step_ms: 200,
    frames: &held(-110, 60),
};

/// Eased out over 0.6 s, held 2.4 s and eased back: pitch `lift`, yaw `turn`.
const fn held(lift: i16, turn: i16) -> [[i16; 5]; 18] {
    const SHARE: [i16; 18] = [
        0, 36, 73, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 73, 36, 0,
    ];
    let mut frames = [[0i16; 5]; 18];
    let mut index = 0;
    while index < 18 {
        frames[index][0] = lift * SHARE[index] / 100;
        frames[index][2] = turn * SHARE[index] / 100;
        index += 1;
    }
    frames
}

/// One step of a held-lift run: when, the pitch's goal and position, a
/// hand said, the gesture being made.
type LiftStep = (Duration, [u16; 3], [u16; 3], bool, Option<&'static str>);

/// A standing lamp at rest under `--give-way`, whose head pitch stops 27
/// counts short of any lift at 130 (its own weight), asked for `clip` at
/// 10 s. `prepare` sets up the servos further.
fn held_lift_run(
    clip: Option<&'static Clip>,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Vec<LiftStep>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.heavy = Some((PITCH, 0.0, 27.0, 130));
    prepare(&mut lamp);
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asked_once = false;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let due = !asked_once && time.get() >= Duration::from_secs(10);
            asked_once |= due;
            Asked {
                gesture: due.then_some(clip).flatten(),
                ..Asked::default()
            }
        },
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.goals,
                glimpse.positions,
                glimpse.hand,
                glimpse.gesture,
            ));
        },
    );
    (report, seen)
}

/// A gesture that lifts the head and holds it there longer than the stall
/// rule waits, on a head that stops short under its own weight (glad on
/// lamp-06c1, #3691): the stall holds it at the peak, but the move's return
/// frames bring it home, and the rest that follows is the pose it stands
/// in, not where it stalled. With the hold keyed on the mood pose alone it
/// stayed 83 counts up until the run ended.
#[test]
fn a_move_stalled_under_the_heads_weight_comes_home_on_its_return() {
    let (report, seen) = held_lift_run(Some(&HELD_LIFT), |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    assert!(report.stalls[0] >= 1, "never stalled: {report:?}");
    assert!(seen.iter().all(|step| !step.3), "no hand was on it");
    let pose = report.standing.expect("stood").pose[0];
    let over = seen.iter().rfind(|step| step.4.is_some()).unwrap().0;
    // The stall held it at its peak, well up.
    assert!(
        seen.iter()
            .any(|step| step.4.is_some() && step.1[0] + 50 < pose && step.1[0] == step.2[0]),
        "never held at its peak"
    );
    // From a second after the move until the lamp is told to stop, at
    // the pose it stands in.
    let after: Vec<_> = seen
        .iter()
        .filter(|step| step.0 > over + Duration::from_secs(1) && step.0 < Duration::from_secs(30))
        .collect();
    assert!(after.len() > 500, "{}", after.len());
    for step in after {
        assert!(step.1[0].abs_diff(pose) <= STOOD_JITTER, "{step:?}");
        assert!(step.2[0].abs_diff(pose) <= STOOD_JITTER, "{step:?}");
    }
}

/// A gentle hand on the base during the same move (the stall rule's hand,
/// #4056): the base is given way to and said as a hand, and stays where
/// the hand holds it through the move's return, while the head the move
/// lifted comes home.
#[test]
fn a_hand_in_a_move_is_still_given_way_to_and_said() {
    let (from, until) = (Duration::from_millis(15_500), Duration::from_secs(25));
    let held_at = HOME[2] + 60 + 26;
    let (report, seen) = held_lift_run(Some(&HELD_LIFT_TURN), |lamp| {
        lamp.hand = Some((from, until, YAW, f32::from(held_at)));
        lamp.strains = vec![(from, until, YAW, 116)];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased, [0; 3], "under its bound: {report:?}");
    assert!(report.stalls[2] >= 1, "{report:?}");
    let hand: Vec<Duration> = seen
        .iter()
        .filter(|step| step.3)
        .map(|step| step.0)
        .collect();
    assert!(!hand.is_empty(), "never said a hand: {report:?}");
    assert!(hand.iter().all(|at| *at >= from), "{hand:?}");
    let pose = report.standing.expect("stood").pose[0];
    let over = seen.iter().rfind(|step| step.4.is_some()).unwrap().0;
    for step in seen
        .iter()
        .filter(|step| step.0 > over + Duration::from_secs(1) && step.0 < until)
    {
        // The base is not pushed back from the hand by the return.
        assert!(step.1[2].abs_diff(step.2[2]) <= STALL_SLACK, "{step:?}");
        assert!(step.2[2].abs_diff(held_at) <= STALL_SLACK, "{step:?}");
        assert!(step.2[0].abs_diff(pose) <= STOOD_JITTER, "{step:?}");
    }
}

/// A stall with no move is held on what is wanted of the joint alone, as
/// before: until that moves `WAKE_COUNTS`. One made in a move is held on
/// what is wanted with the move laid over, and ends with the move; one a
/// hand carried in a move is held as with no move.
#[test]
fn a_stall_in_a_move_is_held_on_the_move_and_one_without_as_before() {
    let at = |position: u16, load: u16| Sample {
        position,
        load,
        temperature: 40,
        status: 0,
    };
    let stalled = |moving: Option<u16>| {
        let mut stall = Stall::default();
        for _ in 0..50 {
            assert!(!stall.step(1_800, at(1_800, 30), 1_800, moving));
        }
        // Lifted to 1700, it stops 27 short under its weight.
        let stopped = (0..u32::from(STALL_STEPS) + 1)
            .any(|_| stall.step(1_700, at(1_727, 130), 1_800, moving.map(|_| 1_700)));
        assert!(stopped, "{stall:?}");
        assert!(!stall.carried, "{stall:?}");
        stall
    };
    let wake = WAKE_COUNTS as u16;
    // No move: held while what is wanted stays, whatever else.
    let mut stall = stalled(None);
    assert!(!stall.with_move);
    for _ in 0..500 {
        assert_eq!(stall.holding(1_800, None), Some(1_727));
        assert_eq!(stall.holding(1_800 + wake - 1, Some(1_000)), Some(1_727));
    }
    assert_eq!(stall.holding(1_800 + wake, None), None);
    // In a move: held while the move stays, let go on its return.
    let mut stall = stalled(Some(1_700));
    assert!(stall.with_move);
    assert_eq!(stall.holding(1_800, Some(1_700 + wake - 1)), Some(1_727));
    assert_eq!(stall.holding(1_800, Some(1_700 + wake)), None);
    // And let go once it is over.
    let mut stall = stalled(Some(1_700));
    assert_eq!(stall.holding(1_800, Some(1_700)), Some(1_727));
    assert_eq!(stall.holding(1_800, None), None);
    // A hand carrying it in a move: held as with no move.
    let mut stall = Stall::default();
    for _ in 0..50 {
        assert!(!stall.step(2_044, at(2_044, 30), 2_044, Some(2_044)));
    }
    let carried = (1..=14u16).any(|count| {
        (0..50)
            .any(|_| stall.step(2_044, at(2_044 - count, 120), 2_044, Some(2_104)) && stall.carried)
    });
    assert!(carried, "{stall:?}");
    assert!(!stall.with_move);
    assert!(stall.holding(2_044, Some(2_000)).is_some());
}

/// #4135: a person asks the lamp lower by voice (`body/stand_asked`, kept).
/// The arm goes to that share of its own stand at the stand's own pace and
/// stays there, then back to the stand as made when the ask is gone. Every
/// share lies on the way the lamp rises, so nothing new is asked of the
/// tipping guard.
#[test]
fn a_stand_asked_lower_is_kept_and_back_as_made_when_it_is_gone() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(32));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen: Vec<(Duration, [u16; 2])> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        gesture_limits(),
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || {
            let at = time.get();
            Asked {
                stand_share: (at >= Duration::from_secs(10) && at < Duration::from_secs(20))
                    .then_some(0.6),
                ..Asked::default()
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.arm_goals)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let at = |secs: u64| {
        seen.iter()
            .rfind(|step| step.0 < Duration::from_secs(secs))
            .unwrap()
            .1
    };
    // As made, it stands and leans in as it speaks (`LEAN`).
    let as_made = at(9);
    assert!(as_made[0] > 2_600 && as_made[1] > 2_530, "{as_made:?}");
    // smooth(0.6) of the way from the fold ([2_050, 2_047]) to the stand.
    let lowered = at(19);
    assert!(lowered[0].abs_diff(2_439) <= 2, "{lowered:?}");
    assert!(lowered[1].abs_diff(2_405) <= 2, "{lowered:?}");
    assert_eq!(at(18), lowered, "kept, not drifting");
    assert_eq!(at(31), as_made);
}

/// The Reviewer-lead's P2 on #4278: an ask never stands the arm higher than
/// the lamp's own `--stand-share` (a careful bring-up's 30 %), only lower.
#[test]
fn a_stand_asked_never_goes_above_the_lamps_own_share() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(24));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen: Vec<(Duration, [u16; 2])> = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        gesture_limits(),
        Some(HOME),
        Some(standing(30, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || Asked {
            stand_share: (time.get() >= Duration::from_secs(10)).then_some(0.6),
            ..Asked::default()
        },
        |glimpse| seen.push((seen_at.get(), glimpse.arm_goals)),
    );
    let at = |secs: u64| {
        seen.iter()
            .rfind(|step| step.0 < Duration::from_secs(secs))
            .unwrap()
            .1
    };
    let capped = at(9);
    assert!(capped[0] > 2_100 && capped[0] < 2_300, "{capped:?}");
    assert_eq!(at(23), capped, "asked 60 %, held at its own 30 %");
}

/// One step of a pose run: when, the arm's goals, the head's goals, the pose said.
type PoseStep = (Duration, [u16; 2], [u16; 3], Option<[f32; 3]>);

/// A holder's pose (`Asked::pose`, the lease's `pose`): held and standing
/// still at full height, the arm goes where it asks, cut into its window
/// between the fold and the stand, and the roll with it; and back to the
/// stand once the pose is gone. Never held, a pose moves nothing.
#[test]
fn a_held_standing_lamp_takes_its_holders_pose_inside_the_arms_window() {
    let run = |pose: [f32; 3], held: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(30));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Speaking, 60)),
            move || {
                let at = time.get();
                Asked {
                    held,
                    pose: (at >= Duration::from_secs(12) && at < Duration::from_secs(20))
                        .then_some(pose),
                    ..Asked::default()
                }
            },
            |glimpse| {
                seen.push((
                    seen_at.get(),
                    glimpse.arm_goals,
                    glimpse.goals,
                    glimpse.posed,
                ))
            },
        );
        seen
    };
    let at = |seen: &[PoseStep], secs: u64| {
        *seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(secs))
            .unwrap()
    };
    let degrees = |counts: f32| counts * 360.0 / 4_096.0;
    // Inside the window: 30 and 20 degrees from the fold ([2_050, 2_047]).
    let inside = run([0.0, 30.0, 20.0], true);
    let stood = at(&inside, 11);
    // Stood first (speaking, it leans a little in from its pose).
    assert!(stood.1[0] > 2_550 && stood.1[1] > 2_500, "{:?}", stood.1);
    let posed = at(&inside, 19);
    assert!(posed.1[0].abs_diff(2_391) <= 2, "{:?}", posed.1);
    assert!(posed.1[1].abs_diff(2_275) <= 2, "{:?}", posed.1);
    let said = posed.3.expect("standing, held: a pose is said");
    assert!(
        (said[1] - 30.0).abs() < 0.3 && (said[2] - 20.0).abs() < 0.3,
        "{said:?}"
    );
    // The pose gone: back where it stands as it speaks.
    assert_eq!(at(&inside, 29).1, stood.1);
    // Past the window: the shoulder kept at the stand's 2_650 and the elbow
    // at the fold's 2_047. The roll asked (10 degrees) stays inside the
    // body's own roll reach (`--reach`'s 1 count here, as on the product),
    // and the pose said is the one kept, so the door says it `clamped`.
    let past = run([10.0, 90.0, -40.0], true);
    let cut = at(&past, 19);
    assert_eq!(cut.1, [2_650, 2_047], "{:?}", cut.1);
    let rolled = f32::from(cut.2[1]) - f32::from(HOME[1]);
    assert!(rolled.abs() <= 1.0, "{rolled}");
    let kept = cut.3.expect("standing, held: a pose is said");
    assert!(
        degrees(rolled).abs() < 0.1 && kept[0].abs() < 0.1,
        "{kept:?}"
    );
    // Never held: the pose moves nothing.
    let never = run([0.0, 30.0, 20.0], false);
    assert_eq!(at(&never, 19).1, stood.1);
}

/// A pose's roll stays inside the body's own roll reach even where the
/// stand's roll is a count over it (the Reviewer-lead's P2 on #4959):
/// `stand_roll = roll + 1`, 10 degrees asked, the head tilts at most that
/// reach, never `POSE_REACH`'s 220 counts.
#[test]
fn a_poses_roll_keeps_inside_the_roll_reach_when_the_stand_roll_is_a_count_over() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let mut limits = gesture_limits();
    limits.stand_roll = limits.roll + 1.0;
    let reach = limits.stand_roll;
    let time = clock.time.clone();
    let mut rolled: f32 = 0.0;
    run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || {
            let at = time.get();
            Asked {
                held: true,
                pose: (at >= Duration::from_secs(12) && at < Duration::from_secs(20))
                    .then_some([10.0, 30.0, 20.0]),
                ..Asked::default()
            }
        },
        |glimpse| {
            rolled = rolled.max((f32::from(glimpse.goals[1]) - f32::from(HOME[1])).abs());
        },
    );
    assert!(
        rolled <= reach + 1.0,
        "tilted {rolled} counts, reach {reach}"
    );
}

/// Folded, or with no stand pose, a lamp says why it takes no pose.
#[test]
fn a_lamp_not_standing_says_why_it_takes_no_pose() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(3));
    let mut unposed = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        || Asked {
            held: true,
            pose: Some([0.0, 30.0, 20.0]),
            ..Asked::default()
        },
        |glimpse| unposed.push((glimpse.posed, glimpse.unposed)),
    );
    let (posed, why) = unposed.last().copied().unwrap();
    assert_eq!(posed, None);
    assert_eq!(why, Some(POSE_NO_ARM));
}

/// Record from pose (`Asked::limp`, the lease's `limp`): held, base yaw's
/// torque goes off, a hand turns the base 200 counts and its goal follows;
/// let go of the limp, the base is taken back where it lies (torque on, its
/// goal there), not pulled back to where it was. Nothing else loses torque.
#[test]
fn a_held_limp_base_turns_by_hand_and_is_taken_back_where_it_lies() {
    limp_base_turned_by_hand(false);
}

/// The same, with the real servos' rule that a goal written to a joint
/// whose torque is off turns it back on (the Reviewer-lead's P1 on
/// #5047): the limp base is written no goal while it is limp, so it stays
/// limp under the hand and follows it 200 counts.
#[test]
fn a_limp_base_is_written_no_goal_so_its_torque_stays_off_under_the_hand() {
    limp_base_turned_by_hand(true);
}

/// Taken back while a hand still turns it (the Reviewer-lead's P2 on
/// #5047): the base moves past `TAKE_HOLD_SLACK` as its torque comes on,
/// and it is held where it got to; the run goes on, not let go on all five.
#[test]
fn a_limp_base_still_turned_when_taken_back_is_held_and_the_run_goes_on() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let base = Joint::BaseYaw.index();
    lamp.may_take_hold = true;
    lamp.goal_turns_torque_on = true;
    // Turned 200 counts at 1,500 a second from just before the limp
    // ends, so it is still moving while its torque comes on.
    lamp.event = Some((Duration::from_millis(4_950), base, Event::Fall(200.0)));
    let time = clock.time.clone();
    let mut after = 0;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let at = time.get();
            Asked {
                held: true,
                limp: at >= Duration::from_secs(2) && at < Duration::from_secs(5),
                ..Asked::default()
            }
        },
        |glimpse| after = after.max(glimpse.step),
    );
    assert!(
        !matches!(report.stop, Stop::Refused { .. }),
        "the run went on: {:?}",
        report.stop
    );
    // Steps went on well past the take-back at 5 s (a step is 20 ms).
    assert!(after > 300, "{after}: {:?}", report.stop);
    assert_eq!(lamp.servos[base].torque, 1, "held, torque on");
}

/// A limp base flagged by its own protection (a status bit, no surprise on
/// a joint left as it is) is not taken back when its holder lets go: no
/// torque and no goal is written to it after the flag, and it stays left
/// (the local leader's P2 on #5047).
#[test]
fn a_limp_base_flagged_by_its_protection_is_not_taken_back() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let base = Joint::BaseYaw.index();
    let yaw = Joint::BaseYaw.id();
    lamp.may_take_hold = true;
    lamp.goal_turns_torque_on = true;
    let flagged_at = Duration::from_secs(3);
    lamp.event = Some((flagged_at, base, Event::Flag(0x20)));
    let time = clock.time.clone();
    run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let at = time.get();
            Asked {
                held: true,
                limp: at >= Duration::from_secs(2) && at < Duration::from_secs(5),
                ..Asked::default()
            }
        },
        |_| {},
    );
    let after: Vec<_> = lamp
        .registers
        .iter()
        .zip(&lamp.register_times)
        .filter(|((id, address, _), at)| {
            *id == yaw && **at > flagged_at && matches!(address, 40 | 42)
        })
        .collect();
    assert!(after.is_empty(), "written to the flagged base: {after:?}");
    let goals: Vec<_> = lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .filter(|(goals, at)| **at > flagged_at && goals.iter().any(|(id, _)| *id == yaw))
        .collect();
    assert!(goals.is_empty(), "goals to the flagged base: {goals:?}");
    assert_eq!(lamp.servos[base].torque, 0, "left as it is: torque off");
}

/// A hand rests on a standing lamp while its holder has the base limp (the
/// Reviewer-lead's and Thirteen's P1 on #5047): the hand's let-go and its
/// retake hold every joint again, but not the limp base, which is left as
/// it is (`Bus::left`): no torque and no goal reaches it while it is limp,
/// nothing is called an overload, and the run goes on.
#[test]
fn a_hand_resting_while_the_base_is_limp_never_retakes_the_base() {
    let secs = Duration::from_secs_f32;
    let (mut lamp, mut clock) = folded(secs(40.0));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    lamp.goal_turns_torque_on = true;
    // Found standing, as `let_go_standing`.
    for (index, at) in [
        (YAW, 2_035.0),
        (1, 2_657.0),
        (2, 2_602.0),
        (ROLL, 2_035.0),
        (PITCH, 1_772.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.status) = (at, at as u16, 0);
    }
    // A hand on the base from 3 s to 6 s, pushing it under load.
    lamp.hand = Some((secs(3.0), secs(6.0), YAW, 2_065.0));
    lamp.strains = vec![(secs(3.0), secs(6.0), YAW, 600)];
    let limits = Limits {
        force: Some(600),
        give_way: Some(GiveWay::Return),
        limp: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    let limp = secs(1.0)..secs(30.0);
    let time = clock.time.clone();
    let asked_limp = limp.clone();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        None,
        || Some((Mood::Resting, 0)),
        move || Asked {
            held: true,
            limp: asked_limp.contains(&time.get()),
            ..Asked::default()
        },
        |_| {},
    );
    assert!(
        !matches!(report.stop, Stop::Overload { .. }),
        "{:?}",
        report.stop
    );
    let yaw = Joint::BaseYaw.id();
    // From just after it went limp until it is taken back at 30 s: no
    // torque on and no goal reaches the base, by register or by a sync goal.
    // (The hand's let-go writes torque off to all five; on a limp base that
    // changes nothing.)
    let quiet = secs(1.2)..secs(29.9);
    let written: Vec<_> = lamp
        .registers
        .iter()
        .zip(&lamp.register_times)
        .filter(|((id, address, data), at)| {
            *id == yaw && quiet.contains(at) && (*address == 42 || (*address == 40 && data[0] == 1))
        })
        .collect();
    assert!(
        written.is_empty(),
        "torque on or a goal to the limp base: {written:?}"
    );
    let goals: Vec<_> = lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .filter(|(goals, at)| quiet.contains(at) && goals.iter().any(|(id, _)| *id == yaw))
        .collect();
    assert!(goals.is_empty(), "goals to the limp base: {goals:?}");
    // The hand's let-go happened, so its retake was tested (Thirteen's P3 on
    // #5047: or the test passes with nothing tested).
    assert!(
        !report.released.is_empty(),
        "no let-go: {:?}",
        report.released_by_hand
    );
    // The run went on past the hand and the limp's end.
    assert!(clock.time.get() >= secs(35.0), "{:?}", report.stop);
}

/// The wake after a hand's let-go leaves a limp base where a hand turned it
/// (the Reviewer-lead's P1 on #5047, 12:36): the base, turned 200 counts
/// while limp, is not driven home and not judged short of it, so the head,
/// let go once for a hand on it, wakes and stays up. Without that, the wake
/// failed its tracking on the base and the head slumped again every 15 s.
#[test]
fn a_limp_base_turned_by_hand_never_fails_the_wake_after_a_hands_let_go() {
    let secs = Duration::from_secs_f32;
    let (mut lamp, mut clock) = folded(secs(60.0));
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    lamp.goal_turns_torque_on = true;
    for (index, at) in [
        (YAW, 2_035.0),
        (1, 2_657.0),
        (2, 2_602.0),
        (ROLL, 2_035.0),
        (PITCH, 1_772.0),
    ] {
        let servo = &mut lamp.servos[index];
        (servo.position, servo.goal, servo.status) = (at, at as u16, 0);
    }
    // The base turned 200 counts by hand while limp; then a hand rests on
    // the head, pressing it, from 5 s to 8 s.
    lamp.event = Some((secs(2.0), YAW, Event::Push(200.0)));
    lamp.hand = Some((secs(5.0), secs(8.0), PITCH, 1_700.0));
    lamp.strains = vec![(secs(5.0), secs(8.0), PITCH, 900)];
    let limits = Limits {
        force: Some(600),
        give_way: Some(GiveWay::Return),
        limp: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let up = Standing::new(
        [2_053, 2_069],
        [1_772, 2_035, 2_035, 2_657, 2_602],
        100,
        5,
        90,
        [560, 560],
    )
    .unwrap();
    let time = clock.time.clone();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some([1_771, 2_035, 2_035]),
        Some(up),
        None,
        || Some((Mood::Resting, 0)),
        move || Asked {
            held: true,
            limp: time.get() >= secs(1.0),
            ..Asked::default()
        },
        |_| {},
    );
    assert!(
        !matches!(report.stop, Stop::Overload { .. } | Stop::Tracking { .. }),
        "{:?}",
        report.stop
    );
    // The hand on the head tripped once (Thirteen's P3 on #5047: or the
    // test passes with nothing tested), and the head was not let go again.
    assert_eq!(
        report.released_by_hand[0], 1,
        "{:?}",
        report.released_by_hand
    );
    assert!(
        report.released.len() == 1,
        "let go {} times, not once: {:?}",
        report.released.len(),
        report.released
    );
    assert!(
        clock.time.get() >= secs(55.0),
        "the run went on: {:?}",
        report.stop
    );
    // The base stays where the hand left it, still limp.
    let yaw = lamp.servos[YAW];
    assert_eq!(yaw.torque, 0, "still limp");
    assert!((yaw.position - 2_235.0).abs() <= 2.0, "{}", yaw.position);
}

fn limp_base_turned_by_hand(goal_turns_torque_on: bool) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let base = Joint::BaseYaw.index();
    // Taking the base back writes its goal by itself, then torque on.
    lamp.may_take_hold = true;
    lamp.goal_turns_torque_on = goal_turns_torque_on;
    lamp.event = Some((Duration::from_secs(3), base, Event::Push(200.0)));
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        Limits::FOLDED,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let at = time.get();
            Asked {
                held: true,
                limp: at >= Duration::from_secs(2) && at < Duration::from_secs(5),
                ..Asked::default()
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.goals[2], glimpse.positions[2])),
    );
    let torque: Vec<(u8, u8)> = lamp
        .registers
        .iter()
        .filter(|(_, address, _)| *address == 40)
        .map(|(id, _, bytes)| (*id, bytes[0]))
        .collect();
    let yaw = Joint::BaseYaw.id();
    assert_eq!(
        torque,
        vec![(yaw, 0), (yaw, 1)],
        "base yaw only, off then on: {torque:?}"
    );
    let at = |secs: f32| {
        *seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs_f32(secs))
            .unwrap()
    };
    // Turned by hand while limp: the goal follows the base.
    let turned = at(4.5);
    assert!(turned.2.abs_diff(HOME[2] + 200) <= 2, "{turned:?}");
    assert!(turned.1.abs_diff(turned.2) <= 2, "{turned:?}");
    // Taken back where it lies, not pulled back at once.
    let taken = at(5.2);
    assert!(taken.1.abs_diff(HOME[2] + 200) <= 30, "{taken:?}");
    // While limp, no goal reaches the base: one would turn its torque back
    // on under the hand (the Reviewer-lead's P1 on #5047).
    let limp = Duration::from_millis(2_100)..Duration::from_millis(4_900);
    let written: Vec<_> = lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .filter(|(_, at)| limp.contains(at))
        .filter(|(goals, _)| goals.iter().any(|(id, _)| *id == yaw))
        .collect();
    assert!(written.is_empty(), "goals to the limp base: {written:?}");
    if goal_turns_torque_on {
        assert_eq!(lamp.servos[base].torque, 1, "taken back: torque on");
    }
}

/// While its holder has the base limp, a gesture asked (a move or a nod
/// from pai-control, the voice or a skill) is dropped and said: played,
/// it would be a no-op on the base, then a jerk when its torque came back.
#[test]
fn a_gesture_asked_while_the_base_is_limp_is_dropped_and_said() {
    let mut asked = false;
    let (report, fates, _) = skill_run(
        6,
        standing(100, 5),
        gesture_limits(),
        |lamp| lamp.may_take_hold = true,
        || Some((Mood::Resting, 0)),
        move |now| {
            let due = !asked && now >= Duration::from_secs(2);
            asked |= due;
            Asked {
                held: true,
                limp: now >= Duration::from_secs(1),
                gesture: due.then_some(&crate::clips::NOD),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.gestures, 0, "{report:?}");
    assert_eq!(fates, [("nod", "dropped: the base is limp")]);
}

/// A computer's `joints` is counted from the found home; the body's look
/// from the pose's own direction. Folded the two are the same; standing,
/// the stand pose's offset is taken off (Ten's finding on #4580).
#[test]
fn an_aim_from_home_takes_the_poses_offset_off() {
    let home = [2_000, 2_044, 2_015];
    // Folded: the pose is home, nothing changes.
    let folded = [2_000.0, 2_044.0, 2_015.0];
    assert_eq!(aim_from_home([30.0, -40.0], home, folded), [30.0, -40.0]);
    // Standing: the head's pitch pose is 228 counts up (1772), the base 10
    // right. Ten degrees up from home (-114 counts) is 114 down from there.
    let standing = [1_772.0, 2_044.0, 2_025.0];
    assert_eq!(aim_from_home([0.0, -114.0], home, standing), [-10.0, 114.0]);
}

/// Fifth's P2 on #4580: a standing lamp held, its holder's look from home
/// (`Asked::aim_from_home`) at 200 counts up, past the 150 of reach the door
/// once cut it to in the home frame. The stand pose is 100 up from home, so
/// the look is 100 up from the pose, inside its reach with the speaking
/// mood's own 30: the head goes 100 counts above where a look at the pose
/// itself (100 up from home) puts it, and the look is said as applied, in
/// the home frame it was asked in.
#[test]
fn a_standing_lamp_held_looks_from_home_where_it_was_asked() {
    let run = |up_from_home: f32| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(16));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Speaking, 60)),
            move || Asked {
                held: true,
                aim: (time.get() >= Duration::from_secs(10)).then_some([0.0, -up_from_home]),
                aim_from_home: true,
                ..Asked::default()
            },
            |glimpse| seen.push((seen_at.get(), glimpse.goals[0], glimpse.look_aimed)),
        );
        let (_, pitch, aimed) = *seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(15))
            .unwrap();
        (i32::from(pitch), aimed.expect("held, a look is said"))
    };
    let (at_pose, _) = run(100.0);
    let (above, aimed) = run(200.0);
    assert!((at_pose - above - 100).abs() <= 3, "{at_pose} {above}");
    assert!((aimed[1] + 200.0).abs() < 1.0, "{aimed:?}");
}

/// An ask, and the source of a `"replace": true` when it says one (a
/// paired computer's is `control:<client>`, through pai-control).
type ReplaceAsk = (Duration, &'static Clip, Priority, Option<&'static str>);

/// Fates said, as `(name, why)`.
type Fated = Vec<(&'static str, &'static str)>;

/// As [`arbitrated_run`], each ask with its replace mark, and the
/// hand-overs the glimpses said.
fn replace_run(
    arbitration: bool,
    asks: Vec<ReplaceAsk>,
    seconds: u64,
) -> (BodyReport, Fated, Vec<Step>, Fated) {
    replace_run_in(arbitration, false, |_| Mood::Reading, asks, seconds)
}

/// As [`replace_run`], with the lamp's mood at each moment and the gesture
/// pause (#2602) on or off.
fn replace_run_in(
    arbitration: bool,
    gesture_pause: bool,
    mood_at: fn(Duration) -> Mood,
    asks: Vec<ReplaceAsk>,
    seconds: u64,
) -> (BodyReport, Fated, Vec<Step>, Fated) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration,
        gesture_pause,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let mood_time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let (mut fates, mut seen, mut handed) = (Vec::new(), Vec::new(), Vec::new());
    let report = run_told(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || Some((mood_at(mood_time.get()), 60)),
        move || match asks.front() {
            Some((at, clip, by, replace)) if time.get() >= *at => {
                let asked = Asked {
                    gesture: Some(*clip),
                    replace: replace.is_some(),
                    lively: false,
                    ..Asked::default()
                };
                let told = (asked, *by, replace.and_then(Source::new));
                asks.pop_front();
                told
            }
            _ => (Asked::default(), Priority::Conversation, None),
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            handed.extend(glimpse.handed_over);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (report, fates, seen, handed)
}

/// A paired computer's new motion (`replace`, at `skill`) asked while a
/// skill's stretch plays at its widest ends it at once, with or without
/// arbitration: the stretch eases out from where it is under the gesture's
/// step, never a jump, and the nod plays after. The hand-over is said once.
#[test]
fn a_replace_ends_a_skill_motion_playing_and_the_hand_over_is_rate_limited() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        let asks = vec![
            (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
            (
                ms(11_200),
                &crate::clips::NOD,
                Priority::Skill,
                Some("control:c_1"),
            ),
        ];
        let (report, fates, seen, handed) = replace_run(arbitration, asks, 16);
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(report.gestures, 2, "{arbitration}");
        assert_eq!(
            fates,
            [
                ("stretching", "taken: it plays"),
                ("stretching", crate::moves::REPLACED),
                ("nod", "taken: it plays"),
            ],
            "{arbitration}"
        );
        assert_eq!(handed, [("stretching", "nod")]);
        let ended = seen.iter().position(|step| step.0 >= ms(11_200)).unwrap();
        let nod = seen.iter().position(|step| step.1 == Some("nod")).unwrap();
        assert!(nod > ended, "{ended} {nod}");
        assert!(seen[ended..nod].iter().all(|step| step.1.is_none()));
        // Each step from before the hand-over to well into the nod: the
        // head's roll and the base's turn carry the gesture alone and move
        // no more than its step; the arm (the gesture under the speaking
        // lean, which eases a count or two a step) two counts over it.
        for pair in seen[ended - 1..nod + 25].windows(2) {
            let (before, after) = (&pair[0], &pair[1]);
            for joint in [1, 2] {
                let by = f32::from(after.2[joint].abs_diff(before.2[joint]));
                assert!(
                    by <= GESTURE_STEP[joint].ceil() + 1.0,
                    "{arbitration} {joint} {pair:?}"
                );
            }
            assert!(after.2[0].abs_diff(before.2[0]) <= 50, "{pair:?}");
            for joint in 0..2 {
                let by = f32::from(after.3[joint].abs_diff(before.3[joint]));
                assert!(
                    by <= GESTURE_STEP[3 + joint].ceil() + 2.0,
                    "{arbitration} arm {joint} {pair:?}"
                );
            }
        }
    }
}

/// One step of [`win_run`]: when, the gesture made, the head's goals, the
/// arm's, and the stand (0 folded, 1 up).
type Won = (Duration, Option<&'static str>, [u16; 3], [u16; 2], f32);

/// A standing lamp that is stopped at `stop_at`, with `asks` over its
/// gesture, and `flags` (held, limp, asleep) at each moment. Steps and
/// fates are the run's.
fn win_run(
    stop_at: Duration,
    asks: Vec<ReplaceAsk>,
    flags: fn(Duration) -> Asked,
) -> (BodyReport, Fated, Vec<Won>) {
    let (mut lamp, mut clock) = folded(stop_at);
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.may_take_hold = true;
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let report = run_told(
        &mut lamp,
        &mut clock,
        Limits {
            arbitration: true,
            ..gesture_limits()
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Reading, 60)),
        move || {
            let base = flags(time.get());
            match asks.front() {
                Some((at, clip, by, replace)) if time.get() >= *at => {
                    let asked = Asked {
                        gesture: Some(*clip),
                        replace: replace.is_some(),
                        lively: false,
                        ..base
                    };
                    let told = (asked, *by, replace.and_then(Source::new));
                    asks.pop_front();
                    told
                }
                _ => (base, Priority::Conversation, None),
            }
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
                glimpse.stand,
            ));
        },
    );
    (report, fates, seen)
}

/// No goal of any joint moves more than a gesture's step (and two counts of
/// the pose under it) in one step, from `from` on.
fn assert_no_jump(seen: &[Won], from: Duration, why: &str) {
    for pair in seen.windows(2).filter(|pair| pair[1].0 >= from) {
        let (before, after) = (&pair[0], &pair[1]);
        for (joint, step) in GESTURE_STEP.iter().take(3).enumerate() {
            let by = f32::from(after.2[joint].abs_diff(before.2[joint]));
            assert!(by <= step.ceil() + 2.0, "{why} {joint} {pair:?}");
        }
        for joint in 0..2 {
            let by = f32::from(after.3[joint].abs_diff(before.3[joint]));
            assert!(
                by <= GESTURE_STEP[3 + joint].ceil() + 2.0,
                "{why} arm {joint} {pair:?}"
            );
        }
    }
}

/// Stop wins over a gesture playing and over a replace asked just before,
/// at, or after it: the gesture ends in the step the stop is seen, its
/// offsets ease out at the gesture's step (the arm's 21 counts a step, 300
/// counts in under `EASE_OUT`'s 700 ms), a replace asked from then on is
/// dropped "it is stopping" and none begins, and the lamp is home in
/// `LEAVE` plus twice the stand's seconds. PASSES today.
#[test]
fn stop_wins_over_a_playing_and_a_just_replaced_gesture() {
    let ms = Duration::from_millis;
    let stop = ms(11_200);
    // Stretching plays at its widest then; a replace 40 ms and 20 ms before
    // the stop, in its step, 20 ms after and 400 ms after.
    for replace in [None, Some(-40i64), Some(-20), Some(0), Some(20), Some(400)] {
        let mut asks = vec![(ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None)];
        if let Some(by) = replace {
            let at = ms(u64::try_from(11_200 + by).unwrap());
            asks.push((at, &crate::clips::NOD, Priority::Skill, Some("control:c_1")));
        }
        let (report, fates, seen) = win_run(stop, asks, |_| Asked::default());
        let why = format!("{replace:?}");
        assert_eq!(report.stop, Stop::Cancelled, "{why} {report:?}");
        assert_eq!(fates[0], ("stretching", "taken: it plays"), "{why}");
        // Nothing plays two steps after the stop was seen, and nothing from
        // outside begins after it.
        let after = |from: Duration| seen.iter().filter(move |step| step.0 >= from);
        assert!(after(stop + TICK * 2).all(|step| step.1.is_none()), "{why}");
        if replace.is_none_or(|by| by >= 0) {
            let dropped = replace.map(|_| ("nod", "dropped: it is stopping"));
            assert_eq!(fates[1..], dropped.into_iter().collect::<Vec<_>>(), "{why}");
        }
        // Eased out at the gesture's step, never a jump.
        assert_no_jump(&seen, ms(7_900), &why);
        // The gesture's reach is gone within its ease (the arm's 300 counts at
        // 21 a step, 15 steps) and a margin: the arm's goals are at the stand
        // pose or below it, the fold under way.
        let eased = after(stop + ms(700)).next().unwrap();
        assert!(
            eased.3[0] <= 2_605 + 8 && eased.3[1] <= 2_540 + 8,
            "{why} {eased:?}"
        );
        // Home within the leave's bound.
        let last = seen.last().unwrap();
        assert!(last.4 < 0.01, "{why} {last:?}");
        assert!(
            last.0 <= stop + Duration::from_secs(3 + 8),
            "{why} {last:?}"
        );
    }
}

/// Lease let-go (`held` going false) does NOT end a gesture playing: the
/// body's map says the lease ends through `limp_base`, `awake_until` and a
/// gesture asked being dropped, never a kill of `playing`, and that is what
/// the code does. Stretching, begun under the lease, plays on to its own
/// end (6.46 s after it began) as it does with the lease kept, through a
/// let-go and through a limp base taken back; a replace asked after the
/// let-go is taken as before (a paired computer's does not need the lease).
/// No goal jumps. PASSES today, as a statement of what the code does; "the
/// let-go ends it at once" is NOT what it does, and does not hold today.
#[test]
fn a_lease_let_go_wins_over_a_playing_and_a_just_replaced_gesture() {
    let ms = Duration::from_millis;
    let ends = |seen: &[Won]| {
        seen.iter()
            .rfind(|step| step.1 == Some("stretching"))
            .unwrap()
            .0
    };
    let stretching = || vec![(ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None)];
    let kept = |_| Asked {
        held: true,
        ..Asked::default()
    };
    let (_, _, seen) = win_run(ms(30_000), stretching(), kept);
    let end = ends(&seen);
    assert!(end > ms(14_000), "{end:?}");
    // Let go at 10 s with the gesture at its widest; and the base let go limp
    // from 10 s to 11.2 s under a lease kept: neither ends it.
    let let_go: fn(Duration) -> Asked = |at| Asked {
        held: at < Duration::from_millis(10_000),
        ..Asked::default()
    };
    let limp: fn(Duration) -> Asked = |at| Asked {
        held: true,
        limp: (Duration::from_millis(10_000)..Duration::from_millis(11_200)).contains(&at),
        ..Asked::default()
    };
    for (name, flag) in [("let go", let_go), ("limp", limp)] {
        let (_, fates, seen) = win_run(ms(30_000), stretching(), flag);
        assert_eq!(fates, [("stretching", "taken: it plays")], "{name}");
        assert_eq!(ends(&seen), end, "{name}: it plays to its own end");
        assert_no_jump(&seen, ms(7_900), name);
    }
    // A replace right after the let-go: the stretching ends, the nod plays.
    let asks = vec![
        (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
        (
            ms(10_040),
            &crate::clips::NOD,
            Priority::Skill,
            Some("control:c_1"),
        ),
    ];
    let (_, fates, seen) = win_run(ms(30_000), asks, let_go);
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it plays"),
            ("stretching", crate::moves::REPLACED),
            ("nod", "taken: it plays"),
        ]
    );
    assert!(ends(&seen) < ms(10_400), "{:?}", ends(&seen));
    assert_no_jump(&seen, ms(7_900), "let go, replaced");
}

/// Sleep (`asleep`) over a gesture playing: the lamp does NOT fold at once;
/// `awake_until` is held to the end of a gesture from outside that already
/// plays ("once a gesture that already plays has ended"), so it folds only
/// after the clip's own end, not before it (stretching, 6.46 s). A gesture
/// asked over it, a replace too, is dropped "asleep" and the one playing
/// goes on, not replaced. Once it has ended, the stand eases down with no
/// jump. PASSES today as a statement of what the code does; "it folds
/// without waiting out the clip" is NOT what it does.
#[test]
fn sleep_wins_over_a_playing_and_a_just_replaced_gesture() {
    let ms = Duration::from_millis;
    for replace in [false, true] {
        let mut asks = vec![(ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None)];
        if replace {
            let nod = (
                ms(11_240),
                &crate::clips::NOD,
                Priority::Skill,
                Some("control:c_1"),
            );
            asks.push(nod);
        }
        let flags = |at| Asked {
            asleep: at >= Duration::from_millis(11_200),
            ..Asked::default()
        };
        let (report, fates, seen) = win_run(ms(40_000), asks, flags);
        assert_eq!(report.stop, Stop::Cancelled, "{replace} {report:?}");
        let mut want = vec![("stretching", "taken: it plays")];
        if replace {
            want.push(("nod", "dropped: asleep"));
        }
        assert_eq!(fates, want, "{replace}");
        let end = seen
            .iter()
            .rfind(|step| step.1 == Some("stretching"))
            .unwrap()
            .0;
        assert!(end > ms(14_000), "{replace} {end:?}: it plays to its end");
        // Up (1.0) while it plays, folded only after, and never nodding.
        let playing = seen.iter().filter(|s| s.0 >= ms(8_000) && s.0 <= end);
        assert!(playing.clone().all(|s| s.4 > 0.99), "{replace}");
        assert!(seen.iter().all(|step| step.1 != Some("nod")), "{replace}");
        assert!(seen.last().unwrap().4 < 0.01, "{replace}");
        assert_no_jump(&seen, ms(7_900), "asleep");
    }
}

/// A replace never ends the conversation's or the person's motion: it is
/// refused with why "the person is using the lamp", with or without
/// arbitration, and what plays plays on.
#[test]
fn a_replace_over_the_conversation_or_the_person_is_refused() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        for holder in [Priority::Conversation, Priority::Safety, Priority::Person] {
            let asks = vec![
                (ms(8_000), &crate::clips::STRETCHING, holder, None),
                (
                    ms(10_000),
                    &crate::clips::NOD,
                    Priority::Skill,
                    Some("control:c_1"),
                ),
            ];
            let (report, fates, _, handed) = replace_run(arbitration, asks, 12);
            assert_eq!(report.gestures, 1, "{arbitration} {holder:?}");
            assert_eq!(
                fates,
                [
                    ("stretching", "taken: it plays"),
                    ("nod", crate::moves::PERSON_USING),
                ],
                "{arbitration} {holder:?}"
            );
            assert!(handed.is_empty());
        }
    }
    assert_eq!(
        crate::moves::PERSON_USING,
        "dropped: the person is using the lamp"
    );
}

/// The person always first (the Reviewer-lead's P2 on #4618): while
/// someone talks with the lamp, a paired computer's motion is refused with
/// why "the person is using the lamp", with or without arbitration, even
/// over a skill's gesture and even with nothing playing.
#[test]
fn a_replace_while_the_person_talks_with_the_lamp_is_refused() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        for mood in [Mood::Listening, Mood::Thinking, Mood::Speaking] {
            let talk: fn(Duration) -> Mood = match mood {
                Mood::Listening => |_| Mood::Listening,
                Mood::Thinking => |_| Mood::Thinking,
                _ => |_| Mood::Speaking,
            };
            // Over a skill's gesture playing.
            let asks = vec![
                (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
                (
                    ms(10_000),
                    &crate::clips::NOD,
                    Priority::Skill,
                    Some("control:c_1"),
                ),
            ];
            let (_, fates, seen, handed) = replace_run_in(arbitration, false, talk, asks, 12);
            assert!(
                fates.contains(&("nod", crate::moves::PERSON_USING)),
                "{arbitration} {mood:?} {fates:?}"
            );
            assert!(handed.is_empty(), "{arbitration} {mood:?}");
            assert!(seen.iter().all(|step| step.1 != Some("nod")));
            // With nothing playing.
            let asks = vec![(
                ms(8_000),
                &crate::clips::NOD,
                Priority::Skill,
                Some("control:c_1"),
            )];
            let (report, fates, ..) = replace_run_in(arbitration, false, talk, asks, 10);
            assert_eq!(report.gestures, 0, "{arbitration} {mood:?}");
            assert_eq!(fates, [("nod", crate::moves::PERSON_USING)]);
        }
    }
}

/// With the gesture pause on (#2602), a skill's gesture paused because the
/// person is speaking to the lamp is not ended by a paired computer's
/// motion: the replace is refused, and nothing new plays over the person.
#[test]
fn a_replace_over_a_gesture_paused_for_talk_is_refused() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        let asks = vec![
            (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
            (
                ms(10_500),
                &crate::clips::NOD,
                Priority::Skill,
                Some("control:c_1"),
            ),
        ];
        let listening_from_ten: fn(Duration) -> Mood = |at| {
            if at >= Duration::from_secs(10) && at < Duration::from_secs(11) {
                Mood::Listening
            } else {
                Mood::Resting
            }
        };
        let (_, fates, seen, handed) =
            replace_run_in(arbitration, true, listening_from_ten, asks, 14);
        assert!(
            fates.contains(&("nod", crate::moves::PERSON_USING)),
            "{arbitration} {fates:?}"
        );
        assert!(!fates.contains(&("stretching", crate::moves::REPLACED)));
        assert!(handed.is_empty());
        assert!(seen.iter().all(|step| step.1 != Some("nod")));
    }
}

/// Without the replace mark, a gesture asked over one playing is as before:
/// dropped without arbitration, and as busy under it at the same priority.
#[test]
fn without_replace_a_gesture_asked_over_one_playing_is_dropped_as_before() {
    let ms = Duration::from_millis;
    for (arbitration, why) in [
        (false, "dropped: another gesture plays"),
        (true, "dropped: busy, skill"),
    ] {
        let asks = vec![
            (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
            (ms(10_000), &crate::clips::NOD, Priority::Skill, None),
        ];
        let (report, fates, _, handed) = replace_run(arbitration, asks, 12);
        assert_eq!(report.gestures, 1);
        assert_eq!(fates, [("stretching", "taken: it plays"), ("nod", why)]);
        assert!(handed.is_empty());
    }
}

/// A replace whose new frames would tip, laid over the pose the lamp is in
/// when it begins, ends what played and is then refused whole by V1's
/// anti-tip rule, as any gesture is.
#[test]
fn a_replace_that_would_tip_from_the_pose_it_begins_in_is_refused() {
    let ms = Duration::from_millis;
    let asks = vec![
        (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
        (
            ms(10_000),
            &PAST_THE_LINE,
            Priority::Skill,
            Some("control:c_1"),
        ),
    ];
    let (report, fates, seen, _) = replace_run(true, asks, 14);
    assert_eq!(report.tipping.refused, 1, "{:?}", report.tipping);
    assert_eq!(report.tipping.last_refused.unwrap().0, "past_the_line");
    assert_eq!(
        fates,
        [
            ("stretching", "taken: it plays"),
            ("stretching", crate::moves::REPLACED),
            ("past_the_line", "dropped: it would tip"),
        ]
    );
    assert!(seen.iter().all(|step| step.1 != Some("past_the_line")));
}

/// Only pai-control's replace is honoured, with or without arbitration:
/// one from `control:<client>` (or the unit-prefixed form,
/// `pai-control/control:<client>`) ends a skill's motion; the same mark
/// from a skill or another part is taken as absent, dropped as today.
#[test]
fn only_lamp_controls_replace_interrupts_and_any_other_askers_is_as_before() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        for source in ["control:c_1", "pai-control/control:c_1"] {
            let asks = vec![
                (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
                (
                    ms(10_000),
                    &crate::clips::NOD,
                    Priority::Skill,
                    Some(source),
                ),
            ];
            let (report, fates, _, handed) = replace_run(arbitration, asks, 14);
            assert_eq!(report.gestures, 2, "{arbitration} {source}");
            assert!(
                fates.contains(&("stretching", crate::moves::REPLACED)),
                "{arbitration} {source} {fates:?}"
            );
            assert_eq!(handed, [("stretching", "nod")]);
        }
        let why = if arbitration {
            "dropped: busy, skill"
        } else {
            "dropped: another gesture plays"
        };
        for source in ["skill:foo", "voice", "unknown/control:c_1"] {
            let asks = vec![
                (ms(8_000), &crate::clips::STRETCHING, Priority::Skill, None),
                (
                    ms(10_000),
                    &crate::clips::NOD,
                    Priority::Skill,
                    Some(source),
                ),
            ];
            let (report, fates, _, handed) = replace_run(arbitration, asks, 12);
            assert_eq!(report.gestures, 1, "{arbitration} {source}");
            assert_eq!(
                fates,
                [("stretching", "taken: it plays"), ("nod", why)],
                "{arbitration} {source}"
            );
            assert!(handed.is_empty());
        }
    }
}

/// A computer's look from home at 5 up and 5 right on a resting folded lamp,
/// held, with one servo stopping `short` counts short of any goal: what the
/// look is answered, and when.
fn a_held_look_at_rest_with(short: (usize, f32)) -> Vec<(Duration, String)> {
    use crate::lease::{Looking, Reach};
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.short = Some(short);
    let limits = Limits {
        rest_glance: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 300,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let reach = Reach {
        yaw: 480.0,
        up: 150.0,
        down: 15.0,
    };
    let start = std::time::Instant::now();
    let looking = Rc::new(std::cell::RefCell::new(Looking::default()));
    let said: Rc<std::cell::RefCell<Vec<(Duration, String)>>> = Default::default();
    let (asking, stepping, kept) = (looking.clone(), looking.clone(), said.clone());
    let (time, seen_at) = (clock.time.clone(), clock.time.clone());
    let mut asked = false;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let at = time.get();
            let mut looking = asking.borrow_mut();
            if !asked && at >= LOOK_ASKED_AT {
                asked = true;
                let line = br#"{"look":{"yaw":5,"pitch":5,"from":"home"}}"#;
                assert_eq!(looking.ask(line, true, reach, start + at), None);
            }
            // Held, pai-body passes nothing of Expression's.
            Asked {
                held: true,
                aim: looking.aim(),
                aim_from_home: looking.from_home(),
                ..Asked::default()
            }
        },
        move |glimpse| {
            let at = seen_at.get();
            let mut looking = stepping.borrow_mut();
            looking.applied(glimpse.look_aimed);
            // As pai-body does: the goals the pose wants, and where the
            // joints read.
            if let Some(line) = looking.step(
                Ok(()),
                Some((glimpse.wanted, glimpse.positions)),
                start + at,
            ) {
                kept.borrow_mut().push((at, line));
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    said.take()
}

const LOOK_ASKED_AT: Duration = Duration::from_secs(8);

/// The one answer of [`a_held_look_at_rest_with`]: there, `clamped`, inside
/// two seconds, at these angles to a tenth of a degree or two.
fn answered_there_clamped_at(said: &[(Duration, String)], yaw: f64, pitch: f64) {
    assert_eq!(said.len(), 1, "{said:?}");
    let (at, line) = &said[0];
    let value: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(value["look"], "there", "at {at:?}: {line}");
    assert_eq!(value["clamped"], true, "{line}");
    assert!(
        *at < LOOK_ASKED_AT + Duration::from_secs(2),
        "answered at {at:?}"
    );
    assert!(
        (value["yaw"].as_f64().unwrap() - yaw).abs() <= 0.2,
        "{line}"
    );
    assert!(
        (value["pitch"].as_f64().unwrap() - pitch).abs() <= 0.2,
        "{line}"
    );
}

/// The local leader's check of #4580 on lamp-75c9 (stable 10579, 7 Nov, run
/// twice, pai-body restarted between): a computer's look from home on a
/// resting lamp, no hand on it, ended `cut_short` ("not there in time:
/// something holds the head") after 5 s. The head's pitch stopped 17 counts
/// short of its goal (step 1501: goal 1743, position 1760, load 80), inside
/// the slack a rest is let stop in but past the look's 6 counts. A look that
/// has stopped moving that near is answered there, from where the head
/// stopped, and said `clamped`; in the simulator, where a rest wrote the
/// pitch's goal where it stopped, it had been said there at 5.0, unclamped.
#[test]
fn a_look_held_on_a_resting_lamp_whose_head_stops_short_is_answered_where_it_stopped() {
    // 17 counts, 1.5 degrees, short of 5 up.
    answered_there_clamped_at(&a_held_look_at_rest_with((PITCH, 17.0)), 5.0, 3.5);
}

/// The same with the base: on lamp-75c9 a look 57 counts right left the
/// base 41 over, its goal written where it stopped, and said nothing of it
/// (`clamped:false`). Stopped 16 short, it is said there where it stopped.
#[test]
fn a_look_held_on_a_resting_lamp_whose_base_stops_short_is_answered_where_it_stopped() {
    // 16 counts, 1.4 degrees, short of 5 right.
    answered_there_clamped_at(&a_held_look_at_rest_with((YAW, 16.0)), 3.6, 5.0);
}

// #5693: powered up away from its default pose, the lamp may never stand.

/// lamp-52e6's poses with the product unit's options
/// (`deploy/product/pai-body.service`, `--torque on` from `BODY_POSES`,
/// `--wake`, `--give-way`, `--limp`, `--refused-let-go`, `--rest-glance` and
/// `--look-at-name` at their defaults, all on): powered up with every joint
/// at `found` (yaw, shoulder, elbow, roll, pitch, by `Joint::index`), torque
/// off and a goal register of 0 on all five, as lamp-52e6 was after a real
/// unplug on 2026-10-14. Spoken to from 100 s to the end, cancelled at
/// 160 s. The report, and whether some step stood at the stand pose.
fn powered_up_at(found: [u16; 5]) -> (BodyReport, bool) {
    let (report, stood_at_pose, _) = powered_up_with(found, |_| {});
    (report, stood_at_pose)
}

/// [`powered_up_at`] with the simulated lamp `prepare`d first (a strain, a
/// stuck servo), and the lamp as it was left.
fn powered_up_with(found: [u16; 5], prepare: impl FnOnce(&mut Lamp)) -> (BodyReport, bool, Lamp) {
    let powered = powered_up(found, prepare);
    (powered.report, powered.stood_at_pose, powered.lamp)
}

/// What [`powered_up`] saw of a start.
struct PoweredUp {
    report: BodyReport,
    stood_at_pose: bool,
    lamp: Lamp,
    /// Each `EXTEND_TIMEOUT_USEC` told systemd: when, and by how much.
    extends: Vec<(Duration, Duration)>,
    /// When the first step was watched: READY=1 (`step_said`).
    ready_at: Option<Duration>,
    /// What each watched step asked of a person (`Glimpse::waiting`).
    said: Vec<Option<&'static str>>,
}

/// [`powered_up_with`], with what systemd would have heard.
fn powered_up(found: [u16; 5], prepare: impl FnOnce(&mut Lamp)) -> PoweredUp {
    powered_up_on(&PAI_52E6, found, prepare, Duration::from_secs(160))
}

/// [`powered_up`] on a lamp with `flags`' poses, the run cancelled at
/// `run_for`.
fn powered_up_on(
    flags: &Flags,
    found: [u16; 5],
    prepare: impl FnOnce(&mut Lamp),
    run_for: Duration,
) -> PoweredUp {
    powered_up_tuned(flags, found, prepare, run_for, |_| {})
}

/// [`powered_up_on`] with the unit's limits `tune`d (its `--recover-load`).
fn powered_up_tuned(
    flags: &Flags,
    found: [u16; 5],
    prepare: impl FnOnce(&mut Lamp),
    run_for: Duration,
    tune: impl FnOnce(&mut Limits),
) -> PoweredUp {
    powered_up_waking(
        flags,
        found,
        prepare,
        run_for,
        Duration::from_secs(100),
        tune,
    )
}

/// As [`powered_up_tuned`], first asked to stand at `wake`.
fn powered_up_waking(
    flags: &Flags,
    found: [u16; 5],
    prepare: impl FnOnce(&mut Lamp),
    run_for: Duration,
    wake: Duration,
    tune: impl FnOnce(&mut Limits),
) -> PoweredUp {
    let (mut lamp, mut clock) = folded(run_for);
    lamp.may_take_hold = true;
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, at) in lamp.servos.iter_mut().zip(found) {
        (servo.position, servo.goal, servo.torque, servo.status) = (f32::from(at), 0, 0, 0);
    }
    prepare(&mut lamp);
    let mut limits = Limits {
        force: Some(600),
        torque_on: true,
        wake: true,
        give_way: Some(GiveWay::Return),
        limp: true,
        refused_let_go: true,
        rest_glance: true,
        look_at_name: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 300,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    tune(&mut limits);
    let up = Standing::new(flags.folded, flags.stand, 100, 6, 90, flags.load)
        .unwrap()
        .idling(true);
    let time = clock.time.clone();
    let news = move || {
        Some(if time.get() >= wake {
            (Mood::Listening, 120)
        } else {
            (Mood::Resting, 0)
        })
    };
    let target = [flags.stand[3], flags.stand[4]];
    let mut stood_at_pose = false;
    let (mut ready_at, mut said) = (None, Vec::new());
    let watched_time = clock.time.clone();
    let report = run_standing(
        &mut lamp,
        &mut clock,
        limits,
        Some(flags.home),
        Some(up),
        news,
        |glimpse| {
            ready_at.get_or_insert(watched_time.get());
            said.push(glimpse.waiting);
            stood_at_pose |= glimpse.stand >= 0.99
                && glimpse
                    .arm_positions
                    .iter()
                    .zip(target)
                    .all(|(at, pose)| at.abs_diff(pose) <= 30);
        },
    );
    // What the journal would say: the start line (`pai-body: it may stand`,
    // or `pai-body: it will not stand this run: <why>` since #5693) and the
    // exit report's stop and standing_refused.
    eprintln!(
        "#5693 found {found:?}: stop {:?}; standing_refused {:?}; lowered {:?}; woke {}; stood {}",
        report.stop,
        report.standing_refused,
        report.lowered.as_ref().map(|l| (&l.from, &l.to)),
        report.woke.is_some(),
        report.stood
    );
    let extends = clock.extends.borrow().clone();
    PoweredUp {
        report,
        stood_at_pose,
        lamp,
        extends,
        ready_at,
        said,
    }
}

fn stands_from(found: [u16; 5]) {
    let (report, stood_at_pose) = powered_up_at(found);
    assert!(
        report.stood && stood_at_pose,
        "found {found:?}: stop {:?}, standing_refused {:?}",
        report.stop,
        report.standing_refused
    );
}

// Controls: shapes that stand today.

#[test]
fn a_lamp_found_folded_at_home_stands() {
    stands_from([2_035, 2_053, 2_069, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_with_its_head_pressed_on_the_base_stands() {
    stands_from([2_035, 2_053, 2_069, 2_035, 2_095]);
}

#[test]
fn a_lamp_found_with_its_shoulder_up_and_elbow_folded_stands() {
    stands_from([1_979, 2_633, 2_074, 2_101, 2_029]);
}

#[test]
fn a_lamp_found_part_way_up_on_its_way_stands() {
    stands_from([2_035, 2_355, 2_335, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_turned_on_its_base_stands() {
    stands_from([2_535, 2_053, 2_069, 2_035, 1_771]);
}

// The shapes #5693 is about: each inside every joint's window
// (shoulder 1,633..3,077, elbow 1,649..3,022 on these poses), each
// expected to stand.

#[test]
fn a_lamp_found_with_its_elbow_up_and_shoulder_folded_stands() {
    stands_from([2_035, 2_053, 2_602, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_with_its_shoulder_up_and_elbow_half_up_stands() {
    stands_from([2_035, 2_633, 2_300, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_with_its_elbow_past_its_stand_stands() {
    stands_from([2_035, 2_657, 2_900, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_with_its_shoulder_a_little_up_and_elbow_well_up_stands() {
    stands_from([2_035, 2_110, 2_400, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_with_its_shoulder_past_its_stand_and_elbow_folded_stands() {
    stands_from([2_035, 2_950, 2_069, 2_035, 1_771]);
}

#[test]
fn a_lamp_found_standing_with_its_head_drooped_far_down_stands() {
    stands_from([2_035, 2_657, 2_602, 2_035, 2_250]);
}

#[test]
fn a_lamp_found_part_way_up_with_its_head_pressed_down_stands() {
    stands_from([2_035, 2_355, 2_335, 2_035, 2_095]);
}

// #5693's edges: every guard of the shoulder's lowering holds for the fold.

/// Whether the lamp is held where it is: torque on all five, and no write
/// of torque off to the shoulder or the elbow in the whole run (#5693: a
/// raised arm is never let go).
fn held_with_torque_on(lamp: &Lamp) -> bool {
    lamp.servos.iter().all(|servo| servo.torque == 1)
        && !lamp.registers.iter().any(|(id, address, bytes)| {
            (*id == 2 || *id == 3) && *address == 40 && bytes == &vec![0]
        })
}

/// The elbow folding from 2,900 is strained (700, over its 560 load) from
/// 5 s for good, as by a hand or the desk: the fold stops there, holds all
/// five where they are, ends the run on that load and keeps holding
/// (#5693): let go, the raised arm would fall.
#[test]
fn a_fold_whose_load_trips_mid_way_stops_and_holds_the_lamp() {
    let (report, stood, lamp) = powered_up_with([2_035, 2_657, 2_900, 2_035, 1_771], |lamp| {
        lamp.strains
            .push((Duration::from_secs(5), Duration::from_secs(200), 2, 700));
    });
    // Stopped on the load, it stays up, held, and asks for a hand (#5693).
    assert_eq!(report.refused_let_go, Some(ARM_HELD), "{report:?}");
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.held_at.is_some(), "{report:?}");
    assert!(!report.stood && !stood, "{report:?}");
    let lowered = report.lowered.clone().unwrap();
    // Shoulder and elbow fold together (#5693); the elbow's is the second.
    assert_eq!(
        lowered.joints,
        vec!["base_pitch", "elbow_pitch"],
        "{lowered:?}"
    );
    // Stopped part of the way down, a few seconds in.
    assert!((2_400..2_900).contains(&lowered.settled[1]), "{lowered:?}");
    assert!(report.kept_holding, "{report:?}");
    assert!(held_with_torque_on(&lamp), "{:?}", lamp.registers);
}

/// An elbow that cannot turn its output (#4390's shape): asked down it
/// never moves, the fold stops on tracking, and the arm, 831 counts from
/// folded, is held where it is rather than let go for a hand (#5693,
/// `ARM_LET_GO_NEAR`); the shoulder, folding with it, is held part way.
#[test]
fn a_joint_that_fails_to_track_stops_the_fold() {
    let (report, stood, lamp) = powered_up_with([2_035, 2_657, 2_900, 2_035, 1_771], |lamp| {
        lamp.pinned = Some((2, 100));
    });
    assert!(!report.stood && !stood, "{report:?}");
    assert_eq!(report.refused_let_go, Some(ARM_HELD), "{report:?}");
    assert!(report.kept_holding, "{report:?}");
    assert!(held_with_torque_on(&lamp), "{:?}", lamp.registers);
    let lowered = report.lowered.clone().unwrap();
    // Asked together (#5693): the shoulder came part of the way down and
    // was held there when the elbow's tracking stopped the fold.
    assert_eq!(
        lowered.joints,
        vec!["base_pitch", "elbow_pitch"],
        "{lowered:?}"
    );
    assert_eq!(lowered.settled[1], 2_900, "{lowered:?}");
    assert!(
        goals_of(&lamp, Joint::BasePitch)
            .iter()
            .all(|goal| (2_053..=2_657).contains(goal)),
        "{:?}",
        goals_of(&lamp, Joint::BasePitch)
    );
    assert_eq!(lamp.servos[1].torque, 1);
    assert_eq!(lamp.servos[2].torque, 1);
    assert_eq!(lamp.servos[PITCH].torque, 1);
}

/// An elbow found at 3,100, past its window (1,649..=3,022 on these
/// poses): the window reaches to it for the recovery (#5693), and the arm
/// folds from there, each elbow goal a step from the last, never a jump;
/// then it stands.
#[test]
fn an_arm_found_past_its_window_is_folded_from_there() {
    let (report, stood, lamp) = powered_up_with([2_035, 2_657, 3_100, 2_035, 1_771], |_| {});
    assert!(report.stood && stood, "{report:?}");
    let lowered = report.lowered.clone().unwrap();
    // Elbow first here (together would tip): both fold, the elbow from 3,100.
    let from: std::collections::BTreeSet<u16> = lowered.from.iter().copied().collect();
    assert_eq!(from, [2_657, 3_100].into_iter().collect(), "{lowered:?}");
    let elbow = goals_of(&lamp, Joint::ElbowPitch);
    assert_eq!(elbow.first(), Some(&3_100), "{elbow:?}");
    assert!(
        elbow
            .windows(2)
            .all(|pair| pair[0].abs_diff(pair[1]) <= ARM_GOAL_STEP),
        "{elbow:?}"
    );
}

/// found.
#[test]
fn a_drooped_head_is_lifted_clear_of_the_base_before_the_arm_folds() {
    let (report, stood, lamp) = powered_up_with([2_035, 2_657, 2_602, 2_035, 2_250], |_| {});
    assert!(report.stood && stood, "{report:?}");
    let lowered = report.lowered.clone().unwrap();
    assert_eq!(
        lowered.joints,
        vec!["wrist_pitch", "base_pitch", "elbow_pitch"],
        "{lowered:?}"
    );
    assert_eq!(lowered.to, vec![2_030, 2_053, 2_069], "{lowered:?}");
    let pitch = goals_of(&lamp, Joint::WristPitch);
    let elbow = goals_of(&lamp, Joint::ElbowPitch);
    // Every goal of the head lies at or above where it was found, and it is
    // at its window's edge before the elbow is first asked to move.
    assert!(pitch.iter().all(|goal| *goal <= 2_250));
    let elbow_moves = elbow.iter().position(|goal| *goal != 2_602).unwrap();
    assert!(pitch[elbow_moves] <= 2_030, "{}", pitch[elbow_moves]);
    // The shoulder and the elbow fold together (#5693): the shoulder's
    // first move is within a few writes of the elbow's.
    let shoulder = goals_of(&lamp, Joint::BasePitch);
    let shoulder_moves = shoulder.iter().position(|goal| *goal != 2_657).unwrap();
    assert!(
        shoulder_moves.abs_diff(elbow_moves) <= 3,
        "shoulder at {shoulder_moves}, elbow at {elbow_moves}"
    );
}

// The two reads on #5703.

/// Every arm goal a start wrote, (shoulder or elbow id, goal), in order.
fn arm_goals_written(lamp: &Lamp) -> Vec<(u8, u16)> {
    lamp.goals
        .iter()
        .flatten()
        .copied()
        .filter(|(id, _)| *id == Joint::BasePitch.id() || *id == Joint::ElbowPitch.id())
        .collect()
}

/// lamp-52e6's poses, the arm's torque on, all five read at `found`.
fn fold_plan_at(found: [u16; 5]) -> Option<Result<Fold, NoFold>> {
    let flags = &PAI_52E6;
    let up = Standing::new(flags.folded, flags.stand, 100, 6, 90, flags.load).unwrap();
    let found = found.map(|position| Sample {
        position,
        load: 20,
        temperature: 40,
        status: 0,
    });
    fold_plan(up, &found, [(1, 60, 1_000, 0); 2], &Limits::FOLDED, false)
}

/// El's P2: a lamp nudged at rest, shoulder 60 up and elbow 45 under
/// folded, is 98 counts off its way, yet each joint is within 80 of its
/// folded count. It folds both and stands; the plan is never empty, and
/// the journal never says "it folds first: , before it wakes".
#[test]
fn a_nearly_folded_arm_off_its_way_folds_and_stands() {
    let found = [2_035, 2_113, 2_024, 2_035, 1_771];
    let (report, stood_at_pose) = powered_up_at(found);
    assert!(report.stood && stood_at_pose, "{report:?}");
    let lowered = report.lowered.clone().unwrap();
    assert_eq!(
        lowered.joints,
        vec!["base_pitch", "elbow_pitch"],
        "{lowered:?}"
    );
    let Some(Ok(fold)) = fold_plan_at(found) else {
        panic!("{:?}", fold_plan_at(found));
    };
    assert_eq!(fold.joints, vec![Joint::ElbowPitch, Joint::BasePitch]);
    assert_eq!(fold.order, FoldOrder::Together);
    assert_eq!(
        fold_said(&fold),
        "it folds first: its elbow and shoulder together"
    );
}

/// The anti-tip gate (both reads' P2): the elbow up at 2,602 over a folded
/// shoulder with the head drooped, folding takes the centre of gravity past
/// where it was found and where it rests folded, together or in either
/// turn. The plan is refused with why, and the start writes no arm goal
/// but where the arm was found.
#[test]
fn a_fold_path_over_the_anti_tip_bound_is_refused_and_nothing_moves() {
    let found = [2_035, 2_053, 2_602, 2_035, 2_250];
    let plan = fold_plan_at(found);
    assert!(
        matches!(&plan, Some(Err(NoFold::Tips(why)))
            if why.starts_with("folding it from here takes its centre of gravity")),
        "{plan:?}"
    );
    let powered = powered_up(found, |_| {});
    assert!(powered.report.lowered.is_none(), "{:?}", powered.report);
    assert!(!powered.report.stood && !powered.stood_at_pose);
    let written = arm_goals_written(&powered.lamp);
    assert!(
        written.iter().all(|(_, goal)| *goal == 3_000),
        "{written:?}"
    );
}

/// El's P2: a start the anti-tip gate refuses is not the stuck lamp. With
/// `--refused-let-go` the arm alone is let go and the lamp asks for it to
/// be folded (`ARM_FOLD`); a hand folds it at 20 s, and it stands. Elbow up
/// with the head drooped. The drooped head (2,250, 479 from home, past what
/// waking brings back on a lamp found folded) is then woken home by the
/// lamp itself: the start after a wait for the arm is the same recovery
/// (#5693, `RECOVER_REACH`).
#[test]
fn a_fold_that_would_tip_waits_for_a_hand_and_then_stands() {
    let flags = &PAI_52E6;
    let up = Standing::new(flags.folded, flags.stand, 100, 6, 90, flags.load).unwrap();
    // Shoulder and elbow both at 3,000 fold together now (#5693, V1's shape
    // keeps the centre of gravity inside); the elbow up over a folded
    // shoulder with the head drooped still tips whichever way it folds.
    {
        let found = [2_035, 2_053, 2_602, 2_035, 2_250];
        let samples = found.map(|position| Sample {
            position,
            load: 20,
            temperature: 40,
            status: 0,
        });
        let Some(Err(NoFold::Tips(why))) =
            fold_plan(up, &samples, [(1, 60, 1_000, 0); 2], &Limits::FOLDED, false)
        else {
            panic!("{found:?}: {:?}", fold_plan_at(found));
        };
        assert_eq!(
            tips_said(&samples, &why),
            format!(
                "found shoulder {} elbow {} head pitch {}: {why}: it lets its arm go and waits for a hand to fold it",
                found[1], found[2], found[4]
            )
        );
        let powered = powered_up(found, |lamp| {
            let (from, until) = (Duration::from_secs(20), Duration::from_secs(23));
            lamp.hands.push((from, until, 1, 2_053.0));
            lamp.hands.push((from, until, 2, 2_069.0));
        });
        let report = &powered.report;
        // The first thing it asks is for its arm to be folded.
        let first = powered.said.iter().flatten().next();
        assert_eq!(first, Some(&ARM_FOLD), "{found:?}: {report:?}");
        assert!(
            matches!(fold_plan_at(found), Some(Err(NoFold::Tips(_)))),
            "{found:?}: {:?}",
            fold_plan_at(found)
        );
        // Nothing moved the arm before the hand did.
        let before_hand = powered
            .lamp
            .goals
            .iter()
            .zip(&powered.lamp.goal_times)
            .filter(|(_, at)| **at < Duration::from_secs(20))
            .flat_map(|(write, _)| write.iter().copied())
            .filter(|(id, _)| *id == 2 || *id == 3)
            .all(|(id, goal)| goal == found[usize::from(id) - 1]);
        assert!(before_hand, "{found:?}");
        assert!(
            report.stood && powered.stood_at_pose,
            "{found:?}: {report:?}"
        );
    }
}

/// The Reviewer-lead's P2 on 790f00f2: a body restarted with its arm held
/// under torque, elbow up over a folded shoulder, a fold the anti-tip gate
/// refuses, does not let the arm go even with `--refused-let-go`: let go,
/// it would fall along the path that tips. Only what gravity already holds
/// is let go (#2938). It keeps holding, never asks for the arm to be
/// folded, and nothing moves the arm.
#[test]
fn a_held_arm_whose_fold_would_tip_keeps_holding_and_is_not_let_go() {
    let found = [2_035, 2_053, 2_602, 2_035, 2_250];
    assert!(
        matches!(fold_plan_at(found), Some(Err(NoFold::Tips(_)))),
        "{:?}",
        fold_plan_at(found)
    );
    let powered = powered_up(found, |lamp| {
        for joint in ARM {
            let servo = &mut lamp.servos[joint.index()];
            (servo.torque, servo.goal) = (1, found[joint.index()]);
        }
    });
    let report = &powered.report;
    assert!(
        !powered.said.iter().flatten().any(|say| *say == ARM_FOLD),
        "{report:?}"
    );
    assert!(
        report
            .pose_wait
            .as_ref()
            .is_none_or(|wait| wait.joints.iter().all(|joint| !ARM.contains(joint))),
        "{report:?}"
    );
    // No torque off went to the shoulder or the elbow before the end.
    let let_go = powered
        .lamp
        .registers
        .iter()
        .zip(&powered.lamp.register_times)
        .filter(|(_, at)| **at < Duration::from_secs(160))
        .any(|((id, address, bytes), _)| {
            ARM.iter().any(|joint| joint.id() == *id) && *address == 40 && bytes == &vec![0]
        });
    assert!(!let_go, "{report:?}");
    let written = arm_goals_written(&powered.lamp);
    assert!(
        written.iter().all(|(_, goal)| *goal == 3_000),
        "{written:?}"
    );
    assert!(!report.stood && !powered.stood_at_pose, "{report:?}");
}

/// Both reads' P2: a start can pass systemd's 90 s. El's slowest found
/// pose folds and wakes for about 108 s before READY=1; before each move
/// it tells systemd how long that move takes, so at every write before
/// READY the start's deadline (90 s, or the latest extension) is ahead.
#[test]
fn a_slow_fold_tells_systemd_to_wait_before_each_move() {
    let powered = powered_up([2_035, 2_593, 2_899, 2_035, 2_420], |_| {});
    assert!(
        powered.report.stood && powered.stood_at_pose,
        "{:?}",
        powered.report
    );
    let ready_at = powered.ready_at.unwrap();
    let deadline = |at: Duration| {
        powered
            .extends
            .iter()
            .filter(|(sent, _)| *sent <= at)
            .map(|(sent, by)| *sent + *by)
            .fold(Duration::from_secs(90), Duration::max)
    };
    for at in powered
        .lamp
        .goal_times
        .iter()
        .copied()
        .filter(|at| *at <= ready_at)
        .chain([ready_at])
    {
        assert!(
            at <= deadline(at),
            "at {at:?} past {:?}; ready {ready_at:?}, extends {:?}",
            deadline(at),
            powered.extends
        );
    }
}

/// El's P3 (Rule 8): the fold pauses about 0.3 s between one move and the
/// next, not a second, so it reads less like a machine homing each axis:
/// from the elbow's goal reaching folded to the shoulder's first goal.
#[test]
fn the_fold_pauses_briefly_between_its_moves() {
    let (_, _, lamp) = powered_up_with([2_035, 2_657, 2_900, 2_035, 1_771], |_| {});
    let arm: Vec<(Duration, u16, u16)> = lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .filter_map(|(write, at)| {
            let of = |id: u8| write.iter().find(|(joint, _)| *joint == id).map(|w| w.1);
            Some((*at, of(2)?, of(3)?))
        })
        .collect();
    let shoulder_moves = arm
        .iter()
        .position(|(_, shoulder, _)| *shoulder != 2_657)
        .unwrap();
    // When the elbow's goal first reached where it ended, folded.
    let folded = arm[shoulder_moves - 1].2;
    let elbow_done = arm.iter().find(|(_, _, elbow)| *elbow == folded).unwrap().0;
    // The eased end of one move and start of the next each spend about
    // half a second under a count, so the goals stand still for about
    // 1.1 s with the 0.3 s pause; with a second's it was 1.8 s.
    let gap = arm[shoulder_moves].0.saturating_sub(elbow_done);
    assert!(gap <= Duration::from_millis(1_400), "{gap:?}");
}

/// The Reviewer-lead's P3: found standing with its head drooped 328 counts
/// (within what waking brings back) and the head's pitch, or the base,
/// flagged by its own protection, that joint is left as it is: the head is
/// woken around a flagged pitch and the lamp folds, but the start never
/// writes the flagged joint a goal nor turns its torque on.
#[test]
fn a_lamp_found_standing_with_a_flagged_head_or_base_never_writes_that_joint() {
    for flagged in [PITCH, YAW] {
        let (report, _, lamp) = powered_up_with([2_035, 2_657, 2_602, 2_035, 2_100], |lamp| {
            lamp.servos[flagged].status = 0x04;
        });
        // A flagged pitch: refused on it, the head's wake runs around it
        // and the lamp folds. A flagged base ends at its force limit's
        // read, before anything moves.
        if flagged == PITCH {
            assert!(
                matches!(report.stop, Stop::Refused { .. }) && report.woke.is_some(),
                "{report:?}"
            );
        }
        let id = u8::try_from(flagged + 1).unwrap();
        assert!(
            lamp.goals.iter().flatten().all(|(joint, _)| *joint != id),
            "{flagged}: {:?}",
            lamp.goals
        );
        assert!(
            lamp.registers
                .iter()
                .all(|(joint, address, data)| *joint != id
                    || !(*address == 42 || (*address == 40 && data.first() == Some(&1)))),
            "{flagged}: {:?}",
            lamp.registers
        );
        assert_eq!(lamp.servos[flagged].torque, 0, "{flagged}");
    }
}

/// At power-up the force limit (register 48) is written to the joints that
/// carry the lamp before any torque is turned on or any goal written (#5693):
/// register 48 starts again from the servo's own limit after a power cut,
/// and the recovery once ran at it. With no `recover_force` of its own the
/// run's limit is written once, not twice.
#[test]
fn recovery_writes_the_force_limit_before_any_torque_on_or_goal() {
    let (report, _, lamp) = powered_up_with([2_035, 2_657, 2_900, 2_035, 1_771], |_| {});
    let first_force = lamp
        .registers
        .iter()
        .position(|(_, address, _)| *address == 48)
        .expect("a force write");
    let first_torque_on = lamp
        .registers
        .iter()
        .position(|(_, address, bytes)| *address == 40 && bytes == &vec![1])
        .expect("a torque on");
    assert!(
        first_force < first_torque_on,
        "{:?}",
        &lamp.registers[..first_torque_on + 1]
    );
    assert!(
        lamp.register_times[first_force]
            <= lamp.goal_times.first().copied().unwrap_or(Duration::MAX),
        "a goal before the force limit"
    );
    assert_eq!(report.force_writes, 3, "{report:?}");
    assert_eq!(report.force, Some(600), "{report:?}");
}

/// lamp-dbda's wrapped poses (13 Nov, #5693), in lamp-52e6's counts: the
/// elbow (run 1: 3,425/196) and both arm joints (run 4: 167/1,073) read far
/// under folded, round past the end of their range. The lamp never writes
/// the arm a goal away from where it is, never writes torque off, says
/// `ARM_WRAPPED`, and once a hand has brought the arm folded and still it
/// takes hold and stands.
#[test]
fn a_wrapped_arm_is_held_asked_for_and_stands_once_a_hand_folds_it() {
    for found in [
        [2_035, 3_441, 218, 2_035, 2_478],
        [2_035, 183, 1_095, 2_035, 1_771],
    ] {
        let folded = PAI_52E6.folded;
        let powered = powered_up(found, |lamp| {
            // A hand folds the arm from 20 s, over a few seconds.
            lamp.hands = vec![
                (
                    Duration::from_secs(20),
                    Duration::from_secs(40),
                    1,
                    f32::from(folded[0]),
                ),
                (
                    Duration::from_secs(20),
                    Duration::from_secs(40),
                    2,
                    f32::from(folded[1]),
                ),
            ];
        });
        let lamp = &powered.lamp;
        assert!(
            held_with_torque_on(lamp) || powered.report.stood,
            "found {found:?}: {:?}",
            lamp.registers
        );
        assert!(
            !lamp
                .registers
                .iter()
                .any(|(_, address, bytes)| *address == 40 && bytes == &vec![0]),
            "found {found:?}: torque written off"
        );
        assert!(
            powered.said.iter().flatten().any(|say| *say == ARM_WRAPPED),
            "found {found:?}: said {:?}",
            powered
                .said
                .iter()
                .flatten()
                .collect::<std::collections::BTreeSet<_>>()
        );
        // Before the hand, every arm goal is within a goal step of where the
        // joint was found.
        for (write, _) in lamp
            .goals
            .iter()
            .zip(&lamp.goal_times)
            .filter(|(_, at)| **at < Duration::from_secs(20))
        {
            for (id, goal) in write.iter() {
                if *id == 2 || *id == 3 {
                    let at = found[usize::from(*id) - 1];
                    assert!(
                        goal.abs_diff(at) <= ARM_GOAL_STEP,
                        "found {found:?}: arm goal {goal} written far from {at}"
                    );
                }
            }
        }
        assert!(
            powered.report.stood && powered.stood_at_pose,
            "found {found:?}: stop {:?}, standing_refused {:?}",
            powered.report.stop,
            powered.report.standing_refused
        );
    }
}

/// A hand pushing the held, wrapped arm without moving it (the elbow's load
/// over `GIVE_WAY_LOAD` from 10 s): its force limit is lowered to
/// `GIVE_WAY_FORCE` so the hand can move it, and put back once the load has
/// eased; torque is never written off.
#[test]
fn a_held_wrapped_arm_gives_way_to_a_hand_that_pushes_it() {
    let found = [2_035, 3_441, 218, 2_035, 2_478];
    let powered = powered_up(found, |lamp| {
        lamp.strains
            .push((Duration::from_secs(10), Duration::from_secs(14), 2, 300));
    });
    let lamp = &powered.lamp;
    let force: Vec<(u8, u16)> = lamp
        .registers
        .iter()
        .filter(|(id, address, _)| *id == 3 && *address == 48)
        .map(|(id, _, bytes)| (*id, u16::from_le_bytes([bytes[0], bytes[1]])))
        .collect();
    assert_eq!(
        force,
        vec![(3, 600), (3, GIVE_WAY_FORCE), (3, 600)],
        "{:?}",
        lamp.registers
    );
    assert!(
        !lamp
            .registers
            .iter()
            .any(|(_, address, bytes)| *address == 40 && bytes == &vec![0]),
        "torque written off"
    );
    assert!(lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// A read that jumps nearly a whole turn is the joint carried across the
/// 0/4095 seam by a hand (#5693), taken as read; one that jumps a few
/// hundred is still a bad read and replaced by the last good one.
#[test]
fn a_seam_crossing_read_is_not_a_bad_read() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(10));
    lamp.servos[2].position = 20.0;
    let mut bus = Bus::new(&mut lamp, &mut clock, None);
    let first = bus.samples().unwrap();
    assert_eq!(first[2].position, 20);
    bus.io.servos[2].position = 4_080.0;
    let second = bus.samples().unwrap();
    assert_eq!(
        second[2].position, 20,
        "one read across the seam is not yet a crossing"
    );
    let third = bus.samples().unwrap();
    assert_eq!(
        third[2].position, 4_080,
        "two reads across the seam are the seam crossed"
    );
    assert_eq!(bus.bad_reads[2], 0);
    bus.io.servos[2].position = 3_000.0;
    let fourth = bus.samples().unwrap();
    assert_eq!(fourth[2].position, 4_080, "a jump of 1,080 is a bad read");
    assert_eq!(bus.bad_reads[2], 1);
}

/// lamp-dbda's poses (its `lamp.env`, 13 Nov 2026): home pitch 2,020 at
/// its window's edge, folded 2,031/2,047, stand 2,643/2,576.
const PAI_DBDA: Flags = Flags {
    stand: [1_772, 2_066, 2_078, 2_643, 2_576],
    folded: [2_031, 2_047],
    home: [2_020, 2_066, 2_078],
    load: [560, 560],
};

/// The hardware lead's six hand poses on lamp-dbda, recorded with torque
/// off (#5693, 13 Nov): yaw, shoulder, elbow, roll, pitch as read, and
/// which arm joints were round past the end of their range (true angle
/// 4,096 more than read; the hand brought them back through the seam).
const DBDA_POSES: [([u16; 5], [bool; 2]); 6] = [
    ([838, 2_915, 3_271, 2_905, 1_456], [false, false]),
    ([2_626, 3_425, 196, 1_354, 2_727], [false, true]),
    ([1_558, 3_548, 255, 2_064, 1_776], [false, true]),
    ([2_979, 2_786, 2_749, 2_064, 1_544], [false, false]),
    ([2_032, 167, 1_073, 1_302, 2_392], [true, true]),
    ([1_427, 4_040, 668, 2_480, 1_455], [false, true]),
];

/// Whether every write of torque off to the shoulder or the elbow found the
/// arm resting (`arm_rests`: no joint more than `ARM_LET_GO_NEAR` above
/// folded, none round past its range; #5693): a raised arm is never let go.
fn arm_let_go_only_when_down(lamp: &Lamp, folded: [u16; 2]) -> bool {
    lamp.registers
        .iter()
        .zip(&lamp.register_positions)
        .filter(|((id, address, bytes), _)| {
            (*id == 2 || *id == 3) && *address == 40 && bytes == &vec![0]
        })
        .all(|(_, at)| arm_rests(ARM.map(|joint| at[joint.index()]), folded))
}

/// One goal write: when, (servo id, goal) each, and where every servo read.
type GoalWrite = (Duration, Vec<(u8, u16)>, [u16; 5]);

/// Every arm goal written is within `ARM_GOAL_STEP` of the joint's last
/// goal or of where it read when written: never a jump (#5693).
fn arm_goals_never_jump(lamp: &Lamp) -> Result<(), String> {
    let mut last: [Option<u16>; 2] = [None; 2];
    // Every arm goal write in time order: the sync writes, and the single
    // register writes of a take-hold (register 42, two bytes).
    let mut writes: Vec<GoalWrite> = lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .zip(&lamp.goal_positions)
        .map(|((write, at), positions)| (*at, write.clone(), *positions))
        .collect();
    writes.extend(
        lamp.registers
            .iter()
            .zip(&lamp.register_times)
            .zip(&lamp.register_positions)
            .filter(|(((_, address, bytes), _), _)| *address == 42 && bytes.len() == 2)
            .map(|(((id, _, bytes), at), positions)| {
                (
                    *at,
                    vec![(*id, u16::from_le_bytes([bytes[0], bytes[1]]))],
                    *positions,
                )
            }),
    );
    writes.sort_by_key(|(at, _, _)| *at);
    for (_, write, at) in &writes {
        for (id, goal) in write {
            let Some(index) = ARM.iter().position(|joint| joint.id() == *id) else {
                continue;
            };
            let read = at[ARM[index].index()];
            // Circular: a goal across the 0/4095 seam from the read is a
            // jump of a whole turn, whatever the count difference says.
            let near = |from: u16| {
                let apart = goal.abs_diff(from);
                apart.min(4_096 - apart) <= ARM_GOAL_STEP && apart <= 2_048
            };
            if !(near(read) || last[index].is_some_and(near)) {
                return Err(format!(
                    "arm joint {id} goal {goal} with the joint at {read} and its last goal {:?}",
                    last[index]
                ));
            }
            last[index] = Some(*goal);
        }
    }
    Ok(())
}

/// Each of lamp-dbda's six hand poses, on its own poses: the lamp recovers
/// by itself from the two inside its range, and holds the wrapped ones,
/// says `ARM_WRAPPED`, and stands once a hand has brought the arm back
/// through the seam to folded (from 30 s). In every one the arm is never
/// let go raised and no arm goal ever jumps.
#[test]
fn each_dbda_pose_recovers_or_holds_for_a_hand() {
    for (found, wrapped) in DBDA_POSES {
        let powered = powered_up_on(
            &PAI_DBDA,
            found,
            |lamp| {
                for (index, joint) in ARM.iter().enumerate() {
                    if wrapped[index] {
                        lamp.servos[joint.index()].position += 4_096.0;
                    }
                }
                if wrapped.contains(&true) {
                    let (from, until) = (Duration::from_secs(30), Duration::from_secs(70));
                    lamp.hands
                        .push((from, until, 1, f32::from(PAI_DBDA.folded[0])));
                    lamp.hands
                        .push((from, until, 2, f32::from(PAI_DBDA.folded[1])));
                }
            },
            Duration::from_secs(400),
        );
        let lamp = &powered.lamp;
        let report = &powered.report;
        assert!(
            arm_let_go_only_when_down(lamp, PAI_DBDA.folded),
            "{found:?}: {:?}",
            lamp.registers
        );
        assert!(
            arm_goals_never_jump(lamp).is_ok(),
            "{found:?}: {:?}",
            arm_goals_never_jump(lamp)
        );
        if wrapped.contains(&true) {
            assert!(
                powered.said.iter().flatten().any(|say| *say == ARM_WRAPPED),
                "{found:?}: said {:?}",
                powered
                    .said
                    .iter()
                    .flatten()
                    .collect::<std::collections::BTreeSet<_>>()
            );
        }
        assert!(
            report.stood && powered.stood_at_pose,
            "{found:?}: stop {:?}, standing_refused {:?}, refused_let_go {:?}",
            report.stop,
            report.standing_refused,
            report.refused_let_go
        );
    }
}

/// From a grid of found poses, inside the arm's range and round past it,
/// with the head home or drooped and no hand to help: the arm is never let
/// go raised, no arm goal ever jumps, and the run ends standing, or held
/// with torque on all five, or waiting for a hand with the arm held.
#[test]
fn from_a_grid_of_poses_the_arm_is_never_dropped_nor_stepped_far() {
    let mut outcomes = std::collections::BTreeMap::new();
    let mut poses = Vec::new();
    for shoulder in (200..=3_900).step_by(500) {
        for elbow in (200..=3_900).step_by(500) {
            for pitch in [1_771, 2_250] {
                poses.push(([2_035, shoulder, elbow, 2_035, pitch], [false, false]));
            }
        }
    }
    for shoulder in [3_400, 3_900] {
        for elbow in [200, 500] {
            poses.push(([2_035, shoulder, elbow, 2_035, 1_771], [false, true]));
        }
    }
    poses.push(([2_035, 167, 1_073, 2_035, 1_771], [true, true]));
    for (found, wrapped) in poses {
        let powered = powered_up(found, |lamp| {
            for (index, joint) in ARM.iter().enumerate() {
                if wrapped[index] {
                    lamp.servos[joint.index()].position += 4_096.0;
                }
            }
        });
        let lamp = &powered.lamp;
        let report = &powered.report;
        assert!(
            arm_let_go_only_when_down(lamp, PAI_52E6.folded),
            "{found:?}: {:?}",
            lamp.registers
        );
        assert!(
            arm_goals_never_jump(lamp).is_ok(),
            "{found:?}: {:?}",
            arm_goals_never_jump(lamp)
        );
        let held = lamp.servos[1].torque == 1 && lamp.servos[2].torque == 1;
        let outcome = if report.stood {
            "stood"
        } else if report.refused_let_go.is_some() && held {
            "waiting, arm held"
        } else if report.refused_let_go.is_some() {
            "waiting, arm let go folded"
        } else if report.kept_holding && held {
            "held"
        } else {
            "other"
        };
        assert_ne!(
            outcome, "other",
            "{found:?}: stop {:?}, standing_refused {:?}",
            report.stop, report.standing_refused
        );
        // Round past its range, the arm is held for a hand, never moved.
        if wrapped.contains(&true) {
            assert_eq!(
                outcome, "waiting, arm held",
                "{found:?}: stop {:?}",
                report.stop
            );
            assert!(report.lowered.is_none(), "{found:?}: {:?}", report.lowered);
        }
        *outcomes.entry(outcome).or_insert(0) += 1;
    }
    eprintln!("grid outcomes: {outcomes:?}");
    // In range are the poses with the shoulder and the elbow 2,200 and up

    // (1,700 is more than `WRAP_UNDER_FOLD` under folded, so it reads as round

    // past the range and waits for a hand): 32 of the grid, and most of those

    // stand by themselves; the rest wait held.

    assert!(
        outcomes.get("stood").copied().unwrap_or(0) >= 20,
        "{outcomes:?}"
    );
}

/// The Reviewer-lead's repro on #6836: lamp-dbda's run-1 pose, the elbow
/// round past its range; a hand carries the elbow back across the seam
/// (true 4,314 to 3,950) and lets go just after the crossing, 0.3 s to
/// 1 s in. The joint is held where it reads on the read that confirms the
/// crossing and is never driven the long way toward its old goal.
///
/// The oracle does not lean on the simulator's two newer models (a hand
/// felt as load, a weak servo slow in proportion): the cases run with
/// each on and off. With both on the elbow stays by 3,950; with the
/// slowdown off it may fall at full speed for the two reads before the
/// hold lands (up to 600 counts), but never round past the arm's range
/// toward 218.
#[test]
fn a_wrapped_arm_let_go_just_after_the_seam_is_not_driven_the_long_way() {
    let releases = [
        0.30f32, 0.33, 0.35, 0.37, 0.40, 0.42, 0.45, 0.5, 0.6, 0.8, 1.0,
    ];
    for (hand_is_load, weak_is_slow) in [(true, true), (false, true), (true, false), (false, false)]
    {
        for held_for in releases {
            let found = [2_035, 3_441, 218, 2_035, 2_478];
            let powered = powered_up_on(
                &PAI_52E6,
                found,
                |lamp| {
                    lamp.hand_is_load = hand_is_load;
                    lamp.weak_is_slow = weak_is_slow;
                    lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
                    lamp.hands.push((
                        Duration::from_secs(20),
                        Duration::from_secs_f32(20.0 + held_for),
                        2,
                        3_950.0,
                    ));
                },
                Duration::from_secs(60),
            );
            let lamp = &powered.lamp;
            let elbow = lamp.servos[Joint::ElbowPitch.index()].position;
            let case = format!(
                "hand as load {hand_is_load}, weak slow {weak_is_slow}, let go {held_for} s in"
            );
            let lowest = if weak_is_slow { 3_850.0 } else { 3_300.0 };
            assert!(
                (lowest..=4_050.0).contains(&elbow),
                "{case}: the elbow ended at true {elbow}; stop {:?}",
                powered.report.stop
            );
            assert!(held_with_torque_on(lamp) || powered.report.stood, "{case}");
            assert!(
                !matches!(powered.report.stop, Stop::BadRead { .. }),
                "{case}: {:?}",
                powered.report.stop
            );
            let goal = lamp.servos[Joint::ElbowPitch.index()].goal;
            assert!(
                powered.report.stood || goal.abs_diff(elbow as u16) <= 60,
                "{case}: the hold landed (goal {goal} where the elbow reads {elbow})"
            );
        }
    }
}

/// The same repro past `WAIT_ASKING` (Migrate's P1 on #6836): nobody has
/// set the arm straight for ten minutes, so the arm is let down slowly and
/// the lamp no longer asks, and a hand then carries the elbow back across
/// the seam at 640 s. A held arm is still read every `WAIT_READ`, so the
/// crossing is caught at once and the elbow is never driven the long way
/// toward 218, whatever the simulator's models.
#[test]
fn a_wrapped_arm_carried_across_the_seam_after_ten_minutes_is_not_driven_the_long_way() {
    for (hand_is_load, weak_is_slow) in [(true, true), (false, true), (true, false), (false, false)]
    {
        for held_for in [0.30f32, 0.40, 0.6, 1.0] {
            let found = [2_035, 3_441, 218, 2_035, 2_478];
            let powered = powered_up_on(
                &PAI_52E6,
                found,
                |lamp| {
                    lamp.hand_is_load = hand_is_load;
                    lamp.weak_is_slow = weak_is_slow;
                    lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
                    lamp.hands.push((
                        Duration::from_secs(640),
                        Duration::from_secs_f32(640.0 + held_for),
                        2,
                        3_950.0,
                    ));
                },
                Duration::from_secs(680),
            );
            let lamp = &powered.lamp;
            let elbow = lamp.servos[Joint::ElbowPitch.index()].position;
            let case = format!(
                "hand as load {hand_is_load}, weak slow {weak_is_slow}, let go {held_for} s in, at 640 s"
            );
            assert!(
                (3_300.0..=4_050.0).contains(&elbow),
                "{case}: the elbow ended at true {elbow}; stop {:?}",
                powered.report.stop
            );
            assert!(
                !matches!(powered.report.stop, Stop::BadRead { .. }),
                "{case}: {:?}",
                powered.report.stop
            );
        }
    }
}

/// The same repro with the hold that the confirming read writes lost on
/// the wire (Migrate's P2 on #6836), the slowdown model off: the next read
/// still trusts a hold where the elbow reads while the goal in its register
/// is across the seam from it, so the hold lands a read later and the elbow
/// is never driven the long way toward 218.
#[test]
fn a_seam_hold_lost_on_the_wire_lands_on_the_next_read() {
    for hand_is_load in [true, false] {
        for held_for in [0.30f32, 0.35, 0.40, 0.45, 0.6] {
            let found = [2_035, 3_441, 218, 2_035, 2_478];
            let powered = powered_up_on(
                &PAI_52E6,
                found,
                |lamp| {
                    lamp.hand_is_load = hand_is_load;
                    lamp.weak_is_slow = false;
                    lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
                    lamp.hands.push((
                        Duration::from_secs(20),
                        Duration::from_secs_f32(20.0 + held_for),
                        2,
                        3_950.0,
                    ));
                    // Every sync goal sent from just before the crossing
                    // until after the hand has let go is lost.
                    lamp.lost_syncs = Some((
                        Duration::from_secs_f32(20.2),
                        Duration::from_secs_f32(20.0 + held_for + 0.05),
                    ));
                },
                Duration::from_secs(60),
            );
            let elbow = powered.lamp.servos[Joint::ElbowPitch.index()].position;
            let case =
                format!("hand as load {hand_is_load}, let go {held_for} s in, the hold lost");
            assert!(
                (3_300.0..=4_050.0).contains(&elbow),
                "{case}: the elbow ended at true {elbow}; stop {:?}",
                powered.report.stop
            );
        }
    }
}

/// The same repro with the elbow's status byte flagged from just after it
/// crosses the seam (Migrate's P2 on #6836), the slowdown model off: a
/// flagged joint is not followed, but its last goal, across the seam from
/// where it reads, is never written again; it is held where it reads.
#[test]
fn a_flagged_elbow_across_the_seam_is_not_held_at_its_old_goal() {
    for at in [20.25f32, 20.30, 20.35] {
        for held_for in [0.40f32, 0.6] {
            let found = [2_035, 3_441, 218, 2_035, 2_478];
            let powered = powered_up_on(
                &PAI_52E6,
                found,
                |lamp| {
                    lamp.weak_is_slow = false;
                    lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
                    lamp.hands.push((
                        Duration::from_secs(20),
                        Duration::from_secs_f32(20.0 + held_for),
                        2,
                        3_950.0,
                    ));
                    lamp.event = Some((
                        Duration::from_secs_f32(at),
                        Joint::ElbowPitch.index(),
                        Event::Flag(0x20),
                    ));
                },
                Duration::from_secs(60),
            );
            let elbow = powered.lamp.servos[Joint::ElbowPitch.index()].position;
            let case = format!("flagged at {at} s, let go {held_for} s in");
            assert!(
                (3_300.0..=4_050.0).contains(&elbow),
                "{case}: the elbow ended at true {elbow}; stop {:?}",
                powered.report.stop
            );
        }
    }
}

/// A lamp found folded whose head cannot rise (the pitch pinned) stops its
/// wake and ends held, as before #5693: it does not take the held wait,
/// whose arm condition it already meets, and loop into the same wake.
#[test]
fn a_found_folded_lamp_whose_wake_stops_ends_held_and_does_not_loop() {
    let powered = powered_up([2_035, 2_053, 2_069, 2_035, 1_500], |lamp| {
        lamp.pinned = Some((PITCH, 100));
    });
    let report = &powered.report;
    assert!(report.kept_holding, "{report:?}");
    assert_ne!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.refused_let_go, None, "{report:?}");
    assert!(!powered.said.iter().flatten().any(|say| *say == ARM_HELD));
    assert!(powered.lamp.servos.iter().all(|servo| servo.torque == 1));
}

/// A factory lamp on build 15146, 23 Nov: set up with its arm raised (shoulder
/// 3162, elbow 3653), it folded for 27 s and its elbow met its rest 61
/// counts above folded, its head askew under it, pressing there at a load
/// of 252 against the unit's `--recover-load 250`. The fold ended on that
/// load, the hold where it lay was refused (61 from its last goal, over
/// `ARM_GOAL_STEP`), so the elbow went on pressing at 252 (52 C and
/// rising), and pai-body exited; systemd's three restarts each ended on
/// `Window` and the unit failed for good. An arm that meets its rest within
/// `ARM_LET_GO_NEAR` of folded is folded: it stops pushing, and the lamp
/// wakes and stands.
#[test]
fn a_fold_that_meets_its_rest_short_of_folded_stops_pushing_and_stands() {
    let rest = f32::from(PAI_52E6.folded[1]) + 61.0;
    let powered = powered_up_tuned(
        &PAI_52E6,
        [2_035, 2_657, 2_900, 2_035, 1_771],
        |lamp| lamp.floor = Some((2, rest, 252)),
        Duration::from_secs(160),
        |limits| limits.recover_load = Some(250),
    );
    let report = &powered.report;
    assert!(report.stood && powered.stood_at_pose, "{report:?}");
    assert_ended_as_asked(report);
    // Its elbow is never left pressing on its rest: no goal under it stays
    // written for more than a few seconds while it lies there.
    let pressing = pressed_on_its_rest(&powered.lamp, rest);
    assert!(pressing <= Duration::from_secs(5), "pressed {pressing:?}");
}

/// The hardware lead at the bench, 23 Nov: found with its arm raised and
/// its base and head turned away, the lamp turns its head and base
/// straight first, the arm held where it is, and only then folds; so the
/// head lies straight under the arm as it comes down.
#[test]
fn a_raised_lamp_turned_away_faces_front_before_its_arm_comes_down() {
    let found = [1_700, 2_657, 2_900, 1_800, 1_771];
    let powered = powered_up(found, |_| {});
    let report = &powered.report;
    assert!(report.stood && powered.stood_at_pose, "{report:?}");
    let lamp = &powered.lamp;
    // The first write that asks the shoulder or the elbow down.
    let first_down = lamp
        .goals
        .iter()
        .position(|goals| {
            goals
                .iter()
                .any(|(id, goal)| (*id == 2 && *goal < 2_637) || (*id == 3 && *goal < 2_880))
        })
        .expect("the arm folds");
    let at = lamp.goal_positions[first_down];
    let home = PAI_52E6.home;
    assert!(at[YAW].abs_diff(home[2]) <= 15, "yaw at {}", at[YAW]);
    assert!(at[ROLL].abs_diff(home[1]) <= 15, "roll at {}", at[ROLL]);
    // And the arm had not moved while they turned.
    assert!(
        at[1].abs_diff(2_657) <= 30 && at[2].abs_diff(2_900) <= 30,
        "{at:?}"
    );
}

/// The run went on until it was asked to stop, 160 s in, standing. Folding
/// down for the exit, an elbow that rests more than `ARM_GOAL_STEP` short
/// of folded is let go rather than held there (the exit's own rule, #1722,
/// unchanged here), which the report says as `Stop::Window`.
fn assert_ended_as_asked(report: &BodyReport) {
    assert!(
        matches!(report.stop, Stop::Cancelled | Stop::Window { joint: 3, .. }),
        "{report:?}"
    );
    assert!(report.steps > 6_000, "it ran to the end: {}", report.steps);
}

/// The longest the elbow lay on `rest` with a goal more than 4 under it.
fn pressed_on_its_rest(lamp: &Lamp, rest: f32) -> Duration {
    let (mut longest, mut since) = (Duration::ZERO, None::<Duration>);
    for ((goals, at), positions) in lamp
        .goals
        .iter()
        .zip(&lamp.goal_times)
        .zip(&lamp.goal_positions)
    {
        let Some((_, goal)) = goals.iter().find(|(id, _)| *id == 3) else {
            continue;
        };
        let presses = f32::from(*goal) < rest - 4.0 && f32::from(positions[2]) <= rest + 1.0;
        match (presses, since) {
            (true, None) => since = Some(*at),
            (true, Some(from)) => longest = longest.max(at.saturating_sub(from)),
            (false, _) => since = None,
        }
    }
    longest
}

// #8659: after a restart the folded shoulder still holds the saved goal.
// The next request to stand arrives at 100 s, well after the resting spell.
#[test]
fn a_folded_shoulder_under_load_rests_at_the_stop_before_standing() {
    for (gap, load, expected) in [(30, 220, 30), (0, 220, 0), (30, 20, 0)] {
        let [shoulder, elbow] = PAI_52E6.folded;
        let rest = shoulder + gap;
        let powered = powered_up_on(
            &PAI_52E6,
            [2_035, rest, elbow, 2_035, 1_771],
            |lamp| {
                lamp.floor = Some((1, f32::from(rest), load));
                for servo in &mut lamp.servos {
                    servo.torque = 1;
                    servo.goal = servo.position as u16;
                }
                lamp.servos[1].goal = shoulder;
            },
            Duration::from_secs(130),
        );
        let mut held = shoulder;
        for (goals, at) in powered.lamp.goals.iter().zip(&powered.lamp.goal_times) {
            if *at >= Duration::from_secs(100) {
                break;
            }
            if let Some((_, goal)) = goals.iter().find(|(id, _)| *id == 2) {
                held = *goal;
            }
            if *at >= Duration::from_secs(5) {
                assert_eq!(
                    held,
                    shoulder + expected,
                    "gap {gap}, load {load} at {at:?}"
                );
            }
        }
        assert_eq!(held, shoulder + expected);
        assert!(powered.report.stood && powered.stood_at_pose);
        assert_ended_as_asked(&powered.report);
    }
}

#[test]
fn the_reported_shoulder_stops_at_2078_after_a_normal_fold() {
    let flags = Flags {
        folded: [2_048, 2_049],
        stand: [1_772, 1_961, 2_033, 2_636, 2_541],
        ..PAI_52E6
    };
    let (report, goals) = standing_session(&flags, 160, 5, &[], &[], |lamp| {
        lamp.floor = Some((1, 2_078.0, 220));
    });
    assert!(report.stood);
    assert_eq!(report.stop, Stop::Cancelled);
    let stood = goals.iter().position(|g| g[0] == flags.stand[3]).unwrap();
    let fold = &goals[stood..];
    let contact = fold.iter().position(|g| g[0] == flags.folded[0]).unwrap();
    let settled = fold[contact..].iter().position(|g| g[0] == 2_078).unwrap();
    assert!(fold[contact + settled..].iter().all(|g| g[0] == 2_078));
}

/// A rest of `seconds` nobody ends, the shoulder found 30 counts short of
/// its fold and stopped there by what `prepare` puts there. Gives the
/// shoulder's goal writes with their times.
fn shoulder_resting_30_short(
    seconds: u64,
    prepare: impl FnOnce(&mut Lamp, u16),
) -> Vec<(Duration, u16)> {
    let [shoulder, elbow] = PAI_52E6.folded;
    let rest = shoulder + 30;
    let powered = powered_up_waking(
        &PAI_52E6,
        [2_035, rest, elbow, 2_035, 1_771],
        |lamp| {
            prepare(lamp, rest);
            for servo in &mut lamp.servos {
                servo.torque = 1;
                servo.goal = servo.position as u16;
            }
            lamp.servos[1].goal = shoulder;
        },
        Duration::from_secs(seconds),
        Duration::from_secs(seconds + 1_000),
        |_| {},
    );
    assert_ended_as_asked(&powered.report);
    powered
        .lamp
        .goals
        .iter()
        .zip(&powered.lamp.goal_times)
        .filter_map(|(goals, at)| {
            let (_, goal) = goals.iter().find(|(id, _)| *id == 2)?;
            Some((*at, *goal))
        })
        .collect()
}

fn goal_at(goals: &[(Duration, u16)], seconds: u64) -> u16 {
    let at = Duration::from_secs(seconds);
    goals.iter().rev().find(|(when, _)| *when <= at).unwrap().1
}

/// #8659: a hand stops the fold 30 short for 20 s and leaves. The reached
/// position is kept at first, as for any stop, but the fold is tried again
/// after a while, and with nothing there the arm comes down onto it.
#[test]
fn a_kept_stop_that_went_away_is_tried_again_and_the_arm_comes_down() {
    let goals = shoulder_resting_30_short(240, |lamp, rest| {
        let gone = Duration::from_secs(20);
        lamp.hand = Some((Duration::ZERO, gone, 1, f32::from(rest)));
        lamp.strains = vec![(Duration::ZERO, gone, 1, 220)];
    });
    let shoulder = PAI_52E6.folded[0];
    assert_eq!(goal_at(&goals, 60), shoulder + 30);
    assert_eq!(goal_at(&goals, 235), shoulder);
}

/// #8659: the same with the stop still there. Each try asks a little past
/// it and gives up; the goal is back at the stop, never far under it.
#[test]
fn a_kept_stop_that_is_still_there_is_tried_gently_and_kept() {
    let goals = shoulder_resting_30_short(800, |lamp, rest| {
        lamp.floor = Some((1, f32::from(rest), 220));
    });
    let rest = PAI_52E6.folded[0] + 30;
    let settled: Vec<_> = goals
        .iter()
        .filter(|(at, _)| *at >= Duration::from_secs(5))
        .collect();
    assert!(
        settled
            .iter()
            .all(|(_, goal)| (rest - 12..=rest).contains(goal)),
        "{settled:?}"
    );
    let tried = |from: u64, until: u64| {
        settled.iter().any(|(at, goal)| {
            (Duration::from_secs(from)..Duration::from_secs(until)).contains(at) && *goal < rest
        })
    };
    assert!(tried(175, 205), "tried after three minutes");
    assert!(tried(470, 515), "and again five minutes on");
    assert!(!tried(210, 465), "and not between");
    assert_eq!(goal_at(&goals, 450), rest);
}

#[test]
fn a_small_hand_lift_does_not_replace_the_folded_stop() {
    let (report, goals) = standing_session(&PAI_52E6, 50, 5, &[], &[], |lamp| {
        let from = Duration::from_secs(24);
        let until = Duration::from_secs(36);
        lamp.hand = Some((from, until, 1, f32::from(PAI_52E6.folded[0]) + 30.0));
        lamp.strains = vec![(from, until, 1, 220)];
    });
    assert!(report.stalls[3] > 0);
    assert_eq!(goals.last().unwrap()[0], PAI_52E6.folded[0]);
}

#[test]
fn a_strain_retreat_rests_at_the_folded_shoulders_stop() {
    let (report, goals) = standing_session(&PAI_52E6, 40, 30, &[], &[], |lamp| {
        lamp.floor = Some((1, f32::from(PAI_52E6.folded[0]) + 30.0, 220));
        lamp.strains = vec![(Duration::from_secs(9), Duration::from_secs(10), 1, 990)];
    });
    assert!(report.stood);
    assert_eq!(report.retreats.len(), 1);
    assert_eq!(goals.last().unwrap()[0], PAI_52E6.folded[0] + 30);
}

/// The same factory lamp's restarts: found folded with torque on, its elbow 61 counts
/// above its folded goal and pressing on its rest (goal register 2000,
/// position 2061, load 256). The goal the servo held was taken as written
/// (within `FOUND_SLACK`, 80) and then refused as a goal (over
/// `ARM_GOAL_STEP`, 50, from where it read): `Stop::Window` at once, three
/// times, and the unit failed. Such an elbow is held where it lies, and
/// the lamp stands when spoken to.
#[test]
fn found_folded_pressing_on_its_rest_short_of_folded_it_stops_pushing_and_stands() {
    let rest = f32::from(PAI_52E6.folded[1]) + 61.0;
    let found = [2_035, PAI_52E6.folded[0] + 12, rest as u16, 2_035, 1_771];
    let powered = powered_up(found, |lamp| {
        lamp.floor = Some((2, rest, 256));
        for (index, servo) in lamp.servos.iter_mut().enumerate() {
            servo.torque = 1;
            servo.goal = match index {
                1 => PAI_52E6.folded[0],
                2 => PAI_52E6.folded[1],
                _ => servo.position as u16,
            };
        }
    });
    let report = &powered.report;
    assert!(report.stood && powered.stood_at_pose, "{report:?}");
    assert_ended_as_asked(report);
    let pressing = pressed_on_its_rest(&powered.lamp, rest);
    assert!(pressing <= Duration::from_secs(5), "pressed {pressing:?}");
}

/// While a raised, wrapped arm is held for a hand, a push on the head (its
/// load over the bound) does not end the run: the head stops pushing, held
/// where it is, and the wait goes on; a hot head joint is let go, the arm
/// kept.
#[test]
fn a_head_pushed_or_hot_while_the_arm_is_held_does_not_end_the_run() {
    let found = [2_035, 3_441, 218, 2_035, 2_478];
    let pushed = powered_up(found, |lamp| {
        lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
        lamp.strains
            .push((Duration::from_secs(5), Duration::from_secs(9), PITCH, 900));
    });
    assert_eq!(
        pushed.report.stop,
        Stop::Cancelled,
        "{:?}",
        pushed.report.stop
    );
    assert!(held_with_torque_on(&pushed.lamp));
    let hot = powered_up(found, |lamp| {
        lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
        lamp.heats.push((Duration::from_secs(5), PITCH, 70));
    });
    assert_eq!(hot.report.stop, Stop::Cancelled, "{:?}", hot.report.stop);
    assert_eq!(
        hot.lamp.servos[PITCH].torque, 0,
        "the hot head joint is let go"
    );
    assert!(
        hot.lamp.servos[1].torque == 1
            && hot.lamp.servos[2].torque == 1
            && !hot.lamp.registers.iter().any(|(id, address, bytes)| {
                (*id == 2 || *id == 3) && *address == 40 && bytes == &vec![0]
            }),
        "the arm is kept"
    );
}

/// A held arm that gets too warm is let down slowly: its force limit drops
/// to `GIVE_WAY_FORCE` and stays there, torque on.
#[test]
fn a_held_arm_that_heats_is_let_down_slowly() {
    let found = [2_035, 3_441, 218, 2_035, 2_478];
    let powered = powered_up(found, |lamp| {
        lamp.servos[Joint::ElbowPitch.index()].position += 4_096.0;
        lamp.heats.push((Duration::from_secs(5), 2, 70));
    });
    let lamp = &powered.lamp;
    assert!(held_with_torque_on(lamp));
    let last_force: Vec<u16> = ARM
        .iter()
        .map(|joint| {
            lamp.registers
                .iter()
                .filter(|(id, address, _)| *id == joint.id() && *address == 48)
                .map(|(_, _, bytes)| u16::from_le_bytes([bytes[0], bytes[1]]))
                .next_back()
                .unwrap_or(0)
        })
        .collect();
    assert_eq!(
        last_force,
        vec![GIVE_WAY_FORCE, GIVE_WAY_FORCE],
        "{:?}",
        lamp.registers
    );
}

/// The product unit's limits (`deploy/product/pai-body.service`).
fn unit_limits() -> Limits {
    Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap()
}

/// Level 1 is today exactly: the unit's limits and stand pace come back
/// unchanged, and 0 (the switch off, nothing said) is level 1. `--speed`
/// keeps its 300 cap, switch on or off; only the energy table goes past it,
/// to `ENERGY_SPEED_CAP`.
#[test]
fn energy_level_one_is_the_unit_exactly() {
    let unit = unit_limits();
    assert_eq!(unit.speed, f32::from(crate::energy::TABLE[0].speed));
    for level in [0, 1, 6] {
        assert_eq!(format!("{:?}", unit.at(level)), format!("{unit:?}"));
        assert_eq!(
            format!("{:?}", Limits::FOLDED.at(level)),
            format!("{:?}", Limits::FOLDED)
        );
    }
    assert_eq!(crate::energy::stand_seconds(6.0, 1), 6.0);
    let lively = unit.at(5);
    assert_eq!((lively.speed, lively.acceleration), (800.0, 4_800.0));
    assert_eq!(lively.stand_roll, 200.0);
    assert_eq!(unit.at(3).stand_roll, 106.0);
    assert_eq!(unit.at(2).stand_roll, unit.stand_roll);
    // Only the speed, its acceleration and the roll standing change.
    assert_eq!(
        format!(
            "{:?}",
            Limits {
                speed: unit.speed,
                acceleration: unit.acceleration,
                stand_roll: unit.stand_roll,
                ..lively
            }
        ),
        format!("{unit:?}")
    );
    let top = crate::energy::TABLE.iter().map(|row| row.speed).max();
    assert_eq!(top, Some(Tuning::ENERGY_SPEED_CAP));
    const { assert!(Tuning::ENERGY_SPEED_CAP <= Tuning::SERVO_SPEED_CAP) };
    let tuning = Tuning {
        reach: [150, 15, 1, 250],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 60,
    };
    assert!(Limits::folded_with(tuning).is_ok());
    assert!(
        Limits::folded_with(Tuning {
            speed: 800,
            ..tuning
        })
        .is_err()
    );
}

/// A held look 480 counts round from 1 s, asked at `level` from the start,
/// and at `later` from 1.2 s: each step's yaw goal.
fn yaw_turned(level: u8, later: u8) -> Vec<(Duration, u16)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(5));
    let time = clock.time.clone();
    let seen = clock.time.clone();
    let mut yaw = Vec::new();
    let limits = Limits {
        yaw: 500.0,
        ..unit_limits()
    };
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let now = time.get();
            Asked {
                held: true,
                aim: (now >= Duration::from_secs(1)).then_some([-480.0, 0.0]),
                energy: if now >= Duration::from_millis(1_200) {
                    later
                } else {
                    level
                },
                ..Asked::default()
            }
        },
        |glimpse| yaw.push((seen.get(), glimpse.goals[2])),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    yaw
}

/// When the yaw goal first lands within 6 counts of the look, from 1 s.
fn landed(yaw: &[(Duration, u16)]) -> Duration {
    let there = i32::from(HOME[2]) - 480;
    yaw.iter()
        .find(|(_, goal)| (i32::from(*goal) - there).abs() <= 6)
        .map(|(at, _)| *at - Duration::from_secs(1))
        .unwrap()
}

/// The fastest the yaw goal moved in one step, counts.
fn fastest(yaw: &[(Duration, u16)]) -> i32 {
    yaw.windows(2)
        .map(|pair| (i32::from(pair[1].1) - i32::from(pair[0].1)).abs())
        .max()
        .unwrap()
}

/// Level 5 turns 480 counts in 1.3 s at most; level 1 and nothing said
/// turn it exactly as each other, slower; a level said mid-turn waits until
/// the pose is still, so a moving joint keeps the speed it started with.
#[test]
fn an_energy_level_turns_faster_and_waits_for_the_lamp_to_settle() {
    let today = yaw_turned(0, 0);
    assert_eq!(yaw_turned(1, 1), today);
    let lively = yaw_turned(5, 5);
    assert!(
        landed(&lively) <= Duration::from_millis(1_300),
        "{:?}",
        landed(&lively)
    );
    assert!(
        landed(&today) > Duration::from_millis(1_700),
        "{:?}",
        landed(&today)
    );
    assert!(fastest(&today) <= 6 && fastest(&lively) > 6);
    // Said at 1.2 s, while turning: the turn ends at today's pace.
    let said_late = yaw_turned(0, 5);
    assert_eq!(landed(&said_late), landed(&today));
    assert!(fastest(&said_late) <= 6);
}

/// #7749: `LEVEL_PATIENCE` is 2 s. A held look 480 counts round from 1 s
/// at 100 counts a second (above 1, under level 2's 425), level 2 sent at
/// 1.2 s: the old level is kept until 2 s after the send, while the head
/// still turns, and level 2 is taken by one step after.
#[test]
fn a_new_energy_level_waits_level_patience_for_a_head_turning_under_its_pace() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(8));
    let time = clock.time.clone();
    let seen = clock.time.clone();
    let mut yaw = Vec::new();
    let limits = Limits {
        yaw: 500.0,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 100,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let send = Duration::from_millis(1_200);
    let patience = Duration::from_secs(2);
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        None,
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let now = time.get();
            Asked {
                held: true,
                aim: (now >= Duration::from_secs(1)).then_some([-480.0, 0.0]),
                energy: if now >= send { 2 } else { 1 },
                ..Asked::default()
            }
        },
        |glimpse| yaw.push((seen.get(), glimpse.goals[2])),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let taken = report
        .energy_levels
        .iter()
        .find(|(_, level)| *level == 2)
        .map(|(at, _)| *at - send);
    assert!(
        taken.is_some_and(|after| (patience..=patience + TICK).contains(&after)),
        "taken {taken:?} after the send"
    );
    // Still turning when it was taken: the head was never still for it.
    assert!(
        Duration::from_secs(1) + landed(&yaw) > send + taken.unwrap(),
        "landed {:?}",
        landed(&yaw)
    );
}

/// the energy level (#6893): off, a step of the follower is the one it
/// always was, to the bit; on, its acceleration changes by at most `JERK`
/// times `acceleration` a second, and it still arrives and settles.
#[test]
fn the_follower_is_as_before_off_and_its_acceleration_slews_under_energy() {
    let limits = Limits::folded_with(Tuning {
        reach: [45, 15, 30, 40],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 50,
    })
    .unwrap();
    let step = TICK.as_secs_f32();
    let (mut at, mut velocity, mut pulled) = (0.0f32, 0.0f32, 0.0f32);
    for _ in 0..200 {
        let gap = 40.0 - at;
        let before = (velocity
            + (FOLLOW * FOLLOW * gap - 2.0 * FOLLOW * velocity)
                .clamp(-limits.acceleration, limits.acceleration)
                * step)
            .clamp(-limits.speed, limits.speed);
        velocity = follow_step(gap, velocity, &mut pulled, &limits, step);
        assert_eq!(velocity.to_bits(), before.to_bits());
        assert_eq!(pulled, 0.0);
        at += velocity * step;
    }
    let energy = Limits {
        energy: true,
        ..limits
    };
    let slew = JERK * energy.acceleration * step;
    let (mut at, mut velocity, mut pulled) = (0.0f32, 0.0f32, 0.0f32);
    let mut most = 0.0f32;
    for tick in 0..400 {
        // A goal 200 counts away, then back, then a small one.
        let goal = match tick {
            0..150 => 200.0,
            150..300 => -50.0,
            _ => -40.0,
        };
        let was = pulled;
        velocity = follow_step(goal - at, velocity, &mut pulled, &energy, step);
        assert!((pulled - was).abs() <= slew + 0.01, "tick {tick}");
        assert!(velocity.abs() <= energy.speed);
        at += velocity * step;
        most = most.max(at);
    }
    assert!((at + 40.0).abs() < 1.0, "{at}");
    assert!(most < 215.0, "{most}");
    // The body's own limits leave it off.
    assert!(!Limits::FOLDED.energy && limits.clip_ceiling().is_none());
    assert_eq!(energy.clip_ceiling(), Some(1_000.0));
}

/// A step of [`listening_at`]: when, the head's and the arm's goals, the stand.
type Listened = (Duration, [u16; 3], [u16; 2], f32);

/// A standing lamp listening from the start for 14 s at an energy `level`
/// (asked from the start), with the lamp changed first: each step's head
/// and arm goals, and the stand.
fn listening_at(level: u8, prepare: impl FnOnce(&mut Lamp)) -> (BodyReport, Vec<Listened>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Listening, 60)),
        move || Asked {
            energy: level,
            ..Asked::default()
        },
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.goals,
                glimpse.arm_goals,
                glimpse.stand,
            ))
        },
    );
    (report, seen)
}

/// The stand pose's shoulder and elbow (`standing`).
const STOOD_ARM: [u16; 2] = [2_650, 2_600];

/// The farthest the head's roll goal went from home over `seen`, counts.
fn rolled(seen: &[Listened]) -> u16 {
    seen.iter()
        .map(|step| step.1[1].abs_diff(HOME[1]))
        .max()
        .unwrap()
}

/// #6893 with #6891: listening, level 1 is today exactly (and as nothing
/// said): the head's roll within its 1 count, the arm at its stand. Level 5
/// tilts the head about 170 counts (0.85 of its 200 standing) and leans the
/// shoulder and the elbow in by 25 and 30.
#[test]
fn listening_at_level_five_tilts_and_leans_in_and_level_one_is_today() {
    let (report, today) = listening_at(0, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(listening_at(1, |_| {}).1, today);
    assert!(rolled(&today) <= 1, "{}", rolled(&today));
    // Stood and listening, before it folds at the end.
    let late = |seen: &[Listened]| {
        seen.iter()
            .rfind(|step| step.0 < Duration::from_secs(12))
            .unwrap()
            .2
    };
    assert_eq!(late(&today), STOOD_ARM);
    let (report, lively) = listening_at(5, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    assert!(
        (160..=175).contains(&rolled(&lively)),
        "{}",
        rolled(&lively)
    );
    let leant = late(&lively);
    assert_eq!(
        [
            i32::from(leant[0]) - i32::from(STOOD_ARM[0]),
            i32::from(leant[1]) - i32::from(STOOD_ARM[1])
        ],
        [-25, -30],
        "{leant:?}"
    );
    // Eased in, never in a leap: three counts a step at most once stood.
    for pair in lively
        .windows(2)
        .filter(|pair| pair[0].3 >= 1.0 && pair[0].0 < Duration::from_secs(12))
    {
        for index in 0..2 {
            assert!(pair[1].2[index].abs_diff(pair[0].2[index]) <= 3, "{pair:?}");
        }
    }
}

/// A standing lamp at an energy `level` listening, at rest for a moment at
/// 7 s, and listening again (its tilt to the other side) until 14 s: when,
/// the head's roll goal, the stand.
fn roll_swapped_at(level: u8) -> Vec<(Duration, u16, f32)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 300,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let now = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let at = now.get();
            let resting = at >= Duration::from_secs(7) && at < Duration::from_millis(7_200);
            Some((
                if resting {
                    Mood::Resting
                } else {
                    Mood::Listening
                },
                60,
            ))
        },
        move || Asked {
            energy: level,
            ..Asked::default()
        },
        |glimpse| seen.push((seen_at.get(), glimpse.goals[1], glimpse.stand)),
    );
    seen
}

/// #6893, row-6893g on lamp-52e6: at level 5 a listening tilt that swaps
/// sides (about 340 counts) is followed no faster than `ROLL_SPEED`, level
/// 1's pace, so the roll servo is not outrun into meeting resistance; level
/// 1 is today exactly, and the rest of the pose keeps the level's speed.
#[test]
fn at_level_five_the_heads_roll_swaps_sides_no_faster_than_level_one() {
    let lively = roll_swapped_at(5);
    let stood: Vec<_> = lively
        .iter()
        .filter(|step| step.2 >= 1.0 && step.0 < Duration::from_secs(13))
        .collect();
    // It does tilt both ways, about 170 counts each.
    for side in [
        stood.iter().map(|step| step.1).max().unwrap() - HOME[1],
        HOME[1] - stood.iter().map(|step| step.1).min().unwrap(),
    ] {
        assert!(side >= 160, "{side}");
    }
    let mut fastest = 0.0f32;
    for pair in stood.windows(2) {
        let seconds = (pair[1].0 - pair[0].0).as_secs_f32();
        let moved = f32::from(pair[1].1.abs_diff(pair[0].1));
        // A count of rounding either side.
        assert!(moved <= ROLL_SPEED * seconds + 2.0, "{pair:?}");
        fastest = fastest.max(moved / seconds);
    }
    assert!(fastest > ROLL_SPEED * 0.8, "{fastest}");
    assert_eq!(roll_swapped_at(1), roll_swapped_at(0));
    // Level 1, for any unit's speed, is its own limits; above it only the
    // roll is held back, and never under the unit's own speed (`--speed`
    // goes no higher than `Tuning::SPEED_CAP`, 300).
    for speed in [120, Tuning::SPEED_CAP] {
        let base = Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap();
        let same = base.for_roll(base);
        assert_eq!(
            [same.speed, same.acceleration],
            [base.speed, base.acceleration]
        );
        let five = base.at(5).for_roll(base);
        assert_eq!(five.speed, f32::from(speed).max(ROLL_SPEED));
        assert_eq!(base.at(5).speed, 800.0);
    }
}

/// When a standing lamp at an energy `level`, idle shifts on, spoken to from
/// one second to seven and then left alone with `--awake-seconds 20`, starts
/// to fold: the first step after its last talk that its stand goes under 1.
fn folds_at(level: u8) -> Duration {
    let (mut lamp, mut clock) = folded(Duration::from_secs(45));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let news = spoken_to(&clock.time);
    let seen_at = clock.time.clone();
    let mut fold = None;
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 20).idling(true).seeded(5)),
        None,
        news,
        move || Asked {
            energy: level,
            ..Asked::default()
        },
        |glimpse| {
            let at = seen_at.get();
            if fold.is_none() && at > Duration::from_secs(8) && glimpse.stand < 1.0 {
                fold = Some(at);
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    fold.expect("it folded")
}

/// #7314, row-7153L2 on lamp-52e6: a livelier character never sits down
/// sooner. At every level the lamp stays up for the whole of
/// `--awake-seconds` after its last talk, as level 1 does.
#[test]
fn at_every_level_the_lamp_folds_no_sooner_than_at_level_one() {
    let today = folds_at(1);
    assert!(today >= Duration::from_millis(26_900), "{today:?}");
    for level in 2..=5 {
        let lively = folds_at(level);
        assert!(
            lively >= today,
            "level {level}: {lively:?} against {today:?}"
        );
    }
}

/// #7314, lamp-52e6 at 16:37:43: the fold was `--awake-seconds 90` after
/// the last Speaking step. At level 5, with `--awake-seconds 90`, spoken to
/// until 7 s and then only at rest, a shift at rest plays inside the window
/// and does not renew it: the lamp stays up until 90 s after its last talk
/// and starts to fold then, not sooner and not 90 s after the shift.
#[test]
fn an_idle_shift_does_not_renew_the_awake_window() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(110));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let news = spoken_to(&clock.time);
    let seen_at = clock.time.clone();
    let mut seen: Vec<(Duration, f32, bool)> = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 90).idling(true).seeded(5)),
        None,
        news,
        || Asked {
            energy: 5,
            ..Asked::default()
        },
        |glimpse| {
            let shifting = glimpse.gesture.is_some_and(idle::is_move_name);
            seen.push((seen_at.get(), glimpse.stand, shifting));
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let last_talk = Duration::from_secs(7);
    let window_ends = last_talk + Duration::from_secs(90);
    // A shift at rest played inside the window, after the talk.
    let shift = seen
        .iter()
        .find(|step| step.2 && step.0 > last_talk)
        .map(|step| step.0)
        .expect("a shift at rest");
    assert!(shift < window_ends - Duration::from_secs(10), "{shift:?}");
    // Up through the window, folding from its end.
    for step in seen
        .iter()
        .filter(|step| step.0 >= Duration::from_secs(12) && step.0 < window_ends - TICK)
    {
        assert_eq!(step.1, 1.0, "{step:?}");
    }
    let fold = seen
        .iter()
        .find(|step| step.0 > last_talk && step.1 < 1.0)
        .map(|step| step.0)
        .expect("it folded");
    assert!(
        fold >= window_ends - TICK && fold <= window_ends + TICK,
        "{fold:?}, shift at {shift:?}"
    );
}

/// What each mood leans toward: speaking and reading `LEAN` at every
/// level, listening only from level 3, resting and thinking never.
#[test]
fn a_moods_lean_follows_the_energy_level_only_while_listening() {
    for level in 0..=6 {
        assert_eq!(mood_lean(Mood::Speaking, level), LEAN);
        assert_eq!(mood_lean(Mood::Reading, level), LEAN);
        assert_eq!(mood_lean(Mood::Resting, level), [0.0; 2]);
        assert_eq!(mood_lean(Mood::Thinking, level), [0.0; 2]);
    }
    for level in [0, 1, 2, 6] {
        assert_eq!(mood_lean(Mood::Listening, level), [0.0; 2]);
    }
    assert_eq!(mood_lean(Mood::Listening, 3), [-10.0, -15.0]);
    assert_eq!(mood_lean(Mood::Listening, 5), [-25.0, -30.0]);
}

/// A hand on the head while it listens at level 5 gives way as ever, and
/// the listening lean is let go while it does: never into a hand.
#[test]
fn a_hand_on_a_listening_lamp_at_level_five_lets_its_lean_go() {
    let ms = Duration::from_millis;
    let (report, seen) = listening_at(5, |lamp| {
        lamp.strains = vec![(ms(9_000), ms(9_200), YAW, 300)];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.eased[2], 1, "{report:?}");
    let at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    assert_eq!(at(ms(8_900)), [2_625, 2_570]);
    let let_go = seen
        .iter()
        .filter(|step| (ms(9_000)..ms(12_000)).contains(&step.0))
        .map(|step| step.2)
        .max()
        .unwrap();
    assert!(
        let_go[0] >= STOOD_ARM[0] - 3 && let_go[1] >= STOOD_ARM[1] - 3,
        "{let_go:?}"
    );
}

/// An arm that strains while it listens at level 5 sits the lamp down as
/// ever: the lean goes with the stand.
#[test]
fn an_arm_straining_at_level_five_still_sits_the_lamp_down() {
    let ms = Duration::from_millis;
    let (report, seen) = listening_at(5, |lamp| {
        lamp.strains = vec![(ms(9_000), ms(14_000), 1, 990)];
    });
    assert!(!report.retreats.is_empty(), "{report:?}");
    assert!(seen.last().unwrap().3 < 1.0, "{:?}", seen.last());
}

/// No `--stand`: nothing to tilt standing, so every level keeps the roll
/// it was given, the body runs, and says so once.
#[test]
fn without_a_stand_every_energy_level_keeps_the_heads_roll_as_given() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(4));
    let mut rolls = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap(),
        Some(HOME),
        None,
        None,
        || Some((Mood::Listening, 60)),
        || Asked {
            energy: 5,
            ..Asked::default()
        },
        |glimpse| rolls.push(glimpse.goals[1].abs_diff(HOME[1])),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(rolls.iter().all(|roll| *roll <= 1), "{rolls:?}");
}

/// Listening on a lamp stood at V1's anti-tip line (the stand pose behind
/// it, as `a_lamp_is_not_stood_up_farther_back_than_v1s_line`): the rule
/// still holds every goal to 22 mm at level 5, and the lean, which would
/// lean it back past that, is cut whole: the arm stays where level 1's is.
#[test]
fn at_v1s_anti_tip_line_a_listening_lean_at_level_five_adds_nothing() {
    let run = |level: u8| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(10));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let pose = [1_900, 2_044, 2_015, 1_800, 2_047];
        let up = Standing::new([2_050, 2_047], pose, 100, 4, 60, [950, 950]).unwrap();
        let mut steps = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits::folded_with(Tuning {
                reach: [150, 15, 1, 250],
                speed: 120,
                servo_speed: 1_000,
                servo_acceleration: 60,
            })
            .unwrap(),
            Some(HOME),
            Some(up),
            None,
            || Some((Mood::Listening, 60)),
            move || Asked {
                energy: level,
                ..Asked::default()
            },
            |glimpse| steps.push((glimpse.goals, glimpse.arm_goals)),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        steps
    };
    let back = |(head, arm): &([u16; 3], [u16; 2])| {
        crate::cog::lean_back_mm([head[2], arm[0], arm[1], head[1], head[0]].map(f32::from))
    };
    let most = |steps: &[([u16; 3], [u16; 2])]| steps.iter().map(back).fold(0.0, f64::max);
    let (today, lively) = (run(1), run(5));
    assert!(most(&lively) <= 22.0, "{}", most(&lively));
    assert!(
        most(&lively) <= most(&today) + 0.05,
        "{} {}",
        most(&lively),
        most(&today)
    );
    // Stood at the line, its arm where level 1's is: the lean is cut whole.
    let arm = |steps: &[([u16; 3], [u16; 2])]| steps[steps.len() - 150].1;
    assert_eq!(arm(&lively), arm(&today));
}

/// Its name alone (`--look-at-name`): a standing lamp at rest, a person
/// heard until 7 s, is spoken to for a moment from 9 s, but at level 5 does
/// not lean in as for a person heard.
#[test]
fn its_name_alone_at_level_five_does_not_lean_it_in() {
    let ms = Duration::from_millis;
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        look_at_name: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let (time, mood_at, seen_at) = (clock.time.clone(), clock.time.clone(), clock.time.clone());
    let mut arm = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            Some(if mood_at.get() < ms(7_000) {
                (Mood::Listening, 60)
            } else {
                (Mood::Resting, 0)
            })
        },
        move || Asked {
            called: (ms(9_000)..ms(9_100)).contains(&time.get()),
            energy: 5,
            ..Asked::default()
        },
        |glimpse| arm.push((seen_at.get(), glimpse.arm_goals)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.calls, 1, "{report:?}");
    let at = |when: Duration| arm.iter().rfind(|step| step.0 < when).unwrap().1;
    // The person heard leant it in; at rest it came back.
    assert_eq!(at(ms(6_900)), [2_625, 2_570]);
    for (when, goals) in arm
        .iter()
        .filter(|step| (ms(8_900)..ms(11_500)).contains(&step.0))
    {
        assert_eq!(*goals, STOOD_ARM, "{when:?}");
    }
}

/// Speaking at `level`, Expression asking `pitch` counts of the head from
/// 8 s to 9.5 s (`None`: nothing): each step's head pitch goal.
fn nodded(level: u8, pitch: Option<f32>) -> Vec<(Duration, u16)> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(12));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits::folded_with(Tuning {
        reach: [150, 15, 1, 250],
        speed: 120,
        servo_speed: 1_000,
        servo_acceleration: 60,
    })
    .unwrap();
    let (time, seen_at) = (clock.time.clone(), clock.time.clone());
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || Asked {
            expression: pitch
                .filter(|_| {
                    (Duration::from_secs(8)..Duration::from_millis(9_500)).contains(&time.get())
                })
                .map(|pitch| [pitch, 0.0, 0.0]),
            energy: level,
            ..Asked::default()
        },
        |glimpse| seen.push((seen_at.get(), glimpse.goals[0])),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    seen
}

/// The farthest Expression's ask took the head's pitch from where it was
/// without it, between 8 s and 10 s.
fn nod_of(level: u8, pitch: f32) -> u16 {
    let (with, without) = (nodded(level, Some(pitch)), nodded(level, None));
    with.iter()
        .zip(&without)
        .filter(|(step, _)| (Duration::from_secs(8)..Duration::from_secs(10)).contains(&step.0))
        .map(|(step, plain)| step.1.abs_diff(plain.1))
        .max()
        .unwrap()
}

/// Speaking, a nod Expression asks is as asked at level 1 (and as nothing
/// said), 1.4 times it at level 5, and never past Expression's reach.
#[test]
fn a_spoken_nod_grows_with_the_energy_level_inside_expressions_reach() {
    assert_eq!(nodded(1, Some(30.0)), nodded(0, Some(30.0)));
    let today = nod_of(0, 30.0);
    assert!((28..=30).contains(&today), "{today}");
    let lively = nod_of(5, 30.0);
    assert!((40..=42).contains(&lively), "{lively}");
    let most = nod_of(5, 55.0);
    assert!(most <= EXPRESSION_REACH[0] as u16 && most >= 58, "{most}");
}

/// A gesture's head roll at `level` with the energy level: a step of
/// 130 counts in 100 ms (1,300 a second, `FASTEST`'s) asked at 8 s while it
/// speaks; each step's head roll goal.
fn rolled_in_a_gesture(level: u8) -> (BodyReport, Vec<u16>) {
    static TILT: Clip = Clip {
        name: "tilt",
        step_ms: 100,
        frames: &[
            [0, 0, 0, 0, 0],
            [0, 130, 0, 0, 0],
            [0, 130, 0, 0, 0],
            [0, 0, 0, 0, 0],
        ],
    };
    let (mut lamp, mut clock) = folded(Duration::from_secs(11));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        energy: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let mut asked = false;
    let mut rolls = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || {
            let due = !asked && time.get() >= Duration::from_secs(8);
            asked |= due;
            Asked {
                gesture: due.then_some(&TILT),
                energy: level,
                ..Asked::default()
            }
        },
        |glimpse| rolls.push(glimpse.goals[1]),
    );
    (report, rolls)
}

/// Level 5 unlocks a gesture's head roll (its `stand_roll` over the unit's
/// 1 count), played no faster than the servo's 1,000 counts a second (20 a
/// 20 ms step); level 1 drops it as today.
#[test]
fn a_gestures_roll_at_level_five_plays_under_the_servos_speed() {
    let (report, today) = rolled_in_a_gesture(1);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    assert!(
        today.iter().all(|roll| roll.abs_diff(HOME[1]) <= 1),
        "{today:?}"
    );
    let (report, lively) = rolled_in_a_gesture(5);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.gestures, 1, "{report:?}");
    let farthest = lively
        .iter()
        .map(|roll| roll.abs_diff(HOME[1]))
        .max()
        .unwrap();
    assert!(farthest >= 120, "{farthest}");
    let fastest = lively
        .windows(2)
        .map(|pair| pair[1].abs_diff(pair[0]))
        .max()
        .unwrap();
    assert!(fastest <= 21, "{fastest}");
}

/// The built-in nod asked at 8 s while it speaks, at `level` with
/// the energy level (#8153): the report and the elbow's goal each step
/// from then on.
fn nodded_at(level: u8) -> (BodyReport, Vec<u16>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(14));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        energy: true,
        ..Limits::folded_with(Tuning {
            reach: [150, 15, 1, 250],
            speed: 120,
            servo_speed: 1_000,
            servo_acceleration: 60,
        })
        .unwrap()
    };
    let time = clock.time.clone();
    let seen = clock.time.clone();
    let mut asked = false;
    let mut elbows = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || {
            let due = !asked && time.get() >= Duration::from_secs(8);
            asked |= due;
            Asked {
                gesture: due.then_some(&crate::clips::NOD),
                energy: level,
                ..Asked::default()
            }
        },
        |glimpse| {
            if seen.get() >= Duration::from_secs(8) {
                elbows.push(glimpse.arm_goals[1]);
            }
        },
    );
    (report, elbows)
}

/// #8153: a built-in clip at level 5 is played 1.6 times its size (the
/// nod's elbow, 212 counts peak to peak as recorded), passed through the
/// anti-tip check as played; at level 1 as recorded.
#[test]
fn a_built_in_clip_at_level_five_plays_larger_than_at_level_one() {
    // Over the 4 s from the ask, before the lamp sits down.
    let span = |goals: &[u16]| {
        let goals = &goals[..200];
        goals.iter().max().unwrap() - goals.iter().min().unwrap()
    };
    let (report, today) = nodded_at(1);
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(report.tipping.refused, 0, "{report:?}");
    let (report, lively) = nodded_at(5);
    assert_eq!(report.gestures, 1, "{report:?}");
    assert_eq!(report.tipping.refused, 0, "{report:?}");
    let (today, lively) = (span(&today), span(&lively));
    assert!((200..=225).contains(&today), "{today}");
    assert!(lively >= today * 3 / 2, "{today} {lively}");
}

/// A gesture only an energy level above 1 starts of itself (`lively`, the
/// voice's fill, a lively skill's run, #6893) is dropped while pai-control
/// holds the body; the same nod not marked plays under the lease, as today.
#[test]
fn a_lively_gesture_is_dropped_under_the_lease_and_a_plain_one_plays() {
    for lively in [true, false] {
        let mut asked = false;
        let (report, fates, _) = skill_run(
            14,
            standing(100, 5),
            gesture_limits(),
            |_| {},
            // Spoken to, it stands; the lease never stands it up itself.
            || Some((Mood::Speaking, 60)),
            move |now| {
                let due = !asked && now >= Duration::from_secs(8);
                asked |= due;
                Asked {
                    held: true,
                    lively: due && lively,
                    gesture: due.then_some(&crate::clips::NOD),
                    ..Asked::default()
                }
            },
        );
        if lively {
            assert_eq!(report.gestures, 0, "{report:?}");
            assert_eq!(fates, [("nod", "dropped: pai-control holds it")]);
        } else {
            assert_eq!(report.gestures, 1, "{report:?} {fates:?}");
        }
    }
}

/// What renews the window around a strain fold in [`strain_rest`].
#[derive(Clone, Copy)]
enum RestScene {
    /// Talk at 0 to 2 s and 60 to 62 s, a 120 s window (Sixth's trace on
    /// #7344), and a new line at 200 s.
    Talk,
    /// pai-control's lease held all run, talk at 0 to 2 s, a 5 s window.
    Lease,
    /// A face in front of it all run, nobody speaking.
    Company,
}

/// #7344: standing, the shoulder reads 990 from 30 s to 31 s and the lamp
/// sits down for the load, under the strain guard with
/// the rest's cooling as `rest_cools` says. When it was seen and
/// how far it stood, each step, to 240 s.
fn strain_rest(rest_cools: bool, scene: RestScene) -> (BodyReport, Vec<(Duration, f32)>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(240));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.strains = vec![(Duration::from_secs(30), Duration::from_secs(31), 1, 990)];
    let heard = clock.time.clone();
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut last = Duration::ZERO;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: Some(StrainGuard {
                load: StrainGuard::LOAD,
                seconds: StrainGuard::SECONDS,
                cools: false,
                rest_cools,
            }),
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(
            100,
            if matches!(scene, RestScene::Talk) {
                120
            } else {
                5
            },
        )),
        Some(Looking::new([342, 200], [250, 120]).unwrap()),
        move || {
            let at = heard.get().as_secs();
            let talk = match scene {
                RestScene::Talk => matches!(at, 0..2 | 60..62 | 200..202),
                RestScene::Lease => at < 2,
                RestScene::Company => false,
            };
            Some(if talk {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            })
        },
        move || {
            let now = time.get();
            let face = matches!(scene, RestScene::Company)
                && now.saturating_sub(last) >= Duration::from_millis(150);
            if face {
                last = now;
            }
            Asked {
                held: matches!(scene, RestScene::Lease),
                seen: face.then_some(Seen {
                    face: Some(crate::gaze::Sight {
                        x: 0.0,
                        y: 0.0,
                        size: 0.2,
                        turned: 0.0,
                    }),
                }),
                ..Asked::default()
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.stand)),
    );
    (report, seen)
}

/// Whether it stood fully at any step inside `from..to` seconds.
fn stood_within(seen: &[(Duration, f32)], from: u64, to: u64) -> bool {
    seen.iter().any(|(at, stand)| {
        (Duration::from_secs(from)..Duration::from_secs(to)).contains(at) && *stand > 0.99
    })
}

/// Whether it was folded at every step inside `from..to` seconds.
fn folded_within(seen: &[(Duration, f32)], from: u64, to: u64) -> bool {
    let steps: Vec<_> = seen
        .iter()
        .filter(|(at, _)| (Duration::from_secs(from)..Duration::from_secs(to)).contains(at))
        .collect();
    !steps.is_empty() && steps.iter().all(|(_, stand)| *stand == 0.0)
}

/// Sixth's trace on #7344: talked to at 0 s, it sits down for the load at
/// 30 s and, with the talk's window still open, stands again at about 91 s
/// with nobody asking. With the rest's cooling the rest ends
/// folded: a line in its minute (60 s) is not taken, the window running out
/// on its own is not either, and the next new line (200 s) stands it.
#[test]
fn a_lamp_folded_for_a_strain_stays_down_on_an_old_talk_window_until_a_new_line() {
    let (report, seen) = strain_rest(false, RestScene::Talk);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(
        stood_within(&seen, 90, 125),
        "off: up again on the old window"
    );

    let (report, seen) = strain_rest(true, RestScene::Talk);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(folded_within(&seen, 36, 200), "on: rests folded");
    assert!(stood_within(&seen, 200, 215), "on: a new line stands it");
}

/// The lease's branch renews the window of a lamp up while it is held:
/// held through a sit-down, off it stands again after the minute; on it
/// stays down, as a hold alone never stands a folded lamp.
#[test]
fn a_lamp_folded_for_a_strain_under_a_held_lease_stays_down() {
    let (_, seen) = strain_rest(false, RestScene::Lease);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(
        stood_within(&seen, 90, 125),
        "off: up again under the lease"
    );
    let (_, seen) = strain_rest(true, RestScene::Lease);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(folded_within(&seen, 36, 240), "on: rests folded");
}

/// The company branch renews the window of a lamp with a face in front of
/// it: someone in the room is never an ask.
#[test]
fn a_lamp_folded_for_a_strain_with_someone_in_front_of_it_stays_down() {
    let (_, seen) = strain_rest(false, RestScene::Company);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(stood_within(&seen, 90, 125), "off: up again for the face");
    let (_, seen) = strain_rest(true, RestScene::Company);
    assert!(stood_within(&seen, 10, 30), "stood first");
    assert!(folded_within(&seen, 36, 240), "on: rests folded");
}

/// #7344, the first builder's rule: a lamp that sat down hot cools first,
/// then a person. The elbow reads 70 from about 8 s and sits it down (down
/// by 15 s), then cools from 12 s to 45 at 29 s (under 50 from 25 s). With
/// a 600 s window from talk at 0 s, off it stands again after its minute;
/// on, a line at 120 s, still in its five cool minutes, leaves it down, and
/// a line at 340 s, after them, stands it.
#[test]
fn a_lamp_folded_hot_stays_down_until_cool_and_then_a_new_line() {
    let run = |rest_cools: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(360));
        lamp.arm_moves = true;
        lamp.overload_clears = 3;
        lamp.heats = (53..=70u8)
            .zip(0u64..)
            .map(|(to, n)| (Duration::from_millis(6_000 + 100 * n), 2, to))
            .chain(
                (45..=62u8)
                    .rev()
                    .zip(0u64..)
                    .map(|(to, n)| (Duration::from_secs(12 + n), 2, to)),
            )
            .collect();
        let heard = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                strain_guard: Some(StrainGuard {
                    load: StrainGuard::LOAD,
                    seconds: StrainGuard::SECONDS,
                    cools: false,
                    rest_cools,
                }),
                ..Limits::FOLDED
            },
            Some(HOME),
            Some(standing(100, 600)),
            None,
            move || {
                Some(
                    if matches!(heard.get().as_secs(), 0..2 | 120..122 | 340..342) {
                        (Mood::Listening, 100)
                    } else {
                        (Mood::Resting, 0)
                    },
                )
            },
            Asked::default,
            |glimpse| seen.push((seen_at.get(), glimpse.stand)),
        );
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert!(
            report.retreats.len() == 1 && report.retreats[0].contains("elbow_pitch at 70"),
            "{:?}",
            report.retreats
        );
        seen
    };
    let seen = run(false);
    assert!(
        stood_within(&seen, 60, 120),
        "off: up again after its minute"
    );
    let seen = run(true);
    assert!(folded_within(&seen, 15, 340), "on: down while it cools");
    assert!(
        stood_within(&seen, 340, 355),
        "on: cool, a new line stands it"
    );
}

/// The Reviewer-lead's HOLD on #8678: a lamp kept down, here folded hot
/// under `rest_cools` (down by 15 s, waiting to cool and for a person),
/// that then thinks a long make from 40 s to 110 s moves nothing for the
/// wander and keeps no joint awake for it: the pose wants each head joint
/// where it is, and the head and the base stay put.
#[test]
fn a_kept_down_lamps_long_thinking_moves_nothing() {
    let (mut lamp, mut clock) = folded(Duration::from_secs(120));
    lamp.arm_moves = true;
    lamp.overload_clears = 3;
    // The elbow warms a degree each 0.1 s to one over the body's heat stop
    // (46 to 63 under a stop of 62; #8828 moved the stop to 69 on pai-voice
    // and lifted its own such climbs to 53 to 70), then cools a degree a
    // second from 62.
    let stop = Standing::TEMPERATURE;
    lamp.heats = (stop - 16..=stop + 1)
        .zip(0u64..)
        .map(|(to, n)| (Duration::from_millis(6_000 + 100 * n), 2, to))
        .chain(
            (45..=62u8)
                .rev()
                .zip(0u64..)
                .map(|(to, n)| (Duration::from_secs(12 + n), 2, to)),
        )
        .collect();
    let heard = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            strain_guard: Some(StrainGuard {
                load: StrainGuard::LOAD,
                seconds: StrainGuard::SECONDS,
                cools: false,
                rest_cools: true,
            }),
            ..Limits::FOLDED
        },
        Some(HOME),
        Some(standing(100, 600)),
        None,
        move || {
            Some(match heard.get().as_secs() {
                0..2 => (Mood::Listening, 100),
                40..110 => (Mood::Thinking, 0),
                _ => (Mood::Resting, 0),
            })
        },
        Asked::default,
        |glimpse| seen.push((seen_at.get(), *glimpse)),
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.retreats.len(), 1, "{:?}", report.retreats);
    // Past the deep pose (40 s + 4.8 s) to the end of the thinking, kept
    // down at every step.
    let thinking: Vec<&Glimpse> = seen
        .iter()
        .filter(|(at, glimpse)| {
            glimpse.mood == Mood::Thinking
                && (Duration::from_secs(46)..Duration::from_secs(110)).contains(at)
        })
        .map(|(_, glimpse)| glimpse)
        .collect();
    assert!(thinking.len() > 2_500, "{}", thinking.len());
    assert!(
        thinking
            .iter()
            .all(|glimpse| glimpse.stand == 0.0 && glimpse.rest_waits.is_some()),
        "kept down throughout"
    );
    for what in ["wanted", "goal", "position"] {
        let of = |glimpse: &Glimpse| match what {
            "wanted" => glimpse.wanted,
            "goal" => glimpse.goals,
            _ => glimpse.positions,
        };
        for index in 0..3 {
            let low = thinking.iter().map(|g| of(g)[index]).min().unwrap();
            let high = thinking.iter().map(|g| of(g)[index]).max().unwrap();
            assert!(
                high - low <= 2,
                "joint {index}'s {what} moved: {low} to {high}"
            );
        }
    }
}

/// #7749: the level asked at `at`, alternating 5 and 2 every 7 s.
fn level_every_seven(at: Duration) -> u8 {
    if (at.as_secs() / 7).is_multiple_of(2) {
        5
    } else {
        2
    }
}

/// #7749: someone there, a new level sent every 7 s for 8 min, shifts at
/// rest playing: each send is taken within 5 s, a shift found playing
/// eased to rest for it; and no shift begins while a level waits.
#[test]
fn a_new_energy_level_ends_a_shift_at_rest_and_is_taken_within_five_seconds() {
    let (report, shifts, folding, _, _) = at_rest_with(
        true,
        true,
        8,
        |at| Asked {
            present: true,
            quiet: false,
            energy: level_every_seven(at),
            ..Asked::default()
        },
        None,
        None,
    );
    assert_eq!(folding, None);
    let sends: Vec<Duration> = (2..68).map(|k| Duration::from_secs(7 * k)).collect();
    // Some sends found a shift playing, so the shift's end is what is tried.
    assert!(
        sends
            .iter()
            .any(|send| shifts.iter().any(|(from, to, _)| from < send && send < to)),
        "{shifts:?}"
    );
    for send in sends {
        let wanted = level_every_seven(send);
        let taken = report
            .energy_levels
            .iter()
            .find(|(at, level)| *at >= send && *level == wanted)
            .map(|(at, _)| *at);
        assert!(
            taken.is_some_and(|at| at - send <= Duration::from_secs(5)),
            "sent {send:?}: taken {taken:?}, {shifts:?}"
        );
        let taken = taken.unwrap();
        assert!(
            !shifts
                .iter()
                .any(|(from, _, _)| send <= *from && *from < taken),
            "sent {send:?}, taken {taken:?}: a shift began while it waited, {shifts:?}"
        );
    }
}

/// #7749: a nod asked at 1 s and a new level sent at 1.3 s: the nod plays
/// to its end step for step as with no level sent, and the level is taken
/// only after it.
#[test]
fn a_new_energy_level_never_cuts_a_gesture_asked_of_it() {
    let nod = |later: u8| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(14));
        // An arm that moves, or it never stands to nod (as `skill_run`).
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let seen = clock.time.clone();
        let asked_once = std::cell::Cell::new(false);
        let mut gestures = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            gesture_limits(),
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Speaking, 60)),
            move || {
                let now = time.get();
                let ask = now >= Duration::from_secs(1) && !asked_once.replace(true);
                Asked {
                    gesture: ask.then_some(&crate::clips::NOD),
                    energy: if now >= Duration::from_millis(1_300) {
                        later
                    } else {
                        1
                    },
                    ..Asked::default()
                }
            },
            |glimpse| gestures.push((seen.get(), glimpse.gesture)),
        );
        let nodding: Vec<Duration> = gestures
            .iter()
            .filter(|(_, name)| *name == Some("nod"))
            .map(|(at, _)| *at)
            .collect();
        (report, nodding)
    };
    let (_, alone) = nod(1);
    let (report, sent) = nod(3);
    assert!(!alone.is_empty());
    assert_eq!(sent, alone);
    let taken = report
        .energy_levels
        .iter()
        .find(|(_, level)| *level == 3)
        .map(|(at, _)| *at);
    assert!(
        taken.is_some_and(|at| at > *sent.last().unwrap()),
        "{taken:?} {sent:?}"
    );
}

/// #7749 (the first builder's 02:14): a shift at rest eased out for a new
/// level only slows. From a hold and mid-motion, `settle` (its arm at the
/// 1.2 sag of presence) and `look_up`: no joint moves more a
/// step than the clip's own pace or the speed it had, and it is home
/// within 4 s, so with energy_in's 1 s read a level lands within 5 s.
#[test]
fn a_shift_eased_out_for_a_new_level_never_speeds_up() {
    let step_us = TICK.as_micros() as u64;
    for clip in [&crate::clips::SETTLE, &crate::clips::LOOK_UP] {
        let scale = |offsets: [f32; 5]| -> [f32; 5] {
            std::array::from_fn(|index| {
                if clip.name == "settle" && index >= 3 {
                    offsets[index] * 1.2
                } else {
                    offsets[index]
                }
            })
        };
        let pace = clip.pace(TICK);
        let ticks = clip.duration_us() / step_us;
        let peak = (0..ticks)
            .max_by_key(|&k| {
                let at = clip.at(k * step_us).unwrap();
                at.iter().map(|value| value.abs() as u32).sum::<u32>()
            })
            .unwrap();
        // Held at its peak (still), and a sixth of the way through (moving).
        for k in [peak, ticks / 6] {
            let from = scale(clip.at(k * step_us).unwrap());
            let speed: [f32; 5] = if k == peak {
                [0.0; 5]
            } else {
                let next = scale(clip.at((k + 1) * step_us).unwrap());
                std::array::from_fn(|index| next[index] - from[index])
            };
            assert!(
                k == peak || speed.iter().any(|v| *v != 0.0),
                "{}",
                clip.name
            );
            let cap: [f32; 5] = std::array::from_fn(|index| pace[index].max(speed[index].abs()));
            let mut at = from;
            let mut steps = 0u32;
            loop {
                steps += 1;
                let before = at;
                let done = ease_out_step(&mut at, steps, from, speed, cap);
                for index in 0..5 {
                    let moved = (at[index] - before[index]).abs();
                    assert!(
                        moved <= cap[index].max(EASE_LEAST) + 1e-3
                            || (done && before[index].abs() < 0.5),
                        "{} from step {k}: joint {index} moved {moved} at step {steps}, cap {}",
                        clip.name,
                        cap[index]
                    );
                }
                if done {
                    break;
                }
                assert!(steps < 200, "{} from step {k}: not home in 4 s", clip.name);
            }
            assert_eq!(at, [0.0; 5]);
        }
    }
}

/// #7689 (b): kept still for someone (`quiet`, the voice's care hold), a
/// standing lamp spoken to plays a plain nod and holds every other gesture,
/// said only `held`: a laugh, a lively nod, and a paired computer's or an
/// app's (`replace`, from pai-control). Without it, each plays as before.
#[test]
fn kept_still_for_someone_it_only_nods_and_says_held() {
    for (quiet, clip, lively, replace) in [
        (true, &crate::clips::NOD, false, false),
        (true, &crate::clips::LAUGH, false, false),
        (true, &crate::clips::NOD, true, false),
        (true, &crate::clips::GREETING, false, true),
        (false, &crate::clips::LAUGH, false, false),
        (false, &crate::clips::NOD, true, false),
    ] {
        let mut asked = false;
        let (report, fates, _) = skill_run(
            14,
            standing(100, 5),
            gesture_limits(),
            |_| {},
            || Some((Mood::Speaking, 60)),
            move |now| {
                let due = !asked && now >= Duration::from_secs(8);
                asked |= due;
                Asked {
                    quiet,
                    lively: due && lively,
                    replace: due && replace,
                    gesture: due.then_some(clip),
                    ..Asked::default()
                }
            },
        );
        let held = quiet && (lively || clip.name != "nod");
        if held {
            assert_eq!(report.gestures, 0, "{} {report:?}", clip.name);
            assert_eq!(fates, [(clip.name, crate::body::QUIET_HELD)]);
            assert!(!QUIET_HELD.contains("harm") && !QUIET_HELD.contains("care"));
        } else if !replace {
            assert_eq!(report.gestures, 1, "{} {report:?} {fates:?}", clip.name);
        }
    }
}

/// #7689 (b): kept still for someone, a lamp at rest makes no shift at
/// all; the same run without it shifts.
#[test]
fn kept_still_for_someone_it_does_not_shift_at_rest() {
    let (free, free_shifts) = shifts_at_rest(
        true,
        10,
        Mood::Resting,
        100,
        None,
        Some(|_| Asked::default()),
    );
    assert!(free.idles > 0 && !free_shifts.is_empty(), "{free:?}");
    let (still, still_shifts) = shifts_at_rest(
        true,
        10,
        Mood::Resting,
        100,
        None,
        Some(|_| Asked {
            quiet: true,
            ..Asked::default()
        }),
    );
    assert_eq!(
        (still.idles, still_shifts.len()),
        (0, 0),
        "{still_shifts:?}"
    );
}

/// #7689 (b), Twelve's 2 on #8408: a skill's gesture under way when the
/// lamp begins to keep still ends at once, eased out, said `held`.
#[test]
fn a_gesture_under_way_ends_as_the_lamp_begins_to_keep_still() {
    let mut asked = false;
    let (report, fates, _) = skill_run(
        14,
        standing(100, 5),
        gesture_limits(),
        |_| {},
        || Some((Mood::Speaking, 60)),
        move |now| {
            let due = !asked && now >= Duration::from_secs(8);
            asked |= due;
            Asked {
                quiet: now >= Duration::from_millis(8_500),
                gesture: due.then_some(&crate::clips::LAUGH),
                ..Asked::default()
            }
        },
    );
    assert_eq!(report.gestures, 1, "{report:?}");
    assert!(
        fates.contains(&("laugh", crate::body::QUIET_HELD)),
        "{fates:?}"
    );
}

/// #7513, a reach map that only says: with the lamp's map given, a standing lamp writes exactly the goals it writes without it (the
/// shadow only says), and it reaches the full height where the shadow judges.
#[test]
fn the_reach_map_shadow_changes_no_goal() {
    let map: &'static crate::reach_map::ReachMap = Box::leak(Box::new(
        crate::reach_map::ReachMap::parse(include_str!("../../fixtures/reach-map-4ace.json"))
            .unwrap(),
    ));
    let run_with = |reach_map: Option<&'static crate::reach_map::ReachMap>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(25));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let seen_at = clock.time.clone();
        let mut seen: Vec<(Duration, f32, [u16; 3])> = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                reach_map,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Listening, 100)),
            Asked::default,
            |glimpse| seen.push((seen_at.get(), glimpse.stand, glimpse.goals)),
        );
        seen
    };
    let without = run_with(None);
    let with = run_with(Some(map));
    assert!(
        with.iter().any(|step| step.1 >= 1.0),
        "the lamp never stood at full height"
    );
    assert_eq!(with, without, "the shadow changed a goal");
}

/// A map of one run for every shoulder and elbow: the head's pitch may be `run` (counts), 48 in from each end under the shadow's margin.
fn flat_map(run: (f64, f64)) -> &'static crate::reach_map::ReachMap {
    let axis = |from: f64, step: f64, count: usize| -> Vec<f64> {
        (0..count).map(|k| from + step * k as f64).collect()
    };
    let (shoulder, elbow, pitch) = (
        axis(2_400.0, 100.0, 7),
        axis(2_400.0, 100.0, 7),
        axis(1_500.0, 50.0, 31),
    );
    let row: Vec<Vec<Vec<(f64, f64)>>> = (0..shoulder.len())
        .map(|_| (0..elbow.len()).map(|_| vec![run]).collect())
        .collect();
    let text = serde_json::json!({
        "axes": {"shoulder": shoulder, "elbow": elbow, "pitch": pitch},
        "safe_pitch_runs": row,
    })
    .to_string();
    Box::leak(Box::new(crate::reach_map::ReachMap::parse(&text).unwrap()))
}

/// #7513, a holding reach map: a held look down past the map's edge is held at the edge the map
/// says, 48 counts in; the same run without the refusing mode, or with the map in shadow, goes past it.
#[test]
fn the_reach_map_on_holds_a_look_at_the_maps_edge_and_the_shadow_does_not() {
    // `goals` of a standing lamp: its rest before the look (at 11 s) and the highest (most down) goal it ever writes at full height.
    let run = |reach_map: Option<&'static crate::reach_map::ReachMap>, refuse: bool| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(25));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen: Vec<(Duration, f32, u16)> = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                reach_map,
                reach_refuse: refuse,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Listening, 100)),
            move || {
                let looking = time.get() >= Duration::from_secs(12);
                let steps = ((time.get().as_millis() as f32 - 12_000.0) / 200.0).floor() + 1.0;
                Asked {
                    held: looking,
                    // 40 counts down from home, a held look: past the map's edge below.
                    aim: looking.then(|| [0.0, (steps * 11.4).min(40.0)]),
                    aim_from_home: looking,
                    ..Asked::default()
                }
            },
            |glimpse| seen.push((seen_at.get(), glimpse.stand, glimpse.goals[0])),
        );
        let rest = seen
            .iter()
            .rfind(|s| s.0 < Duration::from_secs(11) && s.1 >= 1.0)
            .map(|s| s.2)
            .expect("the lamp stands before the look");
        (
            rest,
            seen.iter()
                .filter(|s| s.1 >= 1.0)
                .map(|s| s.2)
                .max()
                .unwrap(),
        )
    };
    let (rest, without) = run(None, false);
    // The map's run ends 68 counts below the rest, so its edge less the 48 count margin is 20 below the rest: inside at rest.
    let high = f64::from(rest) + 68.0;
    let map = flat_map((1_500.0, high));
    let edge = (high - 48.0) as u16;
    let (_, shadow) = run(Some(map), false);
    let (_, refused) = run(Some(map), true);
    assert!(
        without > edge + 20,
        "the look never went past the edge without the map: {without} against {edge}"
    );
    assert_eq!(shadow, without, "the shadow changed a goal");
    assert!(
        refused <= edge + 1,
        "the refusing mode let the head to {refused}, the edge is {edge}"
    );
    assert!(
        refused + 12 >= edge,
        "the refusing mode held the head far inside the edge: {refused} against {edge}"
    );
}

/// #8928's must-fix 1: with a holding reach map and a map whose edge sits just past where the lamp stands, a safety move (the
/// owner's pause folding a standing lamp, a stop from the head) and a hand held on the head play exactly as with no map: not one goal
/// differs, whatever the map says of the poses on the way.
#[test]
fn the_reach_map_on_never_holds_a_pause_fold_a_stop_or_a_hand() {
    // A map whose pitch run ends 30 counts below the stand's pitch: inside at rest, the 48 count margin puts the stand just outside.
    let tight = flat_map((1_500.0, f64::from(HOME[0]) + 10.0));
    let goals_of = |reach_map: Option<&'static crate::reach_map::ReachMap>, what: u8| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(34));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen: Vec<(Duration, [u16; 3], [u16; 2])> = Vec::new();
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                reach_map,
                reach_refuse: true,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Resting, 0)),
            move || {
                let now = time.get();
                let late = now >= Duration::from_secs(14);
                Asked {
                    // 0: the owner's pause at 14 s (folds the standing lamp); 1: the lamp asked to stop standing at 14 s; 2: a hand
                    // held on the head from 14 s (`--hold-from`).
                    paused: what == 0 && late,
                    stand_share: (what == 1 && late).then_some(0.0),
                    held_by_test: what == 2 && late,
                    ..Asked::default()
                }
            },
            |glimpse| seen.push((seen_at.get(), glimpse.goals, glimpse.arm_goals)),
        );
        assert!(
            seen.iter().any(|step| step.0 > Duration::from_secs(15)),
            "{what}: the run ended early: {report:?}"
        );
        seen
    };
    for what in 0..3u8 {
        let off = goals_of(None, what);
        let on = goals_of(Some(tight), what);
        assert_eq!(
            on.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>(),
            off.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>(),
            "case {what}: the map held something it must not"
        );
    }
}

/// Seventh's P2 on #9088: with a holding reach map and a map that holds nothing (every pose inside), a nod on a standing
/// lamp leaves each step's wanted (`Glimpse::wanted`, what a hand's hold and the arrival judge against) and goals exactly as with
/// no map. Before, the map's step wrote the pitch's goal (the wanted plus the nod's offset) to the wanted at every step.
#[test]
fn the_reach_map_on_inside_the_map_leaves_a_gestures_wanted_as_without_the_map() {
    let wide = flat_map((1_500.0, 3_000.0));
    let steps_of = |reach_map: Option<&'static crate::reach_map::ReachMap>| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(16));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let mut asked = false;
        let mut seen: Vec<([u16; 3], [u16; 3], Option<&'static str>)> = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                reach_map,
                reach_refuse: true,
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Speaking, 60)),
            move || {
                let due = !asked && time.get() >= Duration::from_secs(10);
                asked |= due;
                Asked {
                    gesture: due.then_some(&crate::clips::NOD),
                    ..Asked::default()
                }
            },
            |glimpse| seen.push((glimpse.wanted, glimpse.goals, glimpse.gesture)),
        );
        seen
    };
    let off = steps_of(None);
    let on = steps_of(Some(wide));
    assert!(
        off.iter()
            .any(|s| s.2 == Some("nod") && s.1[0].abs_diff(s.0[0]) >= 10),
        "the nod never laid an offset on the pitch: the test proves nothing"
    );
    assert_eq!(
        on, off,
        "the map, holding nothing, changed a step's wanted or goals"
    );
}

/// #8939's honest limit, a guard's sit-down with a holding reach map: a held look down past the map's edge is held at the
/// edge; the strain guard (a long strain of the elbow) or the heat guard (the elbow at 70) then sits the lamp down. A sit-down is a
/// safety move, so the map lets go of the head at once. It lets go eased: the head's pitch never steps farther in one step than
/// the same run takes without the map. Before, the held goal went the whole way past the edge in one step (114 counts, at full
/// height) as the sit-down began.
#[test]
fn a_guards_sit_down_during_a_reach_map_hold_lets_the_head_go_no_faster_than_without_the_map() {
    // Each step's time, stand, pitch goal and retreats, for a held look from 12 s and the guard's case: 0 a long strain of the
    // elbow from 13 s (sits down at about 23 s), 1 the elbow warming to 70 from 14 s.
    let run = |reach_map: Option<&'static crate::reach_map::ReachMap>, case: u8| {
        let (mut lamp, mut clock) = folded(Duration::from_secs(30));
        lamp.arm_moves = true;
        lamp.overload_clears = 3;
        if case == 0 {
            lamp.strains = vec![(Duration::from_secs(13), Duration::from_secs(40), 2, 500)];
        } else {
            lamp.heats = warms(Duration::from_secs(14)).collect();
        }
        let time = clock.time.clone();
        let seen_at = clock.time.clone();
        let mut seen: Vec<(Duration, f32, u16, u16)> = Vec::new();
        run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                reach_map,
                reach_refuse: true,
                strain_guard: Some(StrainGuard {
                    load: 450,
                    seconds: 10,
                    cools: false,
                    rest_cools: false,
                }),
                ..gesture_limits()
            },
            Some(HOME),
            Some(standing(100, 60)),
            None,
            || Some((Mood::Listening, 100)),
            move || {
                let looking = time.get() >= Duration::from_secs(12);
                let steps = ((time.get().as_millis() as f32 - 12_000.0) / 200.0).floor() + 1.0;
                Asked {
                    held: looking,
                    // 40 counts down from home, a held look: past the map's edge below.
                    aim: looking.then(|| [0.0, (steps * 11.4).min(40.0)]),
                    aim_from_home: looking,
                    ..Asked::default()
                }
            },
            |glimpse| {
                seen.push((
                    seen_at.get(),
                    glimpse.stand,
                    glimpse.goals[0],
                    glimpse.retreats,
                ))
            },
        );
        seen
    };
    // The largest step of the pitch's goal from the look on, and the most down goal at full height before the sit-down.
    let steps = |seen: &[(Duration, f32, u16, u16)]| {
        let from = seen
            .iter()
            .position(|s| s.0 >= Duration::from_secs(12))
            .expect("the look began");
        let largest = seen[from..]
            .windows(2)
            .map(|pair| pair[1].2.abs_diff(pair[0].2))
            .max()
            .unwrap();
        let held = seen
            .iter()
            .filter(|s| s.1 >= 1.0 && s.3 == 0)
            .map(|s| s.2)
            .max()
            .unwrap();
        (largest, held)
    };
    for case in 0..2u8 {
        let without = run(None, case);
        assert!(
            without.iter().any(|s| s.3 > 0),
            "case {case}: the guard never sat the lamp down"
        );
        let rest = without
            .iter()
            .rfind(|s| s.0 < Duration::from_secs(11) && s.1 >= 1.0)
            .map(|s| s.2)
            .expect("the lamp stands before the look");
        // The map's run ends 68 counts below the rest, so its edge less the 48 count margin is 20 below the rest.
        let high = f64::from(rest) + 68.0;
        let map = flat_map((1_500.0, high));
        let edge = (high - 48.0) as u16;
        let with = run(Some(map), case);
        let (largest_without, went_without) = steps(&without);
        let (largest_with, held_with) = steps(&with);
        assert!(
            went_without > edge + 20 && held_with <= edge + 1,
            "case {case}: the map did not hold the look at its edge ({held_with}, edge {edge}, without {went_without})"
        );
        assert!(
            with.iter().any(|s| s.3 > 0),
            "case {case}: the guard never sat the lamp down with the map"
        );
        assert!(
            largest_with <= largest_without.max(u16::from(GESTURE_STEP[0] as u8)),
            "case {case}: the head's pitch stepped {largest_with} counts in one step with the map, {largest_without} without"
        );
    }
}

/// The one place the reach map's hold lets go (`reach_release`): each of the pitch, shoulder and elbow goes from where it was last
/// written by at most a clip's own step toward its goal, a joint a hand or a stall holds takes its goal as asked, and it says
/// whether some joint is still short.
#[test]
fn the_reach_maps_hold_lets_go_a_clips_step_at_a_time_and_never_holds_a_joint_in_a_hand() {
    // The pitch 114 counts down (a sit-down after a hold at the edge), the shoulder 30 up, the elbow 5 down.
    let (mut pitch, mut arm) = (1_974u16, [2_680u16, 2_595]);
    assert!(reach_release(
        &mut pitch,
        &mut arm,
        1_860,
        [2_650, 2_600],
        [true; 3]
    ));
    assert_eq!((pitch, arm), (1_884, [2_671, 2_595]));
    // Within a step of every goal: as asked, and nothing short.
    let (mut pitch, mut arm) = (1_880u16, [2_660u16, 2_590]);
    assert!(!reach_release(
        &mut pitch,
        &mut arm,
        1_860,
        [2_650, 2_600],
        [true; 3]
    ));
    assert_eq!((pitch, arm), (1_880, [2_660, 2_590]));
    // A pitch in a hand goes where it is asked at once; the arm still eases.
    let (mut pitch, mut arm) = (1_974u16, [2_680u16, 2_600]);
    assert!(reach_release(
        &mut pitch,
        &mut arm,
        1_860,
        [2_650, 2_600],
        [false, true, true]
    ));
    assert_eq!((pitch, arm), (1_974, [2_671, 2_600]));
    // Up as well as down.
    let (mut pitch, mut arm) = (1_700u16, [2_600u16, 2_600]);
    assert!(reach_release(
        &mut pitch,
        &mut arm,
        1_860,
        [2_650, 2_600],
        [true; 3]
    ));
    assert_eq!((pitch, arm), (1_836, [2_629, 2_600]));
}

/// A holder's pose and look on a lamp on the app's reach (`Limits::app_reach`, lamp-75c9's servo ranges), or not:
/// held and standing, the arm and the head's pitch where the holder asks, from 12 s to 20 s. Each step: when, the
/// arm's goals, the head's goals.
fn held_pose_run(
    app: bool,
    pose: Option<[f32; 3]>,
    aim: Option<[f32; 2]>,
) -> Vec<(Duration, [u16; 2], [u16; 3])> {
    let (mut lamp, mut clock) = folded(Duration::from_secs(30));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    if app {
        for (servo, range) in lamp.servos.iter_mut().zip(PAI_75C9_RANGES) {
            servo.range = range;
        }
    }
    let limits = Limits {
        own_ranges: app,
        app_reach: app,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Speaking, 60)),
        move || {
            let at = time.get();
            let asking = at >= Duration::from_secs(12) && at < Duration::from_secs(20);
            Asked {
                held: true,
                pose: pose.filter(|_| asking),
                aim: aim.filter(|_| asking),
                ..Asked::default()
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.arm_goals, glimpse.goals)),
    );
    seen
}

/// On the app's reach (#8983, the person 30 Nov: "yes, all pls"), a holder's pose takes the arm past its stand, as
/// a computer's move may: the shoulder 60 degrees from the fold (2_050 + 683 = 2_733, the stand at 2_650) is where it
/// goes, inside the app's window (90% of the arm window's room above the stand, 378 counts). Off, the stand holds it
/// (`a_held_standing_lamp_takes_its_holders_pose_inside_the_arms_window`).
#[test]
fn on_the_app_reach_a_holders_pose_takes_the_arm_past_its_stand() {
    let at19 = |seen: &[(Duration, [u16; 2], [u16; 3])]| {
        seen.iter()
            .rfind(|step| step.0 < Duration::from_secs(19))
            .unwrap()
            .1
    };
    let wide = at19(&held_pose_run(true, Some([0.0, 60.0, 20.0]), None));
    assert!(wide[0].abs_diff(2_733) <= 3, "{wide:?}");
    let cut = at19(&held_pose_run(false, Some([0.0, 60.0, 20.0]), None));
    assert_eq!(cut[0], 2_650, "{cut:?}");
    // Past the app's window too (90 degrees: 3_074, the window's top 3_028): held at the window's edge.
    let past = at19(&held_pose_run(true, Some([0.0, 90.0, 20.0]), None));
    assert!(past[0] <= 3_028 && past[0] >= 3_020, "{past:?}");
}

/// On the app's reach, a holder's look pitches the head as far as the app's reach of the pitch (lamp-75c9's own
/// stored range less the margin), not today's `pitch_up`: 300 counts up from the pose is taken whole. Off, it stops
/// at `pitch_up`.
#[test]
fn on_the_app_reach_a_holders_look_pitches_past_todays_reach() {
    let lifted = |app: bool| {
        let seen = held_pose_run(app, None, Some([0.0, -300.0]));
        let before = seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(12))
            .unwrap()
            .2[0];
        let during = seen
            .iter()
            .rfind(|step| step.0 < Duration::from_secs(19))
            .unwrap()
            .2[0];
        i32::from(before) - i32::from(during)
    };
    let today = gesture_limits().pitch_up as i32;
    assert!(
        lifted(false) <= today + 2,
        "off: {} (pitch_up {today})",
        lifted(false)
    );
    assert!(lifted(true) >= 290, "on: {}", lifted(true));
}

/// A held look from home on a standing lamp with the reach map `map` holding (`None`: no map), asked at 12 s, the lease's
/// answer driven as pai-body drives it (`Glimpse::wanted`, `look_aimed`): every answer, and the standing rest's pitch goal.
fn map_held_look(
    map: Option<&'static crate::reach_map::ReachMap>,
    pitch_deg: f32,
) -> (Vec<(Duration, String)>, u16) {
    let (said, rest, _) = map_held_look_with(map, pitch_deg, None, |_| {});
    (said, rest)
}

/// As [`map_held_look`], the lamp first `prepare`d, with every step's (time, pitch goal written, pitch position).
#[allow(clippy::type_complexity)]
fn map_held_look_with(
    map: Option<&'static crate::reach_map::ReachMap>,
    pitch_deg: f32,
    give_way: Option<GiveWay>,
    prepare: impl FnOnce(&mut Lamp),
) -> (Vec<(Duration, String)>, u16, Vec<(Duration, u16, u16)>) {
    use crate::lease::{Looking, Reach};
    let (mut lamp, mut clock) = folded(Duration::from_secs(24));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let steps: Rc<std::cell::RefCell<Vec<(Duration, u16, u16)>>> = Default::default();
    let stepped = steps.clone();
    let reach = Reach {
        yaw: 480.0,
        up: 150.0,
        down: 150.0,
    };
    let start = std::time::Instant::now();
    let looking = Rc::new(std::cell::RefCell::new(Looking::default()));
    let said: Rc<std::cell::RefCell<Vec<(Duration, String)>>> = Default::default();
    let rest: Rc<std::cell::Cell<u16>> = Default::default();
    let (asking, stepping, kept, rested) =
        (looking.clone(), looking.clone(), said.clone(), rest.clone());
    let (time, seen_at) = (clock.time.clone(), clock.time.clone());
    let mut asked = false;
    run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            reach_map: map,
            reach_refuse: map.is_some(),
            give_way,
            ..gesture_limits()
        },
        Some(HOME),
        Some(standing(100, 60)),
        None,
        || Some((Mood::Listening, 100)),
        move || {
            let at = time.get();
            let mut looking = asking.borrow_mut();
            if !asked && at >= Duration::from_secs(12) {
                asked = true;
                let line = format!(r#"{{"look":{{"yaw":0,"pitch":{pitch_deg},"from":"home"}}}}"#);
                assert_eq!(looking.ask(line.as_bytes(), true, reach, start + at), None);
            }
            Asked {
                held: true,
                aim: looking.aim(),
                aim_from_home: looking.from_home(),
                ..Asked::default()
            }
        },
        move |glimpse| {
            let at = seen_at.get();
            stepped
                .borrow_mut()
                .push((at, glimpse.goals[0], glimpse.positions[0]));
            if at < Duration::from_secs(11) && glimpse.stand >= 1.0 {
                rested.set(glimpse.goals[0]);
            }
            let mut looking = stepping.borrow_mut();
            looking.applied(glimpse.look_aimed);
            if let Some(line) = looking.step(
                Ok(()),
                Some((glimpse.wanted, glimpse.positions)),
                start + at,
            ) {
                kept.borrow_mut().push((at, line));
            }
        },
    );
    (said.take(), rest.get(), steps.take())
}

/// The Reviewer's P2 on #9088: the map holds a look's pitch at its edge (the app reach off), and a weight stops the head
/// short of the edge. The stall holds it where it stopped, and the next steps, asking the same look, keep that hold: the
/// head is not pushed at the edge again. Writing the map's goal over the request let the next step's unchanged request,
/// a gap of more than `WAKE_COUNTS` from it, clear the new hold, so the stalled head was pushed again and again.
#[test]
fn a_head_stalled_short_of_the_maps_edge_stays_held_through_the_next_steps() {
    let (_, rest) = map_held_look(None, 0.0);
    // As in the look test below: the map's edge 20 counts below the rest, the look asked 5 degrees down at 12 s.
    let map = flat_map((1_500.0, f64::from(rest) + 68.0));
    let (from, until) = (Duration::from_millis(12_100), Duration::from_secs(22));
    let stopped = f32::from(rest) + 8.0;
    // The stall rule runs (as on a lamp: `give_way`), and the app reach is off (`app_reach` stays false in these limits).
    let (_, _, steps) = map_held_look_with(Some(map), -5.0, Some(GiveWay::Return), |lamp| {
        lamp.hand = Some((from, until, PITCH, stopped));
        lamp.strains = vec![(from, until, PITCH, 130)];
    });
    let held = steps
        .iter()
        .find(|step| {
            step.0 > from && step.1 == step.2 && step.1.abs_diff(stopped as u16) <= STALL_SLACK
        })
        .unwrap_or_else(|| {
            panic!(
                "never held where it stopped: {:?}",
                &steps[steps.len() / 2..][..40]
            )
        })
        .0;
    let pushed: Vec<_> = steps
        .iter()
        .filter(|step| step.0 > held && step.0 < until - Duration::from_millis(100))
        .filter(|step| step.1 > step.2 + STALL_SLACK)
        .collect();
    assert!(
        pushed.is_empty(),
        "held at {held:?}, then pushed again: {:?}",
        &pushed[..pushed.len().min(10)]
    );
}

/// The Reviewer-lead's P2 on #9088: a held look the reach map holds at its edge was answered `cut_short` ("not there in
/// time: … something holds the head or base"), as if a hand had stopped it, while a held pose the map holds is `there` and
/// `clamped`. Held by the map, the look is answered `there`, `clamped`, from where the map kept the head.
#[test]
fn a_look_the_reach_map_holds_is_answered_there_and_clamped() {
    let (level, rest, level_steps) = map_held_look_with(None, 0.0, None, |_| {});
    // The map's run ends 68 counts below the standing rest: its edge, 48 in, is 20 below it. A look 5 degrees down (57
    // counts) goes past it.
    let map = flat_map((1_500.0, f64::from(rest) + 68.0));
    let (said, _) = map_held_look(Some(map), -5.0);
    assert_eq!(said.len(), 1, "{said:?}");
    let value: serde_json::Value = serde_json::from_str(&said[0].1).unwrap();
    assert_eq!(value["look"], "there", "{said:?}");
    assert_eq!(value["clamped"], true, "{said:?}");
    // Kept at the edge, 20 counts down from the standing rest, and answered as the angle the head reached there in the look's
    // own frame (from home), to a servo's few counts: not the 5 degrees down asked, nor what the cut from the follower's eased
    // command said (the Reviewer's P2 on #9088: -6.5 for -1.76 in its case; about -5 here).
    // The look's frame, from the same lamp with no map: a level look's answer, and the pitch the head settled at for it.
    let level_pitch = serde_json::from_str::<serde_json::Value>(&level[0].1).unwrap()["pitch"]
        .as_f64()
        .unwrap();
    let level_at = f64::from(
        level_steps
            .iter()
            .rfind(|step| step.0 <= level[0].0)
            .unwrap()
            .2,
    );
    let pitch = value["pitch"].as_f64().unwrap();
    // The edge is `level_at - (rest + 20)` counts up from the level look's place (fewer counts: the head up).
    let edge = level_pitch + (level_at - (f64::from(rest) + 20.0)) / (4_096.0 / 360.0);
    assert!(
        (pitch - edge).abs() < 0.45,
        "{pitch} for the edge's {edge:.2}: {said:?}"
    );
}

/// A held look far down on the app's reach (#9088: on in the product), then at 18 s a fold: `asleep` (a hand puts the lamp to
/// sleep: a fold for safety) or `stand_share` 0 (an ordinary sit-down). Every step's (time, stand, pitch goal), and the pitch goal
/// the lamp stood at before the look.
fn far_look_fold_run(asleep: bool) -> (Vec<(Duration, f32, u16)>, u16) {
    far_look_fold_run_with(asleep, true, false)
}

/// [`far_look_fold_run`] with the app's reach on or off: off, the held look is cut at today's bound, the head sitting at its down bound.
/// `glance`: as a lamp does it (lamp-75c9, 8 Dec): the sleep takes the holder away on the same step, and Expression asks a rest
/// glance then.
fn far_look_fold_run_with(
    asleep: bool,
    app_reach: bool,
    glance: bool,
) -> (Vec<(Duration, f32, u16)>, u16) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(34));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    for (servo, range) in lamp.servos.iter_mut().zip(PAI_75C9_RANGES) {
        servo.range = range;
    }
    let limits = Limits {
        own_ranges: true,
        app_reach,
        rest_glance: glance,
        ..gesture_limits()
    };
    let time = clock.time.clone();
    let mood_at = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut seen = Vec::new();
    run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let resting = glance && mood_at.get() >= Duration::from_secs(18);
            Some((
                if resting {
                    Mood::Resting
                } else {
                    Mood::Speaking
                },
                60,
            ))
        },
        move || {
            let at = time.get();
            let folding = at >= Duration::from_secs(18);
            let dropped = glance && folding;
            Asked {
                held: !dropped,
                // 400 counts down from the pose: past today's `pitch_up` (the stood reach), inside the app's.
                aim: (at >= Duration::from_secs(12) && !dropped).then_some([0.0, 400.0]),
                expression: dropped.then_some([40.0, 0.0, 0.0]),
                asleep: asleep && folding,
                stand_share: (!asleep && folding).then_some(0.0),
                ..Asked::default()
            }
        },
        |glimpse| seen.push((seen_at.get(), glimpse.stand, glimpse.goals[0])),
    );
    let rest = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(12))
        .unwrap()
        .2;
    (seen, rest)
}

/// The steps where the arm is folding (the stand under its full height) while the head's pitch goal is still past today's reach
/// down: `pitch_up` from the stand pose's pitch (the body's bound at full height, `bounds`), a few counts of slack.
fn folding_under_a_far_head(seen: &[(Duration, f32, u16)]) -> Vec<(Duration, f32, u16)> {
    let today = f32::from(standing(100, 60).pose[0]) + gesture_limits().pitch_up + 4.0;
    seen.iter()
        .filter(|step| {
            step.0 >= Duration::from_secs(18) && step.1 < 0.99 && f32::from(step.2) > today
        })
        .copied()
        .collect()
}

/// An ordinary sit-down while a computer holds the head far down (the app's reach, #9088) waits: the head comes back inside
/// today's reach first, then the arm folds, so the arm never folds under a head the reach map has not cleared (#8648's sit wait,
/// carried; keyed on the far head, not a dev switch).
#[test]
fn a_sit_down_from_a_held_far_look_brings_the_head_in_before_the_arm_folds() {
    let (seen, rest) = far_look_fold_run(false);
    let far = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(18))
        .unwrap()
        .2;
    let today = f32::from(standing(100, 60).pose[0]) + gesture_limits().pitch_up;
    assert!(
        f32::from(far) > today + 100.0,
        "the look was far: {far}, today's reach to {today} (rest {rest})"
    );
    let under = folding_under_a_far_head(&seen);
    assert!(
        under.is_empty(),
        "folding under a far head: {:?}",
        &under[..under.len().min(6)]
    );
    // And it does fold, once the head is in.
    let last = seen.last().unwrap();
    assert!(last.1 < 0.05, "folded by the end: {last:?}");
}

/// A fold for safety (a hand puts the lamp to sleep) from a held far look brings the head in first too, but waits no longer than
/// the head's way back (`FAR_FOLD_WAIT`): a safety fold is never held off.
#[test]
fn a_safety_fold_from_a_held_far_look_waits_only_for_the_heads_way_back() {
    let (seen, _) = far_look_fold_run(true);
    let under = folding_under_a_far_head(&seen);
    assert!(
        under.is_empty(),
        "folding under a far head: {:?}",
        &under[..under.len().min(6)]
    );
    let started = seen
        .iter()
        .find(|step| step.0 >= Duration::from_secs(18) && step.1 < 0.99)
        .expect("it folds")
        .0;
    assert!(
        started
            <= Duration::from_secs(18) + crate::body::FAR_FOLD_WAIT + Duration::from_millis(100),
        "the safety fold began {started:?}"
    );
}

/// lamp-75c9, 8 Dec: a rest glance began on the step the sleep took the holder away, and held the head where it looked, far
/// down, until the wait ran out. A fold's wait takes the head from a glance, so it comes in first.
#[test]
fn a_rest_glance_does_not_hold_a_far_head_while_a_fold_waits_for_it() {
    let (seen, _) = far_look_fold_run_with(true, true, true);
    let far = seen
        .iter()
        .rfind(|step| step.0 < Duration::from_secs(18))
        .unwrap();
    let today = f32::from(standing(100, 60).pose[0]) + gesture_limits().pitch_up;
    assert!(
        far.1 > 0.99 && f32::from(far.2) > today + 100.0,
        "stood, the look far: {far:?}, today's reach to {today}"
    );
    let under = folding_under_a_far_head(&seen);
    assert!(
        under.is_empty(),
        "folding under a far head: {:?}",
        &under[..under.len().min(6)]
    );
    let last = seen.last().unwrap();
    assert!(last.1 < 0.05, "folded by the end: {last:?}");
}

/// The Reviewer's P2 on #9371 (Fifth's second read): an ordinary sit-down with the head at its down bound and no app reach. The
/// bound shrinks with the stand (`bounds`) and the head trails it by a few counts, past the slack, so a wait keyed on the head
/// alone fired again and again mid-fold and the arm stuttered with no cap. The arm folds at one steady pace: the stand never
/// holds or rises on the way down.
#[test]
fn an_ordinary_sit_down_with_the_head_at_its_down_bound_never_waits_mid_fold() {
    let (seen, _) = far_look_fold_run_with(false, false, false);
    let from = seen
        .iter()
        .position(|step| step.0 >= Duration::from_secs(18) && step.1 < 0.99)
        .expect("it folds");
    let folding: Vec<_> = seen[from - 1..]
        .iter()
        .take_while(|step| step.1 > 0.02)
        .collect();
    assert!(folding.len() > 20, "the fold: {folding:?}");
    let held: Vec<_> = folding
        .windows(2)
        .filter(|pair| pair[1].1 > pair[0].1 - 1e-6)
        .collect();
    assert!(
        held.is_empty(),
        "the arm held or rose mid-fold: {:?}",
        &held[..held.len().min(6)]
    );
}

/// Fifth's P3 on #9371: a wait that ended with the head in is over, so a second wait (the head out again before the arm moved)
/// has its own `FAR_FOLD_WAIT`. A wait a safety fold ran out stays counted while the head is still out, so it never waits twice.
#[test]
fn a_second_wait_for_a_far_head_has_its_own_time() {
    use crate::body::far_fold_since_after as after;
    let (first, now) = (Duration::from_secs(10), Duration::from_secs(20));
    assert_eq!(
        after(true, None, now, false, 0.0, 1.0),
        Some(now),
        "it begins"
    );
    assert_eq!(
        after(true, Some(first), now, false, 0.0, 1.0),
        Some(first),
        "it goes on"
    );
    assert_eq!(
        after(false, Some(first), now, true, 0.0, 1.0),
        None,
        "the head came in: over"
    );
    assert_eq!(
        after(false, Some(first), now, false, 0.0, 1.0),
        Some(first),
        "run out with the head still out: stays counted"
    );
    assert_eq!(
        after(false, Some(first), now, false, 1.0, 1.0),
        None,
        "no fold"
    );
}

/// `far_head_holds_fold`: only a fold (the arm to go down) under a head past today's reach waits; never a run that is ending; a
/// fold for safety until it has waited `FAR_FOLD_WAIT`, an ordinary one as long as the head is out.
#[test]
fn a_fold_waits_only_under_a_far_head_and_a_safety_one_only_so_long() {
    use crate::body::{FAR_FOLD_WAIT, far_head_holds_fold as holds};
    let (far, today) = (2_300.0, 2_050.0);
    assert!(holds(far, today, 0.0, 1.0, false, false, None));
    assert!(holds(
        far,
        today,
        0.0,
        1.0,
        false,
        false,
        Some(Duration::from_secs(60))
    ));
    assert!(holds(
        far,
        today,
        0.0,
        1.0,
        false,
        true,
        Some(FAR_FOLD_WAIT - Duration::from_millis(20))
    ));
    assert!(!holds(
        far,
        today,
        0.0,
        1.0,
        false,
        true,
        Some(FAR_FOLD_WAIT)
    ));
    assert!(
        !holds(far, today, 0.0, 1.0, true, false, None),
        "a run that is ending"
    );
    assert!(
        !holds(today + 2.0, today, 0.0, 1.0, false, false, None),
        "the head in"
    );
    assert!(
        !holds(far, today, 1.0, 1.0, false, false, None),
        "not folding"
    );
    assert!(!holds(far, today, 1.0, 0.5, false, false, None), "rising");
    // Mid-fold (Fifth's P2 on #9371): the bound shrinks with the stand and the head trails it, so the head is past `today` by
    // a few counts while the arm is already going down. No wait there, an ordinary fold or one for safety.
    for safety in [false, true] {
        assert!(
            !holds(today + 15.0, today, 0.0, 0.6, false, safety, None),
            "mid-fold (safety {safety}): the head trailing the shrinking bound"
        );
        assert!(
            !holds(far, today, 0.0, 0.99, false, safety, None),
            "the fold has begun"
        );
    }
}

/// lamp-f76a's servos' own stored limits (14 Dec 2026, after the factory's calibration), by `Joint::index`: yaw, shoulder,
/// elbow, roll, pitch.
const LAMP_F76A_RANGES: [(u16, u16); 5] = [
    (840, 3_285),
    (0, 4_095),
    (0, 4_095),
    (880, 3_252),
    (779, 2_455),
];

/// Lamp body v2's stands, as the hardware lead posed them on lamp-f76a on 14 Dec 2026, from this lamp's rest: the lower one, its
/// elbow a count off its fold (shoulder 431 up, head pitch 994 under home), and the high one (701, 342 and 810 under).
fn v2_stand(high: bool) -> Standing {
    let (shoulder, elbow, pitch) = if high { (701, 342, 810) } else { (431, 1, 994) };
    Standing::new(
        [2_050, 2_047],
        [
            HOME[0] - pitch,
            HOME[1],
            HOME[2],
            2_050 + shoulder,
            2_047 + elbow,
        ],
        100,
        6,
        60,
        [950, 950],
    )
    .unwrap()
}

/// A lamp with f76a's servos and the product's reach, standing in `up`, its mood `mood` and asked `clip` at 12 s.
fn v2_run(
    up: Standing,
    ranges: [(u16, u16); 5],
    seconds: u64,
    clip: Option<&'static Clip>,
    mood: impl Fn(Duration) -> Mood,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Lamp, Vec<Step>, f32) {
    let (mut lamp, mut clock) = ranged(ranges, Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let (time, mood_at, seen_at) = (clock.time.clone(), clock.time.clone(), clock.time.clone());
    let (mut asked, mut highest, mut seen) = (false, 0.0f32, Vec::new());
    let report = run_alive(
        &mut lamp,
        &mut clock,
        gesture_limits(),
        Some(HOME),
        Some(up),
        None,
        || Some((mood(mood_at.get()), 60)),
        move || {
            let due = !asked && time.get() >= Duration::from_secs(12);
            asked |= due;
            Asked {
                gesture: clip.filter(|_| due),
                ..Asked::default()
            }
        },
        |glimpse| {
            highest = highest.max(glimpse.stand);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
            ));
        },
    );
    (report, lamp, seen, highest)
}

/// Lamp body v2 (lamp-f76a, 14 Dec): a stand whose head pitch is under the floor tuned for lamp-4ace's head (1,670) is reached,
/// held and folded from. The floor had stayed over the pose, so the head's bounds crossed partway up and the body panicked.
#[test]
fn a_stand_with_the_head_under_the_floor_is_reached_held_and_folded_from() {
    for high in [false, true] {
        let up = v2_stand(high);
        let spoken = |at: Duration| match at.as_secs() {
            1..20 => Mood::Speaking,
            _ => Mood::Resting,
        };
        let (report, lamp, seen, highest) = v2_run(up, LAMP_F76A_RANGES, 100, None, spoken, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!((report.standing, report.stood), (Some(up), true));
        assert!(report.retreats.is_empty(), "{:?}", report.retreats);
        assert_eq!(highest, 1.0);
        let pitch: Vec<u16> = seen.iter().map(|step| step.2[0]).collect();
        let least = *pitch.iter().min().unwrap();
        // No lower than its reach from the pose, and over the servo's own limit less the margin.
        assert!(least >= (up.pose[0] - 150).max(799), "{least}");
        // It stood there: within its sway of the pose, where 1,670 would have held it hundreds of counts off.
        let stood: Vec<u16> = seen
            .iter()
            .filter(|step| (10..20).contains(&step.0.as_secs()))
            .map(|step| step.2[0])
            .collect();
        assert!(
            !stood.is_empty() && stood.iter().all(|at| at.abs_diff(up.pose[0]) <= 150),
            "{:?}",
            (stood.iter().min(), stood.iter().max())
        );
        // And down again: folded, the head home.
        assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
        assert!(
            lamp.servos[PITCH].goal.abs_diff(HOME[0]) <= 60,
            "{}",
            lamp.servos[PITCH].goal
        );
    }
}

/// The factory's first stand goes 30% of the way (`steps.sh --low-stand`): reached and folded from with the same floor, the
/// head then far over it.
#[test]
fn the_low_stand_is_stood_a_third_of_the_way_first() {
    let full = v2_stand(false);
    let up = Standing::new(full.folded, full.pose, 30, 6, 20, [560, 560]).unwrap();
    let spoken = |at: Duration| match at.as_secs() {
        1..10 => Mood::Listening,
        _ => Mood::Resting,
    };
    let (report, lamp, _, highest) = v2_run(up, LAMP_F76A_RANGES, 60, None, spoken, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(report.retreats.is_empty(), "{:?}", report.retreats);
    assert!((0.25..=0.35).contains(&highest), "{highest}");
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
}

/// Such a stand needs the head pitch servo's own limits: without any (0 to 4,095, never calibrated), or past them, the body does
/// not start, writes nothing and says why.
#[test]
fn a_stand_with_the_head_under_the_floor_and_past_its_servo_is_refused() {
    for (range, why) in [
        (
            (0, 4_095),
            "its head pitch servo stores no limits of its own",
        ),
        ((1_200, 2_455), "outside its head pitch servo's own"),
    ] {
        let mut ranges = LAMP_F76A_RANGES;
        ranges[PITCH] = range;
        let (report, lamp, _, _) =
            v2_run(v2_stand(false), ranges, 4, None, |_| Mood::Resting, |_| {});
        match &report.stop {
            Stop::Refused { why: said } => {
                assert!(said.contains("stand") && said.contains(why), "{said}");
            }
            stop => panic!("{stop:?}"),
        }
        assert!(lamp.nothing_was_written());
    }
}

/// A stand over the floor reads no limit of the head pitch servo's, so every lamp standing as today starts as before.
#[test]
fn a_stand_over_the_floor_reads_no_pitch_limit() {
    let (report, lamp, _, _) = v2_run(
        standing(100, 60),
        [(2_000, 2_001); 5],
        8,
        None,
        |_| Mood::Speaking,
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert!(lamp.limit_reads.is_empty(), "{:?}", lamp.limit_reads);
}

/// Found standing in it (started again while it stood), the body takes the lamp as it is, as it does at the usual stand.
#[test]
fn found_standing_with_the_head_under_the_floor_it_is_taken_as_it_is() {
    let up = v2_stand(false);
    let (report, lamp, seen, highest) = v2_run(
        up,
        LAMP_F76A_RANGES,
        3,
        None,
        |_| Mood::Speaking,
        |lamp| {
            for (index, at) in [(1usize, up.pose[3]), (2, up.pose[4]), (PITCH, up.pose[0])] {
                lamp.servos[index].position = f32::from(at);
                lamp.servos[index].goal = at;
                lamp.servos[index].status = 0;
            }
        },
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.standing_refused, None);
    assert!(highest > 0.98, "{highest}");
    assert!(seen[0].2[0].abs_diff(up.pose[0]) <= 20, "{:?}", seen[0]);
    assert_eq!((lamp.servos[1].goal, lamp.servos[2].goal), (2_050, 2_047));
}

/// An elbow standing on its fold has no room under it: a gesture that dips the arm, and a lean, stop at the fold. On lamp-f76a
/// (14 Dec, 19:11) the greeting asked it under its stop, it pushed to load 600 and the lamp sat down for a strain.
#[test]
fn a_gesture_never_asks_the_arm_under_its_fold() {
    for clip in crate::clips::ALL {
        let up = v2_stand(false);
        let (report, _, seen, _) = v2_run(
            up,
            LAMP_F76A_RANGES,
            30,
            Some(clip),
            |_| Mood::Speaking,
            |_| {},
        );
        assert_eq!(report.stop, Stop::Cancelled, "{}: {report:?}", clip.name);
        assert_eq!(report.gestures, 1, "{}", clip.name);
        let least = [0, 1].map(|index| seen.iter().map(|step| step.3[index]).min().unwrap());
        assert!(
            least[0] >= up.folded[0] && least[1] >= up.folded[1],
            "{}: {least:?} under the fold {:?}",
            clip.name,
            up.folded
        );
    }
}

/// A stand of usual pitch keeps its arm as before on a lamp whose pitch floor
/// the app's reach lowers (its servo reaches further, as body.md's 1,471):
/// only a stand's own low pitch limits a gesture's arm to its fold (the
/// reviewer-lead's P2-1 on #11334). The stand has v2's arm, its elbow a count
/// off its fold, so a gesture does ask it under the fold and a fold limit
/// keyed on the floor would change its goals; its head pitch, 1,700, is over
/// the usual floor, so it is no low stand. Every clip's arm goals are the
/// same, step by step, with the floor lowered and without (the simulated
/// clock's read times differ by microseconds, so the steps are compared, not
/// times).
#[test]
fn a_usual_pitch_stand_with_the_reachs_lower_floor_moves_its_arm_as_before() {
    let up = Standing::new(
        [2_050, 2_047],
        [HOME[0] - 300, HOME[1], HOME[2], 2_050 + 431, 2_047 + 1],
        100,
        6,
        60,
        [950, 950],
    )
    .unwrap();
    assert!(up.pose[0] >= Limits::FOLDED.pitch_floor);
    let arm = |floor: u16, clip: &'static Clip| {
        let (mut lamp, mut clock) = ranged(LAMP_F76A_RANGES, Duration::from_secs(30));
        lamp.arm_moves = true;
        lamp.overload_clears = 1;
        let time = clock.time.clone();
        let (mut asked, mut seen) = (false, Vec::new());
        let report = run_alive(
            &mut lamp,
            &mut clock,
            Limits {
                pitch_floor: floor,
                ..gesture_limits()
            },
            Some(HOME),
            Some(up),
            None,
            || Some((Mood::Speaking, 60)),
            move || {
                let due = !asked && time.get() >= Duration::from_secs(12);
                asked |= due;
                Asked {
                    gesture: Some(clip).filter(|_| due),
                    ..Asked::default()
                }
            },
            |glimpse| seen.push(glimpse.arm_goals),
        );
        assert_eq!(report.gestures, 1, "{}: {report:?}", clip.name);
        seen
    };
    let mut under_the_fold = 0;
    for clip in crate::clips::ALL {
        let usual = arm(Limits::FOLDED.pitch_floor, clip);
        if usual
            .iter()
            .any(|goals| goals[0] < up.folded[0] || goals[1] < up.folded[1])
        {
            under_the_fold += 1;
        }
        assert_eq!(arm(1_471, clip), usual, "{}", clip.name);
    }
    // The test tells the two apart: some clip asks this arm under its fold.
    assert!(under_the_fold > 0, "no clip asks the arm under its fold");
}

/// A run of lamp body v2's lower stand with `--body v2`: the mood by time, what `asks` adds each step, and per
/// step the time, the stand, every joint's torque as the wire last left it and the goals.
type Rested = (Duration, f32, [u16; 3], [u16; 2]);
fn rest_run(
    on: bool,
    seconds: u64,
    mood: impl Fn(Duration) -> Mood,
    asks: impl Fn(Duration) -> Asked,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Lamp, Vec<Rested>) {
    let (mut lamp, mut clock) = ranged(LAMP_F76A_RANGES, Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.may_take_hold = true;
    lamp.goal_turns_torque_on = true;
    prepare(&mut lamp);
    let limits = Limits {
        rest_lets_go: on,
        rest_glance: true,
        torque_on: true,
        wake: true,
        ..gesture_limits()
    };
    let (mood_at, asked_at, seen_at) = (clock.time.clone(), clock.time.clone(), clock.time.clone());
    let mut up = v2_stand(false);
    up.awake = Duration::from_secs(8);
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(up),
        None,
        || Some((mood(mood_at.get()), 60)),
        || asks(asked_at.get()),
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.stand,
                glimpse.goals,
                glimpse.arm_goals,
            ))
        },
    );
    (report, lamp, seen)
}

/// The writes of torque enable (register 40) as (servo, value), in order.
fn torques_written(lamp: &Lamp) -> Vec<(u8, u8)> {
    lamp.registers
        .iter()
        .filter(|(_, address, _)| *address == 40)
        .map(|(id, _, bytes)| (*id, bytes[0]))
        .collect()
}

/// Expression's breath: it asks something small of the head all the time.
fn breathing(_: Duration) -> Asked {
    Asked {
        expression: Some([-30.0, 0.0, 0.0]),
        ..Asked::default()
    }
}

/// `--body v2` (the hardware lead, 15 Dec 2026): folded and left alone, all five are let go within seconds though
/// Expression breathes, no goal is written while they are, and a stop leaves them so.
#[test]
fn folded_at_rest_it_lets_go_of_all_five_and_stays_so() {
    let (report, lamp, seen) = rest_run(true, 40, |_| Mood::Resting, breathing, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.rest_releases, 1);
    assert!(report.let_go_at_stop);
    assert_eq!(lamp.servos.map(|servo| servo.torque), [0; 5]);
    assert_eq!(
        torques_written(&lamp)
            .iter()
            .filter(|(_, on)| *on == 0)
            .count(),
        5
    );
    assert!(seen.iter().all(|step| step.1 == 0.0));
}

/// Off, as before: it holds its fold, torque on, and Expression's breath moves the head.
#[test]
fn without_the_switch_it_holds_its_fold_as_before() {
    let (report, lamp, _) = rest_run(false, 40, |_| Mood::Resting, breathing, |_| {});
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.rest_releases, report.let_go_at_stop), (0, false));
    assert_eq!(lamp.servos.map(|servo| servo.torque), [1; 5]);
    assert!(torques_written(&lamp).iter().all(|(_, on)| *on == 1));
}

/// Spoken to while it is let go, it takes hold where it lies and stands; left alone it folds and is let go again, every time. How
/// long the hold takes is the latency it adds: the stand begins within 0.3 s of the same lamp's with the switch off.
#[test]
fn spoken_to_it_takes_hold_and_stands_and_every_fold_lets_go_again() {
    let spoken = |at: Duration| match at.as_secs() {
        10..14 | 50..54 => Mood::Listening,
        _ => Mood::Resting,
    };
    let began = |on: bool| {
        let (report, lamp, seen) = rest_run(on, 90, spoken, breathing, |_| {});
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert!(report.retreats.is_empty(), "{:?}", report.retreats);
        assert_eq!(report.rest_releases, if on { 3 } else { 0 });
        assert_eq!(lamp.servos.map(|servo| servo.torque), [u8::from(!on); 5]);
        let highest = |from: u64, to: u64| {
            seen.iter()
                .filter(|step| (from..to).contains(&step.0.as_secs()))
                .map(|step| step.1)
                .fold(0.0, f32::max)
        };
        assert_eq!((highest(10, 30), highest(50, 70)), (1.0, 1.0));
        // The head's largest goal step from the ask until it stands.
        let jump = seen
            .windows(2)
            .filter(|pair| {
                let at = pair[1].0.as_secs();
                (10..20).contains(&at) || (50..60).contains(&at)
            })
            .flat_map(|pair| (0..3).map(|index| pair[0].2[index].abs_diff(pair[1].2[index])))
            .max()
            .unwrap();
        (
            seen.iter().find(|step| step.1 > 0.0).unwrap().0,
            i32::from(jump),
        )
    };
    let (held, let_go) = (began(false), began(true));
    assert!(
        let_go.0.saturating_sub(held.0) <= Duration::from_millis(300),
        "{held:?} held, {let_go:?} let go"
    );
    // Taken up, nothing jumps that does not when it held.
    assert!(let_go.1 <= held.1 + 5, "{held:?} held, {let_go:?} let go");
}

/// A gesture asked of it while it is let go is not lost: it stands up for it and plays it.
#[test]
fn a_gesture_asked_while_it_is_let_go_is_played() {
    let (report, _, seen) = rest_run(
        true,
        40,
        |_| Mood::Resting,
        |at| Asked {
            gesture: (at.as_millis() / 20 == 600).then_some(&crate::clips::NOD),
            ..breathing(at)
        },
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!((report.gestures, report.rest_releases), (1, 2));
    assert!(seen.iter().any(|step| step.1 == 1.0));
}

/// Moved by a hand while it is let go, nothing pushes back; spoken to, it starts again from where it lies: folded first, then up.
#[test]
fn moved_by_a_hand_while_it_is_let_go_it_folds_before_it_stands() {
    let spoken = |at: Duration| match at.as_secs() {
        30..34 => Mood::Listening,
        _ => Mood::Resting,
    };
    let (report, lamp, seen) = rest_run(true, 90, spoken, breathing, |lamp| {
        let secs = Duration::from_secs;
        lamp.hands = vec![
            (secs(10), secs(15), 2, 2_268.0),
            (secs(10), secs(15), PITCH, 1_980.0),
            (secs(10), secs(15), 0, 2_215.0),
        ];
    });
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // Still let go right up to the talk: no torque written between.
    let on_again = lamp
        .registers
        .iter()
        .filter(|(_, address, bytes)| *address == 40 && bytes[0] == 1)
        .count();
    assert!(on_again >= 5, "{on_again}");
    assert!(
        seen.iter()
            .any(|step| step.0.as_secs() > 30 && step.1 == 1.0)
    );
    assert_eq!(lamp.servos.map(|servo| servo.torque), [0; 5]);
    assert_eq!(report.rest_releases, 2);
    assert!(
        lamp.servos[2].position.round() as u16 <= 2_047 + 20,
        "{}",
        lamp.servos[2].position
    );
}

/// Held by a program (lamp-control's lease), it holds: a held lamp is not let go.
#[test]
fn held_by_a_program_it_is_not_let_go() {
    let (report, lamp, _) = rest_run(
        true,
        30,
        |_| Mood::Resting,
        |at| Asked {
            held: at.as_secs() >= 1,
            ..Asked::default()
        },
        |_| {},
    );
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    assert_eq!(report.rest_releases, 0);
    assert_eq!(lamp.servos.map(|servo| servo.torque), [1; 5]);
}

/// Standing at rest with someone there (a settle is played only under presence), asked each clip at its time: what was
/// playing and where the arm's goals were, every step.
#[allow(clippy::type_complexity)]
fn settling_run(
    asks: Vec<(Duration, &'static Clip, Priority)>,
    seconds: u64,
) -> (BodyReport, Vec<(Duration, Option<&'static str>, [u16; 2])>) {
    let (mut lamp, mut clock) = folded(Duration::from_secs(seconds));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    let limits = Limits {
        arbitration: true,
        presence: true,
        ..gesture_limits()
    };
    let (time, heard, seen_at) = (clock.time.clone(), clock.time.clone(), clock.time.clone());
    let mut asks = VecDeque::from(asks);
    let mut seen = Vec::new();
    let report = run_arbitrated(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            Some(if heard.get() < Duration::from_secs(2) {
                (Mood::Listening, 100)
            } else {
                (Mood::Resting, 0)
            })
        },
        move || match asks.front() {
            Some((at, clip, by)) if time.get() >= *at => {
                let asked = Asked {
                    gesture: Some(*clip),
                    ..Asked::default()
                };
                let by = *by;
                asks.pop_front();
                (asked, by)
            }
            _ => (Asked::default(), Priority::Conversation),
        },
        |glimpse| seen.push((seen_at.get(), glimpse.gesture, glimpse.arm_goals)),
    );
    (report, seen)
}

/// A gesture asked in the middle of a shift at rest that holds the arm off its stand takes the arm over where it is: the
/// shift's offset eases out under the gesture. It used to unwind at `GESTURE_STEP`, 21 counts a step (our test lamp, 17 Dec:
/// a move asked as a settle held the arm 54 and 36 counts low put +60 and +42 on the shoulder and the elbow in one 80 ms
/// reading, a jerk). The gesture still begins at once.
#[test]
fn a_gesture_asked_in_the_middle_of_a_settle_takes_the_arm_over_without_a_step() {
    let at = Duration::from_millis;
    let asked = at(14_600);
    let asks = vec![
        (at(12_000), &crate::clips::SETTLE, Priority::Idle),
        (asked, &crate::clips::TILT_LEFT, Priority::Conversation),
    ];
    let (report, seen) = settling_run(asks, 20);
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    let arm_at = |when: Duration| seen.iter().rfind(|step| step.0 < when).unwrap().2;
    let stood = arm_at(at(12_000));
    let held = arm_at(asked);
    assert!(
        held[0].abs_diff(stood[0]) >= 40 && held[1].abs_diff(stood[1]) >= 25,
        "the settle holds the arm off its stand when the gesture is asked: {stood:?} {held:?}"
    );
    let nod = seen
        .iter()
        .find(|step| step.1 == Some(crate::clips::TILT_LEFT.name))
        .expect("the tilt plays")
        .0;
    assert!(nod < asked + TICK * 5, "it does not wait: {nod:?}");
    let around: Vec<_> = seen
        .iter()
        .filter(|step| step.0 + TICK >= asked && step.0 < asked + at(2_000))
        .collect();
    let largest = [0, 1].map(|joint| {
        around
            .windows(2)
            .map(|pair| pair[1].2[joint].abs_diff(pair[0].2[joint]))
            .max()
            .unwrap()
    });
    assert!(
        largest.iter().all(|step| *step <= 6),
        "counts in one step, shoulder and elbow: {largest:?}"
    );
    assert_eq!(
        arm_at(asked + at(2_000)),
        stood,
        "and it is back on its stand"
    );
}

/// A move of 4 s, 100 ms a frame, whose pitch rises to `peak` in 1.5 s,
/// stays 0.5 s and comes home in 2 s; its way home begins at 2 s.
fn handed_clip(name: &'static str, peak: i16) -> &'static Clip {
    let frames: Vec<[i16; 5]> = (0..=40)
        .map(|k: i16| {
            let x = match k {
                0..=15 => f32::from(k) / 15.0,
                16..=20 => 1.0,
                _ => 1.0 - (f32::from(k) - 20.0) / 20.0,
            };
            let eased = x * x * (3.0 - 2.0 * x);
            [(f32::from(peak) * eased) as i16, 0, 0, 0, 0]
        })
        .collect();
    let clip: &'static Clip = Box::leak(Box::new(Clip {
        name,
        step_ms: 100,
        frames: Box::leak(frames.into_boxed_slice()),
    }));
    crate::blend::register(clip, 2_000);
    clip
}

/// A gesture asked once the one playing is on its way home (its
/// `hand_over_at_ms` reached) is taken at once and laid over the pose the
/// lamp has: the lamp does not ease home between them, no goal jumps, and
/// the first is said to be handed on.
#[test]
fn a_gesture_asked_on_the_way_home_is_laid_over_the_pose_and_not_eased_to_home() {
    let ms = Duration::from_millis;
    let (first, second) = (handed_clip("hand-a", 100), handed_clip("hand-b", -60));
    for arbitration in [true, false] {
        let asks = vec![
            (ms(8_000), first, Priority::Skill, None),
            (ms(10_400), second, Priority::Skill, None),
        ];
        let (report, fates, seen, _) = replace_run(arbitration, asks, 18);
        assert_eq!(report.gestures, 2, "{arbitration} {fates:?}");
        assert_eq!(
            fates,
            [
                ("hand-a", "taken: it plays"),
                ("hand-a", crate::moves::HANDED_ON),
                ("hand-b", "taken: it plays"),
            ],
            "{arbitration}"
        );
        let at = |t: Duration| seen.iter().find(|step| step.0 >= t).unwrap().2[0];
        let (asked, soon) = (at(ms(10_400)), at(ms(10_700)));
        // Eased to home it would be a third of the way there by now; laid
        // over, it is still most of the way out.
        let home = at(ms(7_900));
        let (out, left) = (asked.abs_diff(home), soon.abs_diff(home));
        assert!(
            f32::from(left) > 0.75 * f32::from(out),
            "{arbitration}: {home} then {asked} then {soon}"
        );
        let won: Vec<Won> = seen
            .iter()
            .map(|step| (step.0, step.1, step.2, step.3, 1.0))
            .collect();
        assert_no_jump(&won, ms(8_000), "blend");
    }
}

/// A move that says no way home plays on as before: asked over without
/// `replace`, a second one is dropped.
#[test]
fn a_gesture_without_a_hand_over_point_is_not_taken_while_another_plays() {
    let ms = Duration::from_millis;
    let frames: &'static [[i16; 5]] = Box::leak(
        (0..=40)
            .map(|k| [(k.min(40 - k) * 4) as i16, 0, 0, 0, 0])
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let plain: &'static Clip = Box::leak(Box::new(Clip {
        name: "plain-a",
        step_ms: 100,
        frames,
    }));
    let asks = vec![
        (ms(8_000), plain, Priority::Skill, None),
        (ms(10_400), handed_clip("hand-c", 60), Priority::Skill, None),
    ];
    let (_, fates, _, _) = replace_run(false, asks, 16);
    assert!(
        fates.contains(&("hand-c", "dropped: another gesture plays")),
        "{fates:?}"
    );
}

/// The mood while the lamp reads, then is called by its name at 11.2 s (the blend is taken by 10.9).
fn called_at_11_2(at: Duration) -> Mood {
    if at >= Duration::from_millis(11_200) {
        Mood::Listening
    } else {
        Mood::Reading
    }
}

/// The held pose moves under a blend (the mood leaves reading for rest at
/// 10.8 s, as the lamp's head came up in sim-1's run on the lamp): the blend
/// goes on over the pose as it is each step, never the one it began on, so
/// when it is over the head is where a run with no gestures at all has it,
/// not where it was when the blend began.
#[test]
fn a_blend_lies_over_the_held_pose_as_it_is_each_step() {
    let ms = Duration::from_millis;
    let (first, second) = (handed_clip("fresh-a", 100), handed_clip("fresh-b", -60));
    let mood: fn(Duration) -> Mood = |at| {
        if at < Duration::from_millis(10_800) {
            Mood::Reading
        } else {
            Mood::Resting
        }
    };
    let asks = vec![
        (ms(8_000), first, Priority::Skill, None),
        (ms(10_400), second, Priority::Skill, None),
    ];
    let (_, fates, moved, _) = replace_run_in(true, false, mood, asks, 20);
    assert!(fates.contains(&("fresh-b", "taken: it plays")), "{fates:?}");
    let (_, _, calm, _) = replace_run_in(true, false, mood, Vec::new(), 20);
    let at = |seen: &[Step], t: u64| seen.iter().find(|step| step.0 >= ms(t)).unwrap().2[0];
    let (before, after) = (at(&calm, 10_300), at(&calm, 17_000));
    assert!(
        before.abs_diff(after) > 20,
        "the mood moves the head: {before} {after}"
    );
    let (a, b) = (at(&moved, 17_000), at(&calm, 17_000));
    assert!(a.abs_diff(b) < 8, "{a} against {b} (began at {before})");
}

/// A name call wins over a blend: a gesture handed over or laid over
/// another ends when the lamp is called, eased out, said `ended` for the
/// conversation, not paused (`gesture_pause` is on); no goal jumps.
#[test]
fn a_name_call_ends_a_blended_gesture() {
    let ms = Duration::from_millis;
    let (first, second) = (handed_clip("call-a", 100), handed_clip("call-b", -60));
    let asks = vec![
        (ms(8_000), first, Priority::Skill, None),
        (ms(10_400), second, Priority::Skill, None),
    ];
    let (_, fates, seen, _) = replace_run_in(true, true, called_at_11_2, asks, 18);
    assert!(
        fates.contains(&("call-b", crate::moves::ended(Priority::Conversation))),
        "{fates:?}"
    );
    let won: Vec<Won> = seen
        .iter()
        .map(|step| (step.0, step.1, step.2, step.3, 1.0))
        .collect();
    assert_no_jump(&won, ms(10_000), "call");
}

/// What [`blend_steps`] sees each step: when, the gesture playing, the head's
/// goals, the arm's, the stand and whether a hand is said.
type Beat = (
    Duration,
    Option<&'static str>,
    [u16; 3],
    [u16; 2],
    f32,
    bool,
);

/// A standing lamp at energy `level`, stopped at `stop_at`, with `asks` over
/// its gesture (one per step, as the body is told them) and the flags `flags`
/// gives at each moment (held, limp, a hand, reads to miss).
fn blend_steps(
    limits: Limits,
    level: u8,
    stop_at: Duration,
    asks: Vec<ReplaceAsk>,
    flags: impl FnMut(Duration) -> Asked,
) -> (BodyReport, Fated, Vec<Beat>) {
    blend_steps_called(limits, level, stop_at, asks, flags, None)
}

/// As [`blend_steps`], with the lamp hearing its name (it is listening) from
/// `call_at` on.
fn blend_steps_called(
    limits: Limits,
    level: u8,
    stop_at: Duration,
    asks: Vec<ReplaceAsk>,
    mut flags: impl FnMut(Duration) -> Asked,
    call_at: Option<Duration>,
) -> (BodyReport, Fated, Vec<Beat>) {
    let (mut lamp, mut clock) = folded(stop_at);
    let mood_time = clock.time.clone();
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.may_take_hold = true;
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let report = run_told(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let called = call_at.is_some_and(|at| mood_time.get() >= at);
            Some((
                if called {
                    Mood::Listening
                } else {
                    Mood::Reading
                },
                60,
            ))
        },
        move || {
            let base = Asked {
                energy: level,
                ..flags(time.get())
            };
            match asks.front() {
                Some((at, clip, by, replace)) if time.get() >= *at => {
                    let asked = Asked {
                        gesture: Some(*clip),
                        replace: replace.is_some(),
                        lively: false,
                        ..base
                    };
                    let told = (asked, *by, replace.and_then(Source::new));
                    asks.pop_front();
                    told
                }
                _ => (base, Priority::Conversation, None),
            }
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
                glimpse.stand,
                glimpse.hand,
            ));
        },
    );
    (report, fates, seen)
}

/// The steps as [`assert_no_jump`] takes them.
fn won(seen: &[Beat]) -> Vec<Won> {
    seen.iter()
        .map(|step| (step.0, step.1, step.2, step.3, step.4))
        .collect()
}

/// When `name` first plays in `seen`.
fn began(seen: &[Beat], name: &str) -> Duration {
    seen.iter().find(|step| step.1 == Some(name)).unwrap().0
}

/// The limits of a blend test: arbitration on, and the energy stretch to
/// `ceiling` counts a second when one is given.
fn blend_limits(ceiling: Option<u16>) -> Limits {
    Limits {
        arbitration: true,
        energy: ceiling.is_some(),
        servo_speed: ceiling.unwrap_or(1_000),
        ..gesture_limits()
    }
}

/// POINT 1, two gestures asked at one moment while the first is on its way
/// home. The body is told one ask a step, so "the same step" is two
/// consecutive ones: the first (B) is looked at ahead while A plays on, the
/// second (C) comes before the look is done and takes its place (the newest
/// ask wins, as a plain one waiting does): B is dropped, C is blended once,
/// blends.taken == 1, no fall back, no goal jumps.
#[test]
fn two_gestures_asked_at_once_on_the_way_home_take_the_newest_and_drop_the_first() {
    let ms = Duration::from_millis;
    let (a, b, c) = (
        handed_clip("same-a", 100),
        handed_clip("same-b", -60),
        handed_clip("same-c", 80),
    );
    for arbitration in [true, false] {
        let asks = vec![
            (ms(8_000), a, Priority::Skill, None),
            (ms(10_400), b, Priority::Skill, None),
            (ms(10_400), c, Priority::Skill, None),
        ];
        let (report, fates, seen, _) = replace_run(arbitration, asks, 20);
        assert_eq!(
            (
                report.blends.taken,
                report.blends.fell_back,
                report.blends.cut
            ),
            (1, 0, 0),
            "{arbitration} {:?}",
            report.blends
        );
        assert!(fates.contains(&("same-c", "taken: it plays")), "{fates:?}");
        let dropped = fates
            .iter()
            .any(|fate| fate.0 == "same-b" && fate.1.starts_with("dropped"));
        assert!(dropped, "{arbitration} {fates:?}");
        assert!(seen.iter().all(|step| step.1 != Some("same-b")));
        let won: Vec<Won> = seen
            .iter()
            .map(|step| (step.0, step.1, step.2, step.3, 1.0))
            .collect();
        assert_no_jump(&won, ms(8_000), "same step");
    }
}

/// POINT 2, one clock. `hand_over_real` is the clip's own `hand_over_at_ms`
/// as it is played: 2000 ms with no stretch, and longer in proportion to the
/// clip's stretched duration with a ceiling.
#[test]
fn the_hand_over_point_is_in_real_time_at_the_stretch() {
    let clip = handed_clip("real-time", 140);
    assert_eq!(
        crate::blend::hand_over_real(clip, None),
        Some(Duration::from_millis(2_000))
    );
    let ceiling = Some(50.0);
    let (own, played) = (clip.duration_us(), clip.duration_within_us(ceiling));
    assert!(
        played > own * 3 / 2,
        "the fixture must stretch: {own} {played}"
    );
    let want = Duration::from_millis(2_000).mul_f64(played as f64 / own as f64);
    assert_eq!(crate::blend::hand_over_real(clip, ceiling), Some(want));
    assert!(crate::blend::past_hand_over(clip, ceiling, want));
    assert!(!crate::blend::past_hand_over(
        clip,
        ceiling,
        want - Duration::from_millis(1)
    ));
    // A move that said none has none.
    let bare: &'static Clip = Box::leak(Box::new(Clip {
        name: "real-time-bare",
        step_ms: 100,
        frames: Box::leak(vec![[0; 5]; 3].into_boxed_slice()),
    }));
    assert_eq!(crate::blend::hand_over_real(bare, ceiling), None);
}

/// POINT 2, the body takes the same clock under the energy stretch at each
/// level: a gesture asked 0.1 s after `hand_over_real` of the one playing is
/// blended (the first is `handed on`), and one asked 0.3 s before it is not,
/// but dropped as before.
#[test]
fn a_hand_over_is_taken_by_the_stretched_clock_at_every_energy_level() {
    let ms = Duration::from_millis;
    for level in 1..=3u8 {
        for ceiling in [50u16, 100] {
            let limits = blend_limits(Some(ceiling));
            let (a, b) = (handed_clip("clock-a", 140), handed_clip("clock-b", -90));
            let probe = vec![(ms(8_000), a, Priority::Skill, None)];
            let (_, _, alone) = blend_steps(limits, level, ms(40_000), probe, |_| Asked::default());
            let start = began(&alone, "clock-a");
            let real = crate::blend::hand_over_real(a, Some(f32::from(ceiling))).unwrap();
            assert!(real > ms(2_000), "{level} {ceiling}: {real:?}");
            for (shift, handed) in [(100i64, true), (-300, false)] {
                let at = if handed {
                    start + real + ms(100)
                } else {
                    start + real - ms(300)
                };
                let asks = vec![
                    (ms(8_000), a, Priority::Skill, None),
                    (at, b, Priority::Skill, None),
                ];
                let (report, fates, seen) =
                    blend_steps(limits, level, ms(40_000), asks, |_| Asked::default());
                let why = format!("level {level} ceiling {ceiling} shift {shift}");
                assert_eq!(
                    fates.contains(&("clock-a", crate::moves::HANDED_ON)),
                    handed,
                    "{why} {fates:?}"
                );
                if handed {
                    assert!(fates.contains(&("clock-b", "taken: it plays")), "{why}");
                    assert_eq!(report.blends.taken, 1, "{why} {:?}", report.blends);
                    assert_no_jump(&won(&seen), ms(8_000), &why);
                } else {
                    let dropped = fates
                        .iter()
                        .any(|fate| fate.0 == "clock-b" && fate.1.starts_with("dropped"));
                    assert!(dropped, "{why} {fates:?}");
                    assert_eq!(report.blends.taken, 0, "{why}");
                }
            }
        }
    }
}

/// A blend begun over A, B asked 0.1 s after A's way home began; the flags
/// are the test's.
fn blended_steps(
    limits: Limits,
    asks_b_at: Duration,
    stop_at: Duration,
    flags: impl FnMut(Duration) -> Asked,
) -> (BodyReport, Fated, Vec<Beat>) {
    let (a, b) = (handed_clip("blend-a", 100), handed_clip("blend-b", -60));
    let asks = vec![
        (Duration::from_secs(8), a, Priority::Skill, None),
        (asks_b_at, b, Priority::Skill, None),
    ];
    blend_steps(limits, 1, stop_at, asks, flags)
}

/// When B is asked in [`blended_steps`]: 0.1 s after A's way home began.
fn asked_b_at(limits: Limits) -> Duration {
    let a = handed_clip("blend-a", 100);
    let probe = vec![(Duration::from_secs(8), a, Priority::Skill, None)];
    let (_, _, alone) = blend_steps(limits, 1, Duration::from_secs(30), probe, |_| {
        Asked::default()
    });
    began(&alone, "blend-a") + Duration::from_millis(2_100)
}

/// POINT 3a, blind while a blend plays: three reads missed on purpose 0.6 s
/// into B stand the carry and the clip still together (both clocks), so no
/// goal jumps, B ends in the same step, the blind steps later in time, and the
/// goals of each step after it are the run's with no miss, step for step.
#[test]
fn a_miss_in_the_middle_of_a_blend_holds_the_carry_and_the_clip_together() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let miss = ask + Duration::from_millis(600);
    let (_, _, clean) = blended_steps(limits, ask, Duration::from_secs(30), |_| Asked::default());
    let mut asked = false;
    let (report, fates, missed) = blended_steps(limits, ask, Duration::from_secs(30), move |now| {
        let due = !asked && now >= miss;
        asked |= due;
        Asked {
            missed_by_test: if due { 3 } else { 0 },
            ..Asked::default()
        }
    });
    assert_eq!(report.missed_reads, 3, "{report:?}");
    assert_eq!(report.blends.taken, 1, "{:?}", report.blends);
    assert_eq!(report.gestures_dropped, 0);
    assert!(fates.contains(&("blend-b", "taken: it plays")), "{fates:?}");
    assert!(
        !fates.iter().any(|fate| fate.1.contains("missed")),
        "{fates:?}"
    );
    assert_no_jump(&won(&missed), Duration::from_secs(8), "blind in a blend");
    let last = |seen: &[Beat]| seen.iter().rposition(|s| s.1 == Some("blend-b")).unwrap();
    // The clock the clip and the carry share stood still while blind: the same
    // step ends it, the wall time of that step is the blind steps later.
    let late = missed[last(&missed)].0 - clean[last(&clean)].0;
    assert_eq!(last(&missed), last(&clean), "the same step ends it");
    assert!(late >= TICK * 2 && late <= TICK * 4, "ended {late:?} late");
    // Past the miss, the goals of each step are the clean run's, step for step.
    let from = missed.iter().position(|s| s.0 >= miss).unwrap();
    for index in from..last(&clean) + 5 {
        let (now, then) = (missed[index].2, clean[index].2);
        for joint in 0..3 {
            assert!(
                now[joint].abs_diff(then[joint]) <= 6,
                "{index} {joint}: {now:?} against {then:?}"
            );
        }
    }
}

/// B asked in [`blended_steps`] with one read missed in the step before.
fn blended_with_a_blind_ask() -> (BodyReport, Fated, Vec<Beat>) {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let miss = ask - Duration::from_millis(20);
    let mut asked = false;
    blended_steps(limits, ask, Duration::from_secs(30), move |now| {
        let due = !asked && now >= miss;
        asked |= due;
        Asked {
            missed_by_test: u8::from(due),
            ..Asked::default()
        }
    })
}

/// POINT 3b, a gesture asked while a read is missed does not begin as a
/// blend: no blend is taken, the ease plays with no jump (a step or more with
/// nothing playing), then B plays.
#[test]
fn a_gesture_asked_while_a_read_is_missed_is_eased_to_and_not_blended() {
    let (report, fates, seen) = blended_with_a_blind_ask();
    assert_eq!(report.missed_reads, 1, "{report:?}");
    assert_eq!(report.blends.taken, 0, "{:?}", report.blends);
    assert!(
        fates.contains(&("blend-a", crate::moves::HANDED_ON)),
        "{fates:?}"
    );
    assert!(fates.contains(&("blend-b", "taken: it plays")), "{fates:?}");
    assert_no_jump(&won(&seen), Duration::from_secs(8), "blind ask");
    let (a, b) = (
        seen.iter().rposition(|s| s.1 == Some("blend-a")).unwrap(),
        seen.iter().position(|s| s.1 == Some("blend-b")).unwrap(),
    );
    assert!(b > a + 1, "{a} {b}");
    assert!(seen[a + 1..b].iter().all(|s| s.1.is_none()));
}

/// POINT 3b, as the blend code says it: a blend asked blind is counted
/// `fell_back` and said `a motor reading was missed`.
#[test]
fn a_gesture_asked_while_a_read_is_missed_is_counted_as_fallen_back() {
    let (report, _, _) = blended_with_a_blind_ask();
    assert_eq!(
        (report.blends.taken, report.blends.fell_back),
        (0, 1),
        "{:?}",
        report.blends
    );
    assert_eq!(
        report.blends.last,
        Some(("blend-b", "a motor reading was missed"))
    );
}

/// Runs the same event twice, once with B alone and once with B laid over A
/// on its way home, the event 0.6 s after B began: `(event, plain, blended)`,
/// each `(fates, steps)`.
#[allow(clippy::type_complexity)]
fn same_event_twice(
    limits: Limits,
    flags_for: impl Fn(Duration) -> Box<dyn FnMut(Duration) -> Asked>,
) -> (Duration, (Fated, Vec<Beat>), (Fated, Vec<Beat>)) {
    let ask = asked_b_at(limits);
    let event = ask + Duration::from_millis(600);
    let stop_at = Duration::from_secs(30);
    let (a, b) = (handed_clip("blend-a", 100), handed_clip("blend-b", -60));
    let plain = vec![(ask, b, Priority::Skill, None)];
    let both = vec![
        (Duration::from_secs(8), a, Priority::Skill, None),
        (ask, b, Priority::Skill, None),
    ];
    let (_, plain_fates, plain_seen) = blend_steps(limits, 1, stop_at, plain, flags_for(event));
    let (report, fates, seen) = blend_steps(limits, 1, stop_at, both, flags_for(event));
    assert_eq!(report.blends.taken, 1, "{:?}", report.blends);
    // The look-ahead takes a few steps while the old gesture plays on: the
    // blended one begins a little after the plain one, never before.
    let (plain_at, blend_at) = (began(&plain_seen, "blend-b"), began(&seen, "blend-b"));
    assert!(
        blend_at >= plain_at && blend_at <= plain_at + TICK * 20,
        "{plain_at:?} {blend_at:?}"
    );
    (event, (plain_fates, plain_seen), (fates, seen))
}

/// The fates said of B, which the two runs must say alike.
fn of_b(fates: &Fated) -> Fated {
    fates
        .iter()
        .filter(|fate| fate.0 == "blend-b")
        .copied()
        .collect()
}

/// The first step from `event` on with no gesture playing.
fn gone_at(seen: &[Beat], event: Duration) -> usize {
    seen.iter()
        .position(|s| s.0 >= event && s.1.is_none())
        .unwrap()
}

/// POINT 4, stop 0.6 s into B: a plain gesture and a blended one end in the
/// same step (nothing plays two steps after the stop is seen), with the same
/// fates for B, and no goal jumps.
#[test]
fn stop_in_the_middle_of_a_blend_acts_as_on_a_plain_gesture() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let event = ask + Duration::from_millis(600);
    let stop = |ev: Duration| -> (Duration, (Fated, Vec<Beat>)) {
        let (a, b) = (handed_clip("blend-a", 100), handed_clip("blend-b", -60));
        let asks = vec![
            (Duration::from_secs(8), a, Priority::Skill, None),
            (ask, b, Priority::Skill, None),
        ];
        let (report, fates, seen) = blend_steps(limits, 1, ev, asks, |_| Asked::default());
        assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
        assert_eq!(report.blends.taken, 1, "{:?}", report.blends);
        (ev, (fates, seen))
    };
    let (_, (fates, seen)) = stop(event);
    let plain = vec![(ask, handed_clip("blend-b", -60), Priority::Skill, None)];
    let (report, plain_fates, plain_seen) =
        blend_steps(limits, 1, event, plain, |_| Asked::default());
    assert_eq!(report.stop, Stop::Cancelled, "{report:?}");
    // The look-ahead takes a few steps while the old gesture plays on: the
    // blended one begins a little after the plain one, never before.
    let (plain_at, blend_at) = (began(&plain_seen, "blend-b"), began(&seen, "blend-b"));
    assert!(
        blend_at >= plain_at && blend_at <= plain_at + TICK * 20,
        "{plain_at:?} {blend_at:?}"
    );
    let (here, there) = (gone_at(&seen, event), gone_at(&plain_seen, event));
    assert_eq!(here, there, "the step it is gone in");
    assert!(seen[here].0 <= event + TICK * 2, "{:?}", seen[here]);
    assert!(seen[here..].iter().all(|s| s.1.is_none()));
    assert_eq!(of_b(&fates), of_b(&plain_fates));
    assert_no_jump(&won(&seen), Duration::from_secs(8), "stop in a blend");
    assert_no_jump(&won(&plain_seen), Duration::from_secs(8), "stop, plain");
}

/// POINT 4, a hand (the test input's, `held_by_test`) 0.6 s into B: a plain
/// gesture and a blended one end by it in the same step, `ended: by a hand`,
/// eased out with no jump.
#[test]
fn a_hand_in_the_middle_of_a_blend_acts_as_on_a_plain_gesture() {
    let limits = Limits {
        give_way: Some(GiveWay::Return),
        ..blend_limits(None)
    };
    let hand = |event: Duration| -> Box<dyn FnMut(Duration) -> Asked> {
        Box::new(move |now| Asked {
            held_by_test: now >= event && now < event + Duration::from_secs(4),
            ..Asked::default()
        })
    };
    let (event, (plain_fates, plain), (fates, seen)) = same_event_twice(limits, hand);
    let (here, there) = (gone_at(&seen, event), gone_at(&plain, event));
    assert_eq!(here, there, "the step it is gone in");
    assert!(seen[here..].iter().all(|s| s.1.is_none()));
    assert_eq!(of_b(&fates), of_b(&plain_fates));
    assert!(
        fates.contains(&("blend-b", crate::moves::ENDED_BY_HAND)),
        "{fates:?}"
    );
    assert_no_jump(&won(&seen), Duration::from_secs(8), "hand in a blend");
    assert_no_jump(&won(&plain), Duration::from_secs(8), "hand, plain");
    assert_eq!(
        seen.iter().map(|s| s.5).collect::<Vec<_>>(),
        plain.iter().map(|s| s.5).collect::<Vec<_>>(),
        "the hand is said in the same steps"
    );
}

/// POINT 4, a lease let go (and a limp base) 0.6 s into B: as on a plain
/// gesture, and as the existing statement of the code has it, neither ends
/// it; B plays on to its end in the same step in both, no goal jumps.
#[test]
fn a_lease_let_go_in_the_middle_of_a_blend_acts_as_on_a_plain_gesture() {
    let limits = blend_limits(None);
    type Flags = Box<dyn FnMut(Duration) -> Asked>;
    let let_go = |event: Duration| -> Flags {
        Box::new(move |now| Asked {
            held: now < event,
            ..Asked::default()
        })
    };
    let limp = |event: Duration| -> Flags {
        Box::new(move |now| Asked {
            held: true,
            limp: (event..event + Duration::from_millis(1_200)).contains(&now),
            ..Asked::default()
        })
    };
    let kept = |_: Duration| -> Flags {
        Box::new(|_| Asked {
            held: true,
            ..Asked::default()
        })
    };
    let end = |seen: &[Beat]| seen.iter().rposition(|s| s.1 == Some("blend-b")).unwrap();
    let (_, (_, kept_plain), (kept_fates, kept_seen)) = same_event_twice(limits, kept);
    for (name, flags) in [("let go", let_go as fn(Duration) -> Flags), ("limp", limp)] {
        let (event, (plain_fates, plain), (fates, seen)) = same_event_twice(limits, flags);
        // The blended one begins a few steps after the plain one (the look-ahead), and ends as many after.
        assert!(
            end(&seen) >= end(&plain) && end(&seen) <= end(&plain) + 20,
            "{name}: the step it ends in"
        );
        assert_eq!(
            end(&seen),
            end(&kept_seen),
            "{name}: as with the lease kept"
        );
        assert_eq!(end(&plain), end(&kept_plain), "{name}");
        assert!(
            seen[end(&seen)].0 > event + Duration::from_secs(1),
            "{name}"
        );
        assert_eq!(of_b(&fates), of_b(&plain_fates), "{name}");
        assert_eq!(of_b(&fates), of_b(&kept_fates), "{name}");
        assert_no_jump(&won(&seen), Duration::from_secs(8), name);
    }
}
/// A clip that raises the shoulder 40 and the elbow 80 counts over 1.5 s, holds 1 s and lowers them over 1.5 s.
static ARM_RISE: crate::clips::Clip = crate::clips::Clip {
    name: "arm-rise",
    step_ms: 500,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 0, 20, 40],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 20, 40],
        [0, 0, 0, 0, 0],
    ],
};

/// One step of `arm_rise_run`: (time, gesture, stand, arm goals, glimpse stalls of the elbow).
type RiseStep = (Duration, Option<&'static str>, f32, [u16; 2], u16, [f32; 2]);

/// `ARM_RISE` asked of a standing lamp at 10 s: every step's (time, gesture, stand, arm goals, glimpse stalls of the elbow).
#[allow(clippy::type_complexity)]
fn arm_rise_run(prepare: impl FnOnce(&mut Lamp)) -> Vec<RiseStep> {
    arm_run(ARM_RISE, prepare)
}

/// `clip` asked of a standing lamp at 10 s, as `arm_rise_run` does.
#[allow(clippy::type_complexity)]
fn arm_run(clip: crate::clips::Clip, prepare: impl FnOnce(&mut Lamp)) -> Vec<RiseStep> {
    arm_scene(clip, standing(100, 60), |_| false, prepare).1
}

/// `arm_run` on any `stand`, and `asleep(time)` asks the lamp to stand no more (a fold) from the first time it says so: the report and every step.
#[allow(clippy::type_complexity)]
fn arm_scene(
    clip: crate::clips::Clip,
    stand: Standing,
    mut asleep: impl FnMut(Duration) -> bool + 'static,
    prepare: impl FnOnce(&mut Lamp),
) -> (BodyReport, Vec<RiseStep>) {
    // A move is a leaked clip kept by `moves`: the one asked here is made one.
    let rise: &'static crate::clips::Clip = Box::leak(Box::new(clip));
    crate::moves::kept_for_test(rise);
    let (mut lamp, mut clock) = folded(Duration::from_secs(20));
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    prepare(&mut lamp);
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mut asked = false;
    let mut seen = Vec::new();
    let report = run_alive(
        &mut lamp,
        &mut clock,
        Limits {
            give_way: Some(GiveWay::Return),
            ..gesture_limits()
        },
        Some(HOME),
        Some(stand),
        None,
        || Some((Mood::Resting, 0)),
        move || {
            let due = !asked && time.get() >= Duration::from_secs(10);
            asked |= due;
            Asked {
                gesture: due.then_some(rise),
                stand_share: asleep(time.get()).then_some(0.0),
                ..Asked::default()
            }
        },
        |glimpse| {
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.stand,
                glimpse.arm_goals,
                glimpse.stalls[4],
                glimpse.arm_led,
            ))
        },
    );
    (report, seen)
}

/// The lead (`crate::lead`): a rising clip's shoulder and elbow goals go past the clip by the sag, at most 25 and 40 counts, and
/// are back on the stand's own goals once the clip is over.
#[test]
fn a_rising_arm_clip_is_led_by_the_sag_and_the_lead_eases_out_when_it_ends() {
    let seen = arm_rise_run(|_| {});
    let (shoulder, elbow) = (2_650u16, 2_600u16);
    let played: Vec<_> = seen.iter().filter(|s| s.1 == Some("arm-rise")).collect();
    assert!(!played.is_empty(), "the clip never played");
    let most = |index: usize, rest: u16| {
        played
            .iter()
            .map(|s| s.3[index].saturating_sub(rest))
            .max()
            .unwrap()
    };
    assert_eq!(most(0, shoulder), 40 + 25, "shoulder");
    assert_eq!(most(1, elbow), 80 + 40, "elbow");
    // Over: the first step after the clip, still standing and with the arm back, is on the stand's goals; later ones stay there.
    let over = seen
        .iter()
        .skip_while(|s| s.1 != Some("arm-rise"))
        .skip_while(|s| s.1 == Some("arm-rise"))
        .find(|s| s.2 >= 1.0 && s.3[1] <= elbow + 2)
        .expect("the arm never came back");
    assert!(over.3[0] <= shoulder + 2, "{over:?}");
    // Eased: no step moves an arm goal by more than the clip's own step plus the lead's.
    let largest = seen
        .windows(2)
        .filter(|w| w[0].2 >= 1.0 && w[1].2 >= 1.0)
        .map(|w| w[0].3[1].abs_diff(w[1].3[1]))
        .max()
        .unwrap();
    assert!(largest <= ARM_GOAL_STEP, "{largest}");
}

/// One missed reading while the clip holds its peak: the lead is held, not dropped (40 counts in one 20 ms step would be a jerk).
#[test]
fn a_missed_reading_holds_the_lead_and_does_not_drop_it() {
    let ms = Duration::from_millis;
    let baseline = arm_rise_run(|_| {});
    let first = baseline
        .iter()
        .find(|s| s.1 == Some("arm-rise"))
        .expect("the clip never played")
        .0;
    // 1.2 s into the clip: the rise is over (peak from 1.0 s), the lead is at its cap, the clip holds.
    let (from, until) = (first + ms(1_200), first + ms(1_240));
    let seen = arm_rise_run(|lamp| {
        lamp.silent_from = Some(from);
        lamp.silent_until = Some(until);
    });
    let at =
        |run: &[RiseStep], time: Duration| run.iter().find(|s| s.0 >= time).map(|s| s.3).unwrap();
    for offset in [0u64, 20, 40, 60, 100, 200, 300] {
        let time = from + ms(offset);
        let (without, with) = (at(&baseline, time), at(&seen, time));
        assert!(
            with[1] + 3 >= without[1] && with[0] + 3 >= without[0],
            "{offset} ms after the miss: {with:?} against {without:?} without it"
        );
    }
    // And it is a miss that was read as one: the clip's own steps plus the lead's rate are all that moves a goal.
    let step = |run: &[RiseStep]| {
        run.windows(2)
            .filter(|w| w[0].2 >= 1.0 && w[1].2 >= 1.0)
            .map(|w| w[0].3[1].abs_diff(w[1].3[1]))
            .max()
            .unwrap()
    };
    assert!(
        step(&seen) <= step(&baseline) + 1,
        "{} against {}",
        step(&seen),
        step(&baseline)
    );
}

/// A gentle hand on the elbow (under the lead's own hand load) while the clip rises: the stall rule's hold, 1.5 s later, is kept, no lead is
/// added after it begins, and no goal steps more than a step.
#[test]
fn a_gentle_hand_on_the_elbow_has_the_lead_gone_when_its_hold_begins() {
    let ms = Duration::from_millis;
    // 0.2 s into the clip, as the same run without a hand has it: where the elbow's goal is, and when.
    let baseline = arm_rise_run(|_| {});
    let first = baseline
        .iter()
        .find(|s| s.1 == Some("arm-rise"))
        .expect("the clip never played")
        .0;
    let (from, until) = (first + ms(200), first + ms(3_500));
    let at = baseline
        .iter()
        .find(|s| s.0 >= from)
        .map(|s| f32::from(s.3[1]))
        .unwrap();
    let seen = arm_rise_run(|lamp| {
        lamp.hand = Some((from, until, 2, at + 20.0));
        lamp.strains = vec![(from, until, 2, 200)];
    });
    let begun = seen
        .iter()
        .position(|s| s.4 >= 1)
        .expect("the hand was never taken as a hold");
    let held = seen[begun].3[1];
    // The hold is made of the pose without the lead: it stays for as long as the hand does, not one step.
    assert!(
        seen[begun..]
            .iter()
            .take_while(|s| s.0 < until)
            .all(|s| s.3[1] <= held),
        "{:?}",
        &seen[begun..begun + 8]
    );
    assert_eq!(
        seen[begun].1,
        Some("arm-rise"),
        "the hold must begin while the clip plays"
    );
    assert!(
        seen.windows(2)
            .all(|w| w[0].3[1].abs_diff(w[1].3[1]) <= ARM_GOAL_STEP)
    );
}

/// A hand pushing the elbow hard while the clip rises: the lead is gone on the next step, not after the stall rule's 1.5 s, so the lamp
/// does not push on into the hand; and the hold the stall rule makes later is on the pose without the lead, so it stays.
#[test]
fn a_hard_hand_on_the_elbow_takes_the_lead_off_on_the_next_step_and_its_hold_stays() {
    let ms = Duration::from_millis;
    let elbow = 2_600u16;
    let baseline = arm_rise_run(|_| {});
    let first = baseline
        .iter()
        .find(|s| s.1 == Some("arm-rise"))
        .expect("the clip never played")
        .0;
    // With the lead the goal reaches the clip's 80 plus the lead's 40 by 1.4 s.
    let peak = |run: &[RiseStep], from: Duration| {
        run.iter()
            .filter(|s| s.0 >= from && s.0 <= from + ms(300))
            .map(|s| s.3[1])
            .max()
            .unwrap()
    };
    let led = peak(&baseline, first + ms(1_200));
    assert!(led >= elbow + 80 + 30, "the lead never came: {led}");
    let (from, until) = (first + ms(200), first + ms(3_500));
    let at = baseline
        .iter()
        .find(|s| s.0 >= from)
        .map(|s| f32::from(s.3[1]))
        .unwrap();
    let seen = arm_rise_run(|lamp| {
        lamp.hand = Some((from, until, 2, at + 20.0));
        lamp.strains = vec![(from, until, 2, 600)];
    });
    // Within 1.4 s of the clip's start (long before the stall rule's 1.5 s) the goal is the clip's own, no lead on it.
    let gone = peak(&seen, first + ms(1_000));
    assert!(
        gone <= elbow + 80 + 3,
        "the lead went on into the hand: {gone}"
    );
    // The hold the stall rule makes after that is kept: no goal rises past it while the hand stays.
    let begun = seen
        .iter()
        .position(|s| s.4 >= 1)
        .expect("the hand was never taken as a hold");
    let held = seen[begun].3[1];
    let kept = seen[begun..]
        .iter()
        .take_while(|s| s.0 < until)
        .all(|s| s.3[1] <= held + 3);
    assert!(kept, "the hold was dropped: {:?}", &seen[begun..begun + 20]);
}

/// A clip that raises the shoulder 40 and the elbow 80 counts over 1 s and holds there for 8 s: the lead stays at its cap.
static ARM_PLATEAU: crate::clips::Clip = crate::clips::Clip {
    name: "arm-plateau",
    step_ms: 500,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 0, 20, 40],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 40, 80],
        [0, 0, 0, 20, 40],
        [0, 0, 0, 0, 0],
    ],
};

/// A gentle hand (a load under the lead's own hand load) arrives on the elbow with the lead at its cap: the stall rule makes its hold
/// 1.5 s later, of the pose without the lead, so the hold is kept for as long as the hand stays, not dropped the next step.
#[test]
fn a_hold_made_under_a_gentle_hand_is_of_the_pose_without_the_lead_and_stays() {
    let ms = Duration::from_millis;
    let elbow = 2_600u16;
    let baseline = arm_run(ARM_PLATEAU, |_| {});
    let first = baseline
        .iter()
        .find(|s| s.1 == Some("arm-plateau"))
        .expect("the clip never played")
        .0;
    let (from, until) = (first + ms(1_500), first + ms(5_500));
    let at = baseline
        .iter()
        .find(|s| s.0 >= from)
        .map(|s| f32::from(s.3[1]))
        .unwrap();
    assert!(
        at >= f32::from(elbow) + 80.0 + 30.0,
        "the lead was not at its cap: {at}"
    );
    let seen = arm_run(ARM_PLATEAU, |lamp| {
        lamp.hand = Some((from, until, 2, at + 20.0));
        lamp.strains = vec![(from, until, 2, 200)];
    });
    let begun = seen
        .iter()
        .position(|s| s.4 >= 1)
        .expect("the hand was never taken as a hold");
    let held = seen[begun].3[1];
    assert!(
        seen[begun..]
            .iter()
            .take_while(|s| s.0 < until)
            .all(|s| s.3[1] <= held + 3),
        "{:?}",
        &seen[begun..begun + 8]
    );
}

/// A clip that raises the arm the other way round (counts down from the pose), over 1 s, and holds 8 s: for a lamp whose "up" is the smaller count.
static ARM_PLATEAU_DOWN: crate::clips::Clip = crate::clips::Clip {
    name: "arm-plateau-down",
    step_ms: 500,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 0, -20, -40],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -40, -80],
        [0, 0, 0, -20, -40],
        [0, 0, 0, 0, 0],
    ],
};

/// The most the lead added to the shoulder and the elbow, as the steps saw it (the larger magnitude, with its sign).
fn most_led(seen: &[RiseStep]) -> [f32; 2] {
    [0, 1].map(|index| {
        seen.iter().map(|s| s.5[index]).fold(0.0f32, |most, led| {
            if led.abs() > most.abs() { led } else { most }
        })
    })
}

/// "Up" is the smaller count on a lamp whose stand is below its fold: the lead goes that way (negative as written), at the same caps.
#[test]
fn a_lamp_whose_up_is_the_smaller_count_is_led_down_the_counts() {
    let down = Standing::new(
        [2_050, 2_047],
        [1_900, 2_044, 2_015, 1_450, 1_400],
        100,
        4,
        60,
        [950, 950],
    )
    .unwrap();
    let (_, seen) = arm_scene(ARM_PLATEAU_DOWN, down, |_| false, |_| {});
    let played: Vec<_> = seen
        .iter()
        .filter(|s| s.1 == Some("arm-plateau-down"))
        .collect();
    assert!(!played.is_empty(), "the clip never played");
    assert_eq!(
        most_led(&seen),
        [-crate::lead::CAP[0], -crate::lead::CAP[1]]
    );
    // The goal went past the clip's own 40 and 80 counts, down.
    let (shoulder, elbow) = (1_450u16, 1_400u16);
    assert_eq!(
        played.iter().map(|s| s.3[1]).min().unwrap(),
        elbow - 80 - 40
    );
    assert_eq!(
        played.iter().map(|s| s.3[0]).min().unwrap(),
        shoulder - 40 - 25
    );
}

/// A fold (put to sleep) with the lead at its cap: the lead is gone on the very next step, not eased out.
#[test]
fn a_fold_takes_the_lead_off_at_once_whatever_it_had_reached() {
    let ms = Duration::from_millis;
    let baseline = arm_run(ARM_PLATEAU, |_| {});
    let first = baseline
        .iter()
        .find(|s| s.1 == Some("arm-plateau"))
        .expect("the clip never played")
        .0;
    assert!(
        baseline
            .iter()
            .any(|s| s.0 >= first + ms(2_500) && s.5[1] >= crate::lead::CAP[1]),
        "the lead never reached its cap"
    );
    let sleep_at = first + ms(2_500);
    let (_, seen) = arm_scene(
        ARM_PLATEAU,
        standing(100, 60),
        move |now| now >= sleep_at,
        |_| {},
    );
    let begun = seen
        .iter()
        .position(|s| s.0 >= sleep_at)
        .expect("never slept");
    let before = seen[begun - 1].5[1];
    assert!(
        before >= crate::lead::CAP[1],
        "no lead to take off: {before}"
    );
    assert!(
        seen[begun + 1..begun + 6].iter().all(|s| s.5 == [0.0; 2]),
        "{:?}",
        &seen[begun..begun + 6]
    );
}

/// A clip that raises the shoulder 10 counts "up" (down the counts) and holds for 4 s, on a lamp whose up is the smaller count and
/// whose stand is 0.5 mm inside V1's 22 mm back-lean line.
static ARM_NEAR_THE_LINE: crate::clips::Clip = crate::clips::Clip {
    name: "arm-near-the-line",
    step_ms: 500,
    frames: &[
        [0, 0, 0, 0, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, -10, 0],
        [0, 0, 0, 0, 0],
    ],
};

/// The anti-tip rule judges the goal as it is written, led: a clip that stays inside V1's 22 mm back-lean line by itself, but not once the
/// lead's 25 counts are on its shoulder, has its steps cut short.
#[test]
fn the_anti_tip_rule_judges_the_led_goal_and_cuts_it() {
    let back =
        |shoulder: f32| crate::cog::lean_back_mm([2_015.0, shoulder, 1_800.0, 2_044.0, 1_900.0]);
    // The premises: the clip alone is inside the line, led it would not be.
    let (unled, led) = (
        back(1_700.0 - 10.0),
        back(1_700.0 - 10.0 - crate::lead::CAP[0]),
    );
    assert!(unled < 22.0 && led > 22.0, "{unled} {led}");
    let stand = Standing::new(
        [2_050, 2_047],
        [1_900, 2_044, 2_015, 1_700, 1_800],
        100,
        4,
        60,
        [950, 950],
    )
    .unwrap();
    let (report, seen) = arm_scene(ARM_NEAR_THE_LINE, stand, |_| false, |_| {});
    assert_eq!(
        most_led(&seen)[0],
        -crate::lead::CAP[0],
        "{:?}",
        most_led(&seen)
    );
    assert!(report.tipping.cuts >= 1, "{:?}", report.tipping);
    assert_eq!(report.tipping.refused, 0, "{:?}", report.tipping);
}

/// The look-ahead takes steps, not a long one: the old gesture plays on
/// while the sum is looked at, and the new one begins within a few steps.
#[test]
fn the_old_gesture_plays_on_while_the_blend_is_looked_at() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let (a, b) = (handed_clip("blend-a", 100), handed_clip("blend-b", -60));
    let asks = vec![
        (Duration::from_secs(8), a, Priority::Skill, None),
        (ask, b, Priority::Skill, None),
    ];
    let (report, _, seen) = blend_steps(limits, 1, Duration::from_secs(30), asks, |_| {
        Asked::default()
    });
    assert_eq!(report.blends.taken, 1, "{:?}", report.blends);
    let began_b = began(&seen, "blend-b");
    let between: Vec<_> = seen
        .iter()
        .filter(|s| s.0 >= ask && s.0 < began_b)
        .collect();
    assert!(
        !between.is_empty(),
        "the blend began at the ask: no look-ahead steps"
    );
    assert!(
        between.iter().all(|s| s.1 == Some("blend-a")),
        "the old gesture plays on meanwhile: {between:?}"
    );
    assert!(began_b <= ask + TICK * 20, "{began_b:?} {ask:?}");
    assert_no_jump(&won(&seen), Duration::from_secs(8), "look-ahead");
}

/// A move of 10 s, 100 ms a frame, whose pitch rises to `peak` in 1.5 s, stays
/// until 2 s and comes home by 10 s, so the sum is looked at over 500 ticks.
fn long_clip(name: &'static str, peak: i16) -> &'static Clip {
    let frames: Vec<[i16; 5]> = (0..=100)
        .map(|k: i16| {
            let x = match k {
                0..=15 => f32::from(k) / 15.0,
                16..=20 => 1.0,
                _ => 1.0 - (f32::from(k) - 20.0) / 80.0,
            };
            let eased = x * x * (3.0 - 2.0 * x);
            [(f32::from(peak) * eased) as i16, 0, 0, 0, 0]
        })
        .collect();
    let clip: &'static Clip = Box::leak(Box::new(Clip {
        name,
        step_ms: 100,
        frames: Box::leak(frames.into_boxed_slice()),
    }));
    crate::blend::register(clip, 8_000);
    clip
}

/// Eighth's third read, 1: a long clip's look takes many steps, and the old
/// gesture (on its way home at 75 counts a second) moves all the while. The
/// carry is made from where it is when the look ends and judged as it is: the
/// blend is taken, with no goal jumping, not thrown away for having moved.
#[test]
fn a_long_clip_is_blended_over_an_old_gesture_that_is_still_moving() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let (a, b) = (handed_clip("blend-a", 150), long_clip("blend-long", -60));
    let asks = vec![
        (Duration::from_secs(8), a, Priority::Skill, None),
        (ask, b, Priority::Skill, None),
    ];
    let (report, _, seen) = blend_steps(limits, 1, Duration::from_secs(30), asks, |_| {
        Asked::default()
    });
    assert_eq!(
        (report.blends.taken, report.blends.fell_back),
        (1, 0),
        "{:?}",
        report.blends
    );
    let between = seen
        .iter()
        .filter(|s| s.0 >= ask && s.1 == Some("blend-a"))
        .count();
    assert!(
        between > 10,
        "the look took {between} steps: not a long one"
    );
    assert_no_jump(&won(&seen), Duration::from_secs(8), "long look");
}

/// Eighth's 2: a look whose old gesture ended on its own first is counted and
/// said, and a replace is charged at that moment.
#[test]
fn a_look_outlived_by_its_gesture_is_counted_as_fallen_back() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    // The old one ends 1.9 s after its hand-over; the ask comes at 2.1 s... so
    // ask later in its way home: the last of the 4 s, where the look cannot
    // finish before the end of the old clip.
    let late = ask + Duration::from_millis(1_650);
    let (a, b) = (handed_clip("blend-a", 100), long_clip("blend-long", -60));
    let asks = vec![
        (Duration::from_secs(8), a, Priority::Skill, None),
        (late, b, Priority::Skill, None),
    ];
    let (report, _, seen) = blend_steps(limits, 1, Duration::from_secs(30), asks, |_| {
        Asked::default()
    });
    assert_eq!(report.blends.taken, 0, "{:?}", report.blends);
    assert_eq!(report.blends.fell_back, 1, "{:?}", report.blends);
    assert_eq!(
        report.blends.last,
        Some(("blend-long", "the old one ended first"))
    );
    assert_no_jump(&won(&seen), Duration::from_secs(8), "old one ended first");
}

/// Eighth's 5 and 6: a hand, or a pause, coming while the sum is looked at
/// ends the look; the new ask is dropped with its own fate, the old gesture is
/// not said replaced or handed on (it is left to the hand's or the pause's own
/// rule), and the blend is not begun over the hand.
#[test]
fn a_hand_or_a_pause_while_the_blend_is_looked_at_has_its_own_fate() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let hand_at = ask + Duration::from_millis(100);
    for pause in [false, true] {
        let (a, b) = (handed_clip("blend-a", 100), long_clip("blend-long", -60));
        let asks = vec![
            (Duration::from_secs(8), a, Priority::Skill, None),
            (ask, b, Priority::Skill, None),
        ];
        let (report, fates, seen) =
            blend_steps(limits, 1, Duration::from_secs(30), asks, move |now| {
                let on = now >= hand_at && now < hand_at + Duration::from_millis(40);
                Asked {
                    held_by_test: on && !pause,
                    paused: on && pause,
                    ..Asked::default()
                }
            });
        assert_eq!(report.blends.taken, 0, "{pause} {:?}", report.blends);
        assert!(report.blends.fell_back <= 1, "{pause} {:?}", report.blends);
        assert!(
            !fates.iter().any(|f| f.0 == "blend-a"
                && (f.1 == crate::moves::HANDED_ON || f.1 == crate::moves::REPLACED)),
            "{pause} {fates:?}"
        );
        assert!(
            fates
                .iter()
                .any(|f| f.0 == "blend-long" && f.1.starts_with("dropped:")),
            "{pause} {fates:?}"
        );
        assert_no_jump(&won(&seen), Duration::from_secs(8), "hand in a look");
    }
}

/// Eighth's 5: a name call during the look is not the old one's end (it ran
/// out), and the replace is charged once, as without the call.
#[test]
fn a_name_call_during_the_look_neither_ends_the_old_one_nor_counts_as_its_end() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    // The call at each step through the look and just after it.
    for after_ms in (20..=500).step_by(20) {
        let (a, b) = (handed_clip("blend-a", 100), long_clip("blend-long", -60));
        let asks = vec![
            (Duration::from_secs(8), a, Priority::Skill, None),
            (ask, b, Priority::Skill, Some("control:test")),
        ];
        let call_at = ask + Duration::from_millis(after_ms);
        let (report, fates, _) =
            blend_steps(limits, 1, Duration::from_secs(30), asks, move |now| Asked {
                called: now >= call_at,
                ..Asked::default()
            });
        // A name call is not an end of the old one ("ended first" is for a
        // clip that ran out), and the look goes on: the blend is taken, and
        // the old one is told replaced exactly once.
        assert_ne!(
            report.blends.last.map(|l| l.1),
            Some("the old one ended first"),
            "{after_ms} {report:?}"
        );
        assert_eq!(report.blends.fell_back, 0, "{after_ms} {report:?}");
        assert_eq!(
            fates
                .iter()
                .filter(|f| f.0 == "blend-a" && f.1 == crate::moves::REPLACED)
                .count(),
            1,
            "{after_ms} {fates:?}"
        );
    }
}

/// The lead's must: a name call during the look still wins. The call is
/// heard at each step from the ask on through the look and after it. Either
/// the old gesture ends by the conversation (the look is dropped), or the
/// blend began and the call ends that; either way no more than 2 steps from
/// the call, as a plain gesture, and nothing of the pair plays on.
#[test]
fn a_name_call_during_the_look_ends_the_old_gesture_within_two_steps() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let mut worst = 0;
    for after_ms in (0..=600).step_by(20) {
        let (a, b) = (handed_clip("blend-a", 100), long_clip("blend-long", -60));
        let asks = vec![
            (Duration::from_secs(8), a, Priority::Skill, None),
            (ask, b, Priority::Skill, Some("control:test")),
        ];
        let call = ask + Duration::from_millis(after_ms);
        let (report, fates, seen) = blend_steps_called(
            limits,
            1,
            Duration::from_secs(30),
            asks,
            |_| Asked::default(),
            Some(call),
        );
        // Either the call ends the old one in the look, or the blend began and
        // the call ends that.
        let by_call = crate::moves::ended(Priority::Conversation);
        assert!(
            fates.contains(&("blend-a", by_call)) || fates.contains(&("blend-long", by_call)),
            "{after_ms} {fates:?} {:?}",
            report.blends
        );
        // Steps from the call until neither gesture of the pair is the one
        // playing, a blended one included.
        let over = seen
            .iter()
            .position(|step| {
                step.0 >= call && step.1 != Some("blend-a") && step.1 != Some("blend-long")
            })
            .expect("the pair is still playing");
        let first = seen.iter().position(|step| step.0 >= call).unwrap();
        let steps = over - first;
        worst = worst.max(steps);
        eprintln!(
            "call_after {after_ms} ms: {steps} steps, {:?}",
            report.blends
        );
    }
    assert!(worst <= 2, "the call took {worst} steps to end the gesture");
}

/// Is the gesture late to its word? From the ask to the first step the new
/// one plays, a blend (looked at ahead while the old plays on) against
/// today's way (the old one eased home first), same clips, same ask.
#[test]
fn a_blend_begins_no_later_than_the_ease_it_replaces() {
    let limits = blend_limits(None);
    let ask = asked_b_at(limits);
    let one = |old: &'static Clip, new: &'static Clip| {
        let asks = vec![
            (Duration::from_secs(8), old, Priority::Skill, None),
            (ask, new, Priority::Skill, Some("control:test")),
        ];
        let (report, _, seen) = blend_steps(limits, 1, Duration::from_secs(30), asks, |_| {
            Asked::default()
        });
        (report, began(&seen, new.name).saturating_sub(ask))
    };
    // The same clips with no hand-over point: the old way.
    let plain_old = {
        let frames: Vec<[i16; 5]> = handed_clip("p-a", 100).frames.to_vec();
        Box::leak(Box::new(Clip {
            name: "p-a",
            step_ms: 100,
            frames: Box::leak(frames.into_boxed_slice()),
        })) as &'static Clip
    };
    let (blended, late) = one(handed_clip("l-a", 100), long_clip("l-long", -60));
    let (eased, today) = one(plain_old, long_clip("l-long2", -60));
    eprintln!("ask_to_first_move blended {late:?} today {today:?}");
    assert_eq!(blended.blends.taken, 1, "{:?}", blended.blends);
    assert_eq!(eased.blends.taken, 0, "{:?}", eased.blends);
    assert!(late <= today, "blended {late:?} against today {today:?}");
}

/// Only a skill's ask is laid over a gesture on its way home. The
/// conversation's ask over the same gesture, past the same point, takes the
/// old way: with arbitration it ends the gesture as any higher ask does and
/// waits for the ease, without it is dropped. Nothing is blended or said
/// handed on.
#[test]
fn a_conversations_ask_on_the_way_home_is_not_blended() {
    let ms = Duration::from_millis;
    for arbitration in [true, false] {
        let (first, second) = (handed_clip("conv-a", 100), handed_clip("conv-b", -60));
        let asks = vec![
            (ms(8_000), first, Priority::Skill, None),
            (ms(10_400), second, Priority::Conversation, None),
        ];
        let (report, fates, _, _) = replace_run(arbitration, asks, 20);
        assert_eq!(report.blends.taken, 0, "{arbitration} {fates:?}");
        assert_eq!(report.blends.fell_back, 0, "{arbitration} {fates:?}");
        let expected: Fated = if arbitration {
            vec![
                ("conv-a", "taken: it plays"),
                ("conv-a", crate::moves::ended(Priority::Conversation)),
                ("conv-b", "taken: it plays"),
            ]
        } else {
            vec![
                ("conv-a", "taken: it plays"),
                ("conv-b", "dropped: another gesture plays"),
            ]
        };
        assert_eq!(fates, expected, "{arbitration}");
    }
}

/// The anti-tip check at the step a blended gesture begins judges it on the
/// pose without the old gesture, as the look did. The old one leans the arm
/// out by `lean`, the new one leans it out by `lean` too, but only after the
/// fade is over: each is inside the line, and the new one laid on the goals
/// as written (the old offset still in them) would be past it.
#[test]
fn a_blended_gesture_is_not_refused_for_the_lean_of_the_one_it_is_laid_over() {
    let ms = Duration::from_millis;
    let stand = [1_900, 2_044, 2_015, 2_650, 2_600];
    let mm = |lean: i16| crate::cog::worst_frame(stand, &[[0, 0, 0, lean, -lean]]).1;
    let lean = (1..=360i16)
        .rev()
        .find(|lean| mm(*lean) < 0.75 * crate::cog::CLIP_MM)
        .unwrap();
    assert!(mm(2 * lean - lean / 8) > crate::cog::CLIP_MM, "{lean}");
    let make = |name: &'static str, frames: usize, share: &dyn Fn(f32) -> f32| {
        let frames: Vec<[i16; 5]> = (0..=frames)
            .map(|k| {
                let x = share(k as f32 / 10.0).clamp(0.0, 1.0);
                let at = (f32::from(lean) * x * x * (3.0 - 2.0 * x)) as i16;
                [0, 0, 0, at, -at]
            })
            .collect();
        let clip: &'static Clip = Box::leak(Box::new(Clip {
            name,
            step_ms: 100,
            frames: Box::leak(frames.into_boxed_slice()),
        }));
        clip
    };
    // Out in 2 s, held to 4 s, home by 7 s; its way home may be handed over from 3 s.
    let first = make("lean-a", 70, &|t| (t / 2.0).min((7.0 - t) / 3.0));
    crate::blend::register(first, 3_000);
    // Still for 3 s (the fade is 2.4 s), out by 5.5 s, home by 8.5 s.
    let second = make("lean-b", 85, &|t| ((t - 3.0) / 2.5).min((8.5 - t) / 2.5));
    let asks = vec![
        (ms(8_000), first, Priority::Skill, None),
        (ms(11_100), second, Priority::Skill, None),
    ];
    let (report, fates, _, _) = replace_run(true, asks, 24);
    assert_eq!(report.blends.taken, 1, "{:?} {fates:?}", report.blends);
    assert_eq!(report.tipping.refused, 0, "{:?} {fates:?}", report.tipping);
    assert_eq!(
        fates,
        [
            ("lean-a", "taken: it plays"),
            ("lean-a", crate::moves::HANDED_ON),
            ("lean-b", "taken: it plays"),
        ]
    );
}

/// A long dance's two asks, as pai-skills sends them: the dance, and the same
/// dance again just after the first began, from the same skill.
fn long_dance(
    clip: &'static Clip,
    level: u8,
    stop_at: Duration,
    flags: impl FnMut(Duration) -> Asked,
) -> (BodyReport, Fated, Vec<Beat>) {
    // As the product hears them: the skill's name, no priority of its own.
    long_dance_as(clip, level, Priority::Conversation, false, stop_at, flags)
}

thread_local! {
    /// A test's own limits for a long dance's run, over the product's.
    #[allow(clippy::type_complexity)]
    static DANCE_LIMITS: std::cell::Cell<Option<fn(Limits) -> Limits>> =
        const { std::cell::Cell::new(None) };
    /// Only the first of the two asks: the same dance alone.
    static DANCE_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The reach map a long dance's run holds, when a test gives it one.
    static DANCE_MAP: std::cell::Cell<Option<&'static crate::reach_map::ReachMap>> =
        const { std::cell::Cell::new(None) };
    /// What `body/gesture` says of a long dance's run, with the step it is
    /// said at: the body's real glimpses through [`crate::bus_out::GestureSaid`].
    static DANCE_NEWS: std::cell::RefCell<Vec<(u64, &'static str, pai_msgs::GestureState)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn long_dance_as(
    clip: &'static Clip,
    level: u8,
    by: Priority,
    lively: bool,
    stop_at: Duration,
    flags: impl FnMut(Duration) -> Asked,
) -> (BodyReport, Fated, Vec<Beat>) {
    let ms = Duration::from_millis;
    // As the product's body runs: without `--arbitration`.
    let map = DANCE_MAP.with(std::cell::Cell::get);
    let mut limits = Limits {
        arbitration: false,
        reach_map: map,
        reach_refuse: map.is_some(),
        ..blend_limits((level > 0).then_some(1_000))
    };
    if let Some(with) = DANCE_LIMITS.with(std::cell::Cell::get) {
        limits = with(limits);
    }
    let mut asks: Vec<_> = [8_000, 9_200]
        .map(|at| (ms(at), clip, by, Some("skill:dance"), false))
        .into();
    if DANCE_ONCE.with(std::cell::Cell::get) {
        asks.truncate(1);
    }
    asks.extend(ALSO.with(std::cell::RefCell::take));
    // `Some(source)` marks a replace in this helper's asks, so the source is
    // set and the flag cleared here.
    let (mut lamp, mut clock) = folded(stop_at);
    lamp.arm_moves = true;
    lamp.overload_clears = 1;
    lamp.may_take_hold = true;
    let time = clock.time.clone();
    let seen_at = clock.time.clone();
    let mood_at = clock.time.clone();
    let mut asks = VecDeque::from(asks);
    let mut flags = flags;
    let (mut fates, mut seen) = (Vec::new(), Vec::new());
    let mut said = crate::bus_out::GestureSaid::default();
    DANCE_NEWS.with(|news| news.borrow_mut().clear());
    let report = run_told(
        &mut lamp,
        &mut clock,
        limits,
        Some(HOME),
        Some(standing(100, 60)),
        None,
        move || {
            let talking = TALK_FROM.with(std::cell::Cell::get);
            if talking.is_some_and(|from| mood_at.get() >= from) {
                Some((Mood::Listening, 60))
            } else {
                Some((Mood::Reading, 60))
            }
        },
        move || {
            let base = Asked {
                energy: level,
                ..flags(time.get())
            };
            match asks.front() {
                Some((at, clip, by, source, replace)) if time.get() >= *at => {
                    let asked = Asked {
                        gesture: Some(*clip),
                        replace: *replace,
                        lively,
                        ..base
                    };
                    let told = (asked, *by, source.and_then(Source::new));
                    asks.pop_front();
                    told
                }
                _ => (base, Priority::Conversation, None),
            }
        },
        |glimpse| {
            fates.extend(glimpse.gesture_fates);
            DANCE_NEWS.with(|news| {
                news.borrow_mut().extend(
                    said.step(glimpse)
                        .into_iter()
                        .map(|(name, state, _)| (glimpse.step, name, state)),
                );
            });
            seen.push((
                seen_at.get(),
                glimpse.gesture,
                glimpse.goals,
                glimpse.arm_goals,
                glimpse.stand,
                glimpse.hand,
            ));
        },
    );
    (report, fates, seen)
}

/// What `body/gesture` says when a long dance's second is laid over its
/// first, from the body's real steps (arbitration off, as the product): the
/// first `dropped` and the second `began` in the SAME step under one name,
/// and one `over`, the second's. pai-skills' wait for the clip after the
/// dance reads exactly this; hand-written news would assume it.
#[test]
fn a_taken_long_dance_blend_says_dropped_and_began_in_one_step_and_one_over() {
    use pai_msgs::GestureState::{Began, Dropped, Over};
    for (name, _) in crate::blend::REPEAT_TAILS {
        let clip = crate::clips::named(name).unwrap();
        let (report, _, _) = long_dance(clip, 0, Duration::from_secs(40), |_| Asked::default());
        assert_eq!(report.blends.taken, 1, "{name} {:?}", report.blends);
        let news = DANCE_NEWS.with(|news| news.borrow().clone());
        let states: Vec<_> = news.iter().map(|(_, who, state)| (*who, *state)).collect();
        assert_eq!(
            states,
            [
                (clip.name, Began),
                (clip.name, Dropped),
                (clip.name, Began),
                (clip.name, Over)
            ],
            "{name}: {news:?}"
        );
        assert_eq!(news[1].0, news[2].0, "{name}: one step: {news:?}");
    }
}

#[test]
fn a_long_dance_lays_its_second_dance_over_the_first_once() {
    for (name, _) in crate::blend::REPEAT_TAILS {
        let clip = crate::clips::named(name).unwrap();
        let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
        assert_eq!(
            report.blends.taken, 1,
            "{name} {:?} {fates:?}",
            report.blends
        );
        assert_eq!(
            report.blends.fell_back, 0,
            "{name} {:?} {fates:?}",
            report.blends
        );
        assert_eq!(report.gestures, 2, "{name} {fates:?}");
        assert_eq!(
            fates,
            [
                (name, "taken: it plays"),
                (name, crate::moves::HANDED_ON),
                (name, "taken: it plays"),
            ],
            "{name}"
        );
    }
}

/// A hot lamp's clock: a step walks four ticks of a look, so a look takes
/// seconds, far more than the 75 steps between a dance's point and its end.
/// The look is made while the second dance waits for the point (17 Dec, on
/// the lamp: `the old one ended first (looked 76 steps)`).
#[test]
fn a_long_dance_blends_on_a_slow_clock() {
    let name = "dance_hype";
    let clip = crate::clips::named(name).unwrap();
    crate::blend::set_test_look_ticks(4);
    let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(60), |_| Asked::default());
    crate::blend::set_test_look_ticks(usize::MAX);
    assert_eq!(
        (report.blends.taken, report.blends.fell_back),
        (1, 0),
        "{:?} {fates:?}",
        report.blends
    );
    assert_eq!(report.gestures, 2, "{fates:?}");
}

/// The hype dance leaves the lamp's reach map by itself where its head dips
/// most; the map holds those steps as it plays. A look that asked the whole
/// second dance to be inside the map could never pass (17 Dec, on the lamp:
/// `the old one ended first (looked 76 steps)`, hype only; the waltz, whose
/// head barely dips, blended).
#[test]
fn a_long_dance_that_leaves_the_reach_map_by_itself_still_blends() {
    let clip = crate::clips::named("dance_hype").unwrap();
    let (_, _, seen) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
    let rest = seen
        .iter()
        .rfind(|beat| beat.0 < Duration::from_millis(7_900))
        .map(|beat| beat.2[0])
        .unwrap();
    // The map's run ends so that only dips past 165 counts are outside it,
    // 48 counts in from its end.
    let map = flat_map((1_500.0, f64::from(rest) + 165.0 + 48.0));
    DANCE_MAP.with(|set| set.set(Some(map)));
    crate::blend::set_test_look_ticks(3);
    let (report, fates, seen) = long_dance(clip, 0, Duration::from_secs(60), |_| Asked::default());
    crate::blend::set_test_look_ticks(usize::MAX);
    DANCE_MAP.with(|set| set.set(None));
    let lowest = seen.iter().map(|beat| beat.2[0]).max().unwrap();
    assert!(
        lowest <= rest + 170 && lowest >= rest + 150,
        "the map did not hold the head at its edge: {lowest} from {rest}"
    );
    assert_eq!(
        (
            report.blends.taken,
            report.blends.fell_back,
            report.blends.cut
        ),
        (1, 0, 0),
        "{:?} {fates:?}",
        report.blends
    );
    assert_eq!(report.gestures, 2, "{fates:?}");
}

/// The look asks the map only while the fade lasts, and that takes nothing
/// from what the map does: once the fade is over, every goal of the blended
/// second dance is the goal of the same dance played alone under the same
/// map, its held steps among them.
#[test]
fn after_its_fade_a_blended_dance_is_held_by_the_map_as_the_dance_alone_is() {
    let clip = crate::clips::named("dance_hype").unwrap();
    let (_, _, free) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
    let rest = free
        .iter()
        .rfind(|beat| beat.0 < Duration::from_millis(7_900))
        .map(|beat| beat.2[0])
        .unwrap();
    let goals = |seen: &[Beat]| -> Vec<([u16; 3], [u16; 2])> {
        seen.iter().map(|beat| (beat.2, beat.3)).collect()
    };
    DANCE_MAP.with(|set| set.set(Some(flat_map((1_500.0, f64::from(rest) + 165.0 + 48.0)))));
    DANCE_ONCE.with(|set| set.set(true));
    let (_, _, alone) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
    DANCE_ONCE.with(|set| set.set(false));
    let (report, fates, twice) = long_dance(clip, 0, Duration::from_secs(60), |_| Asked::default());
    DANCE_MAP.with(|set| set.set(None));
    assert_eq!(
        (
            report.blends.taken,
            report.blends.fell_back,
            report.blends.cut
        ),
        (1, 0, 0),
        "{:?} {fates:?}",
        report.blends
    );

    let first = alone
        .iter()
        .position(|beat| beat.0 >= Duration::from_millis(8_000))
        .unwrap();
    let (alone, twice) = (goals(&alone), goals(&twice));
    let ticks = (clip.duration_us() / 20_000) as usize;
    // From just past the longest fade there is (2.4 s) to the clip's end,
    // where the map holds the head more than once.
    let (from, to) = (125, ticks - 5);
    let want = &alone[first + from..first + to];
    let unmapped = goals(&free);
    assert_ne!(
        want,
        &unmapped[first + from..first + to],
        "the map holds nothing in the compared stretch"
    );
    assert!(want.iter().all(|(head, _)| head[0] <= rest + 167));
    // The second dance begins a clip less its tail after the first.
    let second = (first + ticks / 2..twice.len() - to)
        .find(|start| twice[start + from..start + to] == *want);
    assert!(
        second.is_some(),
        "no stretch of the blended run is goal for goal the dance alone"
    );
}

/// When the second cannot be laid over the first (here the hype dance with
/// its point 2.5 s out, where the sum is too fast), the first eases out and
/// the second plays after it: it still dances twice.
#[test]
fn a_long_dance_that_cannot_blend_still_dances_twice() {
    let clip = crate::clips::named("dance_hype").unwrap();
    crate::blend::TEST_TAIL.with(|tail| tail.set(Some(2_500)));
    let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
    crate::blend::TEST_TAIL.with(|tail| tail.set(None));
    assert_eq!(report.blends.taken, 0, "{:?} {fates:?}", report.blends);
    assert_eq!(report.blends.fell_back, 1, "{:?} {fates:?}", report.blends);
    assert_eq!(report.gestures, 2, "{fates:?}");
    assert_eq!(
        fates,
        [
            ("dance_hype", "taken: it plays"),
            ("dance_hype", crate::moves::HANDED_ON),
            ("dance_hype", "taken: it plays"),
        ]
    );
}

/// The first dance ended by something else (a pause by the person) takes the
/// waiting second with it: nothing dances on by itself afterwards.
#[test]
fn a_long_dance_ended_before_its_point_does_not_dance_again() {
    let clip = crate::clips::named("dance_groove").unwrap();
    let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(34), |at| Asked {
        paused: at >= Duration::from_millis(11_000) && at < Duration::from_millis(14_000),
        ..Asked::default()
    });
    assert_eq!(report.blends.taken, 0, "{:?} {fates:?}", report.blends);
    assert!(report.gestures <= 1, "{fates:?}");
}

/// Only the skill that asked for the dance, at the priority it asked at,
/// asks its repeat: the same dance from another skill, or from the same one
/// at another priority, is dropped while the first plays.
#[test]
fn another_skills_ask_for_the_same_dance_is_not_the_repeat() {
    let ms = Duration::from_millis;
    let clip = crate::clips::named("dance_groove").unwrap();
    for (source, by) in [
        ("skill:other", Priority::Conversation),
        ("skill:dance", Priority::Skill),
    ] {
        DANCE_ONCE.with(|set| set.set(true));
        ALSO.with(|also| {
            also.borrow_mut()
                .push((ms(9_200), clip, by, Some(source), false));
        });
        let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(40), |_| Asked::default());
        DANCE_ONCE.with(|set| set.set(false));
        assert_eq!(report.blends.taken, 0, "{source} {fates:?}");
        assert_eq!(report.gestures, 1, "{source} {fates:?}");
        assert!(
            fates.contains(&("dance_groove", "dropped: another gesture plays")),
            "{source} {fates:?}"
        );
    }
}

/// However the first dance is ended before its point, the waiting second is
/// not danced: by the stop, a hand, the lamp's name, or a gesture the
/// conversation has the body take.
#[test]
fn a_long_dance_ended_by_a_stop_a_hand_a_call_or_another_gesture_does_not_dance_again() {
    let ms = Duration::from_millis;
    let name = "dance_groove";
    let clip = crate::clips::named(name).unwrap();
    let event = ms(11_000);
    for case in ["stop", "hand", "name", "gesture"] {
        let limits: fn(Limits) -> Limits = match case {
            "hand" => |limits| Limits {
                give_way: Some(GiveWay::Return),
                ..limits
            },
            "name" => |limits| Limits {
                arbitration: true,
                gesture_pause: true,
                ..limits
            },
            "gesture" => |limits| Limits {
                arbitration: true,
                ..limits
            },
            _ => |limits| limits,
        };
        DANCE_LIMITS.with(|set| set.set(Some(limits)));
        if case == "name" {
            TALK_FROM.with(|set| set.set(Some(event)));
        }
        if case == "gesture" {
            ALSO.with(|also| {
                also.borrow_mut().push((
                    event,
                    &crate::clips::NOD,
                    Priority::Conversation,
                    None,
                    false,
                ));
            });
        }
        let stop_at = if case == "stop" {
            event
        } else {
            Duration::from_secs(60)
        };
        let (report, fates, _) =
            long_dance_as(clip, 0, Priority::Skill, false, stop_at, move |at| Asked {
                held_by_test: case == "hand" && at >= event && at < event + ms(4_000),
                ..Asked::default()
            });
        DANCE_LIMITS.with(|set| set.set(None));
        TALK_FROM.with(|set| set.set(None));
        assert_eq!(report.blends.taken, 0, "{case} {fates:?}");
        let danced = fates
            .iter()
            .filter(|fate| **fate == (name, "taken: it plays"))
            .count();
        assert_eq!(danced, 1, "{case} {fates:?}");
        if case != "stop" {
            assert!(
                fates
                    .iter()
                    .any(|(clip, why)| *clip == name && why.starts_with("ended")),
                "{case}: the first was not ended {fates:?}"
            );
        }
    }
}

/// Each dance's point, at every energy level (which changes its size, its
/// pace and at 5 its length): it dances twice, and the second is never begun
/// over the first and then cut short, which would be worse than easing home
/// between them. Where the sum does not fit it is not laid over at all.
#[test]
fn a_long_dance_dances_twice_and_is_never_cut_at_any_energy_level() {
    let mut laid_over = 0;
    for (name, _) in crate::blend::REPEAT_TAILS {
        let clip = crate::clips::named(name).unwrap();
        for level in 1..=5 {
            let (report, fates, _) =
                long_dance(clip, level, Duration::from_secs(60), |_| Asked::default());
            assert_eq!(report.gestures, 2, "{name} {level} {fates:?}");
            assert_eq!(report.blends.cut, 0, "{name} {level} {fates:?}");
            assert_eq!(
                report.blends.taken + report.blends.fell_back,
                1,
                "{name} {level} {:?}",
                report.blends
            );
            laid_over += report.blends.taken;
        }
    }
    assert!(laid_over >= 20, "{laid_over}");
}

/// With `PAI_BODY_REQUESTS` on the two asks are a skill's: the same.
#[test]
fn a_long_dance_asked_at_a_skills_priority_blends_too() {
    let clip = crate::clips::named("dance_groove").unwrap();
    let (report, fates, _) = long_dance_as(
        clip,
        0,
        Priority::Skill,
        false,
        Duration::from_secs(34),
        |_| Asked::default(),
    );
    assert_eq!(report.blends.taken, 1, "{:?} {fates:?}", report.blends);
    assert_eq!(report.gestures, 2, "{fates:?}");
}

/// The repeat is as lively as it was asked: one that waited while a paired
/// computer took the body is dropped, as a lively gesture asked then is.
#[test]
fn a_lively_long_dances_repeat_is_still_lively_when_it_is_taken() {
    let clip = crate::clips::named("dance_groove").unwrap();
    let (report, fates, _) = long_dance_as(
        clip,
        0,
        Priority::Conversation,
        true,
        Duration::from_secs(34),
        |at| Asked {
            held: at >= Duration::from_millis(11_000),
            ..Asked::default()
        },
    );
    assert_eq!(report.blends.taken, 0, "{fates:?}");
    assert!(
        fates.contains(&("dance_groove", "dropped: pai-control holds it")),
        "{fates:?}"
    );
}

thread_local! {
    /// When someone starts talking with the lamp in `long_dance`'s run.
    static TALK_FROM: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

/// A long dance keeps the priority a short one has in the product (its asks
/// carry none), so someone talking during the first dance ends neither.
#[test]
fn talk_during_a_long_dances_first_dance_does_not_end_it() {
    let clip = crate::clips::named("dance_groove").unwrap();
    TALK_FROM.with(|from| from.set(Some(Duration::from_millis(11_000))));
    let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
    TALK_FROM.with(|from| from.set(None));
    assert_eq!(report.gestures, 2, "{:?} {fates:?}", report.blends);
    assert!(
        fates
            .iter()
            .all(|(_, fate)| *fate == "taken: it plays" || *fate == crate::moves::HANDED_ON),
        "{fates:?}"
    );
}

type Also = (
    Duration,
    &'static Clip,
    Priority,
    Option<&'static str>,
    bool,
);

thread_local! {
    /// What else is asked in `long_dance`'s next run, after its two dances,
    /// in time order: when, the clip, at what priority, by whom, `replace`.
    static ALSO: std::cell::RefCell<Vec<Also>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The reply to "do a long dance" brings the voice's own fills while the
/// first dance plays. The body drops each, and the second dance still comes.
#[test]
fn the_voices_fills_during_a_long_dance_do_not_cost_its_second_dance() {
    let ms = Duration::from_millis;
    let clip = crate::clips::named("dance_groove").unwrap();
    for fill in FILLS {
        let Some(asked) = crate::clips::named(fill) else {
            continue;
        };
        ALSO.with(|also| {
            *also.borrow_mut() = [10_500, 12_500]
                .map(|at| (ms(at), asked, Priority::Conversation, None, false))
                .into();
        });
        let (report, fates, _) = long_dance(clip, 0, Duration::from_secs(34), |_| Asked::default());
        assert_eq!(
            fates,
            [
                ("dance_groove", "taken: it plays"),
                (fill, "dropped: another gesture plays"),
                (fill, "dropped: another gesture plays"),
                ("dance_groove", crate::moves::HANDED_ON),
                ("dance_groove", "taken: it plays"),
            ],
            "{fill} {:?}",
            report.blends
        );
        assert_eq!(report.blends.taken, 1, "{fill}");
    }
}

/// An ask the body does take (a paired computer's `replace`, over a skill's
/// dance) has the lamp: the waiting second dance is dropped, and said.
#[test]
fn a_gesture_that_plays_instead_of_a_long_dance_takes_its_second_dance_too() {
    let clip = crate::clips::named("dance_groove").unwrap();
    ALSO.with(|also| {
        *also.borrow_mut() = vec![(
            Duration::from_millis(11_000),
            &crate::clips::NOD,
            Priority::Skill,
            Some("control:c_1"),
            true,
        )];
    });
    let (report, fates, _) = long_dance_as(
        clip,
        0,
        Priority::Skill,
        false,
        Duration::from_secs(34),
        |_| Asked::default(),
    );
    assert!(
        fates.contains(&("dance_groove", "dropped: another was asked after it")),
        "{fates:?}"
    );
    assert!(fates.contains(&("nod", "taken: it plays")), "{fates:?}");
    assert_eq!(report.blends.taken, 0, "{fates:?}");
    assert_eq!(report.gestures, 2, "{fates:?}");
}

/// The mood intake runs inside the step (`news` is asked once a step). Under a
/// flood on the mood socket and `body/request` it reads at most 32 + 16
/// requests, which took under 1.1 ms on one x86 build server (25 steps; the
/// intake's own test prints it; not measured on a lamp).
/// Here that cost is spent inside every step, in the clock the body steps by:
/// a load that stops the lamp, a hand's load that makes a joint give way, and
/// the let-go after a stop all happen on the same step as without it.
#[test]
fn an_intake_that_spends_a_millisecond_in_every_step_moves_no_stop_hand_or_let_go_to_a_later_step()
{
    let ms = Duration::from_millis;
    let mut baseline = None;
    for cost in [
        Duration::ZERO,
        Duration::from_micros(1_000),
        Duration::from_micros(5_000),
    ] {
        // A mood intake that works for `cost` of the step, then gives the same moods.
        let spending = |time: &Rc<Cell<Duration>>| {
            let (time, mut script) = (time.clone(), script(time));
            move || {
                time.set(time.get() + cost);
                script()
            }
        };
        // A stop: something in the way of the head's tilt, then the let-go.
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        lamp.wall = Some((ROLL, 2_054.0));
        let news = spending(&clock.time);
        let mut steps = 0;
        let report = run(&mut lamp, &mut clock, Limits::FOLDED, None, news, |_| {
            steps += 1
        });
        assert_eq!(
            report.stop,
            Stop::Load {
                joint: 4,
                load: 300
            },
            "cost {cost:?}: {report:?}"
        );
        assert!(let_go_of_the_whole_lamp(&lamp), "cost {cost:?}");
        let stop_step = *baseline.get_or_insert(steps);
        assert_eq!(
            steps, stop_step,
            "cost {cost:?}: the stop came on step {steps}"
        );
        // A hand: a load on a joint, and the step it gives way on.
        let (mut lamp, mut clock) = folded(Duration::from_secs(8));
        lamp.strains = vec![(ms(1_200), ms(1_400), ROLL, 217)];
        let news = spending(&clock.time);
        let mut seen = Vec::new();
        let report = run(
            &mut lamp,
            &mut clock,
            Limits::FOLDED,
            None,
            news,
            |glimpse| seen.push(*glimpse),
        );
        assert_eq!(report.stop, Stop::Cancelled, "cost {cost:?}");
        let strained = seen.iter().position(|g| g.loads[1] == 217).unwrap();
        let gave = seen.iter().position(|g| g.eased[1] == 1).unwrap();
        assert_eq!(
            gave,
            strained + 6,
            "cost {cost:?}: gave way on step {}",
            gave - strained
        );
    }
}
