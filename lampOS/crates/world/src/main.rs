//! lamp-world: reads the senses' topics, keeps one snapshot of the moment
//! and says it on `world/state`, at once on a change and once a second
//! (`docs/world.md`, #9154). Off unless `LAMP_WORLD=on`: it then exits at
//! once with nothing touched.
use lamp_bus::{Bus, Subscriber, monotonic_us};
use lamp_local_time::{LocalTime, quiet_hours};
use lamp_msgs::{
    Diagnostic, Faces, HumanFamiliar, Level, MicrophonePrivacy, NameHeard, RoomPresence, RoomState,
    SaidLine, ScheduleDue, SoundClasses, Speech, TaskStatus, VoiceArrival, VoiceMute, VoicePlayout,
    VoiceState, VoiceTurn, WorldState,
};
use lamp_world::{Cadence, World};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const NAME: &str = "world";
const SOURCE: &str = "lamp-world";
const USAGE: &str = "usage: lamp-world [--bus-root ABSOLUTE_DIR] [--zone system|ZONE]\n\
  --bus-root  the bus's directory (default LAMP_BUS_ROOT, or /run/lampos-bus)\n\
  --zone      the lamp's zone for its quiet hours (default system)\n\
Off unless LAMP_WORLD=on.";
/// Nothing waiting on any topic: rest this long before looking again.
const REST: Duration = Duration::from_millis(50);
/// How often lamp-world says how it is on `diagnostics`.
const DIAGNOSTIC_US: u64 = 30_000_000;
/// At most this many messages are taken from one topic in one look.
const MOST_AT_ONCE: usize = 64;

/// Each topic lamp-world reads, and what it is.
#[derive(Clone, Copy, Debug)]
enum Input {
    Faces,
    Familiar,
    Presence,
    Room,
    NameHeard,
    VoiceState,
    Heard,
    Said,
    Line,
    Playout,
    Turn,
    Mute,
    Privacy,
    Tasks,
    Due,
    Arrival,
    Sound,
}

impl Input {
    const ALL: [Input; 17] = [
        Input::Faces,
        Input::Familiar,
        Input::Presence,
        Input::Room,
        Input::NameHeard,
        Input::VoiceState,
        Input::Heard,
        Input::Said,
        Input::Line,
        Input::Playout,
        Input::Turn,
        Input::Mute,
        Input::Privacy,
        Input::Tasks,
        Input::Due,
        Input::Arrival,
        Input::Sound,
    ];

    fn topic_and_type(self) -> (&'static str, &'static str) {
        match self {
            Input::Faces => (Faces::TOPIC, Faces::TYPE),
            Input::Familiar => (HumanFamiliar::TOPIC, HumanFamiliar::TYPE),
            Input::Presence => (RoomPresence::TOPIC, RoomPresence::TYPE),
            Input::Room => (RoomState::TOPIC, RoomState::TYPE),
            Input::NameHeard => (NameHeard::TOPIC, NameHeard::TYPE),
            Input::VoiceState => (VoiceState::TOPIC, VoiceState::TYPE),
            Input::Heard => (Speech::TOPICS[0], Speech::TYPE),
            Input::Said => (Speech::TOPICS[1], Speech::TYPE),
            Input::Line => (SaidLine::TOPIC, SaidLine::TYPE),
            Input::Playout => (VoicePlayout::TOPIC, VoicePlayout::TYPE),
            Input::Turn => (VoiceTurn::TOPIC, VoiceTurn::TYPE),
            Input::Mute => (VoiceMute::TOPIC, VoiceMute::TYPE),
            Input::Privacy => (MicrophonePrivacy::TOPIC, MicrophonePrivacy::TYPE),
            Input::Tasks => (TaskStatus::TOPIC, TaskStatus::TYPE),
            Input::Due => (ScheduleDue::TOPIC, ScheduleDue::TYPE),
            Input::Arrival => (VoiceArrival::TOPIC, VoiceArrival::TYPE),
            Input::Sound => (SoundClasses::TOPIC, SoundClasses::TYPE),
        }
    }
}

/// What lamp-world has read and passed over, for its diagnostic.
#[derive(Default)]
struct Counts {
    received: u64,
    unreadable: u64,
    failing: u64,
}

