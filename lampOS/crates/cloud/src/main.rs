//! `lamp-cloud [--bus-root ABSOLUTE_DIR] [--control-admin-socket ABSOLUTE_PATH]`: the lamp
//! on the company broker (#1396). Off unless `LAMP_CLOUD=on`. With
//! `--control-admin-socket` (lamp-control's admin socket), the app's
//! developer door is answered (#5299, `lamp_cloud::control`). Its unit hands it, through
//! `LoadCredential=`, setup's account (`account`), the voice's key (`key`)
//! and `lamp-update`'s state (`build`), so it runs as `lampos` and no file
//! is widened. A login a ping rotated is kept in its own state folder.
//!
//! `lamp-cloud exit-note UNIT`: run by systemd as `ExecStopPost=` of a
//! lampOS unit (`deploy/product/exit-note.conf`), it keeps what systemd
//! says of that stop for the reports (#1683), and nothing for a `success`.
//!
//! `lamp-cloud face-remove NAME`: the app's Remove of a person entirely,
//! run by hand as root on the lamp (`lamp_cloud::face_remove`).
use lamp_cloud::account::{self, Account};
use lamp_cloud::lamp::{self, Places, Real, Ring, Texts, Wifi};
use lamp_cloud::{beat, online, ping, reports, signed_out, skills, update_alerts};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use tokio::sync::watch;

const USAGE: &str = "usage: lamp-cloud [--bus-root ABSOLUTE_DIR] [--control-admin-socket ABSOLUTE_PATH]\n\
  | lamp-cloud exit-note UNIT\n\
  | lamp-cloud make-skill make WORDS REQUEST_ID | made REQUEST_ID (the played check, #2813)\n\
  | lamp-cloud face-remove NAME (the app's Remove of a person entirely, by hand, as root)\n\
  With LAMP_CLOUD=on, and CREDENTIALS_DIRECTORY holding account, key and build\n\
  (the unit's LoadCredential=); a rotated login is kept in STATE_DIRECTORY.";

/// How often the lamp's address and zone are looked at again for `info`
/// and the ping.
const IDENTITY_EVERY: Duration = Duration::from_secs(15);

fn say(line: &str) {
    eprintln!("lamp-cloud: {line}");
}

/// Whether the ping's answers are counted for a sign-out
/// ([`signed_out::Login`]): to tell it (`LAMP_SIGNED_OUT=on`), or to wipe
/// the person's service tokens on it (`LAMP_SERVICES=on`, whatever
/// `LAMP_SIGNED_OUT` says); never without a login to reject.
fn watches_login(telling: bool, services: bool, key: &str) -> bool {
    (telling || services) && !key.is_empty()
}

