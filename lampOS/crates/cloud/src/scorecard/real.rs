//! The uploader on the lamp: its gate on the bus, the reports choice from
//! its files, the lamp's zone, and the backend over HTTPS with the lamp's
//! key.
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::tz::TimeZone;
use tokio::sync::watch;

use super::night::{self, BusNight, Quiet};
use super::{Answer, Lamp, Outcome, Uploader};
use crate::account::Account;
use crate::reports::{self, Consent};

/// How often the uploader looks again outside the window: the reports
/// choice (a no deletes `uploads/`) and the nights the collector let go.
pub const TIDY_EVERY: Duration = Duration::from_secs(60);
/// After a pass that found nothing to send, the next look for a night the
/// collector has just written.
pub const LOOK_AGAIN: Duration = Duration::from_secs(5 * 60);
/// How often the loop wakes outside the window.
pub const OUTSIDE_EVERY: Duration = Duration::from_secs(30);

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| u64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}

/// The lamp's side of a pass.
pub struct Real {
    pub reports: reports::Places,
    pub zone: lamp_local_time::LocalTime,
    pub night: Option<BusNight>,
    pub quiet: Quiet,
    pub client: Option<reqwest::Client>,
    pub key: String,
    /// The account's backend base, as the ping's.
    pub base: String,
    /// Where the hostname is read: `/proc/sys/kernel/hostname`.
    pub hostname: PathBuf,
}

impl Real {
    /// The product's: `lamp-cloud`'s reports files in `state`, the system's
    /// zone, the bus's gate, the lamp's key and the account's base.
    pub fn product(
        state: &Path,
        bus: Option<lamp_bus::Bus>,
        key: &str,
        account: &Account,
    ) -> Option<Self> {
        let zone = lamp_local_time::LocalTime::zone("system").ok()?;
        Some(Self {
            reports: reports::Places::product(state),
            zone,
            night: bus.and_then(|bus| BusNight::new(bus).ok()),
            quiet: Quiet::default(),
            client: crate::beat::client().ok(),
            key: key.trim().to_owned(),
            base: account.llm_base_url.clone(),
            hostname: "/proc/sys/kernel/hostname".into(),
        })
    }

    fn lamp_id(&self) -> Option<String> {
        let name = std::fs::read_to_string(&self.hostname).ok()?;
        super::lamp_id(&name).map(str::to_owned)
    }

    /// One look of the gate now, in the window or not.
    fn look(&mut self) -> bool {
        let now = wall_ms();
        let zone = self.zone.time_zone();
        let in_window = night::window(now, &zone).is_some();
        let synced = lamp_ipc::clock_synced() == Some(true);
        let share = reports::consent(&self.reports).share;
        let calm = self.night.as_mut().is_some_and(|night| night.calm(now));
        self.quiet.look(in_window && synced && share && calm, now)
    }
}

impl Lamp for Real {
    fn now_ms(&mut self) -> u64 {
        wall_ms()
    }

    fn admits(&mut self) -> bool {
        self.look()
    }

    fn consent(&mut self) -> Consent {
        reports::consent(&self.reports)
    }

    fn zone(&mut self) -> TimeZone {
        self.zone.time_zone()
    }

    async fn post(&mut self, night: &str, body: Vec<u8>) -> Answer {
        let (Some(client), Some(url)) = (&self.client, super::url(&self.base, night)) else {
            return Answer::Keep(0);
        };
        if self.key.is_empty() {
            return Answer::Keep(401);
        }
        super::post(client, &url, &self.key, body).await
    }

    async fn pause(&mut self, wait: Duration) {
        // The gate is looked at through the pause, so its quiet goes on.
        let until = tokio::time::Instant::now() + wait;
        while tokio::time::Instant::now() < until {
            tokio::time::sleep(night::LOOK_EVERY).await;
            self.look();
        }
    }

    fn say(&mut self, line: &str) {
        eprintln!("lamp-cloud: {line}");
    }
}

/// Writes the identity file now; says why when it can't.
fn identity(uploader: &Uploader, real: &mut Real) {
    let Some(lamp_id) = real.lamp_id() else {
        real.say("scorecard: the lamp's own name can't be read: no identity file");
        return;
    };
    if let Err(error) = uploader.write_identity(&lamp_id) {
        real.say(&format!(
            "scorecard: the identity file can't be written ({})",
            error.kind()
        ));
    }
}

/// The uploader's loop: the identity at start and after each sign-in; in
/// the window, the gate looked at every second and a pass once it admits;
/// outside it, a no deletes `uploads/` and the collector's let-go nights
/// lose their state. Never returns.
pub async fn run(
    uploader: Uploader,
    mut real: Real,
    mut accounts: watch::Receiver<Option<Account>>,
) {
    identity(&uploader, &mut real);
    let mut next_pass = tokio::time::Instant::now();
    let mut next_tidy = tokio::time::Instant::now();
    let mut signing_in = true;
    let mut wait = night::LOOK_EVERY;
    loop {
        tokio::select! {
            changed = accounts.changed(), if signing_in => {
                if changed.is_err() {
                    // No more sign-ins: the loop goes on without them.
                    signing_in = false;
                    continue;
                }
                if let Some(account) = accounts.borrow_and_update().as_ref() {
                    real.base.clone_from(&account.llm_base_url);
                }
                identity(&uploader, &mut real);
                continue;
            }
            () = tokio::time::sleep(wait) => {}
        }
        let now = tokio::time::Instant::now();
        if now >= next_tidy {
            next_tidy = now + TIDY_EVERY;
            if !reports::consent(&real.reports).share {
                uploader.stop(&mut real);
            } else if let Err(error) = uploader.prune() {
                real.say(&format!(
                    "scorecard: the kept states could not be tidied ({})",
                    error.kind()
                ));
            }
        }
        let zone = real.zone.time_zone();
        let Some(window) = night::window(wall_ms(), &zone) else {
            // Outside the window nothing is looked at; the window's first
            // looks drain what came meanwhile and start the quiet afresh.
            real.quiet.reset();
            wait = OUTSIDE_EVERY;
            continue;
        };
        wait = night::LOOK_EVERY;
        if real.look() && now >= next_pass {
            let outcome = uploader.pass(&window, &mut real).await;
            next_pass = tokio::time::Instant::now()
                + match outcome {
                    Outcome::Cancelled => night::LOOK_EVERY,
                    Outcome::Off | Outcome::Nothing | Outcome::Ended => LOOK_AGAIN,
                };
        }
    }
}
