//! The settings writer refreshed from the running lamp-update (#3689, item
//! 1; docs/updates.md, "The settings writer refreshed"): the round asks,
//! and `lamp-update writer-refresh`, run as root by the writer's one-shot
//! unit (crate::writer_unit), does it.
//!
//! The round holds the records' lock for its whole run, and waits while the
//! unit runs, so the unit's program cannot take that lock itself. The round
//! hands its check over instead: under its lock, it asks
//! [`crate::writer_ready::ready`] and writes a request naming the build of
//! lamp-update it found ready ([`ask`]). The unit's program acts only on a
//! fresh request naming its own bytes ([`refresh`]). Run by hand, with no
//! round at work, it takes the lock itself and asks `ready` under it.
//!
//! The copy is placed by [`crate::fixed_copy::place`], with the copy it
//! replaces kept at [`PREV`]. A new writer is proved by its own `back`: the
//! fallback's timer runs it every 2 min, and each run that ends well is
//! noted ([`note_back`]). Once one has run since the refresh, the round asks
//! the unit to remove [`PREV`] ([`Op::Proven`]). Until then no switch of
//! lamp-update's own begins, since that `back` is its only way back
//! ([`unproven`]). A new writer whose `back` fails is put back: [`PREV`]
//! renamed over it ([`Op::PutBack`]), and that build never asked to be the
//! writer again. One whose first `apply` fails (after that apply's own
//! undo, which it made) is put back the same way ([`Op::PutBackForApply`]),
//! but the failure is the build's, refused for good, and the writer may be
//! asked again (#5539).
use crate::{
    fixed_copy::{self, Placed},
    manifest::sha256_hex,
    own::BACK,
    records::{Lock, Records, sync_parent, write_whole},
    writer_ready,
};
use serde::{Deserialize, Serialize};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

/// The bytes of the lamp-update that runs, from which a round refreshes the
/// writer: shared, and shown by their SHA-256 only.
#[derive(Clone)]
pub struct Running(Arc<[u8]>);

impl Running {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes.into())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Running {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Running({})", sha256_hex(&self.0))
    }
}

/// Where the copy the refresh replaces is kept.
pub const PREV: &str = "/usr/local/lib/lampos/lamp-update-back.prev";
/// The round's request, in the records.
pub const REQUEST: &str = "writer-refresh.request";
/// What the last refresh did, in the records.
pub const DONE: &str = "writer-refresh.done";
/// The fallback's unit, which runs the writer's `back`.
pub const BACK_UNIT: &str = "lamp-update-back.service";
/// The writer's last `back` that ended well, in the records.
pub const BACK_OK: &str = "writer-back.ok";
/// How long a request stands: longer than the unit's own bound (120 s), and
/// short enough that one left by a round that stopped is not acted on later.
pub const FRESH: Duration = Duration::from_secs(5 * 60);

/// The round's request: the build of lamp-update that asked, and what for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The SHA-256 of the running lamp-update's bytes.
    pub build: String,
    pub at_unix_ms: u64,
    #[serde(default)]
    pub op: Op,
}

/// What the writer's unit is asked to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Op {
    /// The running lamp-update put at the writer's path, the copy there
    /// kept at [`PREV`].
    #[default]
    Refresh,
    /// The new writer's own `back` failed: [`PREV`] renamed back over it,
    /// and its build put back for good.
    PutBack,
    /// The new writer's first `apply` failed: [`PREV`] renamed back over
    /// it, and its build not put back, since the failure is the build's
    /// (#5539). Only the lamp-update that asked runs it: the unit's program
    /// acts on a request naming its own bytes alone.
    PutBackForApply,
    /// The new writer proved itself: [`PREV`] removed.
    Proven,
    /// The build's own lampos SDK written at [`crate::sdk_tree::DIR`] when it is not exactly there (#7415).
    /// A round's sandbox cannot write `/usr/local/lib/lampos`, and before this only the Hermes one-shot wrote
    /// the SDK, so a lamp without that one-shot kept the first SDK it got. The writer itself is left as it
    /// is, and no [`DONE`] record is written ([`sdk_write`]).
    Sdk,
}

