//! `lamp-selftest`: checks each part of the lamp once, keeps the report
//! under /var/lib/lampOS/selftest/, publishes it on `lamp/selftest`, and
//! prints one line a part (docs/selftest.md).
mod compliance;

use lamp_bus::Bus;
use lamp_msgs::{Occasion, SelfTest, Verdict};
use lamp_selftest::{
    AGAIN_AFTER, BUDGET, hand, head, kernel, listen, mic, quiet, report, ring, speaker, voice_route,
};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

const USAGE: &str = "usage: lamp-selftest [--occasion factory|first-boot|on-demand] [--dir ABSOLUTE] [--bus-root ABSOLUTE]\n       lamp-selftest --check-parts [--bus-root ABSOLUTE]";
const HELP: &str = "Checks each part of the lamp within two minutes and says pass, fail,
not fitted or not checked for each, with one reason. The report is kept in
--dir (default /var/lib/lampOS/selftest) and published on lamp/selftest.

--check-parts only compares installed parts with lamp/health and running
services. It prints the result without touching hardware or replacing the report.

Exit status: 0 every part passed or is not fitted, 1 a part failed,
3 a part could not be checked, 2 the run could not be made (the arguments
were wrong, or the bus could not be opened).";

/// The run could not be made: no verdict was reached.
const COULD_NOT_RUN: u8 = 2;

/// The exit status of a finished run; only a `fail` verdict is 1.
fn finished(verdict: Verdict) -> u8 {
    match verdict {
        Verdict::Pass | Verdict::NotFitted => 0,
        Verdict::Fail => 1,
        Verdict::NotChecked => 3,
    }
}

struct Arguments {
    check_parts: bool,
    occasion: Occasion,
    dir: PathBuf,
    bus_root: Option<PathBuf>,
}

fn parse(given: &[String]) -> Result<Option<Arguments>, String> {
    let mut arguments = Arguments {
        check_parts: false,
        occasion: Occasion::OnDemand,
        dir: report::DIR.into(),
        bus_root: None,
    };
    let mut full_run = false;
    let mut given = given.iter();
    while let Some(flag) = given.next() {
        let mut value = || given.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "-h" | "--help" => return Ok(None),
            "--check-parts" => arguments.check_parts = true,
            "--occasion" => {
                full_run = true;
                arguments.occasion = match value()?.as_str() {
                    "factory" => Occasion::Factory,
                    "first-boot" => Occasion::FirstBoot,
                    "on-demand" => Occasion::OnDemand,
                    other => return Err(format!("no occasion {other:?}")),
                }
            }
            "--dir" => {
                full_run = true;
                arguments.dir = absolute(flag, value()?)?;
            }
            "--bus-root" => arguments.bus_root = Some(absolute(flag, value()?)?),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if arguments.check_parts && full_run {
        return Err("--check-parts accepts only --bus-root".into());
    }
    Ok(Some(arguments))
}

fn absolute(flag: &str, value: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!("{flag} must be an absolute path"))
    }
}

