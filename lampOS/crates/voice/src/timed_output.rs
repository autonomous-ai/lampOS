//! A finite requested reminder while the physical slide is closed (#9111).
//!
//! This worker has no capture, reference, detector, STT, conversational provider,
//! tool runner or say socket. Rendering is bounded on one ordinary thread;
//! only the separate scheduled grant reaches the final PCM boundary.
#[cfg(test)]
use crate::scenario_clock::monotonic_us;
use crate::{
    process::{SessionDirectory, Worker, new_boot},
    transport::WorkerChannels,
};
use lamp_audio::scheduled::ScheduledSpeaker;
#[cfg(not(test))]
use lamp_ipc::monotonic_us;
use lamp_schedule::delivery::PreparedToken;
use lamp_turn_owner::{
    BootId, MonoTime, ScheduledManifest, ScheduledOutputGrant, ScheduledOutputId,
    ScheduledOutputIssuer,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, io, path::Path, sync::mpsc, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const ROLE: &str = "scheduled-speaker";
const TICK: Duration = Duration::from_millis(2);
const PARENT_LEASE_US: u64 = 250_000;
const PREPARE_WITHIN_US: u64 = 25_000_000;
const MOST_EVENTS: usize = 8;

struct Job {
    id: ScheduledOutputId,
    receipt: crate::reminders::ClosedReceipt,
    manifest: Option<ScheduledManifest>,
    prepared_at_us: u64,
    started_at_us: Option<u64>,
    cancelled_at_us: Option<u64>,
}

/// The privacy wait owns this child only after the old active rig is reaped.
/// Its urgent methods do bounded IPC only; rendering and device I/O stay away.
pub(crate) struct WaitOutput {
    worker: Option<Worker>,
    directory: SessionDirectory,
    issuer: ScheduledOutputIssuer,
    job: Option<Job>,
    last_keep_us: Option<u64>,
    failed: bool,
    last_settled: Option<ScheduledOutputId>,
}

impl WaitOutput {
    #[cfg(test)]
    pub(crate) fn recording_fixture() -> (Self, std::thread::JoinHandle<(usize, SessionDirectory)>)
    {
        // This recorder participates in the caller's frozen scenario. Its
        // IPC receiver must not age commands on host time while durable
        // Schedule setup runs on the caller. Real child cleanup remains on
        // the host clock, bounded by the same scenario watchdog.
        assert!(crate::scenario_clock::is_active());
        let at_us = monotonic_us();
        let deadline = crate::scenario_clock::host_deadline().unwrap();
        let directory = SessionDirectory::create().unwrap();
        let fixtures = SessionDirectory::create().unwrap();
        let (worker, mut peer, input) = Worker::cooperative_fixture(&fixtures.path, ROLE);
        let issuer = ScheduledOutputIssuer::new(new_boot().unwrap(), worker.boot);
        let peer = std::thread::spawn(move || {
            let _clock = crate::scenario_clock::Scope::enter_at(
                deadline.saturating_duration_since(std::time::Instant::now()),
                at_us,
            )
            .unwrap();
            let mut prepared = 0;
            loop {
                assert!(
                    std::time::Instant::now() < deadline,
                    "recording peer exceeded scenario watchdog"
                );
                match peer.control.receive::<Command>().unwrap() {
                    Some(Command::Stop {}) => {
                        // The child may exit only after the peer closes its
                        // endpoints, matching the production worker lifetime.
                        drop(peer);
                        drop(input);
                        return (prepared, fixtures);
                    }
                    Some(Command::Prepare { .. }) => prepared += 1,
                    Some(_) | None => std::thread::sleep(TICK),
                }
            }
        });
        (
            Self {
                worker: Some(worker),
                directory,
                issuer,
                job: None,
                last_keep_us: None,
                failed: false,
                last_settled: None,
            },
            peer,
        )
    }

    pub(crate) fn start(executable: &Path, device: &str) -> io::Result<Self> {
        let directory = SessionDirectory::create()?;
        let controller = new_boot()?;
        let worker = match Worker::spawn(executable, &directory.path, ROLE, controller, &[device]) {
            Ok(worker) => worker,
            Err(error) => {
                // Failed startup has already reaped its child. Preserve any
                // unexpected endpoint, but do not leak an empty session folder.
                let _ = std::fs::remove_dir(&directory.path);
                return Err(error);
            }
        };
        let issuer = ScheduledOutputIssuer::new(controller, worker.boot);
        Ok(Self {
            worker: Some(worker),
            directory,
            issuer,
            job: None,
            last_keep_us: None,
            failed: false,
            last_settled: None,
        })
    }

    pub(crate) fn playing(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.started_at_us.is_some() && job.cancelled_at_us.is_none())
    }

    fn send(&mut self, command: &Command) -> io::Result<()> {
        self.worker
            .as_mut()
            .ok_or_else(|| io::Error::other("scheduled worker closed"))?
            .channels
            .control
            .send(command)
    }

    /// A known independent stop revokes this occurrence without opening input.
    pub(crate) fn cancel(&mut self, now_us: u64) {
        if let Some(job) = self.job.as_mut()
            && job.cancelled_at_us.is_none()
        {
            job.cancelled_at_us = Some(now_us);
            let id = job.id;
            if let Err(error) = self.send(&Command::Cancel { id }) {
                self.fail(&error);
            }
        }
    }

    fn fail(&mut self, error: &dyn std::fmt::Display) {
        if !self.failed {
            eprintln!(
                "lamp-voice: closed-slide scheduled output unavailable ({error}); unproved occurrence held"
            );
        }
        self.failed = true;
        // No further grants; the worker drops queued PCM at its <=50 ms lease.
        // The receipt remains alive until its writer is verified closed.
    }

    pub(crate) fn poll(&mut self, now_us: u64) {
        if self.failed {
            return;
        }
        if let Err(error) = self.poll_inner(now_us) {
            self.fail(&error);
        }
    }

    fn poll_inner(&mut self, now_us: u64) -> Result<()> {
        let worker = self
            .worker
            .as_mut()
            .ok_or_else(|| io::Error::other("scheduled worker closed"))?;
        worker.check_running()?;
        for _ in 0..4 {
            let Some(event) = worker.channels.control.receive::<Event>()? else {
                break;
            };
            // An event can arrive after this poll began. Compare its clock to
            // receipt time, not the caller's earlier loop timestamp.
            let received_at_us = monotonic_us();
            let id = match event {
                Event::Prepared { id, .. }
                | Event::Started { id, .. }
                | Event::Completed { id, .. }
                | Event::Fenced { id, .. }
                | Event::Failed { id } => id,
            };
            let Some(job) = self.job.as_mut().filter(|job| job.id == id) else {
                if self.last_settled == Some(id) && matches!(event, Event::Fenced { .. }) {
                    continue;
                }
                return Err(
                    io::Error::other("scheduled worker returned an unowned identity").into(),
                );
            };
            match event {
                Event::Prepared { manifest, .. } => {
                    if job.manifest.replace(manifest).is_some() {
                        return Err(io::Error::other("scheduled manifest repeated").into());
                    }
                }
                Event::Started { at_us, .. } => {
                    if at_us > received_at_us
                        || at_us < job.prepared_at_us
                        || job.manifest.is_none()
                        || job.started_at_us.replace(at_us).is_some()
                    {
                        return Err(io::Error::other("scheduled first PCM receipt refused").into());
                    }
                    eprintln!(
                        "lamp-voice: requested scheduled line sounding with capture off; prepare_to_pcm_us={}",
                        at_us - job.prepared_at_us
                    );
                }
                Event::Completed {
                    epoch,
                    frames,
                    at_us,
                    ..
                } => {
                    let manifest = job
                        .manifest
                        .ok_or_else(|| io::Error::other("scheduled completion without manifest"))?;
                    if job.started_at_us.is_none_or(|started| at_us < started)
                        || at_us > received_at_us
                        || job
                            .cancelled_at_us
                            .is_some_and(|cancelled| at_us > cancelled)
                        || !job.receipt.completed(
                            manifest.digest(),
                            manifest.total_frames(),
                            manifest.total_frames(),
                            epoch,
                            frames,
                        )
                    {
                        return Err(io::Error::other("scheduled whole-line receipt refused").into());
                    }
                    // The finite player's terminal drain fenced this exact job.
                    self.job = None;
                    self.last_settled = Some(id);
                    eprintln!("lamp-voice: requested scheduled line drained; capture stayed off");
                }
                Event::Fenced { .. } => {
                    if job.cancelled_at_us.is_none() {
                        return Err(io::Error::other("unsolicited scheduled fence").into());
                    }
                    self.job = None;
                    self.last_settled = Some(id);
                }
                Event::Failed { .. } => {
                    if job.started_at_us.is_some() {
                        return Err(io::Error::other("render failure after audio").into());
                    }
                    // The worker never admitted PCM for this failed render.
                    self.job = None;
                    self.last_settled = Some(id);
                }
            }
        }
        if self
            .last_keep_us
            .is_none_or(|last| now_us.saturating_sub(last) >= 25_000)
        {
            self.send(&Command::Keep {})?;
            self.last_keep_us = Some(now_us);
        }
        if self.job.as_ref().is_some_and(|job| {
            job.manifest.is_none() && now_us.saturating_sub(job.prepared_at_us) >= PREPARE_WITHIN_US
        }) {
            self.cancel(now_us);
        }
        Ok(())
    }

    /// Called after draining the current privacy source, after this look's
    /// controls. It never renews from the old transition-only muted flag.
    pub(crate) fn observed(
        &mut self,
        evidence: Option<crate::privacy::ClosedSlide>,
        controls_allowed: bool,
        reminders: &mut crate::reminders::Reminders,
        now_us: u64,
    ) {
        self.poll(now_us);
        let evidence = evidence.filter(|e| {
            !self.failed
                && controls_allowed
                && e.acquired_at_us <= now_us
                && now_us < e.expires_at_us
        });
        reminders.availability_closed(evidence.is_some(), now_us);
        if evidence.is_none() {
            self.cancel(now_us);
            return;
        }
        if self
            .job
            .as_ref()
            .is_some_and(|job| !reminders.closed_active_valid(job.id, now_us))
        {
            self.cancel(now_us);
        }
        if self.job.is_none()
            && let Some(offer) = reminders.closed_offer(now_us)
        {
            let admitted = (|| -> Result<()> {
                let id = self.issuer.next_id()?;
                let receipt = reminders.admitted_closed(offer.clone(), id)?;
                self.job = Some(Job {
                    id,
                    receipt,
                    manifest: None,
                    prepared_at_us: now_us,
                    started_at_us: None,
                    cancelled_at_us: None,
                });
                self.send(&Command::Prepare {
                    id,
                    token: offer.token,
                    text: offer.text,
                    timer: offer.timer,
                })?;
                Ok(())
            })();
            if let Err(error) = admitted {
                self.fail(&error);
            }
        }
        if let Some(job) = self
            .job
            .as_ref()
            .filter(|job| job.cancelled_at_us.is_none())
            && let Some(manifest) = job.manifest
        {
            let grant = self.issuer.grant(
                MonoTime::from_micros(now_us),
                MonoTime::from_micros(evidence.expect("fresh evidence").acquired_at_us),
                job.id,
                manifest,
            );
            match grant {
                Ok(grant) => {
                    if let Err(error) = self.send(&Command::Grant { grant }) {
                        self.fail(&error);
                    }
                }
                Err(error) => self.fail(&error),
            }
        }
    }

    /// No normal audio writer starts until this returns with verified cleanup.
    pub(crate) fn finish(mut self) -> io::Result<()> {
        self.cancel(monotonic_us());
        let result = self.worker.as_mut().map_or(Ok(()), Worker::shutdown);
        self.worker = None;
        self.job = None;
        let removed = std::fs::remove_dir(&self.directory.path);
        result.and(removed)
    }
}