/// What a refresh did, kept in the records for the round and a person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    /// The SHA-256 of the copy now at the writer's path.
    pub build: String,
    /// The one it replaced, none when there was none or it was already this.
    #[serde(default)]
    pub before: Option<String>,
    /// The writer's folder was synced after the rename.
    pub synced: bool,
    pub at_unix_ms: u64,
    /// Its `back` has ended well since: [`PREV`] is removed.
    #[serde(default)]
    pub proven: bool,
    /// A build of lamp-update put back as the writer: never asked to be it
    /// again, when [`Done::for_good`].
    #[serde(default)]
    pub put_back: Option<String>,
    /// `put_back` is for good (#5539). A record from before #5539 has none:
    /// it named a writer put back only for a failed first apply the same
    /// way, so its build is asked once more, and the refresh that asks it
    /// keeps it put back, now for good.
    #[serde(default)]
    pub for_good: bool,
}

/// A writer's `back` that ended well, noted by that `back` itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackOk {
    /// The SHA-256 of the writer that ran.
    pub build: String,
    pub at_unix_ms: u64,
}

/// The round's side, under its lock `held`: whether the writer is to be
/// refreshed from `running`, the running lamp-update's bytes. Ok(false)
/// when the writer already holds them. Otherwise `ready` is asked, and when
/// it answers yes a request is written for the unit's program and Ok(true)
/// returned. Why not, when not.
pub fn ask(root: &Path, held: &Lock, running: &[u8], now_unix_ms: u64) -> Result<bool, String> {
    // A build put back as the writer for good is not asked again.
    let build = sha256_hex(running);
    if put_back_for_good(held.folder(), &build) {
        return Ok(false);
    }
    // A lamp with no writer at all (installed before #1680) is not given
    // one: that is `install`'s.
    match fs::read(on_root(root, BACK)) {
        Ok(there) if there == running => return Ok(false),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("{BACK}: {error}")),
    }
    writer_ready::ready(root, held, running)?;
    request(held, running, Op::Refresh, now_unix_ms)?;
    Ok(true)
}

/// Whether the writer under `root` is `running`, the lamp-update that runs: the case of [`ask`]'s Ok(false)
/// in which a round asks for the build's SDK ([`Op::Sdk`], #7415). A lamp with no writer, or one put back
/// for good, is not asked.
pub fn holds(root: &Path, running: &[u8]) -> bool {
    fs::read(on_root(root, BACK)).is_ok_and(|there| there == running)
}

/// Whether the build `build` of lamp-update was put back as the writer for
/// good: its own `back` failed, or it was asked once more after a record
/// from before #5539 named it (crate::writer_swap, [`Done::for_good`]).
pub fn put_back_for_good(records: &Path, build: &str) -> bool {
    done(records).is_some_and(|done| done.for_good && done.put_back.as_deref() == Some(build))
}

/// The round's request for `op`, under its lock `held`, from `running`.
pub fn request(held: &Lock, running: &[u8], op: Op, now_unix_ms: u64) -> Result<(), String> {
    let request = Request {
        build: sha256_hex(running),
        at_unix_ms: now_unix_ms,
        op,
    };
    let bytes = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
    write_whole(&held.folder().join(REQUEST), &bytes, 0o600)
        .map_err(|error| format!("{REQUEST}: {error}"))
}

/// Whether a round is at work: it holds the records' lock. Probed on the
/// lock file as it is, never made (Reviewer 1 on #11618): no folder or file
/// is created, and a lock that happens to be free is let go at once.
fn round_at_work(records: &Path) -> bool {
    fs::File::open(records.join("lock")).is_ok_and(|file| {
        rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err()
    })
}

/// The ops [`judge`] runs before the product's migration: a refreshed
/// writer proved, or put back after its `back` failed.
fn a_judgement(op: Op) -> bool {
    matches!(op, Op::Proven | Op::PutBack)
}

