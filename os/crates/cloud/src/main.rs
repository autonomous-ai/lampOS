//! `pai-cloud [--bus-root ABSOLUTE_DIR] [--control-admin-socket ABSOLUTE_PATH]`: the lamp
//! on the company broker (#1396). Off unless `PAI_CLOUD=on`. With
//! `--control-admin-socket` (pai-control's admin socket), the app's
//! developer door is answered (#5299, `pai_cloud::control`). Its unit hands it, through
//! `LoadCredential=`, setup's account (`account`), the voice's key (`key`)
//! and `lamp-update`'s state (`build`), so it runs as `lampos` and no file
//! is widened. A login a ping rotated is kept in its own state folder.
//!
//! `pai-cloud exit-note UNIT`: run by systemd as `ExecStopPost=` of a
//! lampOS unit (`deploy/product/exit-note.conf`), it keeps what systemd
//! says of that stop for the reports (#1683), and nothing for a `success`.
//!
//! `pai-cloud face-remove NAME`: the app's Remove of a person entirely,
//! run by hand as root on the lamp (`pai_cloud::face_remove`).
use pai_cloud::account::{self, Account};
use pai_cloud::lamp::{self, Places, Real, Ring, Texts, Wifi};
use pai_cloud::{beat, online, ping, reports, signed_out, skills, update_alerts};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use tokio::sync::watch;

const USAGE: &str = "usage: pai-cloud [--bus-root ABSOLUTE_DIR] [--control-admin-socket ABSOLUTE_PATH]\n\
  | pai-cloud exit-note UNIT\n\
  | pai-cloud make-skill make WORDS REQUEST_ID | made REQUEST_ID (the played check, #2813)\n\
  | pai-cloud face-remove NAME (the app's Remove of a person entirely, by hand, as root)\n\
  With PAI_CLOUD=on, and CREDENTIALS_DIRECTORY holding account, key and build\n\
  (the unit's LoadCredential=); a rotated login is kept in STATE_DIRECTORY.";

/// How often the lamp's address and zone are looked at again for `info`
/// and the ping.
const IDENTITY_EVERY: Duration = Duration::from_secs(15);

fn say(line: &str) {
    eprintln!("pai-cloud: {line}");
}

/// Count login rejections for service token and owner voice print removal.
fn watches_login(services: bool, key: &str) -> bool {
    services && !key.is_empty()
}

