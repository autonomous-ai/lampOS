//! The service's rules, apart from its socket: who may ask how often, what
//! the board's heat and the lamp's privacy allow, when the model is fetched,
//! loaded and let go, and what each `pose` is answered. Its clock is passed
//! in, and its NPU, its Store and its threads are given to it, so the tests
//! play all of them.
use crate::{
    engine::{Backend, Input, LoadError, Net},
    head::{self, Found, PoseHead},
    image::{self, Region},
    model::{Kept, ModelManifest, Offered, Source, Store},
};
use pai_msgs::HeatLevel;
use pai_update::fetch::Channel;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The op this build answers.
pub const POSE: &str = "pose";
/// The largest JPEG taken, in bytes: 150 KiB, the same as lamp-control's
/// `protocol::POSE_JPEG_MAX_BYTES` (200 KiB of base64), so the two say one
/// bound (Heron's P3 on #7972).
pub const MOST_JPEG_BYTES: usize = 150 * 1024;
/// A person scored under this is no person: the answer's `pose` is null.
pub const LEAST_SCORE: f32 = 0.2;
/// A client's crop around the person it last showed is kept this long:
/// a frame later than that is looked at whole.
pub const TRACK_FOR: Duration = Duration::from_millis(1500);
/// How long `preparing` tells a client to wait before it asks again.
pub const PREPARING_RETRY: Duration = Duration::from_secs(2);
/// A run of the NPU longer than this has hung (one takes about 3 ms): the
/// watchdog ends the process so systemd starts it again (Heron's P2 6 on
/// #7972), as a hung run holds the net's lock and every ask behind it.
pub const RUN_DEADLINE: Duration = Duration::from_secs(5);
/// A model's load (under a second) longer than this has hung: it holds the
/// net's lock as a run does, so the same watchdog ends the process
/// (Fourteen's P3 on #7972).
pub const LOAD_DEADLINE: Duration = Duration::from_secs(30);
/// How often a kept model is checked against the Store's, so a newer one
/// (another SHA-256) reaches a lamp that already keeps one.
pub const REFRESH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// What the service is set to.
#[derive(Clone, Debug)]
pub struct Config {
    /// The NPU's target, as a model's manifest names it.
    pub board: String,
    /// Where models come from; none, nothing is fetched.
    pub source: Option<Source>,
    /// A loaded model unused this long is let go.
    pub idle: Duration,
    /// One client's shortest time between two asks, at ok, warm and hot.
    pub each: [Duration; 3],
    /// All clients' shortest time between two runs, at ok, warm and hot.
    pub all: [Duration; 3],
    /// The first wait after a failed fetch, doubled each time up to `most_retry`.
    pub first_retry: Duration,
    pub most_retry: Duration,
    /// [`RUN_DEADLINE`].
    pub run_deadline: Duration,
    /// [`LOAD_DEADLINE`].
    pub load_deadline: Duration,
    /// [`REFRESH_EVERY`].
    pub refresh: Duration,
}

impl Config {
    pub fn new(board: &str, source: Option<Source>) -> Self {
        Self {
            board: board.to_owned(),
            source,
            idle: Duration::from_secs(180),
            // 15, 5 and 1 a second for one client.
            each: [
                Duration::from_millis(66),
                Duration::from_millis(200),
                Duration::from_secs(1),
            ],
            // 20, 6 and 2 a second for all of them: at about 20 ms a run
            // the NPU stays more than half free for the eyes.
            all: [
                Duration::from_millis(50),
                Duration::from_millis(166),
                Duration::from_millis(500),
            ],
            first_retry: Duration::from_secs(30),
            most_retry: Duration::from_secs(30 * 60),
            run_deadline: RUN_DEADLINE,
            load_deadline: LOAD_DEADLINE,
            refresh: REFRESH_EVERY,
        }
    }
}

/// What the lamp is like at an ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub private: bool,
    pub heat: HeatLevel,
}

fn heat_at(heat: HeatLevel) -> usize {
    match heat {
        HeatLevel::Ok => 0,
        HeatLevel::Warm => 1,
        HeatLevel::Hot => 2,
    }
}

/// Why an ask was not answered with a pose: its wire `code`, its words and
/// when to ask again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub why: String,
    pub retry_ms: Option<u64>,
}