/// Whether a round at work asked the writer's unit only to judge a
/// refreshed writer ([`a_judgement`]): main's `waits_for_product` lets
/// `writer-refresh` through to [`judge`] then, and only then, before the
/// product's migration. An early no; [`judge`] decides again.
pub fn judgement_asked(records: &Path) -> bool {
    round_at_work(records)
        && fs::read(records.join(REQUEST))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Request>(&bytes).ok())
            .is_some_and(|request| a_judgement(request.op))
}

/// The writer's unit before the product's migration: a round's judgement
/// alone, never a refresh or the SDK. An old-OS round asks it (#11603), and
/// without it a writer refreshed while the new OS ran, then returned, stays
/// unproven, and the updater's own switch waits on it (Bench M2's guest,
/// #9961 c7855843715). Everything is decided here, under the round's lock,
/// from the request as it is now (Reviewers 4 and 1 on #11618): no round at
/// work, or a request that is not fresh, names other bytes, or asks anything
/// else, is refused, and its [`REQUEST`] left for the round.
pub fn judge(
    root: &Path,
    records: &Path,
    running: &[u8],
    clock: &dyn Fn() -> u64,
) -> Result<Done, String> {
    if !round_at_work(records) {
        return Err("before the product's migration the writer is only judged at a round's request, and no round is at work".to_owned());
    }
    let now_unix_ms = clock();
    let op = requested(records, running, now_unix_ms)?;
    let done = match op {
        Op::Proven => prove(root, records),
        Op::PutBack => put_back(root, now_unix_ms, None),
        other => {
            return Err(format!(
                "before the product's migration the writer is only judged, and the round asked {other:?}"
            ));
        }
    };
    finish(records, done)
}

/// Whether the writer was refreshed and has not proved itself yet: its
/// [`PREV`] is still there, and no switch of lamp-update's own may lean on
/// it.
pub fn unproven(root: &Path, records: &Path) -> bool {
    // A put-back's own record is proven (the copy before is the writer
    // again), so `proven` alone tells; the build put back that a later
    // refresh carries forward doesn't make that refresh proven
    // (Reviewer-two's P2 on #4178).
    done(records).is_some_and(|done| !done.proven && done.before.is_some())
        && fs::symlink_metadata(on_root(root, PREV)).is_ok()
}

/// Whether the writer refreshed as `done` has had a `back` end well since.
pub fn proved(records: &Path, done: &Done) -> bool {
    back_ok(records).is_some_and(|ok| ok.build == done.build && ok.at_unix_ms > done.at_unix_ms)
}

/// Noted by the writer's own `back` when it ends well: its own bytes'
/// SHA-256 and the time.
pub fn note_back(records: &Path, own: &[u8], now_unix_ms: u64) -> io::Result<()> {
    let ok = BackOk {
        build: sha256_hex(own),
        at_unix_ms: now_unix_ms,
    };
    write_whole(
        &records.join(BACK_OK),
        &serde_json::to_vec(&ok).map_err(io::Error::other)?,
        0o600,
    )
}

fn back_ok(records: &Path) -> Option<BackOk> {
    serde_json::from_slice(&fs::read(records.join(BACK_OK)).ok()?).ok()
}