/// `exit-note UNIT`: systemd's `$SERVICE_RESULT`, `$EXIT_CODE` and
/// `$EXIT_STATUS` for one stop of `UNIT`, with `systemctl show`'s restarts
/// and run time, kept in `/run/pai-exits`. Always succeeds: a note that
/// cannot be kept must never make a stop fail.
fn exit_note(unit: &str) -> ExitCode {
    let given = |name: &str| pai_env::var(name).unwrap_or_default();
    let (result, code, status) = (
        given("SERVICE_RESULT"),
        given("EXIT_CODE"),
        given("EXIT_STATUS"),
    );
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|boot| boot.trim().to_owned())
        .unwrap_or_default();
    let at_us = pai_ipc::monotonic_us();
    let none = BTreeMap::new();
    if reports::exit_note(unit, &result, &code, &status, at_us, &boot, &none).is_none() {
        return ExitCode::SUCCESS;
    }
    let shown = reports::bounded_output(
        Path::new("/usr/bin/systemctl"),
        &[
            "show",
            unit,
            "-p",
            "NRestarts",
            "-p",
            "ExecMainStartTimestampMonotonic",
            "-p",
            "ExecMainExitTimestampMonotonic",
        ],
    )
    .map(|text| reports::shown(&text))
    .unwrap_or_default();
    if let Some(note) = reports::exit_note(unit, &result, &code, &status, at_us, &boot, &shown)
        && let Err(error) = reports::write_exit_note(Path::new(reports::EXITS), &note)
    {
        say(&format!(
            "the exit note could not be kept ({})",
            error.kind()
        ));
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut bus_root = None;
    let mut control_socket = None;
    let mut arguments = std::env::args().skip(1);
    // The played check's own ask of pai-voice's app-make socket, as the
    // app's `skills.make` and `skills.made` make it (#2813): no switch,
    // since it is run by hand, as lampos (pai-cloud's own user, so the
    // socket's group is what lets it in), on a lamp under test.
    if std::env::args().nth(1).as_deref() == Some("make-skill") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        let (told, code) = pai_cloud::make_skill::command(&rest);
        println!("{told}");
        return ExitCode::from(code);
    }
    // The app's Remove of a person entirely (`face.remove`), run by hand on
    // the lamp (A8, #2192): no switch, no broker, only the eyes' and
    // memory's sockets, as root (or lampos with memory's narrow socket).
    if std::env::args().nth(1).as_deref() == Some("face-remove") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        let (told, code) = pai_cloud::face_remove::command(&rest);
        println!("{told}");
        return ExitCode::from(code);
    }
    if std::env::args().nth(1).as_deref() == Some("exit-note") {
        return match std::env::args().nth(2) {
            Some(unit) => exit_note(&unit),
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        };
    }
    while let Some(argument) = arguments.next() {
        match (argument.as_str(), arguments.next()) {
            ("--bus-root", Some(root)) if root.starts_with('/') => {
                bus_root = Some(PathBuf::from(root))
            }
            ("--control-admin-socket", Some(socket)) if socket.starts_with('/') => {
                control_socket = Some(PathBuf::from(socket))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    if pai_env::var("PAI_CLOUD").ok().as_deref() != Some("on") {
        say("off: PAI_CLOUD is not on");
        return ExitCode::SUCCESS;
    }
    let Some(credentials) = std::env::var_os("CREDENTIALS_DIRECTORY").map(PathBuf::from) else {
        say("no CREDENTIALS_DIRECTORY: run it from its unit");
        return ExitCode::from(2);
    };
    // What setup kept; a login a ping rotated since, in place of it.
    let rotated =
        std::env::var_os("STATE_DIRECTORY").map(|dir| PathBuf::from(dir).join("rotated.json"));
    let Some(setup) = account::kept(&credentials.join("account")) else {
        // An account that is there but doesn't read is a fault, shown as
        // one (hear-m2 on #11536): only the unit's empty fallback is none.
        if !no_account(&credentials.join("account")) {
            say("setup's account cannot be read");
            return ExitCode::from(2);
        }
        // A robot set up on the network it is already on has no Backend
        // account (#10751): its agents still reach the model as the lamp's
        // do, through the forwarder with the voice's own key. Nothing that
        // needs the account runs.
        say("no setup account: only the agents' forwarder, with the voice's key");
        return forwarder_only(&credentials);
    };
    let account = rotated
        .as_deref()
        .and_then(account::kept)
        .filter(|rotated| rotated.device_id == setup.device_id)
        .unwrap_or(setup);
    if !account.complete() {
        say("setup's account has no broker yet: only the ping, which may give one");
    }
    let key = std::fs::read_to_string(credentials.join("key"))
        .map(|key| key.trim().to_owned())
        .unwrap_or_default();
    // Hermes or OpenClaw on the lamp (#5978, #6226): its DeepSeek through
    // pai-cloud's loopback forwarder, with this key. The voice's
    // second.json, when the unit hands it in as `second`, names the relay.
    let hermes_key = key.clone();
    let hermes_second = std::fs::read_to_string(credentials.join("second")).ok();
    // Derive movement energy only for saved words without an explicit level.
    let energy_rater = pai_cloud::energy_rate::Rater::new(
        &pai_cloud::hermes_llm::relay_base(hermes_second.as_deref()),
        &key,
    )
    .map_err(|why| say(&why))
    .ok();
    let hermes_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    // The person's own model for the agent too (#8735), with PAI_OWN_KEYS=on:
    // the model service's files the unit hands in, read once.
    // The reasoning agents' own model too (#10758), when the app set one.
    let hermes_own = (pai_env::var(pai_cloud::settings::KEYS_ENVIRONMENT).as_deref() == Ok("on"))
        .then(|| pai_cloud::hermes_llm::OwnKeys::credentials(&credentials));
    let build = std::fs::read_to_string(credentials.join("build"))
        .map(|state| lamp::build(&state))
        .unwrap_or_default();
    let bus = match bus_root {
        Some(root) => pai_bus::Bus::new(&root).ok(),
        None => pai_bus::Bus::from_environment().ok(),
    };
    // Each model call and search through the forwarder said on
    // `cloud/model_calls` (#10724 step 5), off the request's path.
    if let Some(bus) = &bus
        && let Err(error) = pai_cloud::hermes_llm::receipts_on(bus)
    {
        eprintln!("pai-cloud: model call receipts off: {error}");
    }
    // The build the lamp runs now, for the ping, the app and the reports
    // alike (#8874, #8884): lamp-update's word on the bus, the credential's
    // until it says one.
    let running = lamp::Running::new(bus.clone(), build);
    // Health and crash reports (#1683): only with PAI_REPORTS=on too, and
    // then only with the person's yes, read at each send.
    let shared = reports::on_from_environment()
        .then(|| std::env::var_os("STATE_DIRECTORY"))
        .flatten()
        .map(|state| {
            // The report counters (#6256 F8): only with their switch too.
            let counting = reports::counters::on_from_environment()
                .then(|| reports::counters::WIFI_FILE.into());
            reports::Shared::new(
                reports::Reports::open(reports::Places::product(Path::new(&state)))
                    .counting(counting),
            )
        });
    let reporting = shared.clone().map(|shared| {
        let mut sources = reports::Lamp::new(bus.clone());
        sources.running = Some(running.clone());
        (shared, sources)
    });
    let shared_for_alerts = shared.clone();
    // The app told once that setup is done (#5812): with
    // a state folder, where the acked date is kept.
    pai_cloud::onboarding_done::switch(
        std::env::var_os("STATE_DIRECTORY")
            .map(|dir| PathBuf::from(dir).join(pai_cloud::onboarding_done::FILE)),
    );
    // The app told when an update starts and ends (#6284):
    // with a state folder, where what is owed is kept.
    pai_cloud::update_events::switch(
        std::env::var_os("STATE_DIRECTORY")
            .map(|dir| PathBuf::from(dir).join(pai_cloud::update_events::FILE)),
    );
    let mut login = watches_login(pai_cloud::services::on_from_environment(), &key).then(|| {
        signed_out::Login::open(
            &key,
            std::env::var_os("STATE_DIRECTORY")
                .map(|dir| PathBuf::from(dir).join("signed-out.json")),
            &mut say,
        )
    });
    let telling = login.as_ref().map(|login| (login.watch(), bus.clone()));
    // The person's own services from the app (Queue #4710): only with
    // PAI_SERVICES=on; every token wiped once the lamp is signed out.
    let services = pai_cloud::services::Services::product(&account, &key);
    let wiping = services
        .clone()
        .zip(login.as_ref().map(|login| login.watch()));
    let alerts_bus = bus.clone();
    // The heartbeat's OpenClaw, Hermes and Harness versions (#8881), read
    // from lamp-update's kept status.
    let beat_bus = bus.clone();
    // The energy kept with the character words, said for the body (#6893).
    let energy_bus = bus.clone();
    let alerts_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    // A made skill sent to the Skills Store (fourteen-P13), with the skills
    // page.
    let share = skills::on_from_environment()
        .then(|| pai_cloud::share::Store::of(&account, &key))
        .flatten();
    // A skill added from a file in the owner's app: only with
    // PAI_SKILL_UPLOAD=on and the skills page. What was in flight before a
    // restart is carried on, so the app is still told.
    let upload_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    let upload = (skills::on_from_environment() && pai_cloud::upload::on_from_environment())
        .then(|| pai_cloud::upload::Uploads::product(&account, &key, upload_state.as_deref()))
        .flatten();
    if let Some(upload) = &upload {
        upload.resume();
    }
    // A photo or a text from the owner's app for the spoken turn (#7659):
    // only with PAI_ATTACHMENTS=on, told on the lamp's bus.
    let attachments = pai_cloud::attach::on_from_environment()
        .then(|| pai_cloud::attach::Attachments::product(&account, &key, bus.clone()))
        .flatten();
    // The eyes are asked on this part's own bus (`eyes/who`, #10152).
    let who_bus = bus.as_ref().map(|bus| bus.root().to_path_buf());
    let mut lamp = Real {
        places: Places::default(),
        bus,
        device_id: account.device_id.clone(),
        build: running,
        wifi: Wifi::default(),
        ring: Ring::default(),
        // Skills' lines alone (#1685): only with PAI_SKILL_MESSAGES=on.
        texts: Texts::on(pai_cloud::chat::on_from_environment())
            .carrying_skill_lines(pai_cloud::unasked::on_from_environment())
            .checking_names_at(who_bus.clone()),
        reports: shared,
        // The app's skills page (#1722).
        skills: skills::on_from_environment().then(skills::Places::product),
        // Names and the zone after setup (#1959): only with PAI_SETTINGS_CHANGE=on too.
        // The Wi-Fi too only with PAI_SETTINGS_WIFI=on (#1959's second piece).
        // A person's own keys only with PAI_OWN_KEYS=on (#2094).
        // The owner's place only with PAI_OWNER_PLACE=on (#4333).
        // The chosen voice and character only with PAI_CHOSEN_VOICE=on (#5394).
        changes: pai_cloud::settings::on_from_environment().then(|| {
            pai_cloud::settings::Changes::product(
                pai_cloud::settings::wifi_on_from_environment(),
                pai_cloud::settings::keys_on_from_environment(),
            )
            .taking_the_place(pai_cloud::settings::place_on_from_environment())
            .taking_the_voice(pai_cloud::settings::voice_on_from_environment())
        }),
        // A face from the app's photo (#1968): only with PAI_PHOTO_FACES=on.
        photos: pai_cloud::photos::Place::from_environment(who_bus.clone()),
        // The faces it knows, and removing one (#2192): where the eyes can be
        // asked, on the bus.
        faces: pai_cloud::faces::Eyes::from_environment(who_bus),
        // The lamp's timers and reminders for the app (#2195).
        schedule: pai_cloud::schedule::from_environment(),
        // The lamp's software update for the app (#2194).
        update_page: true,
        // The lamp's agents, a missing one installed from the app (#6240).
        // The owner's Update now (#7517): only with PAI_UPDATE_NOW=on as well,
        // marked in this part's own state folder for lamp-update.
        update_checks: {
            let checks = pai_cloud::update::Checks::with_engines(true);
            if pai_cloud::update::now_from_environment() {
                checks.with_now(pai_msgs::UPDATE_NOW_FILE.into())
            } else {
                checks
            }
        },
        // A restart from the app, asked of setup's change helper (#2193).
        restart: Some(pai_cloud::settings::SOCKET.into()),
        // The lamp turned off from the app, asked of setup's change helper (#3697): only with PAI_SHUTDOWN=on.
        shutdown: pai_cloud::lamp::Shutdown::from_environment(),
        // Harness signed in from the app (#5198): only with PAI_TASKS_SIGN_IN_APP=on, and the
        // backend there for the code, which never goes on the broker.
        harness_sign_in: pai_cloud::harness_sign_in::Place::product(&account, &key),
        // A skill typed in the app (#2813): only with the skills page.
        make_skill: skills::on_from_environment().then(|| pai_cloud::make_skill::SOCKET.into()),
        share,
        services,
        upload,
        attachments,
        // The developer door from the owner's app (#5299): only with
        // --control-admin-socket, each code sealed to this lamp's device id.
        control: control_socket.map(|socket| pai_cloud::control::Door {
            socket,
            device_id: account.device_id.clone(),
        }),
        // The owner's face expressions and room sounds yeses (#5500): only
        // with PAI_CLOUD=on; room sounds only with PAI_PRIVACY_CONTROLS=no-slide.
        consent: pai_cloud::consent::Place::from_environment(),
        // The owner's desk noticing switch (#6543), the yes kept as the
        // spoken one.
        desk_noticing: pai_cloud::consent::desk_from_environment(),
        privacy_light: pai_cloud::privacy_light::Place::from_environment(),
        // The owner's dev monitor (#5883): only with PAI_CLOUD=on and
        // PAI_SETTINGS_CHANGE=on, each link sealed to this lamp's device id.
        monitor: pai_cloud::monitor::Place::from_environment(&account.device_id),
        // The owner's desk and Hydrate bottles (#7470): only with PAI_DEVICES=on.
        devices: pai_cloud::devices::on_from_environment().then(Default::default),
        apps: pai_cloud::apps::Apps::from_environment().map(std::sync::Arc::new),
    };
    // `can` names skills.make only while pai-voice's maker has a computer (fourteen-P15).
    if let Some(socket) = &lamp.make_skill {
        pai_cloud::make_skill::watch(socket.clone());
    }
    // The dev monitor said in the lamp's health while on, and off by itself
    // after its day (#7432).
    if let Some(place) = &lamp.monitor {
        pai_cloud::monitor::keep(
            place.clone(),
            lamp.bus.clone(),
            pai_cloud::settings::SOCKET.into(),
        );
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            say("no runtime");
            return ExitCode::from(1);
        }
    };
    let (accounts_tx, accounts) = watch::channel(Some(account));
    // Software update alerts: the same three gates as reports, so only
    // where `Shared` exists, and the person's yes is read at each send.
    let alerting = shared_for_alerts.map(|shared| {
        (
            shared,
            alerts_bus,
            accounts_tx.subscribe(),
            key.clone(),
            alerts_state,
        )
    });
    let (identity_tx, me) = watch::channel(lamp.identity());
    let looking = Real {
        places: lamp.places.clone(),
        bus: None,
        device_id: lamp.device_id.clone(),
        build: lamp.build.clone(),
        wifi: Wifi::default(),
        ring: Ring::default(),
        texts: Texts::default(),
        reports: None,
        skills: None,
        changes: None,
        photos: None,
        faces: None,
        schedule: None,
        update_page: false,
        update_checks: Default::default(),
        restart: None,
        harness_sign_in: None,
        make_skill: None,
        share: None,
        services: None,
        control: None,
        consent: None,
        desk_noticing: None,
        privacy_light: None,
        monitor: None,
        devices: None,
        apps: None,
        upload: None,
        attachments: None,
        shutdown: None,
    };
    let stopped = runtime.block_on(async move {
        let looks = lamp::look(identity_tx, looking, IDENTITY_EVERY);
        let mut said = |line: &str| say(line);
        let mut keep = |next: &Account| {
            if let Some(path) = &rotated
                && account::keep(path, next).is_err()
            {
                say("the rotated login could not be kept: it lasts until a restart");
            }
        };
        // Where the backend places the lamp (#6414), kept beside the rotated
        // login for the voice to read; said once each time it changes.
        let mut region_kept = std::env::var_os("STATE_DIRECTORY")
            .map(|dir| ping::Region::at(PathBuf::from(dir).join("region")));
        // The burst period the cloud asks of pai-seen (#7401), kept the same
        // way for it to read; said once each time it is kept or let go.
        let mut seen_clip_kept = std::env::var_os("STATE_DIRECTORY")
            .map(|dir| ping::SeenClipKept::at(PathBuf::from(dir).join(ping::SEEN_CLIP_FILE)));
        // The broker's WSS address (#6256 F9), for when its TCP port keeps
        // failing; a new one alone never moves a working connection.
        let (ws_url_tx, ws_url) = watch::channel(String::new());
        let mut heard = |reply: &ping::Reply| {
            ws_url_tx.send_if_modified(|kept| {
                let changed = *kept != reply.mqtt_ws_url;
                kept.clone_from(&reply.mqtt_ws_url);
                changed
            });
            let region = reply.region.as_str();
            if let Some(result) = region_kept.as_mut().and_then(|kept| kept.take(region)) {
                match result {
                    Ok(()) => say(&format!("the backend places the lamp in region {region:?}")),
                    Err(_) => say(&format!(
                        "the backend places the lamp in region {region:?}, which could not be kept"
                    )),
                }
            }
            if let Some(kept) = seen_clip_kept.as_mut() {
                let every_before = kept.kept().map(|clip| clip.every_s);
                let every_now = reply.seen_clip.map(|clip| clip.every_s);
                if let Some(result) = kept.take(reply.seen_clip)
                    && every_now != every_before
                {
                    let what = every_now.map_or_else(
                        || "the backend leaves out seen_clip".to_owned(),
                        |every_s| format!("the backend asks a burst every {every_s} s (seen_clip)"),
                    );
                    match result {
                        Ok(()) => say(&what),
                        Err(_) => say(&format!("{what}, which could not be kept")),
                    }
                }
            }
        };
        let mut said_too = |line: &str| say(line);
        let pinging = beat::pings(
            accounts_tx,
            me.clone(),
            key,
            ping::EVERY,
            &mut said,
            &mut keep,
            &mut heard,
            login.as_mut(),
            beat_bus,
        );
        let telling = async move {
            match telling {
                Some((since, bus)) => signed_out::tell(since, bus).await,
                None => std::future::pending().await,
            }
        };
        let energy = async move {
            match std::path::Path::new(pai_msgs::chosen_voice::ENERGY_FILE).parent() {
                Some(dir) => {
                    pai_cloud::settings::tell_energy(dir.to_path_buf(), energy_bus, energy_rater)
                        .await
                }
                None => std::future::pending().await,
            }
        };
        let staying = online::run(accounts, me, ws_url, &mut lamp, &mut said_too, ping::FIRST);
        let reporting = async move {
            match reporting {
                Some((shared, sources)) => reports::run(shared, sources).await,
                None => std::future::pending().await,
            }
        };
        let mut said_alerts = |line: &str| say(line);
        let alerting = async move {
            match alerting {
                Some((shared, bus, accounts, key, state)) => {
                    update_alerts::run(shared, bus, accounts, key, state, &mut said_alerts).await
                }
                None => std::future::pending().await,
            }
        };
        let mut said_wipes = |line: &str| say(line);
        let wiping = async move {
            match wiping {
                Some((services, since)) => {
                    pai_cloud::services::wipe_when_signed_out(since, services, &mut said_wipes)
                        .await
                }
                None => std::future::pending().await,
            }
        };
        let mut said_hermes = |line: &str| say(line);
        // systemd's stop (SIGTERM, as at the keys helper's restart after a
        // model key's change, #8735): the forwarder drains the agent's chats
        // in flight, then pai-cloud exits. Without a handler, it exits at once.
        let stop = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut terminate) => {
                    terminate.recv().await;
                }
                Err(_) => std::future::pending().await,
            }
        };
        let forwarding = async move {
            pai_cloud::hermes_llm::run(
                hermes_state.as_deref(),
                hermes_second.as_deref(),
                &hermes_key,
                hermes_own,
                stop,
                &mut said_hermes,
            )
            .await
        };
        tokio::select! {
            () = forwarding => true,
            () = alerting => false,
            () = wiping => false,
            () = pinging => false,
            () = staying => false,
            () = looks => false,
            () = reporting => false,
            () = telling => false,
            () = energy => false,
        }
    });
    if stopped {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Whether setup's account is none: the unit's empty fallback
/// (`SetCredential=account:\n`, a robot with no Backend account), or no
/// file at all. One with anything in it that doesn't read is not.
fn no_account(path: &Path) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => bytes.trim_ascii().is_empty(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// pai-cloud with no setup account: the agents' forwarder alone, with the
/// voice's key and its relay as in the whole service, until SIGTERM.
fn forwarder_only(credentials: &Path) -> ExitCode {
    let key = std::fs::read_to_string(credentials.join("key"))
        .map(|key| key.trim().to_owned())
        .unwrap_or_default();
    if key.is_empty() {
        say("no voice key either: nothing to forward with");
        return ExitCode::from(2);
    }
    let second = std::fs::read_to_string(credentials.join("second")).ok();
    let own = (pai_env::var(pai_cloud::settings::KEYS_ENVIRONMENT).as_deref() == Ok("on"))
        .then(|| pai_cloud::hermes_llm::OwnKeys::credentials(credentials));
    let state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            say("no runtime");
            return ExitCode::from(2);
        }
    };
    runtime.block_on(async move {
        let stop = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut terminate) => {
                    terminate.recv().await;
                }
                Err(_) => std::future::pending().await,
            }
        };
        let mut said = |line: &str| say(line);
        pai_cloud::hermes_llm::run(
            state.as_deref(),
            second.as_deref(),
            &key,
            own,
            stop,
            &mut said,
        )
        .await
    });
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lamp removed from the app wipes its service tokens with
    /// PAI_SERVICES alone: the sign-out is watched for it.
    #[test]
    fn the_sign_out_is_watched_for_the_services_with_a_login() {
        assert!(watches_login(true, "key"));
        assert!(!watches_login(false, "key"));
        assert!(!watches_login(true, ""), "no login to reject");
    }
}
