//! Authenticated exact-target reconciliation. No mailbox row is a proof.
//!
//! The setup client lends its idle writer exclusively to the existing face
//! worker for one cross-file transaction. Its epoch fences every old runner;
//! no setup job can be accepted until the transaction is acknowledged. The
//! checkpoint's transient marker binds recovery to both exact setup versions.
//! Its final marker has no identity, name, receipt, proof, or setup digest.
use super::{
    Progress, Step,
    required_face::{
        self,
        driver::{Driver, Executor, ResultValue, Task},
        store,
    },
    storage,
};
use lamp_msgs::required_face::{Authority, Reply};
use lamp_turn_owner::BootId;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

const EVERY_US: u64 = 10_000_000;
const MAX_PROGRESS: usize = 16 * 1024;
const MAILBOX_LOCK_WITHIN: std::time::Duration = std::time::Duration::from_millis(500);

pub(super) fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Marker {
    schema: u8,
    erased: BootId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Pending>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    before: [u8; 32],
    after: [u8; 32],
}
pub(crate) fn marker(bytes: &[u8]) -> Option<Marker> {
    let marker: Marker = serde_json::from_slice(bytes).ok()?;
    (marker.schema == 2).then_some(marker)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fresh {
    schema: u8,
    started: BootId,
}
pub(crate) fn fresh(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Fresh>(bytes).is_ok_and(|m| m.schema == 3)
}
pub(crate) fn fresh_marker(token: BootId) -> store::Snapshot {
    let bytes = serde_json::to_vec(&Fresh {
        schema: 3,
        started: token,
    })
    .expect("bounded marker");
    store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }
}
#[derive(Clone, Debug)]
pub struct Activate {
    pub(super) progress: PathBuf,
    pub(super) before: Progress,
    pub(super) expected: store::Digest,
    pub(super) next: store::Snapshot,
}
pub(crate) fn activate(path: &Path, request: &Activate) -> io::Result<()> {
    let (_, progress) = load_progress(&request.progress)?;
    if progress != request.before
        || !progress.walk_v2_face_redo
        || progress.walk_v2_face_scrub.is_some()
        || progress.walk_v2_face_receipt.is_some()
        || progress.walk_v2_face_target.is_some()
    {
        return Err(io::Error::other("fresh setup changed"));
    }
    let checkpoint = store::load(path)?.ok_or_else(|| io::Error::other("erased marker missing"))?;
    if checkpoint.digest != request.expected
        || !erased(&checkpoint.bytes)
        || !fresh(&request.next.bytes)
    {
        return Err(io::Error::other("fresh setup marker conflict"));
    }
    replace(
        path,
        request.expected,
        &request.next.bytes,
        store::MAX_BYTES,
    )
}

pub(crate) fn final_marker(token: BootId) -> store::Snapshot {
    let bytes = serde_json::to_vec(&Marker {
        schema: 2,
        erased: token,
        pending: None,
    })
    .expect("bounded marker");
    store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }
}
pub(crate) fn erased(bytes: &[u8]) -> bool {
    marker(bytes).is_some_and(|m| m.pending.is_none())
}

pub(super) fn cleared(mut progress: Progress, token: Option<BootId>) -> io::Result<Progress> {
    progress.owner = None;
    progress.face_again_names.clear();
    progress.walk_v2_face_receipt = None;
    progress.walk_v2_face_target = None;
    progress.walk_v2_name_decided = false;
    progress.walk_v2_face_redo = false;
    progress.walk_v2_face_existing_required = false;
    progress.walk_v2_legacy_who = None;
    progress.steps.remove(Step::WhoYouAre.name());
    progress.walk_v2_paused = true;
    progress.walk_v2_face_scrub = token;
    progress.walk_v2_evidence_generation = progress
        .walk_v2_evidence_generation
        .checked_add(1)
        .ok_or_else(|| io::Error::other("setup generation exhausted"))?;
    progress.check()?;
    Ok(progress)
}
fn is_cleared(p: &Progress, token: BootId) -> bool {
    p.walk_v2_face_scrub == Some(token)
        && p.walk_v2_paused
        && p.owner.is_none()
        && p.face_again_names.is_empty()
        && p.walk_v2_face_target.is_none()
        && p.walk_v2_face_receipt.is_none()
        && !p.walk_v2_name_decided
        && !p.steps.contains_key(Step::WhoYouAre.name())
        && p.walk_v2_legacy_who.is_none()
}