/// The unit's side, `lamp-update writer-refresh`: the running lamp-update's
/// bytes `running` placed at the writer's path under `root`, the copy there
/// kept at [`PREV`]. With the records' lock held by another (the round that
/// started the unit), only on a fresh request naming these bytes; with the
/// lock free (by hand), only once `ready` says yes under it. The request
/// is removed either way, and what was done is kept as [`DONE`]. `clock`
/// is Unix ms now: read for the request, and again for a refresh once the
/// copy is in place, so every `back` begun of the copy before began by its
/// [`Done::at_unix_ms`] (Reviewer-three's P3 on #4190).
pub fn refresh(
    root: &Path,
    records: &Path,
    running: &[u8],
    clock: &dyn Fn() -> u64,
    probe: &mut dyn FnMut(&Path) -> Result<String, String>,
) -> Result<Done, String> {
    let now_unix_ms = clock();
    let held = Records::new(records.to_owned()).lock();
    // By hand, with no round at work, only a refresh.
    let op = match &held {
        Ok(lock) => writer_ready::ready(root, lock, running).map(|()| Op::Refresh),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
            requested(records, running, now_unix_ms)
        }
        Err(error) => Err(format!("the records' lock: {error}")),
    };
    let done = op.and_then(|op| match op {
        Op::Refresh => clear_stale_prev(root, records)
            .and_then(|()| {
                fixed_copy::place(
                    &on_root(root, BACK),
                    running,
                    Some(&on_root(root, PREV)),
                    probe,
                )
            })
            .map(|placed| {
                let (before, synced) = match placed {
                    Placed::Already => (None, true),
                    Placed::Replaced { before, synced } => (before, synced),
                };
                let build = sha256_hex(running);
                // A build put back before stays so through a later refresh
                // (Seventh's P3 on #4107). This build asked once more after a
                // record from before #5539 named it is put back for good from
                // now on, whatever puts it back next.
                let (put_back, for_good) = done(records)
                    .map(|done| {
                        let again = done.put_back.as_deref() == Some(build.as_str());
                        (done.put_back, done.for_good || again)
                    })
                    .unwrap_or_default();
                Done {
                    build,
                    before,
                    synced,
                    at_unix_ms: clock(),
                    proven: false,
                    put_back,
                    for_good,
                }
            }),
        Op::PutBack => put_back(root, now_unix_ms, None),
        Op::PutBackForApply => put_back(root, now_unix_ms, Some(records)),
        Op::Proven => prove(root, records),
        // Taken by [`sdk_write`] before a refresh is tried; never a writer's change.
        Op::Sdk => Err("the round asked for the SDK, not the writer".to_owned()),
    });
    finish(records, done)
}

/// The unit's request taken away, then what was done recorded at [`DONE`].
fn finish(records: &Path, done: Result<Done, String>) -> Result<Done, String> {
    match fs::remove_file(records.join(REQUEST)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{REQUEST}: {error}"));
        }
        _ => {}
    }
    let done = done?;
    let bytes = serde_json::to_vec(&done).map_err(|error| error.to_string())?;
    write_whole(&records.join(DONE), &bytes, 0o600).map_err(|error| format!("{DONE}: {error}"))?;
    Ok(done)
}

/// What the writer's unit did in one run ([`unit_run`]).
#[derive(Debug)]
pub enum UnitRun {
    /// The round asked for the build's SDK alone ([`Op::Sdk`]): written, or there already.
    Sdk { written: bool },
    /// The writer's own op ([`refresh`]), then the build's SDK when it was not there: `None` when it was,
    /// and otherwise whether writing it went well. Its failure is said, never the writer's end.
    Writer {
        done: Done,
        sdk: Option<Result<(), String>>,
    },
}

/// `lamp-update writer-refresh`, the unit's program: an SDK ask ([`sdk_write`]) or the writer's op
/// ([`refresh`]), and in a writer's run the build's SDK too when it differs (#7415), so a newer build's SDK
/// lands with its writer.
pub fn unit_run(
    root: &Path,
    records: &Path,
    running: &[u8],
    clock: &dyn Fn() -> u64,
    probe: &mut dyn FnMut(&Path) -> Result<String, String>,
) -> Result<UnitRun, String> {
    if let Some(written) = sdk_write(root, records, running, clock)? {
        return Ok(UnitRun::Sdk { written });
    }
    let done = refresh(root, records, running, clock, probe)?;
    let sdk = (crate::sdk_tree::standalone(root) && !crate::sdk_tree::present(root))
        .then(|| crate::sdk_tree::write(root));
    Ok(UnitRun::Writer { done, sdk })
}

