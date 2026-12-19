//! Read-only owner presence in each process. This is never erasure authority.
//! All disk work and asks of the eyes (calls on the bus, #10152) run on
//! keep_owner_fresh's single background thread.
use super::*;
use crate::onboarding::{Progress, required_face::Checkpoint};
use pai_msgs::required_face::{self as wire, Authority, Reply, Request};
use std::{
    cell::RefCell,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

const MAX_FILE: usize = 16 * 1024;
const MAX_REPLY: usize = 8192;
thread_local! {
    static OBSERVED: RefCell<Option<([u8; 32], Authority, u64)>> = const { RefCell::new(None) };
}

#[derive(PartialEq)]
struct FileSnapshot {
    bytes: Vec<u8>,
    stamp: (u64, u64, i64, i64, i64, i64),
}
fn stamp(m: &std::fs::Metadata) -> (u64, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn read(path: &Path) -> io::Result<Option<FileSnapshot>> {
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let before = file.metadata()?;
    if !before.is_file() || before.len() > MAX_FILE as u64 {
        return Err(io::Error::other("invalid owner presence file"));
    }
    let mut bytes = Vec::new();
    (&file).take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE || stamp(&before) != stamp(&file.metadata()?) {
        return Err(io::Error::other("owner presence file changed"));
    }
    Ok(Some(FileSnapshot {
        bytes,
        stamp: stamp(&before),
    }))
}

#[derive(PartialEq)]
struct Snapshot {
    progress: FileSnapshot,
    checkpoint: Option<FileSnapshot>,
}
struct Candidate {
    name: String,
    target: Option<[u8; 32]>,
    checkpoint: Option<Box<Checkpoint>>,
}
enum Presence {
    NoFace,
    Candidate(Candidate),
}
impl Snapshot {
    fn read(file: &Path) -> Option<Self> {
        // Same canonical suffix as required_face_flow::checkpoint_path; this
        // read-only reader never creates that directory or a checkpoint.
        let mut name = file.file_name()?.to_os_string();
        name.push(".required-face");
        Some(Self {
            progress: read(file).ok()??,
            checkpoint: read(&file.with_file_name(name).join("checkpoint.json")).ok()?,
        })
    }
    fn owner(&self) -> Option<Presence> {
        let progress: Progress = serde_json::from_slice(&self.progress.bytes).ok()?;
        progress.check().ok()?;
        if progress.walk_v2_face_scrub.is_some() || progress.walk_v2_face_redo {
            return None;
        }
        let bytes = self.checkpoint.as_ref().map(|s| s.bytes.as_slice());
        let Some(owner) = progress.owner else {
            return (progress.walk_v2_face_target.is_none()
                && progress.walk_v2_face_receipt.is_none()
                && bytes.is_none_or(|bytes| {
                    crate::onboarding::reconcile::fresh(bytes)
                        || (crate::onboarding::reconcile::marker(bytes).is_some()
                            && serde_json::from_slice::<Value>(bytes)
                                .is_ok_and(|marker| marker.get("pending").is_none()))
                }))
            .then_some(Presence::NoFace);
        };
        if bytes.is_some_and(|b| crate::onboarding::reconcile::marker(b).is_some()) {
            return None;
        }
        match (progress.walk_v2_face_target, progress.walk_v2_face_receipt) {
            (None, None) => Some(Presence::Candidate(Candidate {
                name: owner,
                target: None,
                checkpoint: None,
            })),
            (Some(target), Some(receipt)) => {
                let checkpoint = bytes
                    .and_then(|bytes| Checkpoint::decode(bytes).ok())
                    .filter(|checkpoint| {
                        checkpoint.binding().target == target
                            && checkpoint.receipt_id() == Some(receipt)
                            && !checkpoint.redo_pending()
                    })
                    .map(Box::new);
                Some(Presence::Candidate(Candidate {
                    name: owner,
                    target: Some(target),
                    checkpoint,
                }))
            }
            _ => None,
        }
    }
}

/// One request to the eyes at `socket` (their address: the bus root), as a
/// call on `eyes/who` (#10152), and their answer as a line, within
/// `deadline`. Until #10152 an `authenticate`d request first checked the
/// socket's peer was `pai-eyes.service` as `pai`; the bus checks only
/// that the private service is one uid's (`pai`), so `authenticate` is
/// kept for what it marks and checks nothing more (`crate::eyes_bus`).
fn exchange(
    socket: &Path,
    request: &[u8],
    authenticate: bool,
    deadline: Duration,
) -> Option<Vec<u8>> {
    let _ = authenticate;
    let asked: Value = serde_json::from_slice(request).ok()?;
    let answer = crate::eyes_bus::ask(socket, &asked, deadline)?;
    let mut bytes = serde_json::to_vec(&answer).ok()?;
    bytes.push(b'\n');
    (bytes.len() <= MAX_REPLY).then_some(bytes)
}

/// Legacy names are presence only, never proof of removal or stable identity.
fn legacy_present(socket: &Path, owner: &str) -> bool {
    names(socket).is_some_and(|names| among(&names, owner))
}
pub(super) fn names(socket: &Path) -> Option<Vec<String>> {
    let bytes = exchange(socket, br#"{"list":true}"#, false, LIST_WITHIN)?;
    let answer: Value = serde_json::from_slice(&bytes).ok()?;
    answer["people"]
        .as_array()?
        .iter()
        .map(|name| name.as_str().map(str::to_owned))
        .collect()
}
pub(super) fn saved_owner(file: &Path) -> Option<String> {
    serde_json::from_slice::<Progress>(&read(file).ok()??.bytes)
        .ok()?
        .owner
}
fn no_older(authority: Authority, revision: u64, old: Authority, old_revision: u64) -> bool {
    authority.privacy_epoch >= old.privacy_epoch
        && authority.reset_generation >= old.reset_generation
        && (authority != old || revision >= old_revision)
}
fn bound_present(socket: &Path, checkpoint: &Checkpoint) -> bool {
    let target = checkpoint.binding().target;
    let Ok(query) = crate::process::new_boot() else {
        return false;
    };
    let Ok(request) = wire::encode_request(&Request::InspectTarget { query, target }) else {
        return false;
    };
    let Some(bytes) = exchange(
        socket,
        &request,
        true,
        crate::onboarding::required_face::driver::RPC_DEADLINE,
    ) else {
        return false;
    };
    let Ok(Reply::TargetState {
        query: echoed,
        target: found,
        authority,
        revision,
        present,
    }) = wire::decode_reply(&bytes)
    else {
        return false;
    };
    let (old, old_revision) = checkpoint.inventory_version();
    if echoed != query || found != target || !no_older(authority, revision, old, old_revision) {
        return false;
    }
    OBSERVED.with(|observed| {
        let mut observed = observed.borrow_mut();
        if observed.as_ref().is_some_and(|(prior, old, rev)| {
            *prior == target && !no_older(authority, revision, *old, *rev)
        }) {
            return false;
        }
        *observed = Some((target, authority, revision));
        present
    })
}

pub(super) fn refresh(file: Option<&Path>, socket: Option<&Path>) {
    // This worker may wait for the short RAM-only lock. A try_lock here can
    // lose the first refresh just because a reply reads the empty cache.
    let revision = OWNER_NOW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .revision;
    let found = (|| {
        let (file, socket) = (file?, socket?);
        let renames = renames_of(file);
        if renames.0 != 0 {
            return None;
        }
        let snapshot = Snapshot::read(file)?;
        let candidate = snapshot.owner()?;
        let Presence::Candidate(Candidate {
            name: owner,
            target,
            checkpoint,
        }) = candidate
        else {
            return (Snapshot::read(file).as_ref() == Some(&snapshot)
                && renames_of(file) == renames)
                .then_some(OwnerCache {
                    name: None,
                    revision,
                    target: None,
                    present: false,
                    absence_known: true,
                });
        };
        let present = match (target, checkpoint.as_ref()) {
            (Some(_), Some(kept)) => bound_present(socket, kept),
            (Some(_), None) => false,
            (None, _) => legacy_present(socket, &owner),
        };
        if Snapshot::read(file).as_ref() != Some(&snapshot) || renames_of(file) != renames {
            return None;
        }
        Some(OwnerCache {
            name: Some(owner),
            revision,
            target,
            present,
            absence_known: false,
        })
    })();
    // No file/socket work under the cache lock; a tool forget wins a race.
    let mut now = OWNER_NOW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if now.revision == revision {
        *now = found.unwrap_or(OwnerCache {
            name: None,
            revision,
            target: None,
            present: false,
            absence_known: false,
        });
    }
}