/// `exit-note UNIT`: systemd's `$SERVICE_RESULT`, `$EXIT_CODE` and
/// `$EXIT_STATUS` for one stop of `UNIT`, with `systemctl show`'s restarts
/// and run time, kept in `/run/lampos-exits`. Always succeeds: a note that
/// cannot be kept must never make a stop fail.
fn exit_note(unit: &str) -> ExitCode {
    let given = |name: &str| std::env::var(name).unwrap_or_default();
    let (result, code, status) = (
        given("SERVICE_RESULT"),
        given("EXIT_CODE"),
        given("EXIT_STATUS"),
    );
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|boot| boot.trim().to_owned())
        .unwrap_or_default();
    let at_us = lamp_ipc::monotonic_us();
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
    // The played check's own ask of lamp-voice's app-make socket, as the
    // app's `skills.make` and `skills.made` make it (#2813): no switch,
    // since it is run by hand, as lampos (lamp-cloud's own user, so the
    // socket's group is what lets it in), on a lamp under test.
    if std::env::args().nth(1).as_deref() == Some("make-skill") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        let (told, code) = lamp_cloud::make_skill::command(&rest);
        println!("{told}");
        return ExitCode::from(code);
    }
    // The app's Remove of a person entirely (`face.remove`), run by hand on
    // the lamp (A8, #2192): no switch, no broker, only the eyes' and
    // memory's sockets, as root (or lampos with memory's narrow socket).
    if std::env::args().nth(1).as_deref() == Some("face-remove") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        let (told, code) = lamp_cloud::face_remove::command(&rest);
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
    if std::env::var("LAMP_CLOUD").ok().as_deref() != Some("on") {
        say("off: LAMP_CLOUD is not on");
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
        say("setup's account cannot be read");
        return ExitCode::from(2);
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
    // lamp-cloud's loopback forwarder, with this key; only with
    // LAMP_HERMES_ON_LAMP=on or LAMP_OPENCLAW_ON_LAMP=on. The voice's
    // second.json, when the unit hands it in as `second`, names the relay.
    let hermes_key = key.clone();
    let hermes_second = std::fs::read_to_string(credentials.join("second")).ok();
    // The energy level from the model, once per saved words (#7314): only
    // with LAMP_ENERGY_FROM_MODEL=on, on the same relay and key.
    let energy_rater = lamp_cloud::energy_rate::on_from(
        std::env::var(lamp_cloud::energy_rate::SWITCH)
            .ok()
            .as_deref(),
    )
    .then(|| {
        lamp_cloud::energy_rate::Rater::new(
            &lamp_cloud::hermes_llm::relay_base(hermes_second.as_deref()),
            &key,
        )
    })
    .and_then(|rater| rater.map_err(|why| say(&why)).ok());
    let hermes_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    // The person's own model for the agent too (#8735), with LAMP_OWN_KEYS=on:
    // the model service's files the unit hands in, read once.
    let hermes_own = (std::env::var(lamp_cloud::settings::KEYS_ENVIRONMENT).as_deref() == Ok("on"))
        .then(|| lamp_cloud::hermes_llm::OwnKeys::credentials(&credentials));
    let build = std::fs::read_to_string(credentials.join("build"))
        .map(|state| lamp::build(&state))
        .unwrap_or_default();
    let bus = match bus_root {
        Some(root) => lamp_bus::Bus::new(&root).ok(),
        None => lamp_bus::Bus::from_environment().ok(),
    };
    // The build the lamp runs now, for the ping, the app and the reports
    // alike (#8874, #8884): lamp-update's word on the bus, the credential's
    // until it says one.
    let running = lamp::Running::new(bus.clone(), build);
    // Health and crash reports (#1683): only with LAMP_REPORTS=on too, and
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
    // A rejected login said to the app: only with LAMP_SIGNED_OUT=on, and
    // only with a login to reject. Counted and said on the bus also with
    // LAMP_SERVICES=on alone, so a lamp removed from the app wipes the
    // person's service tokens, and the voice the owner's kept voice print,
    // whatever LAMP_SIGNED_OUT says.
    let telling_on = signed_out::on_from_environment();
    signed_out::tell_the_app(telling_on);
    // The app told once that setup is done (#5812): LAMP_APP_ONBOARDING_DONE=on
    // with a state folder, where the acked date is kept.
    lamp_cloud::onboarding_done::switch(
        lamp_cloud::onboarding_done::on()
            .then(|| std::env::var_os("STATE_DIRECTORY"))
            .flatten()
            .map(|dir| PathBuf::from(dir).join(lamp_cloud::onboarding_done::FILE)),
    );
    // The app told when an update starts and ends (#6284):
    // LAMP_APP_UPDATE_EVENTS=on with a state folder, where what is owed is kept.
    lamp_cloud::update_events::switch(
        lamp_cloud::update_events::on()
            .then(|| std::env::var_os("STATE_DIRECTORY"))
            .flatten()
            .map(|dir| PathBuf::from(dir).join(lamp_cloud::update_events::FILE)),
    );
    let mut login = watches_login(
        telling_on,
        lamp_cloud::services::on_from_environment(),
        &key,
    )
    .then(|| {
        signed_out::Login::open(
            &key,
            std::env::var_os("STATE_DIRECTORY")
                .map(|dir| PathBuf::from(dir).join("signed-out.json")),
            &mut say,
        )
    });
    let telling = login.as_ref().map(|login| (login.watch(), bus.clone()));
    // The person's own services from the app (Queue #4710): only with
    // LAMP_SERVICES=on; every token wiped once the lamp is signed out.
    let services = lamp_cloud::services::Services::product(&account, &key);
    let wiping = services
        .clone()
        .zip(login.as_ref().map(|login| login.watch()));
    let alerts_bus = bus.clone();
    // The nightly scorecard's uploader (#9115): only with
    // LAMP_SCORECARD_UPLOAD=on and the reports' gates, the person's choice
    // read at each send.
    let scorecard = (lamp_cloud::scorecard::on_from_environment()
        && reports::on_from_environment())
    .then(|| std::env::var_os("STATE_DIRECTORY"))
    .flatten()
    .and_then(|state| {
        lamp_cloud::scorecard::Real::product(Path::new(&state), bus.clone(), &key, &account)
    });
    // The heartbeat's OpenClaw, Hermes and Harness versions (#8881): only
    // with LAMP_BEAT_ENGINES=on, read from lamp-update's kept status.
    let beat_bus = ping::engines_on().then(|| bus.clone()).flatten();
    // The energy kept with the character words, said for the body (#6893).
    let energy_bus = bus.clone();
    let alerts_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    // A made skill sent to the Skills Store (fourteen-P13): only with
    // LAMP_SKILLS_SHARE=on and the skills page.
    let share = (skills::on_from_environment() && lamp_cloud::share::on_from_environment())
        .then(|| lamp_cloud::share::Store::of(&account, &key))
        .flatten();
    // A skill added from a file in the owner's app: only with
    // LAMP_SKILL_UPLOAD=on and the skills page. What was in flight before a
    // restart is carried on, so the app is still told.
    let upload_state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from);
    let upload = (skills::on_from_environment() && lamp_cloud::upload::on_from_environment())
        .then(|| lamp_cloud::upload::Uploads::product(&account, &key, upload_state.as_deref()))
        .flatten();
    if let Some(upload) = &upload {
        upload.resume();
    }
    // A photo or a text from the owner's app for the spoken turn (#7659):
    // only with LAMP_ATTACHMENTS=on, told on the lamp's bus.
    let attachments = lamp_cloud::attach::on_from_environment()
        .then(|| lamp_cloud::attach::Attachments::product(&account, &key, bus.clone()))
        .flatten();
    let mut lamp = Real {
        places: Places::default(),
        bus,
        device_id: account.device_id.clone(),
        build: running,
        wifi: Wifi::default(),
        ring: Ring::default(),
        // Skills' lines alone (#1685): only with LAMP_SKILL_MESSAGES=on.
        texts: Texts::on(lamp_cloud::chat::on_from_environment())
            .carrying_skill_lines(lamp_cloud::unasked::on_from_environment())
            .knowing(std::env::var_os(lamp_cloud::lamp::KNOWN_FILE_ENVIRONMENT).map(PathBuf::from)),
        reports: shared,
        // The app's skills page (#1722): only with LAMP_SKILLS_PAGE=on too.
        skills: skills::on_from_environment().then(skills::Places::product),
        // Names and the zone after setup (#1959): only with LAMP_SETTINGS_CHANGE=on too.
        // The Wi-Fi too only with LAMP_SETTINGS_WIFI=on (#1959's second piece).
        // A person's own keys only with LAMP_OWN_KEYS=on (#2094).
        // The owner's place only with LAMP_OWNER_PLACE=on (#4333).
        // The chosen voice and character only with LAMP_CHOSEN_VOICE=on (#5394).
        changes: lamp_cloud::settings::on_from_environment().then(|| {
            lamp_cloud::settings::Changes::product(
                lamp_cloud::settings::wifi_on_from_environment(),
                lamp_cloud::settings::keys_on_from_environment(),
            )
            .taking_the_place(lamp_cloud::settings::place_on_from_environment())
            .taking_the_voice(lamp_cloud::settings::voice_on_from_environment())
        }),
        // A face from the app's photo (#1968): only with LAMP_PHOTO_FACES=on.
        photos: lamp_cloud::photos::Place::from_environment(),
        // The faces it knows, and removing one (#2192): only with LAMP_FACES_PAGE=on.
        faces: lamp_cloud::faces::Eyes::from_environment(),
        // The lamp's timers and reminders for the app (#2195): only with LAMP_APP_SCHEDULE=on.
        schedule: lamp_cloud::schedule::from_environment(),
        // The lamp's software update for the app (#2194): only with LAMP_APP_UPDATE=on.
        update_page: lamp_cloud::update::from_environment(),
        // The lamp's agents, a missing one installed from the app (#6240): only with
        // LAMP_APP_ENGINES=on as well.
        // The owner's Update now (#7517): only with LAMP_UPDATE_NOW=on as well,
        // marked in this part's own state folder for lamp-update.
        update_checks: {
            let checks = lamp_cloud::update::Checks::with_engines(
                lamp_cloud::update::engines_from_environment(),
            );
            if lamp_cloud::update::now_from_environment() {
                checks.with_now(lamp_msgs::UPDATE_NOW_FILE.into())
            } else {
                checks
            }
        },
        // A restart from the app, asked of setup's change helper (#2193): only with LAMP_APP_RESTART=on.
        restart: (std::env::var(lamp_cloud::lamp::RESTART_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on"))
        .then(|| lamp_cloud::settings::SOCKET.into()),
        // The lamp turned off from the app, asked of setup's change helper (#3697): only with LAMP_SHUTDOWN=on.
        shutdown: lamp_cloud::lamp::Shutdown::from_environment(),
        // Guard mode on and off from the owner's app (#2562): only with LAMP_GUARD_FROM_APP=on.
        guard: lamp_cloud::guard::from_environment(),
        // Harness signed in from the app (#5198): only with LAMP_TASKS_SIGN_IN_APP=on, and the
        // backend there for the code, which never goes on the broker.
        harness_sign_in: lamp_cloud::harness_sign_in::Place::product(&account, &key),
        // A skill typed in the app (#2813): only with LAMP_APP_MAKE_SKILL=on and the skills page.
        make_skill: skills::on_from_environment()
            .then(lamp_cloud::make_skill::from_environment)
            .flatten(),
        // A skill written in the app: only with LAMP_SKILL_WRITTEN=on and the skills page.
        write_skill: skills::on_from_environment()
            .then(lamp_cloud::make_skill::write_from_environment)
            .flatten(),
        share,
        services,
        upload,
        attachments,
        // The developer door from the owner's app (#5299): only with
        // --control-admin-socket, each code sealed to this lamp's device id.
        control: control_socket.map(|socket| lamp_cloud::control::Door {
            socket,
            device_id: account.device_id.clone(),
        }),
        // The owner's face expressions and room sounds yeses (#5500): only
        // with LAMP_APP_CONSENT=on; room sounds only with LAMP_PRIVACY_CONTROLS=no-slide.
        consent: lamp_cloud::consent::Place::from_environment(),
        // The owner's desk noticing switch (#6543): only with
        // LAMP_SEEN_ACTIVITY=on, the yes kept as the spoken one.
        desk_noticing: lamp_cloud::consent::desk_from_environment(),
        privacy_light: lamp_cloud::privacy_light::Place::from_environment(),
        // The owner's dev monitor (#5883): only with LAMP_APP_MONITOR=on and
        // LAMP_SETTINGS_CHANGE=on, each link sealed to this lamp's device id.
        monitor: lamp_cloud::monitor::Place::from_environment(&account.device_id),
        // The owner's desk and Hydrate bottles (#7470): only with LAMP_DEVICES=on.
        devices: lamp_cloud::devices::on_from_environment().then(Default::default),
        apps: lamp_cloud::apps::Apps::from_environment().map(std::sync::Arc::new),
    };
    // `can` names skills.make only while lamp-voice's maker has a computer (fourteen-P15).
    if let Some(socket) = &lamp.make_skill {
        lamp_cloud::make_skill::watch(socket.clone());
    }
    // The dev monitor said in the lamp's health while on, and off by itself
    // after its day (#7432).
    if let Some(place) = &lamp.monitor {
        lamp_cloud::monitor::keep(
            place.clone(),
            lamp.bus.clone(),
            lamp_cloud::settings::SOCKET.into(),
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
    let scorecard = scorecard.map(|real| (real, accounts_tx.subscribe()));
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
        guard: None,
        harness_sign_in: None,
        make_skill: None,
        write_skill: None,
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
        // The burst period the cloud asks of lamp-seen (#7401), kept the same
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
            match std::path::Path::new(lamp_msgs::chosen_voice::ENERGY_FILE).parent() {
                Some(dir) => {
                    lamp_cloud::settings::tell_energy(dir.to_path_buf(), energy_bus, energy_rater)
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
        let scoring = async move {
            match scorecard {
                Some((real, accounts)) => {
                    lamp_cloud::scorecard::run(
                        lamp_cloud::scorecard::Uploader::new(lamp_cloud::scorecard::ROOT),
                        real,
                        accounts,
                    )
                    .await
                }
                None => std::future::pending().await,
            }
        };
        let mut said_wipes = |line: &str| say(line);
        let wiping = async move {
            match wiping {
                Some((services, since)) => {
                    lamp_cloud::services::wipe_when_signed_out(since, services, &mut said_wipes)
                        .await
                }
                None => std::future::pending().await,
            }
        };
        let mut said_hermes = |line: &str| say(line);
        // systemd's stop (SIGTERM, as at the keys helper's restart after a
        // model key's change, #8735): the forwarder drains the agent's chats
        // in flight, then lamp-cloud exits. Without a handler, it exits at once.
        let stop = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut terminate) => {
                    terminate.recv().await;
                }
                Err(_) => std::future::pending().await,
            }
        };
        let forwarding = async move {
            lamp_cloud::hermes_llm::run(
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
            () = scoring => false,
        }
    });
    if stopped {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lamp removed from the app wipes its service tokens with
    /// LAMP_SERVICES alone: the sign-out is watched for it.
    #[test]
    fn the_sign_out_is_watched_for_the_services_whatever_lamp_signed_out_says() {
        assert!(watches_login(false, true, "key"));
        assert!(watches_login(true, false, "key"));
        assert!(watches_login(true, true, "key"));
        assert!(!watches_login(false, false, "key"));
        assert!(!watches_login(true, true, ""), "no login to reject");
    }
}