impl Drop for WaitOutput {
    fn drop(&mut self) {
        // Error unwinding cannot leave a writer alive beside a later cycle.
        if let Some(worker) = &mut self.worker {
            let _ = worker.shutdown();
        }
        self.worker = None;
        self.job = None;
        let _ = std::fs::remove_dir(&self.directory.path);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Keep {},
    Prepare {
        id: ScheduledOutputId,
        token: PreparedToken,
        text: String,
        timer: bool,
    },
    Grant {
        grant: ScheduledOutputGrant,
    },
    Cancel {
        id: ScheduledOutputId,
    },
    Stop {},
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Event {
    Prepared {
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
    },
    Started {
        id: ScheduledOutputId,
        at_us: u64,
    },
    Completed {
        id: ScheduledOutputId,
        epoch: u64,
        frames: u64,
        at_us: u64,
    },
    Fenced {
        id: ScheduledOutputId,
        had_audio: bool,
    },
    Failed {
        id: ScheduledOutputId,
    },
}

struct Rendered {
    id: ScheduledOutputId,
    result: Result<(ScheduledManifest, Vec<i16>)>,
}

/// A short, falling two-note reminder tone. It cannot be confused with the
/// rising head-tap listening cue. The device's existing mixer controls volume.
fn tone() -> Vec<i16> {
    let rate = lamp_audio::RENDER_RATE as usize;
    let duration = rate * 120 / 1_000;
    let gap = rate * 40 / 1_000;
    let fade = rate * 15 / 1_000;
    let mut samples = Vec::with_capacity(duration * 2 + gap);
    for (index, hz) in [660.0_f64, 440.0].into_iter().enumerate() {
        if index != 0 {
            samples.resize(samples.len() + gap, 0);
        }
        for n in 0..duration {
            let edge = n.min(duration - 1 - n).min(fade) as f64 / fade as f64;
            let envelope = 0.5 - 0.5 * (std::f64::consts::PI * edge).cos();
            samples.push(
                (3_276.7 * envelope * (std::f64::consts::TAU * hz * n as f64 / rate as f64).sin())
                    .round() as i16,
            );
        }
    }
    samples
}

fn rendered(token: &PreparedToken, words: Vec<i16>) -> Result<(ScheduledManifest, Vec<i16>)> {
    if words.is_empty() || words.len() > crate::say::tts_cache::MOST_FRAMES as usize {
        return Err(io::Error::other("requested reminder line has no bounded PCM").into());
    }
    let mut samples = tone();
    samples.extend(words);
    // No clock zeros, reference padding or arbitrary tail can follow the manifest.
    let mut digest = Sha256::new();
    digest.update(b"lamp-requested-schedule-pcm-v1\0");
    digest.update(serde_json::to_vec(token)?);
    for sample in &samples {
        digest.update(sample.to_le_bytes());
    }
    let manifest = ScheduledManifest::new(digest.finalize().into(), samples.len() as u64)?;
    Ok((manifest, samples))
}

fn renderer() -> io::Result<(mpsc::SyncSender<Command>, mpsc::Receiver<Rendered>)> {
    let (wanted, jobs) = mpsc::sync_channel::<Command>(1);
    let (done, rendered_jobs) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("scheduled-line".into())
        .spawn(move || {
            if let Err(error) =
                crate::worker_scheduling::take(lamp_voice_processes::Scheduling::Ordinary)
            {
                eprintln!(
                    "lamp-voice: scheduled renderer could not take ordinary scheduling: {error}"
                );
                return;
            }
            let cache = crate::say::tts_cache::built_from_environment();
            // Warm the timer's exact fixed line before it is due, without opening audio.
            if let Some(cache) = &cache {
                let _ = cache.samples(crate::language::ring_words(cache.owners(), true));
            }
            while let Ok(Command::Prepare {
                id,
                token,
                text,
                timer,
            }) = jobs.recv()
            {
                let result = (|| {
                    let cache = cache
                        .as_ref()
                        .ok_or_else(|| io::Error::other("scheduled speech is not configured"))?;
                    let words = if timer {
                        crate::language::ring_words(cache.owners(), true).to_owned()
                    } else {
                        crate::ring_clips::words(cache.owners(), &text)
                    };
                    let own = (!timer)
                        .then(|| {
                            crate::ring_clips::Clips::at_dir().own(
                                &token.key.store_id,
                                token.key.id,
                                &words,
                                cache.identity(),
                            )
                        })
                        .flatten();
                    let samples = match own {
                        Some(samples) => samples,
                        None => cache.samples(&words).map_err(io::Error::other)?,
                    };
                    rendered(&token, samples)
                })();
                if done.send(Rendered { id, result }).is_err() {
                    break;
                }
            }
        })?;
    Ok((wanted, rendered_jobs))
}

struct Playing {
    id: ScheduledOutputId,
    manifest: ScheduledManifest,
    samples: Vec<i16>,
    handed: usize,
    begun: bool,
}

/// Only the Linux entry opens hardware. Host tests inject a PCM player below.
#[cfg(target_os = "linux")]
pub fn run_alsa(
    channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    device: &str,
) -> Result<()> {
    run_with(channels, controller, || {
        ScheduledSpeaker::open(device, controller, worker)
    })
}

pub fn run_with(
    channels: WorkerChannels,
    controller: BootId,
    open: impl FnMut() -> lamp_audio::Result<ScheduledSpeaker>,
) -> Result<()> {
    let (render, rendered_jobs) = renderer()?;
    serve(channels, controller, open, render, rendered_jobs)
}

fn serve(
    mut channels: WorkerChannels,
    controller: BootId,
    mut open: impl FnMut() -> lamp_audio::Result<ScheduledSpeaker>,
    render: mpsc::SyncSender<Command>,
    rendered_jobs: mpsc::Receiver<Rendered>,
) -> Result<()> {
    channels.control.send(crate::wire::WorkerEvent::Ready)?;
    let mut speaker: Option<ScheduledSpeaker> = None;
    let mut preparing: Option<ScheduledOutputId> = None;
    let mut playing: Option<Playing> = None;
    let mut pending_grant = None;
    let mut used = 0;
    let mut parent_at = monotonic_us();
    let mut events = VecDeque::new();
    let result = (|| {
        loop {
            let mut drained = false;
            for _ in 0..16 {
                let Some(command) = channels.control.receive::<Command>()? else {
                    drained = true;
                    break;
                };
                parent_at = monotonic_us();
                match command {
                    Command::Stop {} => return Ok(()),
                    Command::Keep {} => {}
                    Command::Prepare {
                        id,
                        token,
                        text,
                        timer,
                    } => {
                        if id.boot() != controller
                            || id.sequence() <= used
                            || preparing.is_some()
                            || playing.is_some()
                            || token.key.validate().is_err()
                            || token.attempt == 0
                            || text.trim().is_empty()
                            || text.len() > 300
                            || text.chars().any(char::is_control)
                        {
                            return Err(io::Error::other(
                                "scheduled prepare identity or bound refused",
                            )
                            .into());
                        }
                        used = id.sequence();
                        render
                            .try_send(Command::Prepare {
                                id,
                                token,
                                text,
                                timer,
                            })
                            .map_err(|_| io::Error::other("scheduled renderer remains busy"))?;
                        preparing = Some(id);
                    }
                    Command::Grant { grant } => {
                        pending_grant = Some(grant);
                    }
                    Command::Cancel { id } => {
                        let mut had_audio = false;
                        let matches = playing.as_ref().is_some_and(|job| job.id == id);
                        if matches {
                            had_audio = playing.as_ref().is_some_and(|job| job.handed > 0);
                            if let Some(pcm) = speaker.as_mut() {
                                pcm.cancel()?;
                            }
                            playing = None;
                            pending_grant = None;
                        }
                        if preparing == Some(id) {
                            preparing = None;
                        }
                        // A stale cancel is only a receipt for that old identity.
                        events.push_back(Event::Fenced { id, had_audio });
                    }
                }
            }
            let at = monotonic_us();
            if at.saturating_sub(parent_at) >= PARENT_LEASE_US {
                return Err(io::Error::other("scheduled parent lease expired").into());
            }
            if drained && playing.is_some() && pending_grant.is_some() && speaker.is_none() {
                speaker = Some(open()?);
                // Device open may be slow. Drain fresh controls before installing
                // a grant or accepting the first PCM; its old lease never grows.
                continue;
            }
            if drained
                && let Some(grant) = pending_grant.take()
                && let Some(job) = playing.as_mut()
            {
                let pcm = speaker
                    .as_mut()
                    .ok_or_else(|| io::Error::other("scheduled speaker missing"))?;
                pcm.install(grant)?;
                if !job.begun {
                    pcm.begin(job.id, job.manifest)?;
                    job.begun = true;
                }
            }
            if !drained
                && playing.as_ref().is_some_and(|job| job.begun)
                && let Some(pcm) = speaker.as_mut()
            {
                // Priority backlog does not suspend the final-boundary lease.
                pcm.poll()?;
            }
            if let Ok(done) = rendered_jobs.try_recv()
                && preparing == Some(done.id)
            {
                preparing = None;
                match done.result {
                    Ok((manifest, samples)) => {
                        playing = Some(Playing {
                            id: done.id,
                            manifest,
                            samples,
                            handed: 0,
                            begun: false,
                        });
                        events.push_back(Event::Prepared {
                            id: done.id,
                            manifest,
                        });
                    }
                    Err(error) => {
                        eprintln!("lamp-voice: requested reminder could not render ({error})");
                        events.push_back(Event::Failed { id: done.id });
                    }
                }
            }
            // Never write while priority controls have not been drained.
            if drained && let Some(job) = playing.as_mut().filter(|job| job.begun) {
                let pcm = speaker.as_mut().expect("begun speaker");
                let progress = if job.handed < job.samples.len() {
                    let end = (job.handed + lamp_audio::RENDER_SAMPLES).min(job.samples.len());
                    let written =
                        pcm.try_write(job.id, job.manifest, &job.samples[job.handed..end])?;
                    if written.frames > 0 && job.handed == 0 {
                        events.push_back(Event::Started {
                            id: job.id,
                            at_us: monotonic_us(),
                        });
                    }
                    job.handed += written.frames;
                    written.progress
                } else {
                    pcm.poll()?
                };
                if let Some(cursor) = progress.final_cursor() {
                    events.push_back(Event::Completed {
                        id: job.id,
                        epoch: cursor.epoch,
                        frames: cursor.frame,
                        at_us: monotonic_us(),
                    });
                    playing = None;
                }
            }
            if events.len() > MOST_EVENTS {
                return Err(io::Error::other("scheduled event bound exceeded").into());
            }
            while let Some(event) = events.front() {
                match channels.control.send(event) {
                    Ok(()) => {
                        events.pop_front();
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) => return Err(error.into()),
                }
            }
            std::thread::sleep(TICK);
        }
    })();
    // Drop discards; it never drains an unqualified or partially played job.
    drop(speaker);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
        time::Instant,
    };

    /// The clock repair does not grant a wider freshness window: the same
    /// first Stop command still fails if the receiver is two seconds ahead.
    #[test]
    fn recording_fixture_rejects_mismatched_clock_after_setup() {
        let directory = SessionDirectory::create().unwrap();
        let controller = new_boot().unwrap();
        let worker = new_boot().unwrap();
        let mut parent =
            WorkerChannels::bind(&directory.path, ROLE, controller, worker, false).unwrap();
        let mut peer =
            WorkerChannels::bind(&directory.path, ROLE, controller, worker, true).unwrap();
        parent.connect(&directory.path, ROLE, false).unwrap();
        peer.connect(&directory.path, ROLE, true).unwrap();
        let sent_at = 10_000_000;
        {
            let _clock =
                crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), sent_at).unwrap();
            parent.control.send(&Command::Stop {}).unwrap();
        }
        let _clock =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), sent_at + 2_000_000)
                .unwrap();
        let error = peer.control.receive::<Command>().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let why = error.to_string();
        assert!(why.contains("sent 2000000 us before now"), "{why}");
        assert!(why.contains("bound 1000000 us"), "{why}");
        assert!(why.contains("same boot true"), "{why}");
    }

    fn token(id: u64) -> PreparedToken {
        PreparedToken {
            key: lamp_schedule::delivery::DeliveryKey {
                store_id: "0123456789abcdef0123456789abcdef".into(),
                id,
                delivery: 1,
            },
            attempt: 1,
            correlation: lamp_schedule::delivery::Correlation {
                consumer_session: "fixture".into(),
                sequence: id,
            },
        }
    }

    struct Fixture {
        dir: SessionDirectory,
        channels: Option<WorkerChannels>,
        worker: Option<thread::JoinHandle<Result<()>>>,
        render: Option<thread::JoinHandle<()>>,
        issuer: ScheduledOutputIssuer,
        frames: Arc<Mutex<Vec<i16>>>,
        opens: Arc<AtomicUsize>,
    }

    impl Fixture {
        fn new(render_delay: Duration) -> Self {
            let dir = SessionDirectory::create().unwrap();
            let controller = new_boot().unwrap();
            let worker_boot = new_boot().unwrap();
            let mut parent =
                WorkerChannels::bind(&dir.path, ROLE, controller, worker_boot, false).unwrap();
            let mut child =
                WorkerChannels::bind(&dir.path, ROLE, controller, worker_boot, true).unwrap();
            parent.connect(&dir.path, ROLE, false).unwrap();
            child.connect(&dir.path, ROLE, true).unwrap();
            let (wanted, jobs) = mpsc::sync_channel(1);
            let (done, rendered_jobs) = mpsc::sync_channel(1);
            let render = thread::spawn(move || {
                while let Ok(Command::Prepare { id, token, .. }) = jobs.recv() {
                    thread::sleep(render_delay);
                    let result =
                        rendered(&token, vec![1_234; lamp_audio::RENDER_RATE as usize / 10]);
                    if done.send(Rendered { id, result }).is_err() {
                        break;
                    }
                }
            });
            let frames = Arc::new(Mutex::new(Vec::new()));
            let opens = Arc::new(AtomicUsize::new(0));
            let saved = Arc::clone(&frames);
            let opened = Arc::clone(&opens);
            let worker = thread::spawn(move || {
                serve(
                    child,
                    controller,
                    move || {
                        opened.fetch_add(1, Ordering::SeqCst);
                        let saved = Arc::clone(&saved);
                        let pcm = lamp_audio::soft_pcm::SoftPcm::real_time(move |samples| {
                            saved.lock().unwrap().extend_from_slice(samples)
                        });
                        ScheduledSpeaker::with_pcm(
                            Box::new(pcm),
                            lamp_audio::soft_pcm::FORMAT,
                            controller,
                            worker_boot,
                        )
                    },
                    wanted,
                    rendered_jobs,
                )
            });
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some(ready) = parent
                    .control
                    .receive::<crate::wire::WorkerEvent>()
                    .unwrap()
                {
                    assert!(matches!(ready, crate::wire::WorkerEvent::Ready));
                    break;
                }
                assert!(Instant::now() < until, "scheduled fixture did not start");
                thread::sleep(TICK);
            }
            Self {
                dir,
                channels: Some(parent),
                worker: Some(worker),
                render: Some(render),
                issuer: ScheduledOutputIssuer::new(controller, worker_boot),
                frames,
                opens,
            }
        }

        fn send(&mut self, command: Command) {
            self.channels
                .as_mut()
                .unwrap()
                .control
                .send(command)
                .unwrap();
        }

        fn event(&mut self) -> Option<Event> {
            self.channels.as_mut().unwrap().control.receive().unwrap()
        }

        fn finish(mut self) {
            self.send(Command::Stop {});
            self.worker.take().unwrap().join().unwrap().unwrap();
            self.render.take().unwrap().join().unwrap();
            self.channels = None;
            std::fs::remove_dir(&self.dir.path).unwrap();
        }
    }

    #[test]
    fn finite_worker_plays_tone_and_line_twice_without_any_input_worker() {
        let mut fixture = Fixture::new(Duration::ZERO);
        for index in 1..=2 {
            let id = fixture.issuer.next_id().unwrap();
            let prepared = monotonic_us();
            fixture.send(Command::Prepare {
                id,
                token: token(index),
                text: "The requested words".into(),
                timer: index == 1,
            });
            let mut manifest = None;
            let mut started = None;
            let until = Instant::now() + Duration::from_secs(3);
            loop {
                fixture.send(Command::Keep {});
                if let Some(manifest) = manifest {
                    let now = MonoTime::from_micros(monotonic_us());
                    let grant = fixture.issuer.grant(now, now, id, manifest).unwrap();
                    fixture.send(Command::Grant { grant });
                }
                if let Some(event) = fixture.event() {
                    match event {
                        Event::Prepared {
                            id: actual,
                            manifest: exact,
                        } => {
                            assert_eq!(actual, id);
                            manifest = Some(exact);
                        }
                        Event::Started { id: actual, at_us } => {
                            assert_eq!(actual, id);
                            assert!(started.replace(at_us).is_none());
                            let onset = at_us - prepared;
                            eprintln!("scheduled host_fixture_prepare_to_first_pcm_us={onset}");
                            assert!(onset < 1_000_000);
                        }
                        Event::Completed {
                            id: actual,
                            frames,
                            at_us,
                            ..
                        } => {
                            assert_eq!(actual, id);
                            assert_eq!(frames, manifest.unwrap().total_frames());
                            assert!(at_us >= started.unwrap());
                            break;
                        }
                        other => panic!("unexpected scheduled event {other:?}"),
                    }
                }
                assert!(Instant::now() < until, "finite reminder did not drain");
                thread::sleep(TICK);
            }
        }
        let (_, expected) = rendered(
            &token(1),
            vec![1_234; lamp_audio::RENDER_RATE as usize / 10],
        )
        .unwrap();
        assert_eq!(
            *fixture.frames.lock().unwrap(),
            [expected.clone(), expected].concat()
        );
        assert_eq!(
            fixture.opens.load(Ordering::SeqCst),
            1,
            "one PCM writer for the closed wait"
        );
        fixture.finish();
    }

    #[test]
    fn cancellation_during_slow_render_never_opens_a_speaker() {
        let mut fixture = Fixture::new(Duration::from_millis(120));
        let id = fixture.issuer.next_id().unwrap();
        fixture.send(Command::Prepare {
            id,
            token: token(1),
            text: "Requested".into(),
            timer: false,
        });
        fixture.send(Command::Cancel { id });
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            fixture.send(Command::Keep {});
            if let Some(event) = fixture.event() {
                assert!(
                    matches!(event, Event::Fenced { id: actual, had_audio: false } if actual == id)
                );
                break;
            }
            assert!(Instant::now() < until);
            thread::sleep(TICK);
        }
        assert_eq!(fixture.opens.load(Ordering::SeqCst), 0);
        assert!(fixture.frames.lock().unwrap().is_empty());
        fixture.finish();
    }

    #[test]
    fn cancellation_after_first_pcm_discards_the_tail_without_completing() {
        let mut fixture = Fixture::new(Duration::ZERO);
        let id = fixture.issuer.next_id().unwrap();
        fixture.send(Command::Prepare {
            id,
            token: token(1),
            text: "Requested".into(),
            timer: true,
        });
        let mut manifest = None;
        let mut cancelled = false;
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            fixture.send(Command::Keep {});
            if !cancelled && let Some(manifest) = manifest {
                let now = MonoTime::from_micros(monotonic_us());
                let grant = fixture.issuer.grant(now, now, id, manifest).unwrap();
                fixture.send(Command::Grant { grant });
            }
            if let Some(event) = fixture.event() {
                match event {
                    Event::Prepared {
                        manifest: exact, ..
                    } => manifest = Some(exact),
                    Event::Started { .. } => {
                        fixture.send(Command::Cancel { id });
                        cancelled = true;
                    }
                    Event::Fenced {
                        id: actual,
                        had_audio,
                    } => {
                        assert_eq!(actual, id);
                        assert!(cancelled && had_audio);
                        break;
                    }
                    other => panic!("cancelled occurrence cannot complete: {other:?}"),
                }
            }
            assert!(Instant::now() < until);
            thread::sleep(TICK);
        }
        let accepted = fixture.frames.lock().unwrap().len() as u64;
        assert!(accepted > 0 && accepted < manifest.unwrap().total_frames());
        fixture.finish();
    }

    #[test]
    fn ordinary_authority_is_not_a_scheduled_speaker_permission() {
        let mut fixture = Fixture::new(Duration::ZERO);
        let at = MonoTime::from_micros(monotonic_us());
        let mut ordinary = lamp_turn_owner::Controller::new(new_boot().unwrap(), at);
        ordinary
            .set_microphone_permission(at, lamp_turn_owner::Permission::Denied)
            .unwrap();
        ordinary
            .set_camera_permission(at, lamp_turn_owner::Permission::Denied)
            .unwrap();
        fixture
            .channels
            .as_mut()
            .unwrap()
            .control
            .send(crate::wire::Control::Authority {
                snapshot: ordinary.snapshot(at).unwrap(),
            })
            .unwrap();
        let error = fixture.worker.take().unwrap().join().unwrap().unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().map(io::Error::kind),
            Some(io::ErrorKind::InvalidData),
            "ordinary authority must be rejected by the scheduled protocol: {error}"
        );
        fixture.render.take().unwrap().join().unwrap();
        assert_eq!(fixture.opens.load(Ordering::SeqCst), 0);
        assert!(fixture.frames.lock().unwrap().is_empty());
        fixture.channels = None;
        std::fs::remove_dir(&fixture.dir.path).unwrap();
    }

    #[test]
    fn tone_is_finite_faded_and_digest_binds_the_exact_delivery() {
        let first = tone();
        assert_eq!(first.len(), lamp_audio::RENDER_RATE as usize * 280 / 1_000);
        assert_eq!(first.first(), Some(&0));
        assert_eq!(first.last(), Some(&0));
        assert!(first.iter().any(|sample| *sample > 1_000));
        let (one, _) = rendered(&token(1), vec![7; 240]).unwrap();
        let (two, _) = rendered(&token(2), vec![7; 240]).unwrap();
        assert_ne!(one.digest(), two.digest());
        assert!(rendered(&token(1), Vec::new()).is_err());
    }

    /// Host parent cost only: real IPC and process-status reads, no rendering,
    /// hardware opening or acoustic timing. Kept explicit on a loaded host.
    #[test]
    #[ignore = "host latency measurement"]
    fn idle_parent_poll_cost() {
        let directory = SessionDirectory::create().unwrap();
        // The peer is an in-process fixture, not the reaped stand-in child.
        // Keep its endpoints apart from the production-owned session folder.
        let fixtures = SessionDirectory::create().unwrap();
        let (worker, mut peer, input) = Worker::cooperative_fixture(&fixtures.path, ROLE);
        let issuer = ScheduledOutputIssuer::new(new_boot().unwrap(), worker.boot);
        let peer = thread::spawn(move || {
            loop {
                match peer.control.receive::<Command>().unwrap() {
                    Some(Command::Stop {}) => {
                        drop(peer);
                        drop(input);
                        break;
                    }
                    Some(Command::Keep {}) | None => thread::sleep(TICK),
                    other => panic!("unexpected idle command {other:?}"),
                }
            }
        });
        let mut output = WaitOutput {
            worker: Some(worker),
            directory,
            issuer,
            job: None,
            last_keep_us: None,
            failed: false,
            last_settled: None,
        };
        let mut samples = Vec::with_capacity(5_000);
        for _ in 0..5_000 {
            let began = Instant::now();
            output.poll(monotonic_us());
            samples.push(began.elapsed().as_micros());
            assert!(!output.failed);
        }
        output.finish().unwrap();
        peer.join().unwrap();
        std::fs::remove_dir(&fixtures.path).unwrap();
        samples.sort_unstable();
        let p99 = samples[samples.len() * 99 / 100];
        eprintln!(
            "scheduled idle_parent_poll_us n={} p50={} p99={p99} max={}",
            samples.len(),
            samples[samples.len() / 2],
            samples.last().unwrap()
        );
        assert!(p99 < 2_000, "parent poll p99 exceeded 2 ms");
    }
}
