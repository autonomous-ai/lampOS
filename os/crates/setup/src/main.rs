//! `pai-setup`: a lamp's first boot and its way back there (#806).
use pai_bus::Bus;
use pai_msgs::TouchEvent;
use pai_setup::{
    light::Light,
    reset::{self, Effects, Plan, System},
    serve::Status,
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const NAME: &str = pai_setup::SUBSCRIBER;

const USAGE: &str = "\
usage: pai-setup COMMAND [OPTIONS]
  recover --config FILE [--enable]
      On a set-up lamp (#3020): off every known network, and not joining
      one, the station is started again after 90 s, then less often up to
      every 10 min, and the hotspot never opens by itself. SIGUSR1 (the
      reset pinhole's short press, from watch-reset) opens setup's hotspot
      and page at once, nothing wiped.
  serve --config FILE --plan FILE [--seconds N] [--enable]
      The lamp's first boot, started by the keeper when the setup marker is
      missing: finish an interrupted reset, bring up the lamp's hotspot and
      answer V1's setup API until the home's Wi-Fi is joined and the
      person's settings are saved; then write the marker, and go on
      answering for 10 minutes so the page can follow the lamp. Just
      before the marker (#5551): the speaker's
      softvol \"Speaker\" at 70%, stored, once per setup.
  online --config FILE [--enable]
      Setup for a robot already online (#11086, #10751), by an organiser
      over SSH as root: one setup request line on standard input, as the
      page posts it but with no ssid or password (a blank llm_api_key keeps
      the voice key install carried over), checked as the page checks it.
      No hotspot, no scan, no join, no Wi-Fi file, no clock service; refused
      if the voice's service cannot be reached or the robot is already set
      up. Saves the name, zone, language, link, reports answer and keys as
      setup does, then the marker; no first volume, first update or parts
      started. One reply line on standard output. A key is never printed;
      give it on standard input, never as an argument.
      Without --enable every request is refused.
  check --plan FILE
      Check a reset plan and print it. Touches nothing.
  watch-reset --plan FILE [--bus-root PATH] [--clock-id ID] [--seconds N] [--enable]
      Watch controls/touch for the reset button held 5 s and released (and,
      with PAI_RESET_OPENS_SETUP=on, pressed 1 to 4 s: recover is asked for
      setup's hotspot). With
      --enable: stop the lamp, wipe the person's data, remove the setup
      marker, and start setup in place (a product lamp) or reboot. Without
      it, a valid reset is only logged.
  reset-now --plan FILE [--enable]
      Reset now: what watch-reset hands to a unit of its own when the reset
      button is held. Without --enable it does nothing.
  resume-reset --plan FILE [--enable]
      At start, before the lamp: finish a reset a power cut interrupted.
      Without --enable it only says whether one is unfinished.
  kit on|off
      Organisers (root): set the same Connect SDK switch under
      the updater lock. The app and this command change the same choice.
  kit check
      Read-only bridge check. On by default after setup. A root-owned
      developer.conf (0644) overrides it. Invalid settings fail closed.
  change --config FILE [--bus-root PATH] [--enable]
      Root's helper for changes after setup (#1959): one request line on
      standard input from pai-cloud, a name or the time zone, checked and
      written with setup's own writers; one reply line on standard output.
      A zone change then restarts pai-schedule once the lamp is quiet.
      The app's restart and shutdown too (#2193, #3697), refused while an
      update installs: answered first, then pai.target is restarted once
      the voice rests (45 s at most), or `shutdown` is started.
      Without --enable every request is refused.
  wifi --config FILE [--enable]
      Root's helper for the Wi-Fi changed after setup (#1959): one request
      line on standard input from pai-cloud, the new network and the broker
      it is on; the new network is kept only once joined with an address and
      the broker reached within 60 s, and the app's confirm line within
      120 s after the joined line, else the old one comes back. One reply
      line on standard output, at the end; then the lamp says what happened.
      The password is never printed.
      Without --enable every request is refused.
  wifi-restore [--boot]
      A Wi-Fi change cut before it ended (#1959): the old network's file kept
      beside the live one goes back. After the helper's stop (ExecStopPost)
      wpa_supplicant re-reads it and the radio restarts; with --boot, before
      wpa_supplicant starts, only the file.
  keys [--folder DIR] [--bus-root PATH] [--enable]
      Root's helper for a person's own keys (#2094): models, Deepgram, and
      an own voice, ElevenLabs' or Gemini's (#8367, #8754):
      one request line on standard input from pai-cloud, a key to check and
      keep, one to remove, or whose each service uses. A key is kept only
      once its service took it, in DIR (/etc/pai/voice/own), and the
      voice is restarted at a quiet moment to take it. One reply line on
      standard output. A key is never printed.
      Without --enable every request is refused.
  forget-agents --dry-run [--root DIR]
      List what a reset would do to Hermes's and OpenClaw's folders under
      DIR (/ by default), changing nothing and following no link (#6343):
      one line an entry, `keep PATH`, `remove PATH`, `empty PATH`, or
      `cut PATH (keys: kept …; dropped …)` for a kept settings file, key
      names only, never values. The reset's own walk, only not acted on.
  forget-engine-homes --dry-run [--root DIR]
      List what a reset would do to the other engines' homes in
      /var/lib/pai-agents under DIR (/ by default), changing nothing and
      following no link (#7771): `empty PATH` for each engine's home, which
      is kept, `remove PATH` for anything else there. Paths only.
  forget-logs --dry-run [--root DIR]
      List what a reset would do to the text logs and the eMMC log copy
      under DIR (/ by default), changing nothing and following no link
      (#7771): `truncate PATH` for syslog, user.log, kern.log and auth.log
      in /var/log.hdd and /var/log, kept in place; `remove PATH` for their
      rotated copies; `empty PATH` for each folder of /var/log.hdd/journal.
      Paths only, never a line.
  wake
      From power-on until the voice asks for the ring: the waking face
      (#1681).
  shutdown [--dry-run]
      Hand shutdown-now to a unit of its own (lamp-setup-shutdown), outside
      pai.target, so stopping the lamp cannot stop it (#3697).
  shutdown-now [--dry-run]
      Turn the lamp off safely (docs/shutdown.md): refused while an update
      installs; else the lamp is paused and the body rests (still 2 s, at
      most 15 s waited), every part is stopped and read back stopped, 0.4 s
      later the body lets go (torque off on all five, each read back, only
      for a lamp found down), the ring shows it is safe to unplug, the disks
      are synced and the machine powers off. --dry-run does all of it but
      the poweroff, and says it instead. One journal line a step.

The plan names the setup marker, the reset journal, the paths to wipe and
the stop and reboot commands (docs/setup.md, \"The reset\").
";

fn options(
    given: impl Iterator<Item = String>,
) -> Result<(BTreeMap<String, String>, bool), String> {
    let mut given = given.peekable();
    let mut options = BTreeMap::new();
    let mut enabled = false;
    while let Some(key) = given.next() {
        if key == "--enable" {
            if enabled {
                return Err("--enable given twice".into());
            }
            enabled = true;
            continue;
        }
        if ![
            "--plan",
            "--config",
            "--bus-root",
            "--clock-id",
            "--seconds",
            "--folder",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("unknown option {key}"));
        }
        let value = given.next().ok_or(format!("{key} needs a value"))?;
        if options.insert(key.clone(), value).is_some() {
            return Err(format!("{key} given twice"));
        }
    }
    Ok((options, enabled))
}

fn plan(path: &Path) -> Result<Plan, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(16_385).read_to_end(&mut bytes)?;
    if bytes.len() > 16_384 {
        return Err("the plan exceeds 16 KiB".into());
    }
    // One version ahead (#1680): read, with what was passed over said.
    let (plan, notes) = reset::read(&bytes)?;
    for note in notes {
        eprintln!("pai-setup: {}: {note}", path.display());
    }
    Ok(plan)
}

fn clock_id(given: Option<&String>) -> io::Result<String> {
    match given {
        Some(id) => Ok(id.clone()),
        None => Ok(std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?
            .trim()
            .to_owned()),
    }
}

/// `forget-agents`, `forget-engine-homes` or `forget-logs`, each
/// `--dry-run [--root DIR]`: [`reset::plan_agents`],
/// [`reset::plan_engine_homes`] or [`reset::plan_logs`] printed, one step a
/// line. Without `--dry-run` it is refused: the step itself runs only as
/// part of a reset.
fn forget_dry_run(
    command: &str,
    mut given: impl Iterator<Item = String>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut dry_run = false;
    let mut root = PathBuf::from("/");
    while let Some(option) = given.next() {
        match option.as_str() {
            "--dry-run" => dry_run = true,
            "--root" => root = PathBuf::from(given.next().ok_or("--root takes a folder")?),
            _ => return Err(format!("{command} takes --dry-run and --root DIR").into()),
        }
    }
    if !dry_run {
        return Err(format!("{command} runs only with --dry-run").into());
    }
    let lines: Vec<String> = match command {
        "forget-agents" => reset::plan_agents(&root)?
            .iter()
            .map(ToString::to_string)
            .collect(),
        "forget-engine-homes" => reset::plan_engine_homes(&root)?
            .iter()
            .map(ToString::to_string)
            .collect(),
        _ => reset::plan_logs(&root)?
            .iter()
            .map(ToString::to_string)
            .collect(),
    };
    for line in lines {
        println!("{line}");
    }
    Ok(true)
}

fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut given = std::env::args().skip(1);
    let command = given.next().ok_or("a command is required")?;
    if command == "--help" || command == "-h" {
        print!("{USAGE}");
        return Ok(true);
    }
    if command == "wake" {
        if given.next().is_some() {
            return Err("wake takes no options".into());
        }
        return wake();
    }
    if matches!(
        command.as_str(),
        "forget-agents" | "forget-engine-homes" | "forget-logs"
    ) {
        return forget_dry_run(&command, given);
    }
    if command == "kit" {
        return match pai_setup::kit::parse(&given.collect::<Vec<_>>())? {
            pai_setup::kit::Request::Check => Ok(pai_update::developer::on()),
            pai_setup::kit::Request::Change(on) => {
                let paths = pai_update::developer::Paths::under(Path::new("/"));
                let records =
                    pai_update::records::Records::new(PathBuf::from(pai_update::install::RECORDS));
                pai_setup::kit::change(on, &paths, &records, &mut pai_setup::change::Systemctl)?;
                println!("kit {}", if on { "on" } else { "off" });
                Ok(true)
            }
        };
    }
    if command == "change" {
        return change(given);
    }
    if command == "wifi" {
        return wifi_change(given);
    }
    if command == "keys" {
        return own_keys(given);
    }
    if command == "online" {
        return online(given);
    }
    if command == "shutdown" || command == "shutdown-now" {
        let dry_run = match given.next().as_deref() {
            None => false,
            Some("--dry-run") if given.next().is_none() => true,
            Some(_) => return Err(format!("{command} takes only --dry-run").into()),
        };
        return if command == "shutdown" {
            start_shutdown(dry_run)
        } else {
            shutdown_now(dry_run)
        };
    }
    if command == "wifi-restore" {
        let boot = match given.next().as_deref() {
            None => false,
            Some("--boot") if given.next().is_none() => true,
            Some(_) => return Err("wifi-restore takes only --boot".into()),
        };
        // A reset journalled: its wipe of the Wi-Fi is not undone (Third on #3579).
        if !reset::wifi_restore_allowed(Path::new(reset::PRODUCT_JOURNAL))? {
            eprintln!(
                "pai-setup: wifi-restore: a reset is journalled, the old network is not put back"
            );
            return Ok(true);
        }
        let mut host = pai_setup::wifi_change::ImageRejoin::new();
        let restored = pai_setup::wifi_change::restore(&mut host, !boot);
        eprintln!("pai-setup: wifi-restore: {restored:?}");
        return Ok(matches!(
            restored,
            pai_setup::wifi_change::Restored::Put | pai_setup::wifi_change::Restored::Nothing
        ));
    }
    let (mut options, enabled) = options(given)?;
    // Recovery takes no plan (#3020): its unit gives `--config` and
    // `--enable` only, as its usage says. Matched after the plan was
    // required, it never ran on a lamp: lamp-52e6 on build 7071 restarted
    // its unit 76 times in 85 min, each start "--plan is required" (the
    // lead's agent on #1711, 27 Oct).
    if command == "recover" {
        let config_path = PathBuf::from(options.remove("--config").ok_or("--config is required")?);
        if !options.is_empty() {
            return Err("recover takes --config and --enable".into());
        }
        let config = serve_config(&config_path)?;
        if !enabled {
            println!(
                "{}",
                serde_json::json!({"enabled": false, "reason": "--enable was not set"})
            );
            return Ok(true);
        }
        return recover(config);
    }
    let plan_path = PathBuf::from(options.remove("--plan").ok_or("--plan is required")?);
    let plan = match plan(&plan_path) {
        Ok(plan) => plan,
        Err(error) => {
            // A newer build's plan this build refuses (#2060): no reset runs,
            // and the watcher stays to tell the person who holds the button.
            if command == "watch-reset"
                && let Some(reset::Refused::Ahead(_)) = error.downcast_ref::<reset::Refused>()
            {
                eprintln!("pai-setup: {}: {error}", plan_path.display());
                return watch_refused(options, enabled);
            }
            return Err(error);
        }
    };
    match command.as_str() {
        "check" => {
            if enabled || !options.is_empty() {
                return Err("check takes only --plan".into());
            }
            println!("{}", serde_json::to_string(&plan)?);
            Ok(true)
        }
        "resume-reset" => {
            if !options.is_empty() {
                return Err("resume-reset takes --plan and --enable".into());
            }
            let unfinished = plan.journal.exists();
            if !enabled {
                println!(
                    "{}",
                    serde_json::json!({"enabled": false, "unfinished": unfinished})
                );
                return Ok(true);
            }
            let steps = reset::resume(&plan, &mut System)?;
            if !steps.is_empty() {
                eprintln!("pai-setup: finished a reset a power cut had interrupted");
            }
            println!("{}", serde_json::json!({"enabled": true, "steps": steps}));
            Ok(true)
        }
        "watch-reset" => {
            // Enabled, it hands the reset to a unit of its own (`detach`),
            // since pai-setup-reset.service is read-only but the bus
            // (#3710): a reset run in here would fail on its journal after
            // the button, wiping nothing. So a plan without `detach` is
            // refused now, at start, where the unit shows failed (Fourteen's
            // P3 on #4048), before the options are read: the clock's id is
            // read from /proc, which a Mac has not. Every shipped plan has it.
            if enabled && plan.detach.is_empty() {
                return Err(format!(
                    "{}: watch-reset --enable needs the plan's detach, the unit the reset runs in \
                     (as the shipped plan's systemd-run): without it the reset would run in this \
                     read-only unit and wipe nothing",
                    plan_path.display()
                )
                .into());
            }
            let (bus, clock, until) = watch_options(&mut options)?;
            let act = || start_reset(&plan, &plan_path);
            // A power cut right after a reset's journal, before its marker
            // went, leaves both: the lamp started, so carry on with it here.
            if enabled && plan.journal.exists() {
                eprintln!("pai-setup: an unfinished reset was found; carrying on with it");
                act()?;
                return Ok(true);
            }
            let mut touch = bus.subscribe_typed(TouchEvent::TOPIC, NAME, TouchEvent::TYPE)?;
            let mut requests = shutdown_requests(&bus)?;
            let mut start = start_shutdown_asked;
            let mut running = shutdown_running;
            let mut open_setup = ask_for_setup;
            let watched = pai_setup::watch(
                &mut touch,
                &clock,
                enabled,
                until,
                pai_ipc::monotonic_us,
                |line| eprintln!("pai-setup: {line}"),
                shutdown_watch(&mut requests, &mut start, &mut running),
                setup_press(&mut open_setup),
                act,
            )?;
            println!(
                "{}",
                serde_json::json!({"enabled": enabled, "watched": format!("{watched:?}")})
            );
            Ok(true)
        }
        "reset-now" => {
            if !options.is_empty() {
                return Err("reset-now takes --plan and --enable".into());
            }
            if !enabled {
                println!(
                    "{}",
                    serde_json::json!({"enabled": false, "reason": "--enable was not set"})
                );
                return Ok(true);
            }
            // The line first, while the voice still runs (#5929).
            let socket = pai_setup::wifi_change::SayService::product().socket;
            let steps = reset::said_then_reset(
                &plan,
                &mut System,
                |line, within| pai_setup::shutdown::say_through(&socket, line, within),
                |line| eprintln!("pai-setup: reset: {line}"),
            )?;
            println!("{}", serde_json::json!({"enabled": true, "steps": steps}));
            Ok(true)
        }
        "serve" => {
            let config_path =
                PathBuf::from(options.remove("--config").ok_or("--config is required")?);
            let seconds = match options.remove("--seconds") {
                Some(seconds) => Some(
                    seconds
                        .parse::<u64>()
                        .ok()
                        .filter(|n| (1..=86_400).contains(n))
                        .ok_or("--seconds must be 1..86400")?,
                ),
                None => None,
            };
            if !options.is_empty() {
                return Err("serve takes --config, --plan, --seconds and --enable".into());
            }
            let config = serve_config(&config_path)?;
            if !enabled {
                println!(
                    "{}",
                    serde_json::json!({"enabled": false, "reason": "--enable was not set"})
                );
                return Ok(true);
            }
            serve(config, plan, seconds)
        }
        _ => Err(format!("unknown command {command}").into()),
    }
}

/// Setup's page on the hotspot while recovery has it open: its stop, the
/// thread serving, and the status the page answers with.
struct Recovering {
    stop: tokio::sync::watch::Sender<bool>,
    serving: std::thread::JoinHandle<()>,
    status: Arc<Mutex<Status>>,
}

impl Recovering {
    /// Opens the hotspot and serves setup's page, as `serve` does, with
    /// the marker kept and no light (the ring is the voice's).
    fn open(config: &pai_setup::serve::Config) -> Self {
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let status = Arc::new(Mutex::new(Status::new(String::new())));
        let serving = std::thread::spawn({
            let config = config.clone();
            let status = Arc::clone(&status);
            move || {
                let served = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(Box::<dyn std::error::Error>::from)
                    .and_then(|runtime| answer(config, None, status, None, runtime, stopped, true));
                if let Err(error) = served {
                    eprintln!("pai-setup: recover: serving setup's page: {error}");
                }
            }
        });
        Self {
            stop,
            serving,
            status,
        }
    }

    /// A setup run in progress on the page: never cut by a retry.
    fn running(&self) -> bool {
        self.status.lock().unwrap().phase == pai_setup::serve::Phase::Connecting
    }

    /// Setup runs on its page since it opened: one more is a setup step
    /// (#8484).
    fn runs(&self) -> u64 {
        self.status.lock().unwrap().run
    }

    fn close(self) {
        let _ = self.stop.send(true);
        let _ = self.serving.join();
    }
}

/// `recover` (#3020): a set-up lamp whose saved network is gone opens
/// its station started again and again, and setup's hotspot only when the
/// person asks. One look every 5 s.
fn recover(config: pai_setup::serve::Config) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::recover::{Act, Recovery, Seen};
    use pai_setup::wifi::{Host, ImageHost};
    // First of all (docs/setup.md, "Setting the Wi-Fi again"): the reset
    // pinhole's short press is asked of this process by `ASK_SIGNAL`, whose
    // own action would end it; taken from here on, and read in the loop.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut asks = {
        let _inside = runtime.enter();
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1())?
    };
    let setup_active = || {
        System
            .run(&[
                "/usr/bin/systemctl".into(),
                "is-active".into(),
                "--quiet".into(),
                "pai-setup.service".into(),
            ])
            .is_ok()
    };
    // First (#4863): a lamp left a hotspot, by a power cut above all, has no
    // client network.
    match pai_setup::recover::at_start(
        &mut ImageHost::new(),
        std::path::Path::new("/"),
        &config.marker,
        &pai_setup::wifi_change::ImageRejoin::new().previous,
        setup_active,
    ) {
        Some(Ok(())) => {
            eprintln!("pai-setup: recover: the radio was left a hotspot: back to the station")
        }
        Some(Err(error)) => eprintln!(
            "pai-setup: recover: the radio was left a hotspot and the station could not start: {error}; the next boot tries again if it is still one"
        ),
        None => {}
    }
    if !config.marker.exists() {
        eprintln!("pai-setup: recover: this lamp is not set up; setup itself serves");
        return Ok(true);
    }
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    stop_on_terminate(&runtime, stop)?;
    let begun = std::time::Instant::now();
    // A lost network never opens the hotspot (docs/setup.md, "When the
    // saved network is gone").
    let mut policy = Recovery::keeping_on(true);
    let mut open: Option<Recovering> = None;
    eprintln!("pai-setup: recover: watching {}", config.interface);
    loop {
        // A look every 5 s, or at once when the pinhole asks.
        let (ended, asked) = runtime.block_on(async {
            tokio::select! {
                // Asked to stop, or its sender gone: as before, an end.
                _ = stopped.wait_for(|stop| *stop) => (true, false),
                _ = asks.recv() => (false, true),
                () = tokio::time::sleep(Duration::from_secs(5)) => (false, false),
            }
        });
        if ended {
            if let Some(open) = open.take() {
                open.close();
                // Stopped, a shutdown too (#4863): device-ap-mode's changes
                // outlive a boot, so the station comes back now.
                match pai_setup::recover::closed(&mut ImageHost::new(), &config.marker) {
                    Some(Ok(())) => {
                        eprintln!("pai-setup: recover: the hotspot closed: back to the station")
                    }
                    Some(Err(error)) => eprintln!(
                        "pai-setup: recover: the hotspot closed and the station could not start: {error}"
                    ),
                    None => {}
                }
            }
            return Ok(true);
        }
        // A 5 s reset removes the marker before its stop and reboot (El's
        // P3 on #3024): setup's own then serves, not this.
        if !config.marker.exists() {
            eprintln!("pai-setup: recover: the marker is gone (a reset): setup itself serves");
            // Left a hotspot, never the station: setup's own takes it over.
            if let Some(open) = open.take() {
                open.close();
            }
            return Ok(true);
        }
        let mut host = ImageHost::new();
        let online =
            pai_setup::serve::station_ip(&config.interface, &config.hotspot_address).is_some();
        let seen = Seen {
            online,
            associated: !online && host.wpa_state() == "COMPLETED",
            busy: open.as_ref().is_some_and(Recovering::running)
                || setup_active()
                || pai_setup::wifi_change::ImageRejoin::new().previous.exists(),
            run: open.as_ref().map_or(0, Recovering::runs),
            phones: if open.is_some() {
                pai_setup::serve::phones(&config.interface)
            } else {
                Some(0)
            },
        };
        let was = policy.recovering();
        let now_ms = u64::try_from(begun.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut act = policy.step(now_ms, seen);
        if asked {
            match policy.ask(now_ms) {
                Some(opened) => act = Some(opened),
                None => eprintln!(
                    "pai-setup: recover: the pinhole asked for setup's hotspot: it is open already, or setup or a Wi-Fi change has the radio"
                ),
            }
        }
        // Counts only (#8484): never a network's name or a phone's address.
        if policy.dropped_stale() {
            eprintln!(
                "pai-setup: recover: a setup run took no step for {} min: it holds the saved network's retry no more ({} phone(s) on the hotspot)",
                pai_setup::recover::PHONE_HOLDS_MS / 60_000,
                seen.phones
                    .map_or_else(|| "uncounted".to_owned(), |phones| phones.to_string())
            );
        }
        let say_line = policy.says_line(act, now_ms);
        // Neither open nor retried from: its line no longer stands (#5550).
        if !policy.recovering() {
            let _ = std::fs::remove_file(pai_setup::recover::TOLD_FILE);
        }
        match act {
            Some(Act::OpenHotspot) => {
                eprintln!(
                    "pai-setup: recover: off every known network for {} s and not joining one: opening setup's hotspot",
                    pai_setup::recover::LOSS_GRACE_MS / 1000
                );
                if let Some(open) = open.take() {
                    open.close();
                }
                open = Some(Recovering::open(&config));
            }
            Some(Act::OpenAsked) => {
                eprintln!(
                    "pai-setup: recover: the pinhole asked for setup's hotspot: opening it, nothing wiped"
                );
                if let Some(open) = open.take() {
                    open.close();
                }
                open = Some(Recovering::open(&config));
            }
            Some(Act::Retry) => {
                eprintln!(
                    "pai-setup: recover: off every known network: starting the station again to try the saved network"
                );
                if let Err(error) = host.station() {
                    eprintln!("pai-setup: recover: the station could not start: {error}");
                }
            }
            Some(Act::Rejoin) => {
                eprintln!("pai-setup: recover: no phone on the hotspot: trying the saved network");
                if let Some(open) = open.take() {
                    open.close();
                }
                if let Err(error) = host.station() {
                    eprintln!("pai-setup: recover: the station could not start: {error}");
                }
            }
            None => {}
        }
        // After the hotspot opened: its first line, or one not played asked
        // again at a later look (#5550).
        if say_line {
            pai_setup::recover::say_line(
                &mut policy,
                now_ms,
                Path::new(pai_setup::recover::TOLD_FILE),
                |recording| pai_setup::wifi_change::SayService::product().play_recording(recording),
            );
        }
        if was && !policy.recovering() {
            if seen.online {
                eprintln!("pai-setup: recover: back on a network; recovery ends");
            } else {
                eprintln!(
                    "pai-setup: recover: the try did not join, or the radio is busy: the hotspot closes; the saved network is tried again"
                );
            }
            if let Some(open) = open.take() {
                open.close();
            }
        }
    }
}

/// `change`: one request from `pai-cloud`, on the socket systemd hands
/// over as standard input and output (`pai-setup-change@.service`).
/// The longest request line `online` reads: the page's request with every
/// field at its longest is well under it.
const ONLINE_LINE_MOST: u64 = 16_384;

/// `pai-setup online`: setup without the network, for a robot already on one
/// ([`pai_setup::serve::online`]).
fn online(given: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    use std::io::{BufRead, Write};
    let (mut options, enabled) = options(given)?;
    let config_path = PathBuf::from(options.remove("--config").ok_or("--config is required")?);
    if !options.is_empty() {
        return Err("online takes --config and --enable".into());
    }
    let config = serve_config(&config_path)?;
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(ONLINE_LINE_MOST + 1)
        .read_line(&mut line)?;
    let answer = if !enabled {
        serde_json::json!({"ok": false, "error": "--enable was not set"})
    } else if line.len() as u64 > ONLINE_LINE_MOST {
        serde_json::json!({"ok": false, "error": "the request is longer than 16 KiB"})
    } else {
        match serde_json::from_str::<pai_setup::serve::SetupRequest>(line.trim()) {
            Err(_) => {
                serde_json::json!({"ok": false, "error": "the request is not a setup request"})
            }
            Ok(request) => {
                // A temporary file a crash left holds a secret: never kept.
                for path in pai_setup::serve::leftover_temporaries(&config) {
                    let _ = std::fs::remove_file(path);
                }
                pai_setup::serve::online(
                    &request,
                    &config,
                    &mut pai_setup::serve::Files(&config),
                    |address| {
                        pai_setup::wifi::Reach::new(address, pai_setup::wifi::REACH_TIMEOUT).check()
                    },
                )
            }
        }
    };
    let ok = answer["ok"] == serde_json::Value::Bool(true);
    match answer["error"].as_str() {
        Some(error) => eprintln!("pai-setup: online refused: {error}"),
        None => eprintln!("pai-setup: online: set up"),
    }
    let mut out = io::stdout().lock();
    writeln!(out, "{answer}")?;
    out.flush()?;
    Ok(ok)
}

fn change(given: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::change;
    use std::io::{BufRead, Write};
    let (mut options, enabled) = options(given)?;
    let config_path = PathBuf::from(options.remove("--config").ok_or("--config is required")?);
    let bus_root = options.remove("--bus-root");
    if !options.is_empty() {
        return Err("change takes --config, --bus-root and --enable".into());
    }
    let config = serve_config(&config_path)?;
    // Only pai-cloud may ask on the socket, as for the keys, pai-skills
    // for the unplug's turn-off alone (#5747), and pai-voice for the
    // language or the voice asked out loud alone: any other peer is refused
    // before its line is read.
    let not_the_cloud = pai_setup::keys::socket_peer_refused();
    let turn_off_only = not_the_cloud && pai_setup::keys::peer_is_turn_off_asker();
    let voice_only = not_the_cloud && !turn_off_only && pai_setup::keys::peer_is_voice_asker();
    if not_the_cloud && !turn_off_only && !voice_only {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", serde_json::json!({"refused": NOT_THE_CLOUD}))?;
        out.flush()?;
        eprintln!(
            "pai-setup: change refused: the peer is not {}",
            pai_setup::keys::ASKER_UNIT
        );
        return Ok(true);
    }
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(change::LINE_MOST as u64 + 1)
        .read_line(&mut line)?;
    if turn_off_only && !change::turn_off_asker_may(&line) {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", serde_json::json!({"refused": NOT_THE_CLOUD}))?;
        out.flush()?;
        eprintln!(
            "pai-setup: change refused: {} may ask the turn-off only",
            pai_setup::keys::TURN_OFF_UNIT
        );
        return Ok(true);
    }
    if voice_only && !change::voice_asker_may(&line) {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", serde_json::json!({"refused": NOT_THE_CLOUD}))?;
        out.flush()?;
        eprintln!(
            "pai-setup: change refused: {} may ask the language or the voice only",
            pai_setup::keys::VOICE_UNIT
        );
        return Ok(true);
    }
    // The privacy light's look (#8696, the first builder's rule): its set
    // and get only from pai-cloud's own process, by the peer's uid and
    // cgroup, whatever else connects to the socket.
    if change::privacy_light_refused(
        &line,
        pai_setup::keys::stdin_is_socket(),
        pai_setup::keys::socket_peer().as_ref(),
        pai_ipc::caller::uid_named(change::PRIVACY_LIGHT_ASKER_USER),
    ) {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", serde_json::json!({"refused": NOT_THE_CLOUD}))?;
        out.flush()?;
        eprintln!(
            "pai-setup: change refused: the privacy light is {}'s alone",
            pai_setup::keys::ASKER_UNIT
        );
        return Ok(true);
    }
    let records = pai_update::records::Records::new(PathBuf::from(pai_update::install::RECORDS));
    if let Some((power, reply, lock)) = change::power(&line, enabled, &records) {
        {
            let mut out = io::stdout().lock();
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
        eprintln!("pai-setup: change: {power:?} asked: {reply}");
        let Some(lock) = lock else {
            return Ok(true);
        };
        return match power {
            change::Power::Shutdown => {
                // The runner takes the update's lock itself.
                drop(lock);
                start_shutdown(false)
            }
            change::Power::Restart => {
                // Held to the end, so no update starts under the restart.
                let _lock = lock;
                let bus = match bus_root {
                    Some(root) => Bus::new(root)?,
                    None => Bus::from_environment()?,
                };
                let mut ears =
                    change::BusEars::new(&bus, &mut |line| eprintln!("pai-setup: change: {line}"));
                let said = change::restart_when_rested(&mut ears, || {
                    match std::process::Command::new("/usr/bin/systemctl")
                        .args(["restart", "pai.target"])
                        .status()
                    {
                        Ok(status) if status.success() => Ok(()),
                        Ok(status) => Err(status.to_string()),
                        Err(error) => Err(error.to_string()),
                    }
                });
                eprintln!("pai-setup: change: {said}");
                Ok(true)
            }
        };
    }
    // The consent folder's revisions in place before anything (#5500).
    if enabled && let Err(why) = change::consent_boundary(&config) {
        eprintln!("pai-setup: change: {why}");
    }
    // answer_holding serializes Local Agent enablement and any account
    // creation with migration, releasing the lock before Control restarts.
    // Developer access changes select kit/legacy behavior under the updater
    // lock and finish service operations before replying. The dev monitor
    // turned off also closes before its reply. Every other change is answered first, and a new
    // language, voice or character waits for lamp-update's lock (at most
    // 8 s) and holds it through the voice's restart.
    let (reply, done, _lock) = match change::close_before_answer(
        &line,
        &config,
        enabled,
        &records,
        &mut change::Clock::default(),
        &mut change::Systemctl,
    ) {
        Some((reply, done)) => (reply, done, None),
        None => change::answer_holding(
            &line,
            &config,
            enabled,
            &records,
            &mut change::Clock::default(),
        ),
    };
    // A caller gone before the reply (it timed out, or its link dropped)
    // never stops what follows: a change written still gets its restart.
    if !change::reply_sent(&mut io::stdout().lock(), &reply) {
        eprintln!("pai-setup: change: the reply was not taken; the change goes on");
    }
    // What was changed, never the value: the journal is not the person's.
    match (&done, reply.get("refused")) {
        (Some(done), _) => eprintln!("pai-setup: change: {}", done.said),
        (None, Some(why)) => {
            eprintln!("pai-setup: change refused: {}", why.as_str().unwrap_or(""))
        }
        _ => {}
    }
    // pai-control first: no quiet, only no update at work, since its
    // restart makes no sound.
    if done.as_ref().is_some_and(|done| done.restart_control) {
        let said = change::restart_control_when_unlocked(
            &mut change::Clock::default(),
            &records,
            &mut change::Systemctl,
        );
        eprintln!("pai-setup: change: {said}");
    }
    // The dev monitor turned on (#5883): as pai-control, no quiet.
    if done.as_ref().is_some_and(|done| done.restart_peek) {
        let said = change::restart_peek_when_unlocked(
            &mut change::Clock::default(),
            &records,
            &mut change::Systemctl,
        );
        eprintln!("pai-setup: change: {said}");
    }
    // The Loudness boost turned on or off: the speaker's pins run again,
    // no quiet, only no update at work, as pai-control.
    if done.as_ref().is_some_and(|done| done.restart_speaker) {
        let said = change::follow_speaker_boost_when_unlocked(
            &mut change::Clock::default(),
            &records,
            &mut change::Systemctl,
        );
        eprintln!("pai-setup: change: {said}");
    }
    // A new room sounds yes from the app (#5500): pai-ears reads it only
    // at its start. No quiet, only no update at work, as pai-control.
    if done.as_ref().is_some_and(|done| done.restart_ears) {
        let said = change::restart_ears_when_unlocked(
            &mut change::Clock::default(),
            &records,
            &mut change::Systemctl,
        );
        eprintln!("pai-setup: change: {said}");
    }
    let Some(done) = done.filter(|done| done.restart_schedule || done.restart_voice) else {
        return Ok(true);
    };
    let bus = match bus_root {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let mut ears = change::BusEars::new(&bus, &mut |line| eprintln!("pai-setup: change: {line}"));
    // A new language (#4473): the voice reads it at start, so it restarts
    // once it rests between turns, as the app's restart waits.
    if done.restart_voice {
        let said = change::when_rested(&mut ears, pai_setup::keys::VOICE_UNIT, || {
            match std::process::Command::new("/usr/bin/systemctl")
                .args(["try-restart", pai_setup::keys::VOICE_UNIT])
                .status()
            {
                Ok(status) if status.success() => Ok(()),
                Ok(status) => Err(status.to_string()),
                Err(error) => Err(error.to_string()),
            }
        });
        eprintln!("pai-setup: change: {said}");
        return Ok(true);
    }
    // Quiet, and no update at work: held to the end, so no round's watch
    // sees pai-schedule change process and puts its build back.
    match change::quiet_and_unlocked(
        &mut ears,
        &records,
        pai_update::quiet::QUIET,
        change::QUIET_MOST,
    ) {
        Ok(_held) => {
            let status = std::process::Command::new("/usr/bin/systemctl")
                .args(["try-restart", change::SCHEDULE_UNIT])
                .status();
            match status {
                Ok(status) if status.success() => {
                    eprintln!(
                        "pai-setup: change: pai-schedule restarted on the new zone, at a quiet moment"
                    );
                }
                Ok(status) => {
                    eprintln!("pai-setup: change: pai-schedule's restart ended with {status}")
                }
                Err(error) => {
                    eprintln!("pai-setup: change: pai-schedule could not be restarted: {error}")
                }
            }
        }
        Err(why) => eprintln!(
            "pai-setup: change: the lamp was not quiet with no update at work within {} min ({why}); pai-schedule keeps the old zone until it next starts",
            change::QUIET_MOST.as_secs() / 60
        ),
    }
    Ok(true)
}

/// `keys`: one request about a person's own keys from `pai-cloud`, on the
/// socket systemd hands over as standard input and output
/// (`pai-setup-keys@.service`, #2094).
fn own_keys(given: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::{change, keys};
    use std::io::{BufRead, Write};
    let (mut options, enabled) = options(given)?;
    let folder = PathBuf::from(
        options
            .remove("--folder")
            .unwrap_or_else(|| keys::FOLDER.to_owned()),
    );
    let bus_root = options.remove("--bus-root");
    let owed_file = PathBuf::from(
        options
            .remove("--owed-file")
            .unwrap_or_else(|| keys::OWED_FILE.to_owned()),
    );
    if !options.is_empty() || !folder.is_absolute() || !owed_file.is_absolute() {
        return Err("keys takes an absolute --folder, --owed-file, --bus-root and --enable".into());
    }
    // Only pai-cloud may ask: any other peer is refused before its line
    // is read (Third's privacy read on #2094).
    if !keys::peer_is_asker() {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", keys::refused(keys::NOT_THE_ASKER, "not_allowed"))?;
        out.flush()?;
        eprintln!(
            "pai-setup: keys refused: the peer is not {}",
            pai_setup::keys::ASKER_UNIT
        );
        return Ok(true);
    }
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(keys::LINE_MOST as u64 + 1)
        .read_line(&mut line)?;
    let (reply, done) = keys::answer(
        &line,
        &keys::Store(folder),
        &mut keys::HttpCheck::default(),
        enabled,
    );
    // What the kept change owes is published before the reply is written:
    // an asker gone mid-reply must not leave the change kept and nothing
    // owed for it. The reply still goes out before any restart.
    let (done, published, delivered) =
        keys::publish_then_reply(&reply, done, &owed_file, &mut io::stdout().lock());
    if let Err(error) = &delivered {
        eprintln!(
            "pai-setup: keys: the reply could not be delivered ({}); what the change owes is kept",
            error.kind()
        );
    }
    // Which service and what happened, never a key: the journal is not the person's.
    match (&done, reply.get("refused")) {
        (Some(done), _) => eprintln!("pai-setup: keys: {}", done.said),
        (None, Some(why)) => {
            eprintln!("pai-setup: keys refused: {}", why.as_str().unwrap_or(""))
        }
        _ => {}
    }
    // A restart this request owes, or one an earlier request left owed
    // because the lamp was never quiet or the update's lock could not be
    // taken: either is paid now, and kept owed until it is
    // (`keys::settle_restarts_within`). A request that owes nothing itself
    // gives an earlier debt one pass only (`keys::settle_bound`).
    // Nothing to settle only when the file is read and owes nothing: one
    // that can't be read is settled, and tried again, as one that owes.
    let done = done.filter(|done| done.restart_voice);
    if done.is_none() && keys::owes_nothing(&owed_file) {
        return Ok(true);
    }
    // A request that owes nothing itself (`keys.get`, a refusal) makes one
    // pass at an earlier request's debt and leaves, so a debt the lamp can't
    // pay for half an hour never keeps page loads holding the socket's
    // connections (Sixth's P3 on #9846).
    let most = keys::settle_bound(done.is_some());
    let bus = match bus_root {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let mut ears = change::BusEars::new(&bus, &mut |line| eprintln!("pai-setup: keys: {line}"));
    // 1 s of quiet, no turn in flight (#8710), and no update at work, held
    // to the end: a round puts its build back when the voice it restarted
    // changes process in its watch.
    let records = pai_update::records::Records::new(PathBuf::from(pai_update::install::RECORDS));
    for line in keys::settle_restarts_within(
        published,
        &owed_file,
        &mut ears,
        &records,
        &mut change::Systemctl,
        most,
    ) {
        eprintln!("pai-setup: keys: {line}");
    }
    Ok(true)
}

/// The change and Wi-Fi helpers' refusal to a socket peer that isn't
/// pai-cloud (`keys::socket_peer_refused`).
const NOT_THE_CLOUD: &str = "only the app's link may change the lamp's settings";

/// `wifi`: one Wi-Fi change from `pai-cloud`, on the socket systemd hands
/// over as standard input and output (`pai-setup-wifi@.service`).
fn wifi_change(given: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::wifi_change;
    use std::io::{BufRead, Write};
    let (mut options, enabled) = options(given)?;
    let config_path = PathBuf::from(options.remove("--config").ok_or("--config is required")?);
    if !options.is_empty() {
        return Err("wifi takes --config and --enable".into());
    }
    let config = serve_config(&config_path)?;
    // Only pai-cloud may ask on the socket, and so confirm, as for the
    // keys: any other peer is refused before its line is read.
    if pai_setup::keys::socket_peer_refused() {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", serde_json::json!({"refused": NOT_THE_CLOUD}))?;
        out.flush()?;
        eprintln!(
            "pai-setup: wifi refused: the peer is not {}",
            pai_setup::keys::ASKER_UNIT
        );
        return Ok(true);
    }
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(wifi_change::LINE_MOST as u64 + 1)
        .read_line(&mut line)?;
    let mut host = wifi_change::ImageRejoin::new();
    let answered = wifi_change::answer(&line, &config.country, enabled, &mut host);
    // Never the password, and never the network's name: `said` holds neither.
    eprintln!("pai-setup: wifi: {}", answered.said);
    {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", answered.reply)?;
        out.flush()?;
    }
    // Then the lamp says what happened, never the network's name.
    if let Some((changed, broker)) = &answered.changed {
        let mut mouth = wifi_change::SayService::product();
        let hotspot = wifi_change::left_to_hotspot(
            Path::new(pai_setup::recover::ON_FILE),
            &host.previous,
            Path::new(pai_setup::recover::TOLD_FILE),
        );
        if hotspot.is_some() && matches!(changed, wifi_change::Changed::NotBack { .. }) {
            eprintln!("pai-setup: wifi: recovery is on: the no-Wi-Fi line waits for its hotspot's");
        }
        let said = wifi_change::say_after(&mut host, &mut mouth, changed, broker, hotspot);
        eprintln!("pai-setup: wifi: {said} line(s) asked of the voice");
    }
    Ok(true)
}

/// `watch-reset`'s own options: the bus, this boot's clock and how long.
fn watch_options(
    options: &mut BTreeMap<String, String>,
) -> Result<(Bus, String, Option<Instant>), Box<dyn std::error::Error>> {
    let bus = match options.remove("--bus-root") {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let clock = clock_id(options.get("--clock-id"))?;
    options.remove("--clock-id");
    let until = match options.remove("--seconds") {
        Some(seconds) => {
            let seconds: u64 = seconds
                .parse()
                .ok()
                .filter(|n| (1..=86_400).contains(n))
                .ok_or("--seconds must be 1..86400")?;
            Some(Instant::now() + Duration::from_secs(seconds))
        }
        None => None,
    };
    if !options.is_empty() {
        return Err("watch-reset does not take that option".into());
    }
    Ok((bus, clock, until))
}

/// `watch-reset` with a plan this build refuses (#2060): each valid reset is
/// refused before its journal and the marker, logged, and said to the person
/// through the voice's say service ([`reset::SAY_REFUSED`]). The reset does
/// not speak otherwise, so this is its first line to the person; it is words
/// for the voice's model, said only while the lamp has a network and the say
/// service is on, with no recording behind it.
fn watch_refused(
    mut options: BTreeMap<String, String>,
    enabled: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let (bus, clock, until) = watch_options(&mut options)?;
    let mut touch = bus.subscribe_typed(TouchEvent::TOPIC, NAME, TouchEvent::TYPE)?;
    let mouth = pai_setup::wifi_change::SayService::product();
    let mut requests = shutdown_requests(&bus)?;
    let mut start = start_shutdown_asked;
    let mut running = shutdown_running;
    let mut open_setup = ask_for_setup;
    let watched = pai_setup::watch_refused(
        &mut touch,
        &clock,
        enabled,
        until,
        pai_ipc::monotonic_us,
        |line| eprintln!("pai-setup: {line}"),
        shutdown_watch(&mut requests, &mut start, &mut running),
        setup_press(&mut open_setup),
        || mouth.say_as("reset", reset::SAY_REFUSED),
    )?;
    println!(
        "{}",
        serde_json::json!({"enabled": enabled, "watched": format!("{watched:?}")})
    );
    Ok(true)
}

/// Hand the reset to a unit of its own (`detach`), outside `pai.target`:
/// the keeper's stop would otherwise end this watcher, and the reset with it,
/// after the marker is gone and before the wipe and the reboot.
fn start_reset(plan: &Plan, plan_path: &Path) -> io::Result<()> {
    if plan.detach.is_empty() {
        let steps = reset::reset(plan, &mut System)?;
        eprintln!("pai-setup: {}", serde_json::to_string(&steps)?);
        return Ok(());
    }
    let mut argv = plan.detach.clone();
    argv.push(std::env::current_exe()?.to_string_lossy().into_owned());
    argv.extend([
        "reset-now".to_owned(),
        "--plan".to_owned(),
        plan_path.to_string_lossy().into_owned(),
        "--enable".to_owned(),
    ]);
    System.run(&argv)
}

/// The watcher's subscription to the requests to turn the lamp off (#3697).
fn shutdown_requests(bus: &Bus) -> io::Result<pai_bus::Subscriber> {
    bus.subscribe_typed(
        pai_msgs::ShutdownRequest::TOPIC,
        NAME,
        pai_msgs::ShutdownRequest::TYPE,
    )
}

/// The watcher's shutdown (#3697): the requests always watched, and `start`
/// only with `PAI_SHUTDOWN` on in this process's environment; off, a valid
/// request is only logged.
fn shutdown_watch<'a>(
    requests: &'a mut pai_bus::Subscriber,
    start: &'a mut dyn FnMut() -> io::Result<()>,
    running: &'a mut dyn FnMut() -> bool,
) -> pai_setup::Shutdown<'a> {
    Some(pai_setup::ShutdownWatch {
        requests,
        start: pai_msgs::shutdown_switched_on().then_some(start),
        running,
    })
}

/// The watcher's part in the reset pinhole's short press (docs/setup.md,
/// "Setting the Wi-Fi again"): `open` only with `PAI_RESET_OPENS_SETUP` on
/// in this process's environment; off, a valid press is only logged.
fn setup_press<'a>(open: &'a mut dyn FnMut() -> io::Result<()>) -> pai_setup::SetupPress<'a> {
    pai_msgs::setup_press_switched_on().then_some(open)
}

/// The press, accepted: `pai-setup recover`, which owns the hotspot on a
/// set-up lamp, is asked to open it ([`pai_setup::recover::ask_argv`]),
/// then [`pai_msgs::SETUP_OPENED`] is said from the voice's speech cache
/// within [`SETUP_OPENED_WITHIN`], as the factory reset says its line: the
/// person hears that the press took. Said or not, the hotspot is asked.
fn ask_for_setup() -> io::Result<()> {
    let asked = System.run(&pai_setup::recover::ask_argv());
    if asked.is_ok() {
        let socket = pai_setup::wifi_change::SayService::product().socket;
        match pai_setup::shutdown::say_through(&socket, pai_msgs::SETUP_OPENED, SETUP_OPENED_WITHIN)
        {
            Ok(()) => eprintln!("pai-setup: said: {}", pai_msgs::SETUP_OPENED),
            Err(why) => eprintln!("pai-setup: the setup line was not said ({why})"),
        }
    }
    asked
}

/// The longest the watcher waits for [`pai_msgs::SETUP_OPENED`] to be
/// played whole: a cached line plays in under 4 s, and the watcher goes back
/// to the pinhole after it.
const SETUP_OPENED_WITHIN: Duration = Duration::from_secs(6);

/// The transient unit `pai-setup shutdown` hands the runner to.
const SHUTDOWN_UNIT: &str = "lamp-setup-shutdown";

/// Whether the runner is still at work (#3729): its unit loaded, from
/// `systemd-run` creating it until it ends and is collected, refused or
/// failed alike. Unreadable reads as not at work: the start is tried, and
/// `systemd-run` itself refuses a second unit of that name.
fn shutdown_running() -> bool {
    let argv = [
        "/usr/bin/systemctl",
        "show",
        "-p",
        "LoadState",
        "--value",
        SHUTDOWN_UNIT,
    ]
    .map(str::to_owned);
    System
        .read(&argv)
        .is_ok_and(|state| state.trim() == "loaded")
}

/// A request to turn off, accepted: `pai-setup shutdown`, as by hand.
fn start_shutdown_asked() -> io::Result<()> {
    start_shutdown(false)
        .map(|_| ())
        .map_err(|error| io::Error::other(error.to_string()))
}

/// Hand the shutdown to a unit of its own, outside `pai.target`, as the
/// reset is handed to one (`start_reset`): stopping the lamp must not stop it.
fn start_shutdown(dry_run: bool) -> Result<bool, Box<dyn std::error::Error>> {
    let mut argv: Vec<String> = [
        "/usr/bin/systemd-run",
        "--no-block",
        "--collect",
        "--property=Type=oneshot",
    ]
    .map(str::to_owned)
    .into();
    argv.push(format!("--unit={SHUTDOWN_UNIT}"));
    argv.push(std::env::current_exe()?.to_string_lossy().into_owned());
    argv.push("shutdown-now".to_owned());
    if dry_run {
        argv.push("--dry-run".to_owned());
    }
    System.run(&argv)?;
    Ok(true)
}

/// `shutdown-now`: the update's lock held to the end, then
/// `pai_setup::shutdown::run` on this lamp.
fn shutdown_now(dry_run: bool) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::shutdown;
    let records = pai_update::records::Records::new(PathBuf::from(pai_update::install::RECORDS));
    // Waited for a moment: the change helper that started this runner lets
    // go of the lock as it exits.
    let _lock = match shutdown::update_lock_within(&records, shutdown::LOCK_WAIT) {
        Ok(lock) => lock,
        Err(why) => {
            eprintln!("pai-setup: shutdown: refused: {why}");
            println!("{}", serde_json::json!({ "refused": why }));
            return Ok(false);
        }
    };
    let mut host = Shutdown {
        started: Instant::now(),
        bus: None,
    };
    let steps = shutdown::run(&mut host, dry_run, &mut |line| {
        eprintln!("pai-setup: shutdown: {line}")
    });
    println!(
        "{}",
        serde_json::json!({"dry_run": dry_run, "steps": steps})
    );
    Ok(true)
}

/// The shutdown's effects on this lamp.
struct Shutdown {
    started: Instant,
    bus: Option<Bus>,
}

impl pai_setup::shutdown::Host for Shutdown {
    /// The voice's say service, at the socket setup's other lines use.
    fn say_aloud(&mut self, line: &str, within: Duration) -> Result<(), String> {
        let socket = pai_setup::wifi_change::SayService::product().socket;
        pai_setup::shutdown::say_through(&socket, line, within)
    }
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
    fn sleep(&mut self, pause: Duration) {
        std::thread::sleep(pause);
    }
    /// The keeper's own pause (`pai-keeper pause`), which owns `robot/pause`.
    fn pause(&mut self, paused: bool) -> io::Result<()> {
        let verb = if paused { "pause" } else { "resume" };
        System.run(&["/usr/local/bin/pai-keeper".to_owned(), verb.to_owned()])
    }
    fn joints(&mut self) -> Option<Vec<f64>> {
        if self.bus.is_none() {
            self.bus = Bus::from_environment().ok();
        }
        let message = self
            .bus
            .as_ref()?
            .latest(pai_msgs::JointState::TOPIC)
            .ok()??;
        (!message.expired)
            .then(|| message.parse::<pai_msgs::JointState>().ok())
            .flatten()
            .map(|state| state.position)
    }
    fn stop(&mut self) -> io::Result<()> {
        // The voice first, while the switch it reads is still there; one
        // that will not stop is left to the target's stop below.
        if let Err(why) = System.run(&pai_setup::shutdown::VOICE_FIRST.map(str::to_owned)) {
            eprintln!("pai-setup: shutdown: the voice did not stop first ({why}); stopping all");
        }
        reset::stop_and_wait(&pai_setup::shutdown::STOP.map(str::to_owned), &mut System)
    }
    /// The active `lamp*` units. An accepted connection's instance (`@`)
    /// is left out: its socket is what is started again.
    fn active(&mut self) -> Vec<String> {
        let argv = [
            "/usr/bin/systemctl",
            "list-units",
            "--state=active",
            "--plain",
            "--no-legend",
            "--full",
            "lamp*",
        ]
        .map(str::to_owned);
        System
            .read(&argv)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_whitespace().find(|word| *word != "\u{25cf}"))
            .filter(|unit| !unit.contains('@'))
            .map(str::to_owned)
            .collect()
    }
    fn start(&mut self, units: &[String]) -> io::Result<()> {
        let mut argv = vec!["/usr/bin/systemctl".to_owned(), "start".to_owned()];
        argv.extend(units.iter().cloned());
        System.run(&argv)
    }
    /// `pai-body-measure let-go` as the body's user, as the body runs
    /// (the servo port's owner refuses root), on the body's own device,
    /// lock and poses.
    fn let_go(&mut self) -> Result<String, String> {
        let output = std::process::Command::new("/usr/bin/setpriv")
            .args([
                "--reuid=pai",
                "--regid=pai",
                "--groups=dialout",
                "--",
                "/opt/pai/body/current/pai-body-measure",
                "let-go",
                "--device",
                "/dev/ttyACM0",
                "--unit-id",
                &host_name(),
                "--lock-directory",
                "/run/pai-locks/motor",
                "--lamp-env",
                "/etc/pai/body/lamp.env",
            ])
            .output()
            .map_err(|why| why.to_string())?;
        let said = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() {
            Ok(said)
        } else {
            Err(format!(
                "{}: {said} {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
    fn light(&mut self) -> io::Result<()> {
        unplug_light()
    }
    fn sync(&mut self) {
        rustix::fs::sync();
    }
    /// As the reset's reboot: a poweroff that fails is forced, once synced.
    fn power_off(&mut self) -> io::Result<()> {
        let failed = System.run(&pai_setup::shutdown::POWER_OFF.map(str::to_owned));
        if failed.is_err() {
            rustix::fs::sync();
            #[cfg(target_os = "linux")]
            let _ = rustix::system::reboot(rustix::system::RebootCommand::PowerOff);
        }
        failed
    }
}

/// The ring's safe-to-unplug light, left on: the voice has let the ring go
/// with its stop.
#[cfg(target_os = "linux")]
fn unplug_light() -> io::Result<()> {
    use pai_ring::setup::SetupLook;
    let mut ring = pai_ring::linux::open_setup()?;
    ring.show(SetupLook::Unplug, SetupLook::Unplug, 1.0, 1.0)?;
    ring.leave();
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn unplug_light() -> io::Result<()> {
    Err(io::Error::other("there is no lamp's ring here"))
}

fn serve_config(path: &Path) -> Result<pai_setup::serve::Config, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(16_385).read_to_end(&mut bytes)?;
    if bytes.len() > 16_384 {
        return Err("the configuration exceeds 16 KiB".into());
    }
    let (config, notes) = pai_setup::serve::read(&bytes)?;
    for note in notes {
        eprintln!("pai-setup: {}: {note}", path.display());
    }
    Ok(config)
}

/// The lamp's name as the kernel has it, which is the name its `.local`
/// address is announced under.
fn host_name() -> String {
    rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .trim()
        .to_owned()
}

/// How long the page may still need the server after setup is done.
const LINGER: Duration = Duration::from_secs(600);

fn serve(
    config: pai_setup::serve::Config,
    plan: Plan,
    seconds: Option<u64>,
) -> Result<bool, Box<dyn std::error::Error>> {
    // A reset a power cut or a failed stop left unfinished comes first.
    let finished = reset::resume(&plan, &mut System)?;
    if !finished.is_empty() {
        eprintln!("pai-setup: finished an interrupted reset");
    }
    if config.marker.exists() {
        eprintln!("pai-setup: this lamp is already set up; nothing to serve");
        return Ok(true);
    }
    // A temporary file a crash left holds a secret: never kept.
    for path in pai_setup::serve::leftover_temporaries(&config) {
        let _ = std::fs::remove_file(path);
    }
    // The runtime the server answers on, and the stop (`systemctl stop`, a
    // shutdown), asked for before the light starts: from here on a stop
    // ends serving as its end does, so the light is put out with black.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    stop_on_terminate(&runtime, stop)?;
    // The setup light from here to the marker (`pai_setup::light`): the
    // voice is not running, and a dark, silent lamp looks broken.
    let status = Arc::new(Mutex::new(Status::new(String::new())));
    let light = setup_light(config.light, &status).map(Arc::new);
    let served = answer(
        config,
        seconds,
        status,
        light.clone(),
        runtime,
        stopped,
        false,
    );
    if let Some(light) = &light {
        light.stop();
    }
    served
}

/// The setup light on the lamp's ring, when setup's `light` is on.
#[cfg(target_os = "linux")]
fn setup_light(on: bool, status: &Arc<Mutex<Status>>) -> Option<Light> {
    Light::spawn_if(
        on,
        Arc::clone(status),
        pai_ring::linux::open_setup,
        |line| eprintln!("pai-setup: {line}"),
    )
}

#[cfg(not(target_os = "linux"))]
fn setup_light(on: bool, _: &Arc<Mutex<Status>>) -> Option<Light> {
    if on {
        eprintln!("pai-setup: the setup light needs a lamp's ring, and there is none here");
    }
    None
}

/// `wake`: the waking face until the voice asks for the ring
/// (`pai_setup::wake`).
fn wake() -> Result<bool, Box<dyn std::error::Error>> {
    let socket = Path::new(pai_ring::waking::RELEASE_SOCKET);
    // One left from an earlier start; the unit's runtime folder is fresh.
    if std::fs::symlink_metadata(socket)
        .is_ok_and(|metadata| std::os::unix::fs::FileTypeExt::is_socket(&metadata.file_type()))
    {
        std::fs::remove_file(socket)?;
    }
    let listener = std::os::unix::net::UnixListener::bind(socket)?;
    let ended = wake_on_ring(listener);
    // Gone, so a later open of the voice's goes on at once.
    let _ = std::fs::remove_file(socket);
    eprintln!("pai-setup: the waking face has ended: {ended:?}");
    Ok(ended == pai_setup::wake::Ended::Released)
}

#[cfg(target_os = "linux")]
fn wake_on_ring(listener: std::os::unix::net::UnixListener) -> pai_setup::wake::Ended {
    pai_setup::wake::run(
        listener,
        pai_ring::linux::open_waking,
        |line| eprintln!("pai-setup: {line}"),
        pai_setup::wake::RETRY,
    )
}

#[cfg(not(target_os = "linux"))]
fn wake_on_ring(_: std::os::unix::net::UnixListener) -> pai_setup::wake::Ended {
    eprintln!("pai-setup: the waking face needs a lamp's ring, and there is none here");
    pai_setup::wake::Ended::SocketFailed
}

/// Serving itself, from the hotspot until it is time to stop.
fn answer(
    config: pai_setup::serve::Config,
    seconds: Option<u64>,
    status: Arc<Mutex<Status>>,
    light: Option<Arc<Light>>,
    runtime: tokio::runtime::Runtime,
    mut stopped: tokio::sync::watch::Receiver<bool>,
    recovering: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    use pai_setup::{
        http::{Shared, router},
        light::ReleasingSave,
        serve::Files,
        wifi::ImageHost,
    };
    // One look at the networks while the radio is still a station: as the
    // hotspot it may refuse to scan (V1 lists networks in station mode only).
    // A radio that is down fails at once; the page then waits on its own scans.
    // At most 4 s: a stuck `iw` must not hold the hotspot back.
    let looked = std::time::Instant::now();
    let before_hotspot = pai_setup::scan::scan_within(&config.interface, Duration::from_secs(4));
    match &before_hotspot {
        Ok(list) => eprintln!(
            "pai-setup: {} networks seen before the hotspot, in {} ms",
            list.len(),
            looked.elapsed().as_millis()
        ),
        Err(error) => eprintln!(
            "pai-setup: no networks seen before the hotspot ({} ms): {error}",
            looked.elapsed().as_millis()
        ),
    }
    let before_hotspot = before_hotspot.ok().filter(|list| !list.is_empty());
    // A stop during the look: no hotspot. One while the hotspot comes up
    // ends serving at once, once it has begun, or is the hotspot's failure.
    let Some(started) = pai_setup::serve::start_unless_stopped(
        || asked_to_stop(&runtime, &mut stopped),
        // The hotspot first: on a fresh image it is what names the lamp.
        || {
            pai_setup::serve::start(
                &config,
                &mut ImageHost::new(),
                |argv| System.run(argv),
                host_name,
                |line| eprintln!("pai-setup: {line}"),
            )
        },
        |line| eprintln!("pai-setup: {line}"),
    )?
    else {
        return Ok(true);
    };
    *status.lock().unwrap() = started;
    // Said from the start, so the app knows before a setup whether to ask
    // for own keys (#2094). Recovery saves the network only, so never.
    status.lock().unwrap().takes_own_keys =
        pai_setup::serve::takes_own_keys_at_start(&Files(&config), recovering);
    // Said from the start too (#8642): the answer on reports a person kept,
    // or with none kept the default (on), so the lamp's own page starts its
    // box from it and a kept no is never ticked again. A recovery request
    // never changes it.
    status.lock().unwrap().share_reports = pai_setup::serve::kept_share_reports(&config.reports);
    // Recovery's (#3020): the lamp is set up, its network gone; the page
    // says so, and setting a new network keeps everything else.
    if recovering {
        let mut status = status.lock().unwrap();
        status.runtime_phase = pai_setup::recover::RECOVERING.into();
    }
    eprintln!(
        "pai-setup: the lamp's hotspot is up; answering on {}",
        config.listen
    );
    let shared = Arc::new(Shared {
        config: config.clone(),
        status: Arc::clone(&status),
        start: Box::new({
            let status = Arc::clone(&status);
            let config = config.clone();
            move |accepted| {
                let status = Arc::clone(&status);
                let config = config.clone();
                let light = light.clone();
                std::thread::spawn(move || {
                    // V1 replies first and starts 2 s later, so the reply
                    // reaches the phone before the hotspot goes.
                    std::thread::sleep(Duration::from_secs(2));
                    let interface = config.interface.clone();
                    let hotspot = config.hotspot_address.clone();
                    let station = move || pai_setup::serve::station_ip(&interface, &hotspot);
                    // The internet check's TLS goes to the backend this request
                    // names, or the product's relay (#6256).
                    let mut host = ImageHost::new();
                    host.reach = pai_setup::wifi::Reach::new(
                        pai_setup::wifi::reach_address(
                            accepted
                                .backend
                                .as_ref()
                                .map_or("", |backend| backend.llm_base_url.as_str()),
                        ),
                        pai_setup::wifi::REACH_TIMEOUT,
                    );
                    if recovering {
                        // A set-up lamp's: the network only, every other
                        // field ignored (El's P1 on #3024).
                        pai_setup::serve::run(
                            &status,
                            &accepted,
                            &config.country,
                            &mut host,
                            &mut pai_setup::serve::NetworkOnly(Files(&config)),
                            station,
                        );
                    } else {
                        pai_setup::serve::run(
                            &status,
                            &accepted,
                            &config.country,
                            &mut host,
                            // The ring let go just before the marker starts the lamp.
                            &mut ReleasingSave {
                                save: Files(&config),
                                light: light.as_deref(),
                            },
                            station,
                        );
                    }
                    let now = status.lock().unwrap().clone();
                    eprintln!(
                        "pai-setup: run {} ended {:?}{}",
                        now.run,
                        now.phase,
                        if now.error.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", now.error)
                        }
                    );
                });
            }
        }),
        scan: Box::new({
            let interface = config.interface.clone();
            move || pai_setup::scan::scan(&interface)
        }),
        scanned: Mutex::new(None),
        last_good: Mutex::new(before_hotspot),
    });
    // A few scans as the hotspot before anyone asks, so the page's first ask
    // finds a fresh list: early, while nobody is likely on the hotspot yet.
    std::thread::spawn({
        let shared = Arc::clone(&shared);
        move || pai_setup::http::warm(&shared, 3, Duration::from_secs(5))
    });
    let web_stop = config.web_stop.clone();
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&config.listen).await?;
        let limit = seconds.map(Duration::from_secs);
        let started = tokio::time::Instant::now();
        let done = async move {
            let mut completed_at = None;
            loop {
                tokio::select! {
                    _ = stopped.wait_for(|stop| *stop) => {
                        eprintln!("pai-setup: asked to stop");
                        return;
                    }
                    () = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
                if limit.is_some_and(|limit| started.elapsed() >= limit) {
                    return;
                }
                if status.lock().unwrap().set_up_completed
                    && completed_at
                        .get_or_insert_with(tokio::time::Instant::now)
                        .elapsed()
                        >= LINGER
                {
                    return;
                }
            }
        };
        axum::serve(listener, router(shared))
            .with_graceful_shutdown(done)
            .await
    })?;
    if !web_stop.is_empty() {
        System.run(&web_stop)?;
    }
    Ok(true)
}

/// Whether a stop has come. The short wait lets the runtime take in a
/// signal that came while it was not running.
fn asked_to_stop(
    runtime: &tokio::runtime::Runtime,
    stopped: &mut tokio::sync::watch::Receiver<bool>,
) -> bool {
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_millis(20), stopped.wait_for(|stop| *stop))
            .await
            .is_ok_and(|seen| seen.is_ok())
    })
}

/// A stop (`systemctl stop`, a shutdown) told on `stop`, from now on: it
/// is heard while the runtime runs, which is whenever serving waits.
fn stop_on_terminate(
    runtime: &tokio::runtime::Runtime,
    stop: tokio::sync::watch::Sender<bool>,
) -> std::io::Result<()> {
    let _inside = runtime.enter();
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    runtime.spawn(async move {
        terminate.recv().await;
        let _ = stop.send(true);
    });
    Ok(())
}

fn main() -> ExitCode {
    // Its log lines never block it or end it (`pai_ipc::log_relay`).
    let _log = pai_ipc::log_relay::guard();
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("pai-setup: {error}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