/// The unit's side of [`Op::Sdk`] (#7415): with the records' lock held by another (the round that started the
/// unit) and a fresh request naming these bytes for the SDK, the build's SDK is written under `root` when it
/// is not exactly there ([`crate::sdk_tree::present`]), and the request removed. Ok(Some(true)) when it was
/// written, Ok(Some(false)) when it was there already, and Ok(None) when the request is no SDK one, so the
/// refresh goes on as before. [`DONE`] is never touched: the writer's own record stays the writer's.
pub fn sdk_write(
    root: &Path,
    records: &Path,
    running: &[u8],
    clock: &dyn Fn() -> u64,
) -> Result<Option<bool>, String> {
    match Records::new(records.to_owned()).lock() {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
        _ => return Ok(None),
    }
    if requested(records, running, clock()) != Ok(Op::Sdk) {
        return Ok(None);
    }
    let wrote = if crate::sdk_tree::admitted(root) {
        crate::sdk_tree::stage_product(root).map(|()| true)
    } else if !crate::sdk_tree::standalone(root) {
        Err("SDK waits for product admission".into())
    } else if crate::sdk_tree::present(root) {
        Ok(false)
    } else {
        crate::sdk_tree::write(root).map(|()| true)
    };
    match fs::remove_file(records.join(REQUEST)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{REQUEST}: {error}"));
        }
        _ => {}
    }
    wrote.map(Some)
}

/// [`PREV`] renamed back over the writer, which failed: the copy that ran
/// before is the writer again. With no `records`, its own `back` failed,
/// and the failed one's build is kept as put back for good. With them, its
/// first apply failed: the build put back before, if any, is carried
/// forward from the refresh's record, and the failed one is not put back
/// (#5539).
fn put_back(root: &Path, now_unix_ms: u64, records: Option<&Path>) -> Result<Done, String> {
    let (writer, prev) = (on_root(root, BACK), on_root(root, PREV));
    let read = |path: &Path| fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let (failed, kept) = (read(&writer)?, read(&prev)?);
    let (put_back, for_good) = match records {
        None => (Some(sha256_hex(&failed)), true),
        Some(records) => done(records)
            .map(|done| (done.put_back, done.for_good))
            .unwrap_or_default(),
    };
    fs::rename(&prev, &writer).map_err(|error| format!("{}: {error}", writer.display()))?;
    Ok(Done {
        build: sha256_hex(&kept),
        before: Some(sha256_hex(&failed)),
        synced: sync_parent(&writer).is_ok(),
        at_unix_ms: now_unix_ms,
        proven: true,
        put_back,
        for_good,
    })
}

/// A [`PREV`] that holds another copy than the writer, and that no record
/// pairs with (lamp-52e6, #5539), removed before a refresh: only when
/// [`BACK_OK`] names the writer now in place. That writer's own `back` has
/// ended well, so [`PREV`] isn't the only good copy. Without that note it
/// is kept, and the refresh refuses. A [`PREV`] the record of a refresh
/// not proved yet names as its copy before is left to
/// [`fixed_copy::place`], which refuses it. Anything but two regular files
/// is left to it as well.
fn clear_stale_prev(root: &Path, records: &Path) -> Result<(), String> {
    let (writer, prev) = (on_root(root, BACK), on_root(root, PREV));
    let regular = |path: &Path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file());
    if !regular(&prev) || !regular(&writer) {
        return Ok(());
    }
    let read = |path: &Path| fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let (there, kept) = (read(&writer)?, read(&prev)?);
    if there == kept {
        return Ok(());
    }
    let kept = sha256_hex(&kept);
    let paired = done(records)
        .is_some_and(|done| !done.proven && done.before.as_deref() == Some(kept.as_str()));
    if paired {
        return Ok(());
    }
    if back_ok(records).is_none_or(|ok| ok.build != sha256_hex(&there)) {
        return Err(format!(
            "{} holds another copy than {}, no refresh in the records kept it, and the writer in place has no back noted as ended well: it may be the only good copy, so nothing was replaced",
            prev.display(),
            writer.display()
        ));
    }
    fs::remove_file(&prev).map_err(|error| format!("{}: {error}", prev.display()))?;
    let _ = sync_parent(&prev);
    Ok(())
}