#[derive(Clone, Debug)]
pub struct Scrub {
    pub(super) progress: PathBuf,
    pub(super) checkpoint: store::Digest,
    pub(super) before: Progress,
    pub(super) token: BootId,
    pub(super) target: Option<[u8; 32]>,
}

fn load_progress(path: &Path) -> io::Result<(store::Snapshot, Progress)> {
    let snapshot = lamp_ipc::private_store::load(path, MAX_PROGRESS)?
        .ok_or_else(|| io::Error::other("setup missing"))?;
    let progress: Progress = serde_json::from_slice(&snapshot.bytes).map_err(io::Error::other)?;
    progress.check()?;
    Ok((snapshot, progress))
}
fn replace(path: &Path, expected: store::Digest, bytes: &[u8], max: usize) -> io::Result<()> {
    match lamp_ipc::private_store::replace_fenced(
        path,
        store::Expected::Digest(expected),
        bytes,
        max,
        || Some(()),
    ) {
        store::WriteOutcome::Durable(actual) if actual == digest(bytes) => Ok(()),
        _ => Err(io::Error::other("privacy replacement not durable")),
    }
}

/// Only the face worker invokes this, with the setup writer lease held. A
/// failure never rolls old private bytes back and never releases that lease.
pub(crate) fn scrub(path: &Path, request: &Scrub) -> io::Result<Progress> {
    scrub_with(path, request, |_| Ok(()))
}
pub(super) fn scrub_with(
    path: &Path,
    request: &Scrub,
    mut boundary: impl FnMut(u8) -> io::Result<()>,
) -> io::Result<Progress> {
    let _mailbox = mailbox_guard(&request.progress)?;
    let mut checkpoint =
        store::load(path)?.ok_or_else(|| io::Error::other("checkpoint missing"))?;
    if checkpoint.digest != request.checkpoint {
        return Err(io::Error::other("checkpoint changed"));
    }
    let (mut disk, mut progress) = load_progress(&request.progress)?;
    if progress != request.before {
        return Err(io::Error::other("setup changed"));
    }
    let mut mark = if let Some(mark) = marker(&checkpoint.bytes) {
        mark
    } else {
        let target = request
            .target
            .ok_or_else(|| io::Error::other("missing exact target"))?;
        let old = required_face::Checkpoint::decode(&checkpoint.bytes)
            .map_err(|_| io::Error::other("checkpoint invalid"))?;
        if old.binding().target != target
            || (progress.walk_v2_face_target.is_some()
                && (progress.walk_v2_face_target != Some(target)
                    || progress.walk_v2_face_receipt != old.receipt_id()))
        {
            return Err(io::Error::other("checkpoint binding changed"));
        }
        let after = cleared(progress.clone(), Some(request.token))?;
        let bytes = serde_json::to_vec(&after).map_err(io::Error::other)?;
        // Legacy copies are removed before their identifying binding is retired.
        // A partial/unbound copy cannot be attributed safely and blocks cleanup.
        cleanup_setup_copies(&request.progress, &progress, target)?;
        store::cleanup_private_copies(path, target)?;
        boundary(0)?;
        let mark = Marker {
            schema: 2,
            erased: request.token,
            pending: Some(Pending {
                before: disk.digest,
                after: digest(&bytes),
            }),
        };
        let bytes = serde_json::to_vec(&mark).map_err(io::Error::other)?;
        replace(path, checkpoint.digest, &bytes, store::MAX_BYTES)?;
        checkpoint = store::Snapshot {
            digest: digest(&bytes),
            bytes,
        };
        boundary(1)?;
        mark
    };
    if mark.erased != request.token {
        return Err(io::Error::other("scrub token changed"));
    }
    if let Some(pending) = &mark.pending {
        if disk.digest == pending.before {
            // The old setup is still exactly hash-bound. Repeat cleanup under
            // the producer lock: an older writer may have appended after an
            // interrupted attempt installed this marker but before progress.
            if let Some(target) = progress.walk_v2_face_target.or(request.target) {
                cleanup_setup_copies(&request.progress, &progress, target)?;
            } else {
                require_no_unattributed_mailbox(&request.progress)?;
            }
            progress = cleared(progress, Some(mark.erased))?;
            let bytes = serde_json::to_vec(&progress).map_err(io::Error::other)?;
            if digest(&bytes) != pending.after {
                return Err(io::Error::other("setup cleanup mismatch"));
            }
            replace(&request.progress, disk.digest, &bytes, MAX_PROGRESS)?;
            disk = store::Snapshot {
                digest: digest(&bytes),
                bytes,
            };
            boundary(2)?;
        } else if disk.digest != pending.after || !is_cleared(&progress, mark.erased) {
            return Err(io::Error::other("setup recovery conflict"));
        } else {
            // No old target remains to attribute a legacy interrupted writer's
            // private row. Refuse completion instead of guessing another person.
            require_no_unattributed_mailbox(&request.progress)?;
        }
        lamp_ipc::private_store::cleanup_temps(path)
            .map_err(|_| io::Error::other("checkpoint temp cleanup"))?;
        lamp_ipc::private_store::cleanup_temps(&request.progress)
            .map_err(|_| io::Error::other("setup temp cleanup"))?;
        boundary(3)?;
        mark.pending = None;
        let bytes = serde_json::to_vec(&mark).map_err(io::Error::other)?;
        replace(path, checkpoint.digest, &bytes, store::MAX_BYTES)?;
        boundary(4)?;
    }
    lamp_ipc::private_store::cleanup_temps(path)
        .map_err(|_| io::Error::other("checkpoint temp cleanup"))?;
    if progress.walk_v2_face_scrub == Some(mark.erased) {
        if !is_cleared(&progress, mark.erased) {
            return Err(io::Error::other("setup is not cleared"));
        }
        progress.walk_v2_face_scrub = None;
        let bytes = serde_json::to_vec(&progress).map_err(io::Error::other)?;
        replace(&request.progress, disk.digest, &bytes, MAX_PROGRESS)?;
        boundary(5)?;
    } else if progress.walk_v2_face_scrub.is_some()
        || progress.walk_v2_face_target.is_some()
        || progress.walk_v2_face_receipt.is_some()
        || progress.owner.is_some()
    {
        return Err(io::Error::other("erased marker setup conflict"));
    }
    lamp_ipc::private_store::cleanup_temps(&request.progress)
        .map_err(|_| io::Error::other("setup temp cleanup"))?;
    Ok(progress)
}

