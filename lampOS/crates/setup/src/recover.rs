//! A set-up lamp whose saved network is gone opens setup's own hotspot after
//! 90 s, so a new router never needs a reset (#3020, `docs/setup.md`, "When
//! the saved network is gone"). Off unless `LAMP_WIFI_RECOVERY=on`.
//!
//! The policy here is pure: [`Recovery::step`] takes what was seen and the
//! time, and says what to do. V1 did the same in the parent repository's
//! `system/network/recovery.go` (90 s lost, a retry every 2 min with no
//! phone on the hotspot, 45 s to join), and `crates/surround`'s `Recovery`
//! has its shape. Stricter than V1: a lamp only slow to get its address
//! (joined to a known network's radio) never opens the hotspot, nor while
//! setup or a Wi-Fi change runs. Its own network still in reach but not
//! joining (a changed password) is gone: that is a case it is for.
//!
//! With [`KEEP_TRYING`] on as well (`docs/setup.md`, "When the saved network
//! is gone"), a lost network never opens the hotspot: the lamp keeps trying
//! its saved network, as a phone does, its station started again after 90 s
//! off every known network and then less often, at most every
//! [`RETRY_MOST_MS`], while wpa_supplicant scans by itself in between. The
//! hotspot opens only when the person asks, with the reset pinhole's short
//! press ([`Recovery::ask`], `LAMP_RESET_OPENS_SETUP`).

/// How long the lamp must be off every known network, and not joining
/// one, before the hotspot opens: V1's `wifiLossGrace`.
pub const LOSS_GRACE_MS: u64 = 90_000;
/// How often, with the hotspot open and no phone on it, the saved network
/// is tried again: V1's.
pub const RETRY_EVERY_MS: u64 = 120_000;
/// How long past its due time a phone on the hotspot may hold a retry
/// (El's P2 on #3024): a phone that remembers the open hotspot from setup
/// may join it by itself while the router reboots, and would otherwise
/// keep the lamp off its network all night. A setup run holds it while it
/// takes steps: one that took none for this long holds it no more (#8484),
/// as an app closed halfway, or a run that never ended, would otherwise
/// keep the lamp on its hotspot for good. A step is a run coming on, so a
/// live run must fit inside it whole. A page run is about 6 min at most:
/// the 2 s pause, `device-sta-mode`'s 45 s, the join's 60 s and
/// `device-ap-mode`'s 4 min back ([`crate::wifi::RADIO_TIMEOUT`],
/// [`crate::wifi::JOIN_WAIT`], [`crate::wifi::HOTSPOT_TIMEOUT`]). A Wi-Fi
/// change is about 7 min at most when its radio commands answer: its join,
/// [`crate::wifi_change::ONLINE_WAIT`], [`crate::wifi_change::CONFIRM_WAIT`]
/// and three [`crate::wifi_change::BACK_WAIT`]s back. Only if every radio
/// command also runs to its bound (45 s each, and 10 s for each reload on
/// the way back) does it reach about 10.5 min, past this, and the Lost arm's
/// 90 s after this still ends after it. If the Wi-Fi queries inside its
/// checks hang as well (10 s each, and 5 s for the broker), it can reach
/// about 12 min, past the Lost arm's 90 s too (El's and Twelve's P3s on
/// #8564).
pub const PHONE_HOLDS_MS: u64 = 600_000;
/// How long a try of the saved network has to join: V1's.
pub const JOIN_WAIT_MS: u64 = 45_000;
/// Whether a lost network opens the hotspot, said on `setup/recovery`
/// ([`lamp_msgs::SetupRecovery`]) while `lamp-setup recover` runs with its
/// switch on: lamp-cloud reads it for `system.info`'s `recovery` (#3020), so
/// the app names the hotspot only to a lamp that will open one, and a Wi-Fi
/// change for its wait ([`crate::wifi_change::left_to_hotspot`]). It was the
/// file `on` in its runtime folder until it moved onto the bus (#10152).
pub struct Said {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Said {
    /// How often it is said: the topic's own `every`. A thread of its own says
    /// it, so a turn of recovery held up by a radio command (45 s at most)
    /// never lets it run out.
    pub const EVERY: std::time::Duration = std::time::Duration::from_secs(5);