/// [`PREV`] removed: the writer refreshed has proved itself.
fn prove(root: &Path, records: &Path) -> Result<Done, String> {
    let mut done = done(records).ok_or_else(|| format!("{DONE}: no refresh to prove"))?;
    let prev = on_root(root, PREV);
    match fs::remove_file(&prev) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{}: {error}", prev.display()));
        }
        _ => {}
    }
    done.synced = sync_parent(&prev).is_ok();
    done.proven = true;
    Ok(done)
}

/// Install's side, under its lock, once it has placed build `build` of
/// lamp-update as the writer (crate::install, #5539): the refresh's
/// [`PREV`], [`REQUEST`] and [`DONE`] describe a writer that is gone, so
/// they are cleared. Only when install `changed` the writer's bytes, or
/// when [`DONE`] names another build than `build` (a run cut after it
/// placed the writer and before it cleared): otherwise nothing is touched,
/// and a bare [`PREV`] stays with [`clear_stale_prev`]. In this order, so a
/// cut anywhere leaves [`DONE`] naming the old build for the next run:
/// [`PREV`] removed and its folder synced, the request removed, and
/// [`DONE`] last. A build put back (and whether for good) is kept in a
/// fresh proven record for `build`, with nothing before it, rather than
/// dropped with [`DONE`], so that build is still not asked. A record from
/// before #5539 carries as it is. Whether anything was there to clear;
/// what could not be removed or synced, as Err.
pub fn forget_writer(
    root: &Path,
    records: &Path,
    build: &str,
    changed: bool,
    now_unix_ms: u64,
) -> Result<bool, String> {
    let old = done(records);
    let stale = old.as_ref().is_some_and(|done| done.build != build);
    if !changed && !stale {
        return Ok(false);
    }
    let gone = |path: &Path| match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("{}: {error}", path.display())),
    };
    let synced =
        |path: &Path| sync_parent(path).map_err(|error| format!("{}: {error}", path.display()));
    let prev = on_root(root, PREV);
    let mut acted = gone(&prev)?;
    synced(&prev)?;
    acted |= gone(&records.join(REQUEST))?;
    let record = records.join(DONE);
    match old.filter(|done| done.put_back.is_some()) {
        Some(old) => {
            let done = Done {
                build: build.to_owned(),
                before: None,
                synced: true,
                at_unix_ms: now_unix_ms,
                proven: true,
                put_back: old.put_back,
                for_good: old.for_good,
            };
            let bytes = serde_json::to_vec(&done).map_err(|error| error.to_string())?;
            write_whole(&record, &bytes, 0o600).map_err(|error| format!("{DONE}: {error}"))?;
            acted = true;
        }
        None => acted |= gone(&record)?,
    }
    synced(&record)?;
    Ok(acted)
}

/// The round's request taken back, when its unit could not run it.
pub fn forget(records: &Path) {
    let _ = fs::remove_file(records.join(REQUEST));
}

/// What the last refresh did, if one is kept and can be read.
pub fn done(records: &Path) -> Option<Done> {
    serde_json::from_slice(&fs::read(records.join(DONE)).ok()?).ok()
}

/// What a fresh request in `records` naming `running`'s bytes asks, or
/// why there is none.
fn requested(records: &Path, running: &[u8], now_unix_ms: u64) -> Result<Op, String> {
    let path = records.join(REQUEST);
    let bytes = fs::read(&path).map_err(|error| {
        format!(
            "another lamp-update holds the records' lock and asked nothing ({REQUEST}: {error})"
        )
    })?;
    let request: Request = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{REQUEST} cannot be read: {error}"))?;
    if request.build != sha256_hex(running) {
        return Err(format!(
            "{REQUEST} names build {}, and this lamp-update is another",
            request.build.get(..12).unwrap_or(&request.build)
        ));
    }
    let age = now_unix_ms.saturating_sub(request.at_unix_ms);
    if request.at_unix_ms > now_unix_ms || age > FRESH.as_millis() as u64 {
        return Err(format!(
            "{REQUEST} is not fresh: asked {} s ago",
            age / 1000
        ));
    }
    Ok(request.op)
}

fn on_root(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

#[cfg(test)]
mod tests;
