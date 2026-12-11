use lamp_tasks::runtime::{
    Config, DAEMON_RETRY_AFTER, HarnessSwitches, REPORT_EVERY, SET_UP_LOOK_EVERY, SetUpLater,
    SystemClock, read_targets_or_newer, request, serve,
};
use std::{
    io::{self, Read},
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let command = args
        .next()
        .ok_or("usage: lamp-tasks serve [--enable ...] | request --socket ABS | skill list | skill call NAME [JSON]")?;
    if command == "request" {
        if args.next().as_deref() != Some("--socket") {
            return Err("request requires --socket ABS".into());
        }
        let path = PathBuf::from(args.next().ok_or("--socket needs a path")?);
        if args.next().is_some() {
            return Err("unexpected request option".into());
        }
        let mut bytes = Vec::new();
        io::stdin()
            .take(lamp_tasks::protocol::MAX_LINE_BYTES as u64 + 2)
            .read_to_end(&mut bytes)?;
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        if bytes.len() > lamp_tasks::protocol::MAX_LINE_BYTES {
            return Err("request exceeds 8192 bytes".into());
        }
        // Validate before converting to Value, whose map would silently keep
        // only the last copy of a duplicated operation or guard field.
        let typed = lamp_tasks::protocol::Request::parse(&bytes).map_err(io::Error::other)?;
        let value = serde_json::to_value(typed)?;
        println!("{}", request(&path, &value, Duration::from_millis(1500))?);
        return Ok(());
    }
    if command != "serve" {
        return Err("expected serve or request".into());
    }
    let mut enabled = false;
    let mut dir = None;
    let mut socket = None;
    let mut voice_socket = None;
    let mut app_socket = None;
    let mut executable = None;
    let mut targets = None;
    let mut boot_id = None;
    let mut bus_root = PathBuf::from(lamp_bus::DEFAULT_ROOT);
    let mut run_for = None;
    let mut as_person = false;
    // On unless `--no-watch`: confirmed on lamp-4ace on 2026-10-15
    // (docs/joining.md). `--watch` is still taken, and changes nothing.
    let mut watch = true;
    let mut progress = false;
    let mut push_wait = false;
    let mut push_watch = false;
    let mut close_told = false;
    let mut set_up_later = false;
    let mut sign_in_by_code = false;
    let mut folder_missing = false;
    let mut new_folder = false;
    let mut route = false;
    let mut reply_named = false;
    let mut engines_ready = false;
    let mut absolute_folder = false;
    let mut from_machines = None;
    let mut engines_from_machines = false;
    let mut seen = std::collections::BTreeSet::new();
    while let Some(arg) = args.next() {
        if !seen.insert(arg.clone()) {
            return Err("duplicate option".into());
        }
        match arg.as_str() {
            "--enable" => enabled = true,
            "--harness-as-person" => as_person = true,
            "--watch" => watch = true,
            "--no-watch" => watch = false,
            "--progress" => progress = true,
            "--push-wait" => push_wait = true,
            "--push-watch" => push_watch = true,
            "--close-told" => close_told = true,
            "--set-up-later" => set_up_later = true,
            "--sign-in-by-code" => sign_in_by_code = true,
            "--folder-missing" => folder_missing = true,
            "--route" => route = true,
            "--reply-named" => reply_named = true,
            "--new-folder" => new_folder = true,
            "--engines-ready" => engines_ready = true,
            "--absolute-folder" => absolute_folder = true,
            "--engines-from-machines" => engines_from_machines = true,
            "--targets-from-machines" => {
                let engine = args
                    .next()
                    .ok_or("--targets-from-machines needs claude, codex or opencode")?;
                from_machines = Some(
                    serde_json::from_value::<lamp_tasks::harness::EngineKind>(
                        serde_json::Value::String(engine),
                    )
                    .map_err(|_| "--targets-from-machines needs claude, codex or opencode")?,
                );
            }
            "--dir" => dir = Some(PathBuf::from(args.next().ok_or("--dir needs a path")?)),
            "--socket" => socket = Some(PathBuf::from(args.next().ok_or("--socket needs a path")?)),
            "--app-socket" => {
                app_socket = Some(PathBuf::from(
                    args.next().ok_or("--app-socket needs a path")?,
                ))
            }
            "--voice-socket" => {
                voice_socket = Some(PathBuf::from(
                    args.next().ok_or("--voice-socket needs a path")?,
                ))
            }
            "--harness" => {
                executable = Some(PathBuf::from(
                    args.next()
                        .ok_or("--harness needs an absolute executable path")?,
                ))
            }
            "--targets" => {
                targets = Some(PathBuf::from(args.next().ok_or("--targets needs a path")?))
            }
            "--bus-root" => bus_root = PathBuf::from(args.next().ok_or("--bus-root needs a path")?),
            "--boot-id" => boot_id = Some(args.next().ok_or("--boot-id needs an identity")?),
            "--run-for-ms" => {
                let ms = args
                    .next()
                    .ok_or("--run-for-ms needs milliseconds")?
                    .parse::<u64>()?;
                if !(1..=86_400_000).contains(&ms) {
                    return Err("--run-for-ms must be 1..86400000".into());
                }
                run_for = Some(Duration::from_millis(ms));
            }
            _ => return Err("unknown option".into()),
        }
    }
    if from_machines.is_some() && !set_up_later {
        return Err("--targets-from-machines writes targets only with --set-up-later".into());
    }
    if app_socket.is_some() && !sign_in_by_code {
        return Err("--app-socket takes the app's sign-in, only with --sign-in-by-code".into());
    }
    if engines_from_machines && from_machines.is_none() {
        return Err(
            "--engines-from-machines asks the computers --targets-from-machines finds; it needs that too"
                .into(),
        );
    }
    // The lamp's own machine as a target, with OpenClaw or Hermes (#5978,
    // #6226): read only here, and only with the machines' engines looked at.
    let hermes_switch = std::env::var(lamp_tasks::runtime::HERMES_ON_LAMP).ok();
    let openclaw_switch = std::env::var(lamp_tasks::runtime::OPENCLAW_ON_LAMP).ok();
    let lamp_engine = std::env::var(lamp_tasks::runtime::LAMP_ENGINE).ok();
    let lamp_engines = lamp_tasks::runtime::lamp_engines(
        hermes_switch.as_deref(),
        openclaw_switch.as_deref(),
        lamp_engine.as_deref(),
    );
    if !lamp_engines.is_empty() && !engines_from_machines {
        eprintln!(
            "tasks: LAMP_OPENCLAW_ON_LAMP or LAMP_HERMES_ON_LAMP is on, but without --engines-from-machines the lamp's own engine is never looked for while Harness is signed in; the lamp is a target only signed out (#6407)"
        );
    }
    if push_wait && !watch {
        return Err("--push-wait reads with the watch; it cannot go with --no-watch".into());
    }
    if push_watch && !watch {
        return Err("--push-watch reads with the watch; it cannot go with --no-watch".into());
    }
    if !enabled {
        println!(
            "{{\"enabled\":false,\"message\":\"Tasks is off; supply --enable to start it.\"}}"
        );
        return Ok(());
    }
    // Targets written for a newer build: the part runs with hand-overs off
    // and says so, rather than stopping and saying nothing (#1505).
    let targets_path = targets.ok_or("--targets is required")?;
    let read = match read_targets_or_newer(&targets_path) {
        // With `--set-up-later` no file is no computer yet: the part runs
        // with hand-overs off, and uses the file once it is written (#1676).
        Err(error) if set_up_later && error.kind() == io::ErrorKind::NotFound => {
            eprintln!("tasks: no task targets yet; hand-overs are off until they are written");
            Ok(Default::default())
        }
        read => read?,
    };
    let (targets, targets_newer) = match read {
        Ok(targets) => (targets, None),
        Err(version) => {
            eprintln!(
                "tasks: the task targets were written for a newer build or mistyped (version {version}); hand-overs are off until they match this build"
            );
            (Default::default(), Some(version))
        }
    };
    let config = Config {
        enabled,
        dir: dir.ok_or("--dir is required")?,
        socket: socket.ok_or("--socket is required")?,
        voice_socket: voice_socket.ok_or("--voice-socket is required")?,
        bus_root,
        targets,
        run_for,
        watch,
        progress,
        push_wait,
        push_watch,
        close_told,
        targets_newer,
        set_up_later: set_up_later.then_some(SetUpLater {
            targets: targets_path,
            every: SET_UP_LOOK_EVERY,
            from_machines,
            engines: engines_from_machines,
            // The work folder is under `lampos`'s (Harness's) home.
            lamp: lamp_tasks::runtime::lamp_side(
                hermes_switch.as_deref(),
                openclaw_switch.as_deref(),
                lamp_engine.as_deref(),
                std::env::var_os("HOME").map(PathBuf::from),
            )
            .map(|side| lamp_tasks::runtime::LampSide {
                // Codex and Claude Code with their direct switch on are
                // the lamp's engines while their wrapper is here (#9646,
                // #9647); Hermes and OpenClaw keep their own switches.
                direct: lamp_tasks::direct::ENGINES
                    .into_iter()
                    .filter(|(engine, switch)| {
                        matches!(
                            engine,
                            lamp_tasks::harness::EngineKind::Codex
                                | lamp_tasks::harness::EngineKind::Claude
                        ) && lamp_tasks::direct::on(std::env::var(switch).ok().as_deref())
                    })
                    .map(|(engine, _)| engine)
                    .collect(),
                ..side
            }),
        }),
        sign_in_by_code,
        app_socket,
        app_caller: lamp_tasks::runtime::app_caller_is_lamp_cloud,
        report_every: REPORT_EVERY,
        daemon_retry_after: DAEMON_RETRY_AFTER,
    };
    // Each run's own cgroup (#8180): serve into its leaf, the unit's
    // controllers handed down; said once either way.
    lamp_tasks::run_cgroup::set_up();
    let clock = SystemClock::new(boot_id.as_deref())?;
    let executable = executable.ok_or("--harness is required")?;
    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, stop.clone())?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, stop.clone())?;
    serve(
        config,
        clock,
        executable,
        HarnessSwitches {
            as_person,
            folder_missing,
            engines_ready,
            route,
            reply_named,
            absolute_folder,
            new_folder,
        },
        stop,
    )?;
    Ok(())
}

