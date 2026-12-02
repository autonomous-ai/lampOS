//! The independent lamp-side producer. It never opens a network socket or
//! publishes an action. Backend's reader owns authentication and delivery.
use lamp_bus::{Bus, kernel_boot_id, monotonic_us};
use lamp_local_time::LocalTime;
use lamp_scorecard::{
    collect::{self, Budget},
    journal::Window,
    measurements,
    observe::Observer,
    schedule,
    store::{self, Store},
};
use serde::Deserialize;
use std::{
    env,
    path::PathBuf,
    process::{Command, ExitCode},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const HELP: &str = "lamp-scorecard serve [--bus-root ABSOLUTE_DIR] [--state-root ABSOLUTE_DIR] [--identity-file ABSOLUTE_FILE] [--zone system|IANA]\nLAMP_SCORECARD=on enables collection; off or unset makes no reads/writes.\nLAMP_SCORECARD_IMPLICIT=on adds six incomplete diagnostics after consumer acceptance.\nSee docs/nightly-scorecard.md for the incomplete evidence and Backend handoff.";

struct Options {
    bus: PathBuf,
    state: PathBuf,
    identity: PathBuf,
    zone: String,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, &'static str> {
    match args.next().as_deref() {
        Some("--help" | "-h") => return Ok(None),
        Some("serve") => {}
        _ => return Err("expected serve or --help"),
    }
    let mut result = Options {
        bus: PathBuf::from("/run/lampos-bus"),
        state: PathBuf::from("/var/lib/lampos-scorecard"),
        identity: PathBuf::from("/var/lib/lampos-scorecard/identity.json"),
        zone: "system".into(),
    };
    let mut seen = Vec::new();
    while let Some(option) = args.next() {
        if seen.contains(&option) {
            return Err("option repeated");
        }
        let value = args.next().ok_or("option needs a value")?;
        if value.len() > 4096 {
            return Err("option is too long");
        }
        match option.as_str() {
            "--zone" => result.zone = value,
            "--bus-root" | "--state-root" | "--identity-file" => {
                let path = PathBuf::from(value);
                if !path.is_absolute()
                    || path
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir))
                {
                    return Err("path must be absolute without parent components");
                }
                match option.as_str() {
                    "--bus-root" => result.bus = path,
                    "--state-root" => result.state = path,
                    _ => result.identity = path,
                }
            }
            _ => return Err("unknown option"),
        }
        seen.push(option);
    }
    Ok(Some(result))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Identity {
    schema: String,
    lamp_id: String,
}

fn identity(path: &std::path::Path) -> Result<String, &'static str> {
    let bytes = store::read_identity(path)
        .map_err(|_| "scorecard identity absent or ownership refused; night skipped")?;
    let value: Identity =
        serde_json::from_slice(&bytes).map_err(|_| "scorecard identity refused")?;
    if value.schema != "lamp-scorecard-identity/1" || !measurements::token(&value.lamp_id) {
        return Err("scorecard identity refused");
    }
    Ok(value.lamp_id)
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| d.as_millis().try_into().ok())
        .unwrap_or(0)
}

struct Guard {
    observer: Observer,
    local: LocalTime,
    boot: &'static str,
    clock_check: Instant,
    synced: bool,
}

impl Guard {
    fn poll(&mut self) -> bool {
        if self.clock_check.elapsed() >= Duration::from_secs(1) {
            self.synced = lamp_ipc::clock_synced() == Some(true);
            self.clock_check = Instant::now();
        }
        let ready = self.observer.poll(monotonic_us(), wall_ms(), self.boot);
        if !self.synced {
            self.observer.quiet.reset();
        }
        ready && self.synced
    }

    fn same_night(&mut self, night: &str, generation: u64, anchor: &schedule::Day) -> bool {
        self.poll()
            && self.observer.quiet.generation() == generation
            && schedule::night(wall_ms(), &self.local.time_zone())
                .ok()
                .flatten()
                .as_deref()
                == Some(night)
            && schedule::days(wall_ms(), &self.local.time_zone())
                .ok()
                .and_then(|days| days.first().cloned())
                .as_ref()
                == Some(anchor)
            && self.observer.quiet.ready(monotonic_us() / 1000)
    }
}

fn journal(day: &schedule::Day) -> Result<Command, &'static str> {
    let mut command = Command::new("/usr/bin/journalctl");
    command.args(["--no-pager", "--quiet", "--output=json", "--all", "--utc"]);
    // journalctl's inclusive upper bound is narrowed by the reducer to the
    // contract's half-open window. No rotation/restart/flush/vacuum commands.
    command.arg(format!(
        "--since=@{}.{:06}",
        day.start_us / 1_000_000,
        day.start_us % 1_000_000
    ));
    command.arg(format!(
        "--until=@{}.{:06}",
        day.end_us / 1_000_000,
        day.end_us % 1_000_000
    ));
    command.env("LC_ALL", "C").env("SYSTEMD_COLORS", "0");
    Ok(command)
}