/// Feeds one message on `input`'s topic into `world`. A payload that is
/// not its type is counted and passed over: nothing of it is said, as it
/// may hold what was heard.
fn feed(world: &mut World, input: Input, payload: &lamp_bus::Message, counts: &mut Counts) {
    let at = payload.header.at_us;
    let read = match input {
        Input::Faces => payload.parse::<Faces>().map(|v| world.faces(&v, at)),
        Input::Familiar => payload
            .parse::<HumanFamiliar>()
            .map(|v| world.familiar(&v, at)),
        Input::Presence => payload
            .parse::<RoomPresence>()
            .map(|v| world.presence(&v, at)),
        Input::Room => payload.parse::<RoomState>().map(|v| world.room(&v, at)),
        Input::NameHeard => payload.parse::<NameHeard>().map(|_| world.name_heard(at)),
        Input::VoiceState => payload
            .parse::<VoiceState>()
            .map(|v| world.voice_state(&v, at)),
        Input::Heard => payload.parse::<Speech>().map(|v| world.heard(&v, at)),
        Input::Said => payload.parse::<Speech>().map(|v| world.said(&v, at)),
        Input::Line => payload.parse::<SaidLine>().map(|v| world.line(&v, at)),
        Input::Playout => payload
            .parse::<VoicePlayout>()
            .map(|v| world.playout(&v, at)),
        Input::Turn => payload.parse::<VoiceTurn>().map(|v| world.turn(&v, at)),
        Input::Mute => payload.parse::<VoiceMute>().map(|v| world.mute(&v)),
        Input::Privacy => payload
            .parse::<MicrophonePrivacy>()
            .map(|v| world.privacy(&v, at)),
        Input::Tasks => payload.parse::<TaskStatus>().map(|v| world.tasks(&v)),
        Input::Due => payload.parse::<ScheduleDue>().map(|v| world.due(&v, at)),
        Input::Arrival => payload.parse::<VoiceArrival>().map(|_| world.arrival(at)),
        Input::Sound => payload.parse::<SoundClasses>().map(|v| world.sound(&v, at)),
    };
    match read {
        Ok(()) => counts.received += 1,
        Err(_) => counts.unreadable += 1,
    }
}

/// Takes what is waiting on every topic, without waiting. True if
/// anything was read.
fn look(world: &mut World, ears: &mut [(Input, Subscriber)], counts: &mut Counts) -> bool {
    let mut any = false;
    for (input, subscriber) in ears.iter_mut() {
        for _ in 0..MOST_AT_ONCE {
            match subscriber.recv(Duration::ZERO) {
                Ok(Some(message)) => {
                    any = true;
                    feed(world, *input, &message, counts);
                }
                Ok(None) => break,
                Err(_) => {
                    counts.failing += 1;
                    break;
                }
            }
        }
        // Its source's comings and goings are not this part's news.
        let _ = subscriber.notices();
    }
    any
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn run(root: PathBuf, zone: &str) -> std::io::Result<()> {
    let bus = Bus::new(root)?;
    let zone = LocalTime::zone(zone)?;
    let mut ears = Input::ALL
        .iter()
        .map(|input| {
            let (topic, type_name) = input.topic_and_type();
            bus.subscribe_typed(topic, NAME, type_name)
                .map(|subscriber| (*input, subscriber))
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    let mut out = bus.publisher_declared(WorldState::TOPIC, &WorldState::declaration(), SOURCE)?;
    let mut diagnostics =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), SOURCE)?;
    let mut world = World::new();
    let mut cadence = Cadence::default();
    let mut counts = Counts::default();
    let mut said_at: Option<u64> = None;
    eprintln!(
        "lamp-world: started, {} topics read, world/state said on change and once a second",
        ears.len()
    );
    loop {
        let any = look(&mut world, &mut ears, &mut counts);
        let now = monotonic_us();
        let quiet = quiet_hours(zone.minute_of_day(unix_ms()));
        if let Some(state) = cadence.take(world.snapshot(now, quiet), now)
            && state.check().is_ok()
        {
            let _ = out.publish_json(now, &state);
        }
        if said_at.is_none_or(|at| now.saturating_sub(at) >= DIAGNOSTIC_US) {
            let level = if counts.unreadable > 0 || counts.failing > 0 {
                Level::Warn
            } else {
                Level::Ok
            };
            let diagnostic = Diagnostic::new(
                level,
                "world",
                "counts and states only; no words, names, face ids or pictures",
            )
            .with("received", counts.received)
            .with("unreadable", counts.unreadable)
            .with("failing", counts.failing);
            let _ = diagnostics.publish_json(now, &diagnostic);
            said_at = Some(now);
        }
        if !any {
            thread::sleep(REST);
        }
    }
}

fn main() -> ExitCode {
    let mut root = std::env::var_os("LAMP_BUS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/lampos-bus"));
    let mut zone = String::from("system");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--bus-root", Some(value)) => root = PathBuf::from(value),
            ("--zone", Some(value)) => zone = value,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    if !root.is_absolute() {
        eprintln!("lamp-world: --bus-root must be absolute\n{USAGE}");
        return ExitCode::from(2);
    }
    if std::env::var("LAMP_WORLD").as_deref() != Ok("on") {
        eprintln!("lamp-world: off (LAMP_WORLD is not on); nothing started");
        return ExitCode::SUCCESS;
    }
    match run(root, &zone) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-world: stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