fn main() {
    // The skill-start launcher (#7133): lamp-update's root-owned copy of
    // this binary at `skill_start::LAUNCHER`, or `lamp-tasks skill-start`.
    // It asks lamp-tasks for a gateway run's start and becomes its fence.
    // First, before any argument is read: from the launcher's own program
    // it is the launcher whatever argv says, never lamp-tasks' commands.
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(args) =
        lamp_tasks::skill_start::launcher_args(lamp_tasks::skill_start::exe_is_launcher(), &argv)
    {
        let (status, why) = lamp_tasks::skill_start::launcher_main(&args);
        eprintln!("skill-start: {why}");
        std::process::exit(status);
    }
    // `lamp-tasks skill ...` (#5978): the lamp's own Hermes calling the
    // lamp's skill tools. A short client, one JSON line out, no service.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("skill") {
        let (line, status) = lamp_tasks::skill_call::run(
            std::path::Path::new(lamp_tasks::skill_call::TOOLS_DIR),
            &args[1..],
        );
        println!("{line}");
        std::process::exit(status);
    }
    // `lamp-tasks make-try-fence` (#8157): a made skill's tried run,
    // started by lamp-tasks itself; the grant on stdin, then the fence.
    if args.first().map(String::as_str) == Some(lamp_tasks::make_try::FENCE_ARG) {
        let (status, why) = lamp_tasks::make_try::fence_main();
        eprintln!("lamp-tasks make-try-fence: {why}");
        std::process::exit(status);
    }
    // `lamp-tasks net-relay ...` (#6306): inside a skill run's own network
    // namespace, started by its namespace script before Hermes; the run's
    // model calls on 127.0.0.1:7741 piped to lamp-tasks' bridge socket.
    if args.first().map(String::as_str) == Some("net-relay") {
        if let Err(error) = lamp_tasks::net_bridge::relay_main(&args[1..]) {
            eprintln!("lamp-tasks net-relay: {error}");
            std::process::exit(1);
        }
        std::process::exit(0);
    }
    // Its log lines never block it or end it, and its last ones reach the
    // journal (`lamp_ipc::log_relay`).
    let _log = lamp_ipc::log_relay::guard();
    if let Err(error) = run() {
        // An error is also a shutdown path. A full stderr pipe or blocked
        // logging filesystem must not keep the service alive after it has
        // withdrawn readiness. Exit even if this one writer cannot finish.
        // One deadline covers both the writer and the relay: the line is
        // queued before an empty relay is taken as finished (#876).
        let deadline = Instant::now() + Duration::from_millis(500);
        let message = format!("tasks: {error}");
        let (done, received) = std::sync::mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .name("tasks-exit-report".into())
            .spawn(move || {
                // Test seam (debug builds only): a writer that is slow to run.
                #[cfg(debug_assertions)]
                if let Some(ms) = std::env::var("LAMP_TASKS_TEST_SLOW_EXIT_REPORT_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                {
                    std::thread::sleep(Duration::from_millis(ms));
                }
                eprintln!("{message}");
                let _ = done.try_send(());
            })
            .is_ok()
        {
            let _ = received.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        }
        // `exit` runs no destructor, so the guard would not pass the line on.
        lamp_ipc::log_relay::finish(deadline.saturating_duration_since(Instant::now()));
        std::process::exit(1);
    }
}