impl Refused {
    pub(crate) fn new(code: &'static str, why: impl Into<String>, retry: Option<Duration>) -> Self {
        Self {
            code,
            why: why.into(),
            retry_ms: retry.map(|wait| wait.as_millis().max(1) as u64),
        }
    }

    pub fn json(&self) -> Value {
        let mut answer = json!({"ok": false, "code": self.code, "why": self.why});
        if let Some(retry_ms) = self.retry_ms {
            answer["retry_ms"] = json!(retry_ms);
        }
        answer
    }
}

/// What the lamp has of the model.
#[derive(Clone, Debug)]
enum Model {
    /// The disk not looked at yet.
    Unknown,
    /// None kept, none being fetched.
    Absent,
    Preparing,
    Kept(Kept),
    /// A fetch or a check failed; fetched again from `retry_at`.
    Unavailable {
        why: String,
        retry_at: Instant,
        wait: Duration,
    },
    /// No NPU here: nothing to retry.
    Unsupported(String),
}

/// Where a client's person was last seen, for the next frame's crop.
struct Track {
    region: Region,
    width: usize,
    height: usize,
    at: Instant,
}

struct Loaded {
    net: Box<dyn Net>,
    head: Box<dyn PoseHead>,
    manifest: ModelManifest,
    used: Instant,
}

/// The Store's keys, read again for every fetch and load.
pub type Keys = Box<dyn Fn() -> Result<Vec<[u8; 32]>, String> + Send + Sync>;
/// A channel to the Store, made for each fetch.
pub type Channels = Box<dyn Fn() -> Result<Box<dyn Channel + Send>, String> + Send + Sync>;
/// Runs a fetch off the asker's thread.
pub type Spawn = Box<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

pub struct Service {
    config: Config,
    backend: Box<dyn Backend>,
    store: Store,
    keys: Keys,
    channels: Channels,
    spawn: Spawn,
    model: Mutex<Model>,
    /// The one net: a run holds this lock, so runs go one at a time.
    net: Mutex<Option<Loaded>>,
    asked: Mutex<(HashMap<String, Instant>, Option<Instant>)>,
    /// Each client's crop: forgotten after [`TRACK_FOR`], when the lamp is
    /// private and when the model is let go. Taken after `net`.
    tracks: Mutex<HashMap<String, Track>>,
    /// When the NPU's run or load under way started, by the real clock,
    /// and its deadline: what the watchdog reads ([`Service::hung`]).
    running: Mutex<Option<(Instant, Duration)>>,
    /// After a load the NPU could not take now ([`LoadError::Transient`]):
    /// when the kept model's load is tried again, and the wait after that.
    load_wait: Mutex<Option<(Instant, Duration)>>,
    /// Whether an update check is under way, and when the next is due.
    updating: AtomicBool,
    next_refresh: Mutex<Option<Instant>>,
}