#[derive(Debug)]
pub struct Scrubbed {
    pub(super) progress: Progress,
    pub(super) target: Option<[u8; 32]>,
}

#[cfg_attr(test, derive(Debug))]
struct Ticket {
    progress: Progress,
    epoch: u64,
    generation: (BootId, u64),
    checkpoint: store::Digest,
    target: [u8; 32],
    query: BootId,
    inventory: (Authority, u64),
    owner_revision: u64,
}
#[cfg_attr(test, derive(Debug))]
enum Flight {
    Inspect(Ticket),
    Scrub {
        token: BootId,
        epoch: u64,
    },
    Activate {
        token: BootId,
        epoch: u64,
        before: Progress,
        next: store::Snapshot,
        boot: BootId,
    },
    Apply {
        activation: Option<(store::Snapshot, BootId)>,
        target: Option<[u8; 32]>,
        token: BootId,
        epoch: u64,
        result: Result<Progress, ()>,
    },
    Failed,
}
#[derive(Default)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Maintenance {
    flight: Option<Flight>,
    next_us: u64,
    serial: u64,
    observed: Option<(Authority, u64)>,
    recovered: bool,
}
impl Maintenance {
    pub(crate) fn settled(&self) -> bool {
        self.recovered && self.flight.is_none()
    }
    pub(crate) fn poll<E: Executor>(
        &mut self,
        driver: &mut Driver<E>,
        storage: &storage::Client,
        committed: &Progress,
        desired: &Progress,
        now_us: u64,
    ) {
        if self.flight.as_ref().is_some_and(|flight| {
            matches!(flight,
            Flight::Inspect(ticket) if ticket.generation != driver.maintenance_generation())
        }) {
            self.flight = None;
        }
        let Ok(snapshot) = storage.snapshot() else {
            return;
        };
        if let Some(completion) = driver.maintenance_result() {
            match (self.flight.take(), completion.result) {
                (
                    Some(Flight::Inspect(ticket)),
                    ResultValue::Inspected(Ok(Reply::TargetState {
                        query,
                        target,
                        authority,
                        revision,
                        present,
                    })),
                ) => {
                    let current = driver.maintenance_snapshot().map(|s| s.digest);
                    let authority_ok = driver.authority().is_none_or(|old| {
                        authority.privacy_epoch >= old.privacy_epoch
                            && authority.reset_generation >= old.reset_generation
                    }) && self.observed.is_none_or(|(old, rev)| {
                        authority.privacy_epoch >= old.privacy_epoch
                            && authority.reset_generation >= old.reset_generation
                            && (authority != old || revision >= rev)
                    });
                    let (stored, stored_revision) = ticket.inventory;
                    let inventory_ok = authority.privacy_epoch >= stored.privacy_epoch
                        && authority.reset_generation >= stored.reset_generation
                        && (authority != stored || revision >= stored_revision);
                    if query == ticket.query
                        && target == ticket.target
                        && authority_ok
                        && inventory_ok
                    {
                        self.observed = Some((authority, revision));
                        if ticket.progress == *committed
                            && committed == desired
                            && snapshot.epoch == ticket.epoch
                            && snapshot.progress.as_ref() == Some(committed)
                            && current == Some(ticket.checkpoint)
                            && driver.maintenance_generation() == ticket.generation
                            && crate::known_faces::owner_revision() == Some(ticket.owner_revision)
                        {
                            if present {
                                let _ = crate::known_faces::publish_owner_present(
                                    ticket.progress.owner.as_deref(),
                                    ticket.owner_revision,
                                    Some(ticket.target),
                                );
                            } else {
                                self.begin(
                                    driver,
                                    storage,
                                    ticket.progress,
                                    ticket.checkpoint,
                                    ticket.query,
                                    Some(target),
                                );
                            }
                        }
                    }
                }
                (Some(Flight::Scrub { token, epoch }), ResultValue::Scrubbed(result)) => {
                    let target = result.as_ref().ok().and_then(|done| done.target);
                    self.flight = Some(Flight::Apply {
                        activation: None,
                        target,
                        token,
                        epoch,
                        result: result.map(|done| done.progress),
                    });
                }
                (
                    Some(Flight::Activate {
                        token,
                        epoch,
                        before,
                        next,
                        boot,
                    }),
                    ResultValue::Activated(result),
                ) => {
                    self.flight = Some(Flight::Apply {
                        token,
                        epoch,
                        result: result.map(|()| before),
                        activation: Some((next, boot)),
                        target: None,
                    });
                }
                (
                    Some(
                        Flight::Scrub { .. }
                        | Flight::Activate { .. }
                        | Flight::Apply { .. }
                        | Flight::Failed,
                    ),
                    _,
                ) => self.flight = Some(Flight::Failed),
                _ => {}
            }
        }
        if let Some(Flight::Apply {
            activation,
            target,
            token,
            epoch,
            result,
        }) = &self.flight
        {
            match storage.finish_face_scrub(
                *token,
                *epoch,
                result.clone(),
                *target,
                activation.is_none(),
            ) {
                Ok(()) => {
                    if let Some((next, boot)) = activation {
                        driver.activation_completed(next.clone(), *boot);
                    } else {
                        driver.scrub_completed(*token);
                    }
                    self.flight = None;
                    self.recovered = true;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(_) => {
                    self.flight = Some(Flight::Failed);
                    return;
                }
            }
        }
        if self.flight.is_some() {
            return;
        }
        let Some(checkpoint) = driver.maintenance_snapshot() else {
            return;
        };
        if let Some(mark) = marker(&checkpoint.bytes) {
            if !self.recovered && snapshot.ready && !snapshot.busy && committed == desired {
                self.begin(
                    driver,
                    storage,
                    committed.clone(),
                    checkpoint.digest,
                    mark.erased,
                    None,
                );
            }
            return;
        }
        if now_us < self.next_us
            || !snapshot.ready
            || snapshot.busy
            || committed != desired
            || snapshot.progress.as_ref() != Some(committed)
            || committed.walk_v2_face_redo
            || committed.walk_v2_face_scrub.is_some()
        {
            return;
        }
        let Ok(kept) = required_face::Checkpoint::decode(&checkpoint.bytes) else {
            return;
        };
        let target = kept.binding().target;
        if committed.walk_id.is_none()
            || committed.walk_v2_evidence_generation == 0
            || (committed.walk_v2_face_receipt.is_some() && committed.walk_v2_face_target.is_none())
            || (committed.walk_v2_face_target.is_some()
                && (committed.walk_v2_face_target != Some(target)
                    || committed.walk_v2_face_receipt != kept.receipt_id()))
        {
            return;
        }
        self.serial = match self.serial.checked_add(1) {
            Some(n) => n,
            None => return,
        };
        let mut seed = driver.voice_boot().bytes().to_vec();
        seed.extend_from_slice(&self.serial.to_le_bytes());
        let Ok(query) = BootId::new(digest(&seed)[..16].try_into().expect("fixed query length"))
        else {
            return;
        };
        let ticket = Ticket {
            progress: committed.clone(),
            epoch: snapshot.epoch,
            generation: driver.maintenance_generation(),
            checkpoint: checkpoint.digest,
            target,
            query,
            inventory: kept.inventory_version(),
            owner_revision: match crate::known_faces::owner_revision() {
                Some(n) => n,
                None => return,
            },
        };
        if driver
            .maintenance_submit(Task::Inspect {
                query,
                target,
                expected: ticket.checkpoint,
            })
            .is_ok()
        {
            self.flight = Some(Flight::Inspect(ticket));
            self.next_us = now_us.saturating_add(EVERY_US);
        }
    }
    pub(crate) fn activate<E: Executor>(
        &mut self,
        driver: &mut Driver<E>,
        storage: &storage::Client,
        before: &Progress,
        boot: BootId,
    ) {
        if !self.settled() {
            return;
        }
        let Ok(request) =
            driver.activation_task(boot, storage.progress_path().to_owned(), before.clone())
        else {
            return;
        };
        let Ok(Some(epoch)) = storage.begin_face_scrub(before, boot, None) else {
            return;
        };
        let next = request.next.clone();
        self.flight = if driver.maintenance_submit(Task::Activate(request)).is_ok() {
            Some(Flight::Activate {
                token: boot,
                epoch,
                before: before.clone(),
                next,
                boot,
            })
        } else {
            Some(Flight::Failed)
        };
    }
    fn begin<E: Executor>(
        &mut self,
        driver: &mut Driver<E>,
        storage: &storage::Client,
        before: Progress,
        checkpoint: store::Digest,
        token: BootId,
        target: Option<[u8; 32]>,
    ) {
        let Ok(Some(epoch)) = storage.begin_face_scrub(&before, token, target) else {
            return;
        };
        driver.privacy_hold();
        crate::known_faces::owner_forgotten();
        let task = Scrub {
            progress: storage.progress_path().to_owned(),
            checkpoint,
            before,
            token,
            target,
        };
        self.flight = if driver.maintenance_submit(Task::Scrub(task)).is_ok() {
            Some(Flight::Scrub { token, epoch })
        } else {
            Some(Flight::Failed)
        };
    }
}

/// The v2 producer and the scrub transaction share this append/replace lock.
/// It is held only on existing blocking I/O workers, never on the voice loop.
/// Contention has a finite budget; a timeout never permits an unlocked append.
pub(super) fn mailbox_guard(progress: &Path) -> io::Result<std::fs::File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let path = progress.with_extension("mailbox-lock");
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o7077 != 0
    {
        return Err(io::Error::other("mailbox lock invalid"));
    }
    let deadline = std::time::Instant::now() + MAILBOX_LOCK_WITHIN;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mailbox lock deadline",
            ));
        }
        match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => break,
            Err(error) => {
                let error = io::Error::from(error);
                if error.kind() != io::ErrorKind::WouldBlock {
                    return Err(error);
                }
                std::thread::park_timeout(remaining.min(std::time::Duration::from_millis(5)));
            }
        }
    }
    Ok(file)
}

