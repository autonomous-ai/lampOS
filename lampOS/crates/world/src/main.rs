//! lamp-world: reads the senses' topics, keeps one snapshot of the moment
//! and says it on `world/state`, at once on a change and once a second
//! (`docs/world.md`, #9154). Off unless `LAMP_WORLD=on`: it then exits at
//! once with nothing touched. On, it runs until SIGTERM or SIGINT, and then
//! says that it stops on purpose.
use lamp_bus::{Bus, kernel_boot_id, monotonic_us};
use lamp_local_time::{LocalTime, quiet_hours};
use lamp_msgs::{Diagnostic, Level, MindState, WorldState};
use lamp_world::mind::{PersonalState, Projection};
use lamp_world::read::{Counts, Input, look, unix_ms};
use lamp_world::{Cadence, PUBLISHER, SUBSCRIBER, World};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// The part's name in its `diagnostics` reports.
const HEALTH_NAME: &str = "world";
const USAGE: &str = "usage: lamp-world [--bus-root ABSOLUTE_DIR] [--zone system|ZONE] [--mind]\n\
  --bus-root  the bus's directory (default LAMP_BUS_ROOT, or /run/lampos-bus)\n\
  --zone      the lamp's zone for its quiet hours (default system)\n\
Off unless LAMP_WORLD=on.";
/// Nothing waiting on any topic: rest this long before looking again.
const REST: Duration = Duration::from_millis(50);
/// How often lamp-world says how it is on `diagnostics`: once a second, as
/// the topic asks. lamp-health takes a part not heard from for 5 s as stale.
const DIAGNOSTIC_US: u64 = 1_000_000;

fn run(root: PathBuf, zone: &str, mind: bool) -> std::io::Result<()> {
    let bus = Bus::new(root)?;
    let zone = LocalTime::zone(zone)?;
    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    let mut ears = Input::ALL
        .iter()
        .map(|input| {
            let (topic, type_name) = input.topic_and_type();
            bus.subscribe_typed(topic, SUBSCRIBER, type_name)
                .map(|subscriber| (*input, subscriber))
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    let mut out =
        bus.publisher_declared(WorldState::TOPIC, &WorldState::declaration(), PUBLISHER)?;
    let mut diagnostics =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), PUBLISHER)?;
    let mut projection = if mind {
        let mut publisher =
            bus.publisher_declared(MindState::TOPIC, &MindState::declaration(), PUBLISHER)?;
        if !publisher.stamp_monotonic_clock() {
            return Err(std::io::Error::other("world/mind requires a boot clock"));
        }
        Some((
            Projection::new(monotonic_us(), PersonalState::Omit),
            publisher,
        ))
    } else {
        None
    };
    let mut world = World::new();
    let mut cadence = Cadence::default();
    let mut counts = Counts::default();
    let mut said_at: Option<u64> = None;
    // Reads that went wrong, as of the report before.
    let mut trouble_said = 0;
    // The clock a slide reading's lease runs on, as the voice's reader
    // checks it. Without it no reading is taken, and the slide stays
    // unknown.
    let boot = kernel_boot_id();
    if boot.is_none() {
        eprintln!("lamp-world: this boot's id cannot be read: the slide is never told");
    }
    eprintln!(
        "lamp-world: started, {} topics read, world/state said on change and once a second",
        ears.len()
    );
    while !stop.load(Ordering::Relaxed) {
        let any = look(&mut world, &mut ears, boot, &mut counts);
        let now = monotonic_us();
        let quiet = quiet_hours(zone.minute_of_day(unix_ms()));
        if let Some(state) = cadence.take(world.snapshot(now, quiet), now)
            && state.check().is_ok()
        {
            let _ = out.publish_json(now, &state);
        }
        if let Some((projection, publisher)) = &mut projection {
            let clock = lamp_world::read::Clock::now(boot);
            if let Some(mut view) = projection.sample(&bus, &world, clock, quiet) {
                view.expire(monotonic_us());
                if publisher.publish_json(clock.now_us, &view).is_err() {
                    counts.failing += 1;
                }
            }
        }
        if said_at.is_none_or(|at| now.saturating_sub(at) >= DIAGNOSTIC_US) {
            // At warn while a read goes wrong: a message not its type, a
            // read that failed or a slide reading refused since the report
            // before. The counts are since it started.
            let trouble = counts.unreadable + counts.failing + counts.refused;
            let diagnostic = if trouble > trouble_said {
                Diagnostic::new(
                    Level::Warn,
                    HEALTH_NAME,
                    "a message could not be read, or a slide reading was refused",
                )
            } else {
                Diagnostic::ok(HEALTH_NAME)
            }
            .with("received", counts.received)
            .with("unreadable", counts.unreadable)
            .with("failing", counts.failing)
            .with("refused", counts.refused)
            .with("late", counts.late);
            trouble_said = trouble;
            let _ = diagnostics.publish_json(now, &diagnostic);
            said_at = Some(now);
        }
        if !any {
            // The draft must observe renewals inside the 50 ms lease.
            thread::sleep(if mind {
                Duration::from_millis(10)
            } else {
                REST
            });
        }
    }
    // Stopped on purpose: lamp-health forgets the part rather than count
    // its silence as a part that stopped working.
    let _ = diagnostics.publish_json(monotonic_us(), &Diagnostic::stopping(HEALTH_NAME));
    eprintln!("lamp-world: stopped on purpose");
    Ok(())
}

fn main() -> ExitCode {
    let mut root = std::env::var_os("LAMP_BUS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/lampos-bus"));
    let mut zone = String::from("system");
    let mut mind = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--mind" {
            mind = true;
            continue;
        }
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
    match run(root, &zone, mind) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-world: stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