    /// Says it on the bus the environment names, now and every [`Self::EVERY`]
    /// until dropped, and then once more as no hotspot, so a reader knows at
    /// once. Without the bus nothing is said, once in the journal, and
    /// recovery runs all the same.
    pub fn open(hotspot_on_loss: bool) -> Self {
        Self::on(lamp_bus::Bus::from_environment(), hotspot_on_loss)
    }

    /// [`Self::open`] on `bus`.
    pub fn on(bus: std::io::Result<lamp_bus::Bus>, hotspot_on_loss: bool) -> Self {
        use std::sync::atomic::Ordering;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let out = bus.and_then(|bus| {
            bus.publisher_declared(
                lamp_msgs::SetupRecovery::TOPIC,
                &lamp_msgs::SetupRecovery::declaration(),
                "setup",
            )
        });
        let mut out = match out {
            Ok(out) => out,
            Err(error) => {
                eprintln!(
                    "lamp-setup: recover: {} is not said: {error}",
                    lamp_msgs::SetupRecovery::TOPIC
                );
                return Self { stop, thread: None };
            }
        };
        let stopping = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut told = false;
            let mut say = |hotspot_on_loss: bool| {
                let state = lamp_msgs::SetupRecovery { hotspot_on_loss };
                if let Err(error) = out.publish_json(lamp_ipc::monotonic_us(), &state)
                    && !told
                {
                    told = true;
                    eprintln!(
                        "lamp-setup: recover: {}: {error}",
                        lamp_msgs::SetupRecovery::TOPIC
                    );
                }
            };
            while !stopping.load(Ordering::Acquire) {
                say(hotspot_on_loss);
                let until = std::time::Instant::now() + Self::EVERY;
                while !stopping.load(Ordering::Acquire) && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            say(false);
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Said {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
/// What setup's status says while recovering (`runtime_phase`).
pub const RECOVERING: &str = "recovering";
/// The switch, exactly `on`.
pub const SWITCH: &str = "LAMP_WIFI_RECOVERY";
/// What the lamp says as the hotspot first opens for a loss (#3743, agreed
/// with Sixth on #3020): what happened and what to do, with no control named
/// and nothing erased; and that it keeps trying its saved network by itself
/// (#8484), which it does every [`RETRY_EVERY_MS`]. With no network the voice's model can't be reached,
/// so it is only ever [`RECORDING_OPENED`], recorded at build time in the
/// lamp's own voice; this is its transcript. Under 10 s, so any loader
/// takes the clip.
pub const SAY_OPENED: &str = "I can't reach my Wi-Fi, so I've opened setup. I'll keep trying it, or set my Wi-Fi again in the app.";
/// [`SAY_OPENED`]'s recording, by the name the say service takes, the
/// failure notice `wifi_recovering` (`docs/failure-notices.md`).
pub const RECORDING_OPENED: &str = "wifi_recovering";
/// A [`RECORDING_OPENED`] not played (refused: the lamp speaking, a higher
/// say, the voice not up yet; or no say service) is asked again this long
/// after, the wait doubling each time (#5550): at 5 s, 15 s and 35 s.
pub const SAY_AGAIN_FIRST_MS: u64 = 5_000;
/// Never past this from the first ask: its ask's `expires_in_ms`.
pub const SAY_AGAIN_WITHIN_MS: u64 = 60_000;
/// Kept once [`RECORDING_OPENED`] was taken by the voice for this opening
/// (beside [`ON_FILE`]), and removed whenever the hotspot is neither open
/// nor being retried from: a Wi-Fi change that left the lamp on no network
/// leaves its own lost line to this one only once it is here (#5550).
pub const TOLD_FILE: &str = "/run/lampos-setup-recover/told";

/// Whether the switch's value turns recovery on.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The switch for keeping on trying the saved network in place of opening
/// the hotspot on a loss, exactly `on`; read only with [`SWITCH`] on.
pub const KEEP_TRYING: &str = "LAMP_WIFI_KEEP_TRYING";
/// With [`KEEP_TRYING`], the longest gap between two starts of the station
/// while the lamp is off every known network: the first is after
/// [`LOSS_GRACE_MS`], each next gap twice the last, up to this.
pub const RETRY_MOST_MS: u64 = 600_000;
/// How long a hotspot the person asked for ([`Recovery::ask`]) stays open
/// before the saved network is tried again, with no phone on it: time to
/// find the app and join it. A phone on it holds it [`PHONE_HOLDS_MS`] more,
/// and a setup run on its page as long as it takes steps, as for a loss.
pub const ASKED_HOLDS_MS: u64 = 600_000;
/// The signal `lamp-setup watch-reset` sends `lamp-setup recover`'s main
/// process for the pinhole's short press ([`ask_argv`]).
pub const ASK_SIGNAL: &str = "SIGUSR1";

/// The command `watch-reset` runs to ask `recover` for setup's hotspot.
pub fn ask_argv() -> Vec<String> {
    [
        "/usr/bin/systemctl",
        "kill",
        "--kill-whom=main",
        &format!("--signal={ASK_SIGNAL}"),
        "lamp-setup-recover.service",
    ]
    .map(str::to_owned)
    .into()
}

/// One look at the lamp's Wi-Fi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// A station address on the Wi-Fi: joined to a network the saved file
    /// names (the saved one, or another known one wpa_supplicant took).
    pub online: bool,
    /// Joined to a known network's radio (`wpa_state=COMPLETED`), its
    /// address not yet there: only slow. A wrong key never gets here.
    pub associated: bool,
    /// Setup itself, or a Wi-Fi change from the app, is running.
    pub busy: bool,
    /// Setup runs on the open hotspot's page since it opened
    /// (`serve::Status::run`), 0 with none open: one more is a setup
    /// step, as is `busy` coming on (#8484).
    pub run: u64,
    /// Phones on the hotspot; None when they can't be counted, which counts
    /// as some.
    pub phones: Option<u16>,
}

/// What to do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Open setup's hotspot and page (`device-ap-mode`), saying why.
    OpenHotspot,
    /// Close it and try the saved network (`device-sta-mode`).
    Rejoin,
    /// Open setup's hotspot and page as the person asked ([`Recovery::ask`]):
    /// no line, the person knows why.
    OpenAsked,
    /// With [`KEEP_TRYING`]: no hotspot open, start the station again
    /// (`device-sta-mode`), the saved network tried afresh.
    Retry,
}

/// Where the lamp is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Online,
    /// The saved network gone since.
    Lost {
        since_ms: u64,
    },
    /// The hotspot open; the saved network tried again from then.
    Hotspot {
        retry_ms: u64,
    },
    /// Trying the saved network until then.
    Rejoining {
        until_ms: u64,
    },
    /// With [`KEEP_TRYING`]: the station started again, no hotspot, its try
    /// until then.
    Retrying {
        until_ms: u64,
    },
}

/// The policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recovery {
    state: State,
    /// [`SAY_OPENED`] was said for this loss: kept until the lamp is online
    /// again, so neither a reopening after a failed retry nor one after a
    /// retry that went back to `Lost` (only slow, or busy) says it again
    /// (Second's P3 on #4157).
    told: bool,
    /// [`SAY_OPENED`] not played and asked again: the first ask, the wait,
    /// and when it is due (`u64::MAX` once asked).
    again: Option<Again>,
    /// The last look's `busy`: a line asked again waits while setup or a
    /// Wi-Fi change runs, the person already setting the network (#5550).
    busy: bool,
    /// The last look's `run`.
    run: u64,
    /// While `busy`: when its last setup step was seen (#8484).
    stepped_ms: Option<u64>,
    /// The step whose hold has ended, once ended: said once a step.
    dropped_for: Option<u64>,
    /// This look ended it: [`Recovery::dropped_stale`].
    dropped: bool,
    /// [`KEEP_TRYING`] on: a loss never opens the hotspot.
    keep_trying: bool,
    /// With [`KEEP_TRYING`]: how long off every known network before the
    /// station is started again, from [`LOSS_GRACE_MS`], doubling to
    /// [`RETRY_MOST_MS`]; back to the first once online.
    retry_gap_ms: u64,
    /// The hotspot open now is one the person asked for ([`Recovery::ask`]).
    asked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Again {
    first_ms: u64,
    wait_ms: u64,
    due_ms: u64,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            state: State::Online,
            told: false,
            again: None,
            busy: false,
            run: 0,
            stepped_ms: None,
            dropped_for: None,
            dropped: false,
            keep_trying: false,
            retry_gap_ms: LOSS_GRACE_MS,
            asked: false,
        }
    }
}