/// Remove only the exact setup target's attributed rows. Unrelated rows keep
/// their original bytes/order; matching display names alone are never enough.
pub(super) fn filter_mailbox(lines: &str, target: [u8; 32]) -> io::Result<String> {
    let mut retained = String::new();
    for line in lines.split_inclusive('\n') {
        if line.trim().is_empty() {
            retained.push_str(line);
            continue;
        }
        let remove = serde_json::from_str::<serde_json::Value>(line)
            .map_err(io::Error::other)
            .and_then(|row| {
                let bound = row
                    .get("face_target")
                    .map(|v| serde_json::from_value::<[u8; 32]>(v.clone()))
                    .transpose()
                    .map_err(|_| io::Error::other("invalid mailbox target"))?;
                let forget = row
                    .get("required_face_forgotten")
                    .map(|v| serde_json::from_value::<super::forget::Effect>(v.clone()))
                    .transpose()
                    .map_err(|_| io::Error::other("invalid mailbox forget"))?;
                // Stable attribution wins over names, even for stale rows. A
                // conflicting pair cannot safely be assigned to either target.
                if let Some(bound) = bound {
                    if forget.as_ref().is_some_and(|effect| !effect.targets(bound)) {
                        return Err(io::Error::other("conflicting mailbox targets"));
                    }
                    return Ok(bound == target);
                }
                if let Some(forget) = forget {
                    return Ok(forget.targets(target));
                }
                // A delayed legacy producer may have captured an older alias.
                // Neither a different current name nor an anonymous current
                // checkpoint proves that this identity belongs to somebody else.
                require_no_unattributed_row(&row)?;
                Ok(false)
            })?;
        if !remove {
            retained.push_str(line);
        }
    }
    Ok(retained)
}
fn cleanup_setup_copies(
    progress_path: &Path,
    progress: &Progress,
    target: [u8; 32],
) -> io::Result<()> {
    let next = progress_path.with_extension("storage-next");
    if let Some(copy) = lamp_ipc::private_store::load(&next, MAX_PROGRESS)? {
        let candidate: Progress = serde_json::from_slice(&copy.bytes).map_err(io::Error::other)?;
        candidate.check()?;
        if candidate.walk_id != progress.walk_id
            || candidate.walk_v2_face_target != Some(target)
            || candidate.walk_v2_face_receipt != progress.walk_v2_face_receipt
        {
            return Err(io::Error::other("unattributed setup temporary"));
        }
        // Retire an attributable copy through the same checked CAS writer;
        // retaining a non-identifying marker avoids an unsafe path unlink.
        replace(&next, copy.digest, b"{}", MAX_PROGRESS)?;
        store::remove_snapshot(&next, digest(b"{}"))?;
    }
    for path in [
        super::mailbox_of(progress_path),
        super::mailbox_of(progress_path).with_extension("storage-taking"),
    ] {
        let Some(copy) = lamp_ipc::private_store::load(&path, MAX_PROGRESS)? else {
            continue;
        };
        let lines = std::str::from_utf8(&copy.bytes).map_err(io::Error::other)?;
        let filtered = filter_mailbox(lines, target)?;
        if filtered != lines {
            let bytes = if filtered.is_empty() {
                b"\n".as_slice()
            } else {
                filtered.as_bytes()
            };
            replace(&path, copy.digest, bytes, MAX_PROGRESS)?;
            lamp_ipc::private_store::cleanup_temps(&path)
                .map_err(|_| io::Error::other("mailbox temporary cleanup"))?;
        }
    }
    lamp_ipc::private_store::cleanup_temps(&next)
        .map_err(|_| io::Error::other("setup temporary cleanup"))?;
    Ok(())
}