impl Service {
    pub fn new(
        config: Config,
        backend: Box<dyn Backend>,
        store: Store,
        keys: Keys,
        channels: Channels,
        spawn: Spawn,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            backend,
            store,
            keys,
            channels,
            spawn,
            model: Mutex::new(Model::Unknown),
            net: Mutex::new(None),
            asked: Mutex::new((HashMap::new(), None)),
            tracks: Mutex::new(HashMap::new()),
            running: Mutex::new(None),
            load_wait: Mutex::new(None),
            updating: AtomicBool::new(false),
            next_refresh: Mutex::new(None),
        })
    }

    /// Whether a client may ask now, at this heat: `Err` with the refusal.
    fn admit(&self, client: &str, heat: HeatLevel, now: Instant) -> Result<(), Refused> {
        let at = heat_at(heat);
        let mut asked = self.asked.lock().expect("asked");
        let (each, all) = (self.config.each[at], self.config.all[at]);
        if let Some(last) = asked.0.get(client)
            && now < *last + each
        {
            return Err(Refused::new(
                "rate",
                format!("at most one pose each {} ms now", each.as_millis()),
                Some(*last + each - now),
            ));
        }
        if let Some(last) = asked.1
            && now < last + all
        {
            return Err(Refused::new(
                "busy",
                "the NPU is busy with other asks",
                Some(last + all - now),
            ));
        }
        // A bounded table: clients are a few, and one not heard from for
        // the longest wait is forgotten.
        let longest = self.config.each[2];
        asked
            .0
            .retain(|_, last| now.saturating_duration_since(*last) < longest);
        asked.0.insert(client.to_owned(), now);
        asked.1 = Some(now);
        Ok(())
    }

    /// Starts a fetch if the model is not kept and none is going: the
    /// first ask, or a pose-using app installed. What the model is now.
    pub fn prepare(self: &Arc<Self>, now: Instant) -> Result<Kept, Refused> {
        let mut model = self.model.lock().expect("model");
        if matches!(*model, Model::Unknown) {
            *model = match (self.keys)() {
                Err(why) => Model::Unavailable {
                    why,
                    retry_at: now + self.config.first_retry,
                    wait: self.config.first_retry,
                },
                Ok(keys) => match self.store.load(&keys, POSE, &self.config.board) {
                    Ok(Some(kept)) => Model::Kept(kept),
                    Ok(None) => Model::Absent,
                    Err(why) => Model::Unavailable {
                        why,
                        retry_at: now,
                        wait: self.config.first_retry,
                    },
                },
            };
        }
        match &*model {
            Model::Kept(kept) => return Ok(kept.clone()),
            Model::Preparing => {
                return Err(Refused::new(
                    "preparing",
                    "the pose model is being fetched",
                    Some(PREPARING_RETRY),
                ));
            }
            Model::Unsupported(why) => return Err(Refused::new("unavailable", why, None)),
            Model::Unavailable { why, retry_at, .. } if now < *retry_at => {
                return Err(Refused::new(
                    "unavailable",
                    format!("the pose model is unavailable: {why}"),
                    Some(*retry_at - now),
                ));
            }
            Model::Unknown | Model::Absent | Model::Unavailable { .. } => {}
        }
        let Some(source) = self.config.source.clone() else {
            return Err(Refused::new(
                "unavailable",
                "no model source is set on this lamp",
                None,
            ));
        };
        let wait = match &*model {
            Model::Unavailable { wait, .. } => *wait,
            _ => self.config.first_retry,
        };
        *model = Model::Preparing;
        drop(model);
        let service = self.clone();
        (self.spawn)(Box::new(move || service.fetch(&source, wait)));
        Err(Refused::new(
            "preparing",
            "the pose model is being fetched",
            Some(PREPARING_RETRY),
        ))
    }

    /// One fetch, on its own thread; `wait` is what a failure waits. A
    /// model the NPU refused before is looked at by its manifest alone and
    /// never fetched again: only one of another SHA-256 is.
    fn fetch(&self, source: &Source, wait: Duration) {
        let fetched = (|| {
            let keys = (self.keys)()?;
            let mut channel = (self.channels)()?;
            let offered =
                self.store
                    .offered(channel.as_mut(), source, &keys, POSE, &self.config.board)?;
            self.not_refused(&offered)?;
            let file = self.store.fetch_file(
                channel.as_mut(),
                source,
                POSE,
                &self.config.board,
                &offered,
            )?;
            self.store.keep(POSE, &offered, &file)
        })();
        let mut model = self.model.lock().expect("model");
        *model = match fetched {
            Ok(kept) => {
                eprintln!(
                    "[lamp-npu] model {} ({}) kept",
                    kept.manifest.id, kept.manifest.licence
                );
                // Just fetched: the Store's next look is a whole wait away.
                *self.next_refresh.lock().expect("next_refresh") =
                    Some(Instant::now() + self.config.refresh);
                Model::Kept(kept)
            }
            Err(why) => {
                eprintln!(
                    "[lamp-npu] fetch failed, again in {} s: {why}",
                    wait.as_secs()
                );
                Model::Unavailable {
                    why,
                    retry_at: Instant::now() + wait,
                    wait: (wait * 2).min(self.config.most_retry),
                }
            }
        };
    }

    /// `Err` when the Store still offers the model the NPU refused.
    fn not_refused(&self, offered: &Offered) -> Result<(), String> {
        if self.store.refused(POSE).as_deref() == Some(offered.manifest.sha256.as_str()) {
            return Err(format!(
                "the NPU refused model {} (sha256 {}): waiting for another from the Store",
                offered.manifest.id,
                &offered.manifest.sha256[..12]
            ));
        }
        Ok(())
    }

    /// Checks the kept model against the Store's, at most each
    /// [`Config::refresh`]: a model of another SHA-256 (a newer version, a
    /// re-conversion) is fetched off the asker's thread and swapped in, and
    /// the loaded one let go, so the next ask loads the new one. Whether a
    /// check was started.
    pub fn refresh(self: &Arc<Self>, now: Instant) -> bool {
        let Some(source) = self.config.source.clone() else {
            return false;
        };
        let kept = match &*self.model.lock().expect("model") {
            Model::Kept(kept) => kept.clone(),
            _ => return false,
        };
        {
            let mut next = self.next_refresh.lock().expect("next_refresh");
            if next.is_some_and(|at| now < at) {
                return false;
            }
            if self.updating.swap(true, Ordering::SeqCst) {
                return false;
            }
            *next = Some(now + self.config.refresh);
        }
        let service = self.clone();
        (self.spawn)(Box::new(move || service.update(&source, &kept)));
        true
    }

    /// One update check, on its own thread.
    fn update(&self, source: &Source, kept: &Kept) {
        let found = (|| -> Result<Option<(Offered, Vec<u8>)>, String> {
            let keys = (self.keys)()?;
            let mut channel = (self.channels)()?;
            let offered =
                self.store
                    .offered(channel.as_mut(), source, &keys, POSE, &self.config.board)?;
            if offered.manifest == kept.manifest || self.not_refused(&offered).is_err() {
                return Ok(None);
            }
            let file = self.store.fetch_file(
                channel.as_mut(),
                source,
                POSE,
                &self.config.board,
                &offered,
            )?;
            Ok(Some((offered, file)))
        })();
        match found {
            Ok(None) => {}
            Err(why) => eprintln!("[lamp-npu] update check failed: {why}"),
            Ok(Some((offered, file))) => {
                // Swapped under the net's lock, so no load reads the folder
                // while it is renamed; only if the kept model is still the
                // one this check started from.
                let mut net = self.net.lock().expect("net");
                let mut model = self.model.lock().expect("model");
                if matches!(&*model, Model::Kept(now) if now == kept) {
                    match self.store.keep(POSE, &offered, &file) {
                        Ok(new) => {
                            eprintln!(
                                "[lamp-npu] model {} updated to {} ({})",
                                kept.manifest.id, new.manifest.id, new.manifest.licence
                            );
                            *model = Model::Kept(new);
                            *net = None;
                            self.tracks.lock().expect("tracks").clear();
                        }
                        Err(why) => eprintln!("[lamp-npu] update not kept: {why}"),
                    }
                }
            }
        }
        self.updating.store(false, Ordering::SeqCst);
    }

    /// How long the NPU's run or load under way has taken, once past its
    /// deadline: the watchdog's cue to end the process.
    pub fn hung(&self, now: Instant) -> Option<Duration> {
        let (started, deadline) = (*self.running.lock().expect("running"))?;
        let taken = now.saturating_duration_since(started);
        (taken >= deadline).then_some(taken)
    }

    /// A model that failed at its load. Refused for good (a format this
    /// build can't read): let go and marked as refused by its SHA-256, so
    /// the next fetch reads only the Store's manifest and takes a model of
    /// another SHA-256 alone (Heron's P2 4 on #7972: the same 2-10 MB were
    /// fetched and written every 30 s, for ever). Not taken now (the
    /// driver busy or short of memory): kept, and loaded again after a
    /// wait that doubles, never marked (Fourteen's P2 1 on #7972).
    fn failed(&self, now: Instant, error: LoadError, sha256: &str) -> Refused {
        if let LoadError::Transient(why) = error {
            let mut load_wait = self.load_wait.lock().expect("load_wait");
            let wait = load_wait.map_or(self.config.first_retry, |(_, wait)| wait);
            *load_wait = Some((now + wait, (wait * 2).min(self.config.most_retry)));
            eprintln!(
                "[lamp-npu] the NPU could not load the model now, again in {} s: {why}",
                wait.as_secs()
            );
            return Refused::new(
                "unavailable",
                format!("the pose model is unavailable: {why}"),
                Some(wait),
            );
        }
        let mut model = self.model.lock().expect("model");
        match error {
            LoadError::Transient(_) => unreachable!("answered above"),
            LoadError::Unsupported(why) => {
                *model = Model::Unsupported(why.clone());
                Refused::new("unavailable", why, None)
            }
            LoadError::Failed(why) => {
                eprintln!("[lamp-npu] the NPU refused the model: {why}");
                self.store.remove(POSE);
                self.store.mark_refused(POSE, sha256);
                *model = Model::Unavailable {
                    why: why.clone(),
                    retry_at: now + self.config.first_retry,
                    wait: self.config.first_retry * 2,
                };
                Refused::new(
                    "unavailable",
                    format!("the pose model is unavailable: {why}"),
                    Some(self.config.first_retry),
                )
            }
        }
    }

    /// The kept model failed its check at its load (and was removed):
    /// unavailable, and fetched again after the first wait.
    fn lost(&self, now: Instant, why: String) -> Refused {
        eprintln!("[lamp-npu] {why}");
        let mut model = self.model.lock().expect("model");
        *model = Model::Unavailable {
            why: why.clone(),
            retry_at: now + self.config.first_retry,
            wait: self.config.first_retry * 2,
        };
        Refused::new(
            "unavailable",
            format!("the pose model is unavailable: {why}"),
            Some(self.config.first_retry),
        )
    }

    /// `client`'s `pose` of `jpeg`. `conditions` is read at the ask and
    /// again once the run is done: a lamp gone private meanwhile gets no
    /// answer but `private`.
    pub fn pose(
        self: &Arc<Self>,
        client: &str,
        jpeg: &[u8],
        now: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Value, Refused> {
        let started = Instant::now();
        let first = conditions();
        if first.private {
            return Err(self.private());
        }
        if jpeg.is_empty() || jpeg.len() > MOST_JPEG_BYTES {
            return Err(Refused::new(
                "bad_request",
                format!("jpeg: 1 to {MOST_JPEG_BYTES} bytes"),
                None,
            ));
        }
        self.admit(client, first.heat, now)?;
        let kept = self.prepare(now)?;
        // Decoded and cropped before the net's lock, so a slow picture never
        // holds the NPU from the others (Heron's P2 5 on #7972). The crop
        // needs the model's input: the loaded one's, read briefly; at a
        // first load (or a model swapped meanwhile) it is cropped again
        // under the lock.
        let decode_at = Instant::now();
        let picture = image::decode(jpeg).map_err(|why| Refused::new("bad_request", why, None))?;
        self.run_picture(client, picture, kept, decode_at, started, now, conditions)
    }

    /// The eyes' `pose` of a picture they decoded and fitted themselves
    /// (lamp-npu's faces socket, `crate::faces::POSE_OP`): red, green and
    /// blue interleaved, `width` by `height`, by the same model, rules and
    /// heat budget as an app's `pose`, with no JPEG to decode.
    pub fn pose_rgb(
        self: &Arc<Self>,
        client: &str,
        rgb: &[u8],
        (width, height): (usize, usize),
        now: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Value, Refused> {
        let started = Instant::now();
        let first = conditions();
        if first.private {
            return Err(self.private());
        }
        if width == 0
            || height == 0
            || width > image::MOST_SIDE
            || height > image::MOST_SIDE
            || rgb.len() != width * height * 3
        {
            return Err(Refused::new(
                "bad_request",
                format!(
                    "rgb: {width}x{height}, 3 bytes a pixel, at most {} a side",
                    image::MOST_SIDE
                ),
                None,
            ));
        }
        self.admit(client, first.heat, now)?;
        let kept = self.prepare(now)?;
        let decode_at = Instant::now();
        let picture = image::Picture {
            rgb: rgb.to_vec(),
            width,
            height,
        };
        self.run_picture(client, picture, kept, decode_at, started, now, conditions)
    }

    /// One picture's run, once admitted and its model kept: cropped, run,
    /// its head's decode, and the answer.
    #[allow(clippy::too_many_arguments)]
    fn run_picture(
        self: &Arc<Self>,
        client: &str,
        picture: image::Picture,
        kept: Kept,
        decode_at: Instant,
        started: Instant,
        now: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Value, Refused> {
        let (width, height) = (picture.width, picture.height);
        let cropped = |input: Input| {
            let region = self
                .tracked(client, width, height, now)
                .unwrap_or_else(|| Region::whole(width, height, input));
            (input, region, image::crop(&picture, region, input))
        };
        let known = self
            .net
            .lock()
            .expect("net")
            .as_ref()
            .map(|loaded| loaded.net.input());
        let mut made = known.map(cropped);
        let mut decode_ms = decode_at.elapsed();
        let mut net = self.net.lock().expect("net");
        if net.is_none() {
            if let Some((retry_at, _)) = *self.load_wait.lock().expect("load_wait")
                && now < retry_at
            {
                return Err(Refused::new(
                    "unavailable",
                    "the NPU could not load the pose model: tried again soon",
                    Some(retry_at - now),
                ));
            }
            // The model kept now: an update swaps it under this lock, so
            // one swapped in since this ask's `prepare` (during its
            // decode) is the one loaded, never taken as lost (Fourteen's
            // P2 2 on #7972).
            let kept = match &*self.model.lock().expect("model") {
                Model::Kept(now_kept) => now_kept.clone(),
                _ => kept,
            };
            // Checked again as it is loaded: never a file changed since.
            let keys = (self.keys)().map_err(|why| Refused::new("unavailable", why, None))?;
            let checked = match self.store.load(&keys, POSE, &self.config.board) {
                Ok(Some(checked)) if checked == kept => checked,
                Ok(Some(_)) | Ok(None) => {
                    return Err(self.lost(now, "the kept model is gone".to_owned()));
                }
                // Removed by the check: never run, fetched again later.
                Err(why) => return Err(self.lost(now, why)),
            };
            let sha256 = checked.manifest.sha256.clone();
            let Some(head) = head::named(&checked.manifest.head) else {
                drop(net);
                return Err(self.failed(
                    now,
                    LoadError::Failed(format!("head {:?}", checked.manifest.head)),
                    &sha256,
                ));
            };
            *self.running.lock().expect("running") =
                Some((Instant::now(), self.config.load_deadline));
            // An app's frame is bytes (`image::crop`): a model of half
            // floats is `faces`' `print` alone (#8964), and one of a raw
            // int16 tensor `faces`' Light-ASD alone (#9157); both refused here.
            let loaded = self.backend.load(&checked.path).and_then(|net| {
                if net.input().half {
                    Err(LoadError::Failed(
                        "the model's input is F16: a frame of unsigned bytes is taken".to_owned(),
                    ))
                } else if net.input().raw.is_some() {
                    Err(LoadError::Failed(
                        "the model's input is an int16 tensor: a frame of unsigned bytes is taken"
                            .to_owned(),
                    ))
                } else {
                    Ok(net)
                }
            });
            *self.running.lock().expect("running") = None;
            match loaded {
                Ok(loaded) => {
                    eprintln!("[lamp-npu] model {} loaded", checked.manifest.id);
                    *self.load_wait.lock().expect("load_wait") = None;
                    *net = Some(Loaded {
                        net: loaded,
                        head,
                        manifest: checked.manifest,
                        used: now,
                    });
                }
                Err(error) => {
                    drop(net);
                    return Err(self.failed(now, error, &sha256));
                }
            }
        }
        let loaded = net.as_mut().expect("loaded above");
        loaded.used = now;
        let input = loaded.net.input();
        let (region, frame) = match made.take() {
            Some((was, region, frame)) if was == input => (region, frame),
            _ => {
                let again = Instant::now();
                let (_, region, frame) = cropped(input);
                decode_ms += again.elapsed();
                (region, frame)
            }
        };
        *self.running.lock().expect("running") = Some((Instant::now(), self.config.run_deadline));
        let run = loaded.net.run(&frame);
        *self.running.lock().expect("running") = None;
        let (outputs, run) =
            run.map_err(|why| Refused::new("unavailable", why, Some(PREPARING_RETRY)))?;
        let ran_at = Instant::now();
        let mut found = loaded
            .head
            .decode(&outputs, input)
            .map_err(|why| Refused::new("unavailable", why, None))?;
        // In the picture's pixels, as they are: the crop is made of them.
        for k in &mut found.keypoints {
            (k.x, k.y) = region.back(input, width, height, k.x, k.y);
        }
        let next = loaded.head.next(&found, width, height);
        self.track(client, next, width, height, now);
        let model_id = loaded.manifest.id.clone();
        drop(net);
        if conditions().private {
            return Err(self.private());
        }
        let ms = |from: Instant, to: Instant| round2((to - from).as_secs_f64() * 1e3);
        let pose = (found.score >= LEAST_SCORE).then(|| answer(&found, width, height));
        let done = Instant::now();
        Ok(json!({
            "ok": true,
            "pose": pose,
            "width": width,
            "height": height,
            "model": model_id,
            "ms": {
                "decode": round2(decode_ms.as_secs_f64() * 1e3),
                "npu": round2(run.npu + run.input),
                "post": ms(ran_at, done),
                "total": ms(started, done),
            },
        }))
    }

    /// Lets a model unused for the idle time go. Whether one is loaded.
    pub fn tick(&self, now: Instant) -> bool {
        let mut net = self.net.lock().expect("net");
        if net
            .as_ref()
            .is_some_and(|loaded| now.saturating_duration_since(loaded.used) >= self.config.idle)
        {
            eprintln!(
                "[lamp-npu] model let go after {} s idle",
                self.config.idle.as_secs()
            );
            *net = None;
            self.tracks.lock().expect("tracks").clear();
        }
        net.is_some()
    }

    /// `client`'s crop for a picture this size, if still fresh.
    fn tracked(&self, client: &str, width: usize, height: usize, now: Instant) -> Option<Region> {
        let tracks = self.tracks.lock().expect("tracks");
        let track = tracks.get(client)?;
        (track.width == width
            && track.height == height
            && now.saturating_duration_since(track.at) < TRACK_FOR)
            .then_some(track.region)
    }

    /// Keeps `client`'s next crop, or forgets it for the whole picture.
    fn track(&self, client: &str, next: Option<Region>, width: usize, height: usize, now: Instant) {
        let mut tracks = self.tracks.lock().expect("tracks");
        tracks.retain(|_, track| now.saturating_duration_since(track.at) < TRACK_FOR);
        match next {
            Some(region) => {
                tracks.insert(
                    client.to_owned(),
                    Track {
                        region,
                        width,
                        height,
                        at: now,
                    },
                );
            }
            None => {
                tracks.remove(client);
            }
        }
    }

    /// Refuses as private, and forgets where anyone was.
    fn private(&self) -> Refused {
        self.tracks.lock().expect("tracks").clear();
        Refused::new("private", "the lamp is private", None)
    }

    /// What the service has, for `status`.
    pub fn status(&self) -> Value {
        let loaded = self.net.lock().expect("net").is_some();
        let model = self.model.lock().expect("model").clone();
        let (state, kept, why) = match model {
            Model::Unknown | Model::Absent => ("absent", None, None),
            Model::Preparing => ("preparing", None, None),
            Model::Kept(kept) => ("ready", Some(kept.manifest), None),
            Model::Unavailable { why, .. } | Model::Unsupported(why) => {
                ("unavailable", None, Some(why))
            }
        };
        let mut status = json!({
            "ok": true,
            "ops": [POSE],
            "board": self.config.board,
            "pose": {"state": state, "loaded": loaded},
        });
        if let Some(manifest) = kept {
            status["pose"]["model"] = json!(manifest.id);
            status["pose"]["head"] = json!(manifest.head);
            status["pose"]["licence"] = json!(manifest.licence);
        }
        if let Some(why) = why {
            status["pose"]["why"] = json!(why);
        }
        status
    }
}

/// The answer's `pose`: keypoints kept on the picture.
fn answer(found: &Found, width: usize, height: usize) -> Value {
    let keypoints: Vec<Value> = found
        .keypoints
        .iter()
        .map(|k| {
            let x = k.x.clamp(0.0, width as f32);
            let y = k.y.clamp(0.0, height as f32);
            json!({"x": round2(f64::from(x)), "y": round2(f64::from(y)), "score": round3(k.score)})
        })
        .collect();
    json!({"score": round3(found.score), "keypoints": keypoints})
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn round3(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}