fn pass(
    guard: &mut Guard,
    store: &mut Store,
    lamp_id: &str,
    night: &str,
    implicit: bool,
) -> Result<usize, &'static str> {
    let days = schedule::days(wall_ms(), &guard.local.time_zone())?;
    let anchor = days.first().ok_or("local day unavailable")?.clone();
    store
        .retain(&days)
        .map_err(|_| "scorecard retention failed")?;
    let mut pending = Vec::new();
    for day in days {
        if store.allows(&day)
            && store
                .available(&day, lamp_id)
                .map_err(|_| "completed scorecard refused")?
        {
            pending.push(day);
        }
    }
    if pending.is_empty() {
        return Ok(0);
    }
    if !guard.poll() {
        return Err("scorecard collection cancelled");
    }
    let generation = guard.observer.quiet.generation();
    let mut budget = Budget::default();
    let mut completed = 0;
    for day in pending {
        let reduction = collect::collect_with_implicit(
            &mut journal(&day)?,
            Window {
                start_us: day.start_us,
                end_us: day.end_us,
            },
            &mut budget,
            implicit,
            || guard.same_night(night, generation, &anchor),
        )?;
        let bundle = measurements::make(lamp_id, &day, wall_ms().saturating_mul(1000), reduction)?;
        store
            .commit(&day, &bundle, || {
                guard.same_night(night, generation, &anchor)
            })
            .map_err(|_| "scorecard commit refused")?;
        completed += 1;
    }
    Ok(completed)
}

fn serve(options: Options, implicit: bool) -> Result<(), &'static str> {
    let boot = kernel_boot_id().ok_or("kernel boot identity unavailable")?;
    let bus = Bus::new(options.bus).map_err(|_| "scorecard bus unavailable")?;
    let local = LocalTime::zone(&options.zone).map_err(|_| "scorecard local time unavailable")?;
    let mut guard = Guard {
        observer: Observer::new(&bus).map_err(|_| "scorecard subscriptions unavailable")?,
        local,
        boot,
        clock_check: Instant::now(),
        synced: false,
    };
    let mut store =
        Store::open(&options.state).map_err(|_| "scorecard state unavailable or already locked")?;
    let mut last_attempt: Option<String> = None;
    let mut last_consent = None;
    let mut last_choice = None;
    let mut maintenance_at = Instant::now() - Duration::from_secs(60);
    let mut retained_day = None;
    loop {
        let ready = guard.poll();
        let now = wall_ms();
        let mono = monotonic_us() / 1000;
        let trusted_now = guard
            .synced
            .then_some(now.saturating_mul(1000))
            .filter(|us| schedule::utc(*us).is_ok());
        if std::mem::take(&mut guard.observer.reports_stop_seen) {
            store
                .consent(false, trusted_now, None)
                .map_err(|_| "scorecard consent cleanup failed")?;
            last_consent = Some(false);
        }
        let consent = if guard.observer.quiet.reports_stopped(mono) {
            Some(false)
        } else if guard.observer.quiet.reports_enabled(mono) {
            Some(true)
        } else {
            None
        };
        if let Some(share) = consent {
            let choice = guard.observer.reports_choice_us;
            if (last_consent != Some(share) || choice != last_choice)
                && store
                    .consent(share, trusted_now, choice)
                    .map_err(|_| "scorecard consent cleanup failed")?
            {
                last_consent = Some(share);
                last_choice = choice;
            }
        }
        if trusted_now.is_some() && maintenance_at.elapsed() >= Duration::from_secs(60) {
            let days = schedule::days(now, &guard.local.time_zone())?;
            let day = days.first().ok_or("local day unavailable")?.date.clone();
            if retained_day.as_ref() != Some(&day) {
                // Only old counts are removed; no journal read is needed.
                store
                    .retain(&days)
                    .map_err(|_| "scorecard retention failed")?;
                retained_day = Some(day);
            }
            maintenance_at = Instant::now();
        }
        if ready && trusted_now.is_some() {
            let night = schedule::night(now, &guard.local.time_zone())?;
            if let Some(night) = night
                && last_attempt.as_deref() != Some(&night)
            {
                last_attempt = Some(night.clone());
                let result = if store
                    .reserve(&night)
                    .map_err(|_| "nightly reservation failed")?
                {
                    identity(&options.identity)
                        .and_then(|id| pass(&mut guard, &mut store, &id, &night, implicit))
                } else {
                    Ok(0)
                };
                match result {
                    Ok(count) => eprintln!("lamp-scorecard: nightly pass wrote {count} day files"),
                    Err(note) => eprintln!("lamp-scorecard: {note}"),
                }
            }
        }
        std::thread::sleep(Duration::from_millis(schedule::CHECK_MS));
    }
}

fn main() -> ExitCode {
    let options = match options(env::args().skip(1)) {
        Ok(None) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Some(options)) => options,
        Err(note) => {
            eprintln!("lamp-scorecard: {note}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    match env::var("LAMP_SCORECARD").ok().as_deref() {
        None | Some("off") => return ExitCode::SUCCESS,
        Some("on") => {}
        _ => {
            eprintln!("lamp-scorecard: LAMP_SCORECARD is on or off");
            return ExitCode::from(2);
        }
    }
    let implicit = match env::var("LAMP_SCORECARD_IMPLICIT").ok().as_deref() {
        None | Some("off") => false,
        Some("on") => true,
        _ => {
            eprintln!("lamp-scorecard: LAMP_SCORECARD_IMPLICIT is on or off");
            return ExitCode::from(2);
        }
    };
    match serve(options, implicit) {
        Ok(()) => ExitCode::SUCCESS,
        Err(note) => {
            eprintln!("lamp-scorecard: {note}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_command_is_read_only_and_keeps_explicit_window_bounds() {
        let day = schedule::Day {
            date: "2026-11-29".into(),
            start_us: 1_795_910_400_000_000,
            end_us: 1_795_996_800_000_000,
        };
        let command = journal(&day).unwrap();
        assert_eq!(command.get_program(), "/usr/bin/journalctl");
        let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            &args[..6],
            [
                "--no-pager",
                "--quiet",
                "--output=json",
                "--all",
                "--utc",
                "--since=@1795910400.000000"
            ]
        );
        assert_eq!(args[6], "--until=@1795996800.000000");
        assert_eq!(args.len(), 7);
    }
}