fn require_no_unattributed_mailbox(progress: &Path) -> io::Result<()> {
    for path in [
        super::mailbox_of(progress),
        super::mailbox_of(progress).with_extension("storage-taking"),
    ] {
        let Some(copy) = lamp_ipc::private_store::load(&path, MAX_PROGRESS)? else {
            continue;
        };
        let lines = std::str::from_utf8(&copy.bytes).map_err(io::Error::other)?;
        require_no_unattributed_lines(lines)?;
    }
    Ok(())
}

pub(super) fn require_no_unattributed_lines(lines: &str) -> io::Result<()> {
    for line in lines.lines().filter(|line| !line.trim().is_empty()) {
        let row: serde_json::Value = serde_json::from_str(line).map_err(io::Error::other)?;
        require_no_unattributed_row(&row)?;
    }
    Ok(())
}

fn require_no_unattributed_row(row: &serde_json::Value) -> io::Result<()> {
    if [
        "face_target",
        "face_receipt",
        "required_face_forgotten",
        "owner_linked",
        "owner_renamed",
        "face_forgotten",
    ]
    .iter()
    .any(|key| row.get(key).is_some())
    {
        return Err(io::Error::other("unattributed mailbox identity"));
    }
    Ok(())
}

#[cfg(test)]
mod mailbox_deadline_tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use std::{
        sync::mpsc,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn mailbox_lock_contention_has_a_half_second_deadline() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("mailbox-deadline-{}-{suffix}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let progress = root.join("progress.json");
        let mut samples = Vec::new();
        for _ in 0..25 {
            let begin = Instant::now();
            drop(mailbox_guard(&progress).unwrap());
            samples.push(begin.elapsed().as_micros());
        }
        let first = samples[0];
        samples.sort_unstable();
        eprintln!(
            "mailbox lock uncontended samples=25 first_us={first} p95_us={} max_us={}",
            samples[23], samples[24]
        );
        let held = mailbox_guard(&progress).unwrap();
        let path = progress.clone();
        let (send, receive) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let begin = Instant::now();
            let result = mailbox_guard(&path).map(drop).map_err(|e| e.kind());
            send.send((begin.elapsed(), result)).unwrap();
        });
        // Always release and join, including against the old indefinitely
        // blocking implementation, so the red regression cannot hang the suite.
        let observed = receive.recv_timeout(Duration::from_secs(2));
        drop(held);
        worker.join().unwrap();
        drop(mailbox_guard(&progress).unwrap());
        std::fs::remove_dir_all(root).unwrap();
        let (elapsed, result) =
            observed.expect("mailbox acquisition remained blocked beyond its deadline");
        assert_eq!(result, Err(io::ErrorKind::TimedOut));
        eprintln!(
            "mailbox lock contention configured_ms=500 elapsed_us={}",
            elapsed.as_micros()
        );
        assert!(
            elapsed < Duration::from_millis(1500),
            "timeout was not bounded: {elapsed:?}"
        );
    }
}
