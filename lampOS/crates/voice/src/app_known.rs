//! What Lamp knows of the installed apps, as it knows its skills (the
//! owner's ask of 30 Nov; `LAMP_APP_KNOWN`, off; docs/app-tools.md). On
//! lamp-9adf at 10:04 "let's do squats with Gym Coach" came back from
//! speech to text as "Let's do plus with 10 codes.": the model never heard
//! the app's name, and its section named the app with nothing of what it
//! does.
//!
//! lamp-control tells every installed app, started or not, on
//! `apps/installed` (`lamp_msgs::app_installed`): its name, its title and a
//! one-line summary from its English help. With the switch on and a bus,
//! the second route's worker reads it now and every [`READ_EVERY`] after,
//! on a thread of its own, so no stream or turn waits on the bus. Then:
//!
//! - the titles join the terms speech to text listens for, after every
//!   other term (`key_terms::app_terms`);
//! - a running app's summary is told beside its title in the app tools'
//!   section (`app_tools::section_with`), quoted, as data and never an
//!   instruction.
//!
//! Off, without a bus or with nothing told, both are as before.
use lamp_msgs::app_installed::{InstalledApp, InstalledApps};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// `on`, and nothing else.
pub const ENVIRONMENT: &str = "LAMP_APP_KNOWN";
/// How often the list is read again: lamp-control tells it every 5 s.
pub const READ_EVERY: Duration = Duration::from_secs(5);

/// Whether [`ENVIRONMENT`] is `on`.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

static KNOWN: OnceLock<Mutex<Vec<InstalledApp>>> = OnceLock::new();

/// The installed apps as last read: none until [`start`] has read them,
/// without the switch, or with `apps/installed` old. Waits only for the
/// reader's swap of the list, never for a read of the bus, so a turn never
/// loses the apps' names to that swap (Reviewer-lead's P3 on #9054).
pub fn installed() -> Vec<InstalledApp> {
    KNOWN
        .get()
        .map(|known| {
            known
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        })
        .unwrap_or_default()
}

/// The installed apps' titles, as last read.
pub fn titles() -> Vec<String> {
    installed().into_iter().map(|app| app.title).collect()
}

/// The summary of the installed app `app`, as last read.
pub fn summary(app: &str) -> Option<String> {
    installed()
        .into_iter()
        .find(|known| known.app == app)
        .and_then(|known| known.summary)
}

/// The apps in the latest `apps/installed` on `bus`: each checked again on
/// its own, so one bad entry never hides the rest; none when the topic is
/// old or unreadable.
fn read(bus: &lamp_bus::Bus) -> Vec<InstalledApp> {
    bus.latest(InstalledApps::TOPIC)
        .ok()
        .flatten()
        .filter(|message| !message.expired)
        .and_then(|message| message.parse::<InstalledApps>().ok())
        .map(|list| {
            list.apps
                .into_iter()
                .filter(|app| {
                    InstalledApps {
                        apps: vec![app.clone()],
                    }
                    .check()
                    .is_ok()
                })
                .take(InstalledApps::MAX_APPS)
                .collect()
        })
        .unwrap_or_default()
}

/// With the switch on, the list on the bus at `root` is read now and every
/// [`READ_EVERY`] after, on a thread of its own. Once a process; a second
/// call changes nothing. False when it is not read.
pub fn start(root: &Path) -> bool {
    if !on() {
        return false;
    }
    if KNOWN.get().is_some() {
        return true;
    }
    let Ok(bus) = lamp_bus::Bus::new(root) else {
        return false;
    };
    let known = KNOWN.get_or_init(|| Mutex::new(Vec::new()));
    let started = std::thread::Builder::new()
        .name("lamp-voice-apps-known".into())
        .spawn(move || {
            let mut said = None;
            loop {
                let read = read(&bus);
                // Said when the count changes: never a title.
                if said != Some(read.len()) {
                    eprintln!(
                        "lamp-voice second: {} installed apps are known by name ({ENVIRONMENT})",
                        read.len()
                    );
                    said = Some(read.len());
                }
                if let Ok(mut held) = known.lock() {
                    *held = read;
                }
                std::thread::sleep(READ_EVERY);
            }
        });
    if let Err(error) = started {
        eprintln!("lamp-voice second: the installed apps are not known by name: {error}");
        return false;
    }
    true
}