impl Recovery {
    /// With [`KEEP_TRYING`] on (`keep_trying`): a lost network never opens
    /// the hotspot, and the station is started again instead.
    pub fn keeping_on(keep_trying: bool) -> Self {
        Self {
            keep_trying,
            ..Self::default()
        }
    }

    /// The person asked for setup's hotspot at `now_ms` (the reset
    /// pinhole's short press): opened at once, held [`ASKED_HOLDS_MS`]
    /// before the saved network is tried again. `None` while it is open
    /// already, or while setup or a Wi-Fi change has the radio (the last
    /// look's `busy`).
    pub fn ask(&mut self, now_ms: u64) -> Option<Act> {
        if self.busy || matches!(self.state, State::Hotspot { .. }) {
            return None;
        }
        self.state = State::Hotspot {
            retry_ms: now_ms.saturating_add(ASKED_HOLDS_MS),
        };
        self.asked = true;
        Some(Act::OpenAsked)
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Whether the lamp's status should say `recovering`: the hotspot open,
    /// or a try of the saved network from it.
    pub fn recovering(&self) -> bool {
        matches!(self.state, State::Hotspot { .. } | State::Rejoining { .. })
    }

    /// Whether `act`, the step's own, is the hotspot's first opening for
    /// this loss: [`SAY_OPENED`] is said then, once a loss, until the lamp
    /// is online again.
    pub fn says_opened(&mut self, act: Option<Act>) -> bool {
        let first = act == Some(Act::OpenHotspot) && !self.told;
        self.told |= first;
        if first {
            self.again = None;
        }
        first
    }

    /// [`SAY_OPENED`], asked at `now_ms`, was not played: asked again after
    /// [`SAY_AGAIN_FIRST_MS`], then twice the wait each time, while that is
    /// within [`SAY_AGAIN_WITHIN_MS`] of the first ask.
    pub fn not_played(&mut self, now_ms: u64) {
        let (first_ms, wait_ms) = match self.again {
            Some(again) => (again.first_ms, again.wait_ms.saturating_mul(2)),
            None => (now_ms, SAY_AGAIN_FIRST_MS),
        };
        let due_ms = now_ms.saturating_add(wait_ms);
        self.again = (due_ms.saturating_sub(first_ms) <= SAY_AGAIN_WITHIN_MS).then_some(Again {
            first_ms,
            wait_ms,
            due_ms,
        });
    }

    /// Whether [`SAY_OPENED`] is to be asked again now: due, within its
    /// minute, the hotspot open (not during a try of the saved network,
    /// when it is closed, nor once the lamp is online), and the last look
    /// not busy (a setup run on the hotspot's page: the person is already
    /// setting the network; it stays due for a later look).
    pub fn says_again(&mut self, now_ms: u64) -> bool {
        let Some(again) = self.again.as_mut() else {
            return false;
        };
        let due = now_ms >= again.due_ms
            && now_ms.saturating_sub(again.first_ms) <= SAY_AGAIN_WITHIN_MS
            && matches!(self.state, State::Hotspot { .. })
            && !self.busy;
        if due {
            again.due_ms = u64::MAX;
        }
        due
    }

    /// Whether [`SAY_OPENED`] is to be asked at this look, after `act` (the
    /// step's own) is done: the hotspot's first opening for this loss
    /// ([`says_opened`](Self::says_opened)), or one not played that is due
    /// again ([`says_again`](Self::says_again)). `recover`'s one ask.
    pub fn says_line(&mut self, act: Option<Act>, now_ms: u64) -> bool {
        self.says_opened(act) || self.says_again(now_ms)
    }

    /// Whether this look ended a setup run's hold on the retry, as it took
    /// no step for [`PHONE_HOLDS_MS`] (#8484): true once a run, for its one
    /// journal line.
    pub fn dropped_stale(&self) -> bool {
        self.dropped
    }

    /// What `seen` at `now_ms` asks for.
    pub fn step(&mut self, now_ms: u64, seen: Seen) -> Option<Act> {
        self.busy = seen.busy;
        // A setup run holds the hotspot's retry only while it takes steps
        // (#8484): busy coming on, or a new run on the page (a page
        // closed, its count back to 0, is none).
        let stepped = seen.run > self.run;
        self.run = seen.run;
        self.stepped_ms = match self.stepped_ms {
            Some(at) if seen.busy && !stepped => Some(at),
            _ if seen.busy => Some(now_ms),
            _ => None,
        };
        let holds = self
            .stepped_ms
            .is_some_and(|at| now_ms.saturating_sub(at) < PHONE_HOLDS_MS);
        // Ended with the hotspot open or tried from, where it held the
        // retry; said once for the step it outlived.
        self.dropped =
            seen.busy && !holds && self.recovering() && self.dropped_for != self.stepped_ms;
        if self.dropped {
            self.dropped_for = self.stepped_ms;
        }
        // A hotspot the person asked for is opened over a lamp that may still
        // read its station's address while the radio turns: online ends it
        // only once a setup run on its page has joined a network; with none,
        // its retry does.
        let asked_open = self.asked && matches!(self.state, State::Hotspot { .. }) && seen.run == 0;
        let (state, act) = match self.state {
            _ if seen.online && !asked_open => (State::Online, None),
            State::Online => (State::Lost { since_ms: now_ms }, None),
            // Slow, or someone else at the radio: the 90 s start again, so
            // only a whole 90 s off every known network opens it. A setup
            // run holds them only while it takes steps, as it holds the
            // retry (#8484): a run that never ended would otherwise keep a
            // lamp off its network and off the hotspot for good.
            State::Lost { .. } if seen.associated || holds => {
                (State::Lost { since_ms: now_ms }, None)
            }
            // Kept on trying: the station again, never the hotspot, each
            // gap twice the last up to [`RETRY_MOST_MS`].
            State::Lost { since_ms }
                if self.keep_trying && now_ms.saturating_sub(since_ms) >= self.retry_gap_ms =>
            {
                self.retry_gap_ms = self.retry_gap_ms.saturating_mul(2).min(RETRY_MOST_MS);
                (
                    State::Retrying {
                        until_ms: now_ms.saturating_add(JOIN_WAIT_MS),
                    },
                    Some(Act::Retry),
                )
            }
            State::Lost { since_ms }
                if !self.keep_trying && now_ms.saturating_sub(since_ms) >= LOSS_GRACE_MS =>
            {
                (
                    State::Hotspot {
                        retry_ms: now_ms.saturating_add(RETRY_EVERY_MS),
                    },
                    Some(Act::OpenHotspot),
                )
            }
            State::Lost { since_ms } => (State::Lost { since_ms }, None),
            // Every 2 min, never during a setup run that takes steps (one
            // quiet 10 min holds it no more, #8484), and from under a phone
            // only once it has held the retry 10 min. Not sooner when the
            // saved network shows in a scan: with a changed password it
            // always does, and the hotspot would never stay up.
            State::Hotspot { retry_ms }
                if !holds
                    && now_ms >= retry_ms
                    && (seen.phones == Some(0)
                        || now_ms.saturating_sub(retry_ms) >= PHONE_HOLDS_MS) =>
            {
                (
                    State::Rejoining {
                        until_ms: now_ms.saturating_add(JOIN_WAIT_MS),
                    },
                    Some(Act::Rejoin),
                )
            }
            State::Hotspot { retry_ms } => (State::Hotspot { retry_ms }, None),
            // Joined to the radio and waiting for an address, or someone
            // else at the radio (a Wi-Fi change): never cut back to the
            // hotspot, as it is never opened from Lost for those. It is
            // lost afresh, so once that clears the whole 90 s run again
            // before the hotspot (reviewer-two on #3024). A setup run that
            // no longer holds the retry (#8484) does not take the try
            // either: it runs out as for a lost network, the hotspot again.
            State::Rejoining { .. } if seen.associated || holds => {
                (State::Lost { since_ms: now_ms }, None)
            }
            // Kept on trying, a try from the asked hotspot that did not
            // join is lost afresh on the station, never the hotspot again.
            State::Rejoining { until_ms } if now_ms >= until_ms && self.keep_trying => {
                (State::Lost { since_ms: now_ms }, None)
            }
            State::Rejoining { until_ms } if now_ms >= until_ms => (
                State::Hotspot {
                    retry_ms: now_ms.saturating_add(RETRY_EVERY_MS),
                },
                Some(Act::OpenHotspot),
            ),
            State::Rejoining { until_ms } => (State::Rejoining { until_ms }, None),
            // Slow, busy or run out: lost afresh, its next start of the
            // station after the gap now due.
            State::Retrying { until_ms } if seen.associated || holds || now_ms >= until_ms => {
                (State::Lost { since_ms: now_ms }, None)
            }
            State::Retrying { until_ms } => (State::Retrying { until_ms }, None),
        };
        if !matches!(state, State::Hotspot { .. }) {
            self.asked = false;
        }
        if state == State::Online {
            self.told = false;
            self.again = None;
            self.retry_gap_ms = LOSS_GRACE_MS;
        }
        self.state = state;
        act
    }
}

/// `recover`'s line as its hotspot opens, through `play` (the say
/// service's recording ask: its journal line when not played). No network,
/// so the recording only, never words for the model (#3743). Not played:
/// journalled, the hotspot stays open all the same, and it is asked again
/// at a later look within its minute ([`Recovery::not_played`], #5550).
/// Played (begun, or waiting to be): `told` ([`TOLD_FILE`]) is kept, so a
/// Wi-Fi change's helper leaves its lost line to this one.
pub fn say_line(
    policy: &mut Recovery,
    now_ms: u64,
    told: &std::path::Path,
    play: impl FnOnce(&str) -> Option<String>,
) {
    match play(RECORDING_OPENED) {
        Some(why) => {
            eprintln!("lamp-setup: recover: {why}");
            policy.not_played(now_ms);
        }
        None => {
            if let Err(error) = std::fs::write(told, "") {
                eprintln!("lamp-setup: recover: {}: {error}", told.display());
            }
        }
    }
}

/// How long the boot repair waits for the Wi-Fi's interface to appear: the
/// unit starts after `network-pre.target`, which a driver's late firmware
/// load may beat, and `device-sta-mode` stops at its first `iw` without it.
pub const INTERFACE_WAIT_MS: u64 = 30_000;

/// Whether the image's `device-ap-mode` left the radio a hotspot (#4863),
/// read from what it changes that outlives a boot: `wpa_supplicant@wlan0`
/// masked (its unit a link to `/dev/null`) or not enabled (no link in
/// `multi-user.target.wants`, where `device-sta-mode`'s `systemctl enable`
/// puts it), or `denyinterfaces wlan0` in dhcpcd's file. Any one leaves the
/// lamp with no client network at boot, and only `device-sta-mode` undoes
/// them; not enabled also covers one cut between its `unmask` and its
/// `enable` (Fifth's P3 on #4931). `root` is `/` on a lamp. Read from the
/// lamp's own state, not a note of ours: it holds whoever left the hotspot
/// (a build before this one too, as lamp-0c89 was left), and this unit
/// can't write `/var/lib` (`ProtectSystem=strict`). The image's scripts name
/// `wlan0` only, so this does too.
pub fn left_as_hotspot(root: &std::path::Path) -> bool {
    let units = root.join("etc/systemd/system");
    let masked = std::fs::read_link(units.join("wpa_supplicant@wlan0.service"))
        .is_ok_and(|target| target == std::path::Path::new("/dev/null"));
    let enabled = std::fs::symlink_metadata(
        units.join("multi-user.target.wants/wpa_supplicant@wlan0.service"),
    )
    .is_ok();
    let denied = std::fs::read_to_string(root.join("etc/dhcpcd.conf"))
        .is_ok_and(|conf| conf.lines().any(|line| line == "denyinterfaces wlan0"));
    masked || !enabled || denied
}

/// `device-sta-mode`, then a sync whatever it ended with: the root is
/// mounted `commit=600`, and its lasting steps (dhcpcd's file, the units
/// enabled, disabled and unmasked) come before its first restart, which
/// systemd refuses during a shutdown.
pub fn back_to_station(host: &mut impl crate::wifi::Host) -> std::io::Result<()> {
    let result = host.station();
    rustix::fs::sync();
    result
}

/// As `recover` closes its hotspot on a stop (#4863): the radio goes back to
/// the station, unless the marker is gone, a reset, where setup's own
/// hotspot takes over. `None`: nothing was done.
pub fn closed(
    host: &mut impl crate::wifi::Host,
    marker: &std::path::Path,
) -> Option<std::io::Result<()>> {
    marker.exists().then(|| back_to_station(host))
}

/// How many times the boot repair runs `device-sta-mode` before it gives
/// up until the next boot, and the wait between (Fifth's P2 on #4931): the
/// script disables the hotspot before its first `iw`, which has no
/// fallback, so a radio not ready yet leaves the lamp neither a hotspot nor
/// a station. Worst case 30 s for the interface, 3 x 45 s
/// ([`crate::wifi::RADIO_TIMEOUT`]) and 2 x 20 s: under 4 min, before the
/// watch begins; the unit is `Type=simple`, so no start timeout applies.
pub const STATION_TRIES: u32 = 3;
pub const STATION_RETRY_MS: u64 = 20_000;

/// At `recover`'s start, whatever its switch says (#4863): a set-up lamp
/// left a hotspot ([`left_as_hotspot`]) by a stop that never closed it, a
/// power cut above all, goes back to the station. Never before the marker
/// (a first setup's hotspot is meant), nor while setup runs or a Wi-Fi
/// change's `.lamp-previous` is there (theirs is the radio). `None`: nothing
/// was done. A failed return still left a hotspot is tried again
/// [`STATION_TRIES`] times in all, [`STATION_RETRY_MS`] apart (the host's
/// wait, so tests don't sleep); after the last, the next boot tries again.
pub fn at_start(
    host: &mut impl crate::wifi::Host,
    root: &std::path::Path,
    marker: &std::path::Path,
    previous: &std::path::Path,
    setup_active: impl FnOnce() -> bool,
) -> Option<std::io::Result<()>> {
    if !marker.exists() || !left_as_hotspot(root) || previous.exists() || setup_active() {
        return None;
    }
    let interface = root.join("sys/class/net/wlan0");
    let since = host.now_ms();
    while !interface.exists() && host.now_ms().saturating_sub(since) < INTERFACE_WAIT_MS {
        host.sleep(std::time::Duration::from_secs(1));
    }
    let mut tries = 1;
    loop {
        let result = back_to_station(host);
        if result.is_ok() || tries >= STATION_TRIES || !left_as_hotspot(root) {
            return Some(result);
        }
        tries += 1;
        host.sleep(std::time::Duration::from_millis(STATION_RETRY_MS));
    }
}