fn main() -> ExitCode {
    // Its log lines never block it or end it (`lamp_ipc::log_relay`).
    let _log = lamp_ipc::log_relay::guard();
    let given: Vec<String> = std::env::args().skip(1).collect();
    let arguments = match parse(&given) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("lamp-selftest: {why}\n{USAGE}");
            return ExitCode::from(COULD_NOT_RUN);
        }
    };
    let started = Instant::now();
    let bus = match open_bus(arguments.bus_root.as_deref()) {
        Ok(bus) => bus,
        Err(status) => return ExitCode::from(status),
    };
    if arguments.check_parts {
        let result = compliance::check(&bus);
        println!("{}", result.line());
        return ExitCode::from(finished(result.verdict));
    }
    // A passive run never begins inside a turn (#812): it waits for the
    // voice to rest, and leaves the run for the next time if it does not.
    if arguments.occasion == Occasion::FirstBoot
        && !quiet::wait(|| quiet::read(&bus), std::thread::sleep)
    {
        eprintln!(
            "lamp-selftest: the voice was in a turn for {} s; this run is left for the next time",
            quiet::MOST.as_secs()
        );
        return ExitCode::SUCCESS;
    }
    let mut checks = listen::checks(&bus);
    checks.insert(0, Box::new(mic::VoiceMic { bus: &bus }));
    // The colours are asked for at the factory and on demand; at first
    // boot the ring is only listened to.
    checks.push(Box::new(ring::Ring {
        bus: &bus,
        active: arguments.occasion != Occasion::FirstBoot,
    }));
    // The speaker check is asked for only at the factory and on demand; at
    // first boot the part says why it was not.
    checks.push(Box::new(speaker::Speaker {
        bus: &bus,
        occasion: arguments.occasion,
        answer_within: speaker::ANSWER_WITHIN,
    }));
    // The head moves a few counts only from rest, standing, and never at
    // first boot; otherwise the part says why it did not.
    checks.push(Box::new(head::HeadMove {
        bus: &bus,
        occasion: arguments.occasion,
    }));
    checks.push(Box::new(kernel::Kernel {
        path: kernel::KMSG.into(),
    }));
    // The second route's files, looked at and never read for a key (#1712).
    checks.push(Box::new(voice_route::VoiceRoute {
        unit: voice_route::UNIT.into(),
        drop_ins: voice_route::DROP_INS.into(),
    }));
    // Only at the factory is someone there to be asked to touch.
    if arguments.occasion == Occasion::Factory {
        checks.push(Box::new(hand::ByHand {
            bus: &bus,
            given: hand::GIVEN,
            ask: Box::new(|what| eprintln!("lamp-selftest: {what}")),
        }));
    }
    let mut test = lamp_selftest::run(arguments.occasion, &mut checks, BUDGET);
    // A passive run checks a failed part once more, half a minute later,
    // and keeps the fail only if it fails again (the reviewer on #1245): it
    // runs by itself every six hours, and lamp-health says its fails.
    if arguments.occasion == Occasion::FirstBoot && test.verdict == Verdict::Fail {
        eprintln!(
            "lamp-selftest: a part failed; it is checked again in {} s",
            AGAIN_AFTER.as_secs()
        );
        std::thread::sleep(AGAIN_AFTER);
        quiet::wait(|| quiet::read(&bus), std::thread::sleep);
        test = lamp_selftest::again(test, &mut checks, BUDGET);
    }
    print!("{}", report::text(&test));
    match report::keep(&arguments.dir, &test) {
        Ok(path) => eprintln!("lamp-selftest: kept {}", path.display()),
        Err(error) => eprintln!(
            "lamp-selftest: the report cannot be kept in {}: {error}",
            arguments.dir.display()
        ),
    }
    if let Err(error) = publish(&bus, &test, started) {
        eprintln!("lamp-selftest: {} not published: {error}", SelfTest::TOPIC);
    }
    ExitCode::from(finished(test.verdict))
}

/// The bus, or the exit status of a run that could not be made.
fn open_bus(root: Option<&Path>) -> Result<Bus, u8> {
    match root {
        Some(root) => Bus::new(root),
        None => Bus::from_environment(),
    }
    .map_err(|error| {
        eprintln!("lamp-selftest: the bus cannot be opened: {error}");
        COULD_NOT_RUN
    })
}

fn publish(bus: &Bus, test: &SelfTest, started: Instant) -> std::io::Result<()> {
    let mut out = bus.publisher_declared(SelfTest::TOPIC, &SelfTest::declaration(), "selftest")?;
    out.publish_json(started.elapsed().as_micros() as u64, test)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(given: &[&str]) -> Result<Option<Arguments>, String> {
        parse(&given.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn arguments_have_defaults_and_refuse_what_they_do_not_know() {
        let plain = args(&[]).unwrap().unwrap();
        assert!(!plain.check_parts);
        assert!(
            args(&["--check-parts", "--bus-root", "/tmp/bus"])
                .unwrap()
                .unwrap()
                .check_parts
        );
        assert!(args(&["--check-parts", "--occasion", "factory"]).is_err());
        assert!(args(&["--dir", "/tmp/out", "--check-parts"]).is_err());
        assert_eq!(plain.occasion, Occasion::OnDemand);
        assert_eq!(plain.dir, PathBuf::from("/var/lib/lampOS/selftest"));
        let factory = args(&["--occasion", "factory", "--dir", "/tmp/x"])
            .unwrap()
            .unwrap();
        assert_eq!(factory.occasion, Occasion::Factory);
        assert!(args(&["--occasion", "later"]).is_err());
        assert!(args(&["--dir", "relative"]).is_err());
        assert!(args(&["--occasion"]).is_err());
        assert!(args(&["--help"]).unwrap().is_none());
    }

    #[test]
    fn the_exit_status_says_what_the_run_reached() {
        // 0 pass or not fitted, 1 a finished fail, 3 not checked; 2 is only
        // a run that could not be made, and never a verdict.
        assert_eq!(finished(Verdict::Pass), 0);
        assert_eq!(finished(Verdict::NotFitted), 0);
        assert_eq!(finished(Verdict::Fail), 1);
        assert_eq!(finished(Verdict::NotChecked), 3);
        assert_eq!(COULD_NOT_RUN, 2);
        for verdict in [
            Verdict::Pass,
            Verdict::NotFitted,
            Verdict::Fail,
            Verdict::NotChecked,
        ] {
            assert_ne!(finished(verdict), COULD_NOT_RUN);
        }
    }

    #[test]
    fn a_bus_that_cannot_be_opened_is_a_run_that_could_not_be_made() {
        // A relative root is refused by the bus.
        assert_eq!(
            open_bus(Some(Path::new("relative/bus"))).err(),
            Some(COULD_NOT_RUN)
        );
        assert!(open_bus(Some(Path::new("/run/lampos-bus"))).is_ok());
    }
}
