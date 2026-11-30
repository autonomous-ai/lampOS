//! Disk and socket work runs here, outside Voice's urgent loop. This module
//! never grants audio authority and never infers completion from a timeout.
use super::{
    FromWorker, JOINED_TEXT_BYTES, Joined, LEASE_US, MAX_JOINED, Offer, ToWorker, json_bytes,
    transport::WorkerTransport,
};
#[cfg(test)]
use crate::scenario_clock::monotonic_us;
use lamp_bus::{Bus, Kind, Message};
#[cfg(not(test))]
use lamp_ipc::monotonic_us;
use lamp_msgs::ScheduleDue;
use lamp_schedule::{
    client,
    delivery::{
        AbsentEvidence, AckEvidence, Correlation, DeliveryKey, DeliveryLedger, Evidence,
        ItemEvidence, PendingEvidence, PreparedToken, QualifiedCompletion, QualifiedRetirement,
        Reconciled, RetirementBasis,
    },
    engine::Persistence,
    protocol::Request,
    store::Store,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const DUE_AGE_US: u64 = 3_000_000;
/// An item rung offline from the generic line, its words not told (#8708).
const RUNG_UNTOLD: &str = "rung with no link from the generic line, its words not told: \
                           offered again, said in its words once the link is back";
const TICK: Duration = Duration::from_millis(200);
/// How long the ledger may refuse every item, with `LAMP_LEDGER_REFENCE`
/// on, before its re-fence is armed again (#5560).
const REARM_US: u64 = 60_000_000;
const REQUEST_BUDGET: Duration = Duration::from_millis(250);
const PACE_US: u64 = 5_000_000;
const QUEUE: usize = 4;
/// With `LAMP_OFFLINE_RINGS=on` (#8632), how often a walk of the store for
/// the soonest ring not yet due begins, at most: once a second, so it costs
/// the tick's budget one Schedule call a second, not one every tick (the
/// Reviewer-lead's P3 on #8687). A walk of more than one page goes on a
/// page a tick. For the owner's table.
const UPCOMING_WALK_EVERY_US: u64 = 1_000_000;
/// What of a tick's budget joining late ones leaves the offer (29e7).
const JOIN_SPARE: Duration = Duration::from_millis(100);

mod missed;

/// A timestamp already validated by Schedule's deadline parser in this child.
/// Parent validation is deliberately only bounded text/shape validation.
pub(super) fn valid_due_local(local: &str) -> bool {
    let bytes = local.as_bytes();
    (20..=40).contains(&bytes.len())
        && bytes.is_ascii()
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes.get(10) == Some(&b'T')
        && bytes.get(13) == Some(&b':')
        && bytes.get(16) == Some(&b':')
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || b"-+:TZ.".contains(byte))
        && (bytes.last() == Some(&b'Z')
            || bytes[19..].contains(&b'+')
            || bytes[19..].contains(&b'-'))
}

fn due_local(item: &Value) -> Option<String> {
    if !item.get("repeat")?.is_null() || item["late_by_ms"].as_u64()? <= 2 * 3_600_000 {
        return None;
    }
    let local = item["local"].as_str()?;
    let deadline = lamp_schedule::time::Deadline {
        unix_ms: item["due_unix_ms"].as_i64()?,
        local: local.to_owned(),
        elapsed: None,
        repeat: None,
    };
    deadline.check().ok()?;
    let (stamp, _) = local.strip_suffix(']')?.rsplit_once('[')?;
    valid_due_local(stamp).then(|| stamp.to_owned())
}

fn compact_due_local(times: Vec<Option<String>>) -> Vec<Option<String>> {
    if times.iter().any(Option::is_some) {
        times
    } else {
        Vec::new()
    }
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
/// One phase's socket budget. It also spans the ledger's durable writes
/// between exchanges, so a slow disk spends it (lampOS#935). A stepped test
/// scenario spends no logical time inside one tick, so there the budget cannot
/// run out, and the scope's host watchdog bounds the real waits instead.
fn request_deadline() -> Instant {
    #[cfg(test)]
    if let Some(deadline) = crate::scenario_clock::host_deadline() {
        return deadline;
    }
    Instant::now() + REQUEST_BUDGET
}
fn exchange(socket: &Path, request: &Request, deadline: Instant) -> io::Result<Value> {
    client::exchange(socket, &serde_json::to_value(request)?, deadline).map_err(invalid)
}

#[derive(Default)]
struct Freshness {
    publisher: Option<(String, u64, u64, u64)>,
    payload: Vec<u8>,
    retired: Vec<String>,
}
impl Freshness {
    fn accept(&mut self, message: &Message, clock: &str, now: u64) -> io::Result<ScheduleDue> {
        let due: ScheduleDue = message.parse()?;
        due.check().map_err(invalid)?;
        let header = &message.header;
        if message.expired
            || message.payload.len() > 4096
            || header.topic != ScheduleDue::TOPIC
            || header.kind != Kind::Latest
            || header.source != "schedule"
            || header.type_name.as_deref() != Some(ScheduleDue::TYPE)
            || header.expires_ms != Some(3_000)
            || due.stamp.clock_id != clock
            || now
                .checked_sub(due.stamp.at_us)
                .is_none_or(|age| age > DUE_AGE_US)
            || due.stamp.sequence == 0
            || !due.enabled
            || !due.ready
        {
            return Err(invalid("Schedule due authority is unavailable"));
        }
        if let Some((boot, header_seq, stamp_seq, stamp_at)) = &self.publisher {
            if boot == &header.boot {
                if header.seq < *header_seq
                    || due.stamp.sequence < *stamp_seq
                    || due.stamp.at_us < *stamp_at
                {
                    return Err(invalid("Schedule due ordering regressed"));
                }
                if header.seq > *header_seq && due.stamp.sequence <= *stamp_seq {
                    return Err(invalid("Schedule due typed sequence reused"));
                }
                if header.seq == *header_seq
                    && (due.stamp.sequence != *stamp_seq
                        || due.stamp.at_us != *stamp_at
                        || message.payload != self.payload)
                {
                    return Err(invalid("Schedule due publisher reused a sequence"));
                }
            } else {
                if self.retired.len() >= 8 || self.retired.contains(&header.boot) {
                    return Err(invalid(
                        "Schedule due publisher history exhausted or replayed",
                    ));
                }
                self.retired.push(boot.clone());
            }
        }
        self.publisher = Some((
            header.boot.clone(),
            header.seq,
            due.stamp.sequence,
            due.stamp.at_us,
        ));
        self.payload.clone_from(&message.payload);
        Ok(due)
    }
    fn read(&mut self, bus: &Bus, clock: &str, now: u64) -> io::Result<ScheduleDue> {
        if bus.declaration(ScheduleDue::TOPIC)? != Some(ScheduleDue::declaration()) {
            return Err(invalid("Schedule due declaration differs"));
        }
        let message = bus
            .latest(ScheduleDue::TOPIC)?
            .ok_or_else(|| invalid("Schedule due is missing"))?;
        let publishers = bus.publishers(ScheduleDue::TOPIC)?;
        if publishers.len() != 1
            || publishers[0].name != "schedule"
            || publishers[0].boot != message.header.boot
        {
            return Err(invalid("Schedule due needs one current publisher"));
        }
        self.accept(&message, clock, now)
    }
}

/// Said late enough to join others and wait for a pause in the talk, as
/// [`Offer::late_line`] says it.
fn late_line(late: bool, late_by_ms: Option<u64>) -> bool {
    late_by_ms.is_none_or(|ms| late && ms >= lamp_schedule::engine::SAID_LATE_MS)
}

/// A due item given up with nothing proven a second time: it may have been
/// heard twice.
const HELD: &str = "held: an attempt may have been heard and was never proven said, \
                    so it is not offered again";
/// A due item the person stopped over its ring, a spoken stop, the head or
/// the button, after some of it played: they heard it (Seventh's P3 on
/// #5258, with `LAMP_RING_STOP_ENDS_IT`).
const STOPPED_HELD: &str = "held: stopped by the person over its ring, so it is not \
                            offered again";
/// A fenced cut-in after some of its audio: once more, as a repeat.
const CUT_ONCE_MORE: &str = "not completed: this attempt can no longer speak, cut after some of \
                             it played: to be offered again once, said as a repeat";
/// A line cut in on an attempt after some of its audio, less than a real
/// share (an echo's or a cough's cut, Heron's P2 on #5509): offered again,
/// not counted toward the hold, this many times for each item; the next
/// light cut holds it ([`LIGHT_CUT_HELD`]).
const LIGHT_CUT_RETRIES: u8 = 3;
/// Its held line.
const LIGHT_CUT_HELD: &str = "held: cut early by a line each time it was offered, \
                              so it is not offered again";
/// A due item given up with nothing proven the first time (#5219).
const ONCE_MORE: &str = "not completed: given up before it was proven said, \
                         to be offered once more";
/// Attempts given up before any of their audio came are offered again this
/// many times for each item, without counting toward the once more; the
/// next is held ([`NO_AUDIO_HELD`]).
const NO_AUDIO_RETRIES: u8 = 5;
/// Its journal line, the `n`th time of [`NO_AUDIO_RETRIES`].
fn no_audio_again(n: u8) -> String {
    format!(
        "not completed: given up before any of it was played, to be offered again \
         ({n} of {NO_AUDIO_RETRIES})"
    )
}
/// A due item given up before any of its audio came more often than
/// [`NO_AUDIO_RETRIES`] allows: whatever keeps it from being said is not
/// passing, and it waits to be resolved.
const NO_AUDIO_HELD: &str = "held: given up again before any of it was played, \
                             after every try allowed, so it is not offered again";

/// What the consumer did with each due item, and why due work is not
/// available when it is not: a line in the journal when either changes,
/// never one per tick (the first builder, 2026-10-16: due reminders on
/// lamp-4ace were never said and nothing said where they stopped).
struct Journal {
    /// Each item's last line, and when it was written, in lines.
    items: BTreeMap<DeliveryKey, (String, u64)>,
    written: u64,
    /// Why due work was last unavailable; at start, that it is not read
    /// yet, so the first good read is said.
    unavailable: Option<String>,
    #[cfg(test)]
    lines: Vec<String>,
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            items: BTreeMap::new(),
            written: 0,
            unavailable: Some("not read yet".into()),
            #[cfg(test)]
            lines: Vec::new(),
        }
    }
}
impl Journal {
    /// Items remembered at once; past it the item written longest ago is
    /// forgotten, and its next line may repeat.
    const ITEMS: usize = 64;

    fn item(&mut self, key: &DeliveryKey, what: impl Into<String>) {
        let what = what.into();
        if self.items.get(key).is_some_and(|(said, _)| said == &what) {
            return;
        }
        if self.items.len() >= Self::ITEMS
            && !self.items.contains_key(key)
            && let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(key, _)| key.clone())
        {
            self.items.remove(&oldest);
        }
        self.say(format!(
            "reminder id {} delivery {}: {what}",
            key.id, key.delivery
        ));
        self.written += 1;
        self.items.insert(key.clone(), (what, self.written));
    }
    /// Due work is unavailable for `why`, or available again with `None`.
    fn due(&mut self, why: Option<String>) {
        if self.unavailable == why {
            return;
        }
        match &why {
            Some(why) => self.say(format!("due reminders unavailable: {why}")),
            None => self.say("due reminders available".into()),
        }
        self.unavailable = why;
    }
    fn say(&mut self, line: String) {
        eprintln!("lamp-voice schedule-consumer: {line}");
        #[cfg(test)]
        self.lines.push(line);
    }
}

fn closed_claim(token: &PreparedToken) -> lamp_schedule::protocol::ClosedClaim {
    lamp_schedule::protocol::ClosedClaim {
        consumer_session: token.correlation.consumer_session.clone(),
        sequence: token.correlation.sequence,
        attempt: token.attempt,
    }
}

fn ensure_closed_claim(
    socket: &Path,
    pending: &PendingEvidence,
    token: &PreparedToken,
    deadline: Instant,
) -> io::Result<()> {
    let claim = closed_claim(token);
    if !pending.explicit() || pending.key() != &token.key {
        return Err(invalid("closed reservation has no exact explicit request"));
    }
    if let Some(kept) = pending.closed_claim() {
        return if kept == &claim {
            Ok(())
        } else {
            Err(invalid("closed reservation belongs to another attempt"))
        };
    }
    let request = Request::ClaimClosed {
        guard: lamp_schedule::protocol::Guard {
            store_id: token.key.store_id.clone(),
            revision: pending.revision(),
            request_id: format!("closed-{}-{}", token.correlation.sequence, token.attempt),
        },
        id: token.key.id,
        delivery: token.key.delivery,
        set_request: pending.request_id().to_owned(),
        claim: claim.clone(),
    };
    let reply = exchange(socket, &request, deadline)?;
    if reply["ok"] != true
        || reply["reserved"] != true
        || reply["id"].as_u64() != Some(token.key.id)
        || reply["delivery"].as_u64() != Some(token.key.delivery)
        || reply["store_id"].as_str() != Some(token.key.store_id.as_str())
        || reply["revision"].as_u64() != pending.revision().checked_add(1)
        || serde_json::from_value::<lamp_schedule::protocol::ClosedClaim>(reply["claim"].clone())
            .ok()
            .as_ref()
            != Some(&claim)
    {
        return Err(invalid(
            "closed reservation was not confirmed; no output may begin",
        ));
    }
    Ok(())
}

struct Consumer<P: Persistence> {
    journal: Journal,
    ledger: DeliveryLedger<P>,
    missed: missed::Missed,
    session: String,
    sequence: u64,
    current: Option<Offer>,
    retry: BTreeMap<DeliveryKey, (PreparedToken, QualifiedRetirement)>,
    /// Items an attempt of was given up with nothing proven after some of
    /// its audio came, in this process ([`Self::abandoned`]): a second is
    /// held.
    abandoned: BTreeSet<DeliveryKey>,
    /// How often each item was offered again after an attempt given up
    /// before any of its audio came ([`NO_AUDIO_RETRIES`]).
    unvoiced: BTreeMap<DeliveryKey, u8>,
    /// How often each item was offered again after a light cut
    /// ([`LIGHT_CUT_RETRIES`]).
    light_cuts: BTreeMap<DeliveryKey, u8>,
    /// The attempts the last cut put on the retry, its own first and those
    /// joined to it: a stop the person said for that cut holds them
    /// ([`ToWorker::RingStopped`]).
    last_cut: Vec<PreparedToken>,
    next_offer_us: u64,
    cursor: u64,
    recovery: usize,
    outgoing: VecDeque<FromWorker>,
    /// A line was heard after a reminder: Schedule is told once every
    /// completed one is acknowledged ([`Self::tell_noticed`]).
    notice_owed: bool,
    /// With `LAMP_LEDGER_REFENCE` on, the file kept while the ledger refuses
    /// every item, so a timer is not set to never ring (#5560's fallback),
    /// and whether it was last kept (`None`: not yet judged).
    cannot_ring: Option<(PathBuf, Option<bool>)>,
    /// Since when the ledger has refused every item, with
    /// [`Self::cannot_ring`]: after [`REARM_US`] the re-fence is armed again,
    /// so a store put back while this voice runs is not refused for good.
    refusing_since: Option<u64>,
    /// With `LAMP_OFFLINE_RINGS=on` (#8632): the store walked for the
    /// soonest ring not yet due ([`Self::upcoming`]).
    upcoming: Option<UpcomingWalk>,
    /// Rung with no link from the generic line, their words not told
    /// (#8708): each waits for the link, passed over meanwhile so it never
    /// holds up a later ring in the same outage, until the voice says the
    /// link is back ([`ToWorker::LinkBack`]; the Reviewer-lead's P2 on
    /// #8800).
    link_waits: BTreeSet<DeliveryKey>,
}

/// The walk for the soonest ring not yet due: a page of the store a tick,
/// what the walk found so far, what the voice was last told, by identity
/// and due time (`None` before anything was told), and a change still to
/// tell, sent in the tick's idle slot so it never fills the queue.
#[derive(Default)]
struct UpcomingWalk {
    cursor: u64,
    soonest: Option<(super::Upcoming, i64)>,
    told: Option<Option<(u64, u64, i64)>>,
    owed: Option<Option<super::Upcoming>>,
    /// When the last walk ended: the next begins
    /// [`UPCOMING_WALK_EVERY_US`] after it.
    ended_at: Option<u64>,
    /// With a speech service to render through (#8708): every id the walk
    /// found and each reminder's text, handed at its end to the clips'
    /// thread ([`Consumer::clips_owed`]), never to the voice.
    clips: bool,
    live: BTreeSet<u64>,
    reminders: Vec<(u64, String)>,
    wanted: Option<crate::ring_clips::Wanted>,
}
impl<P: Persistence> Consumer<P> {
    #[cfg(test)]
    fn new(ledger: DeliveryLedger<P>, session: String) -> Self {
        Self::with_missed(ledger, session, missed::Missed::for_test())
    }
    fn with_missed(ledger: DeliveryLedger<P>, session: String, missed: missed::Missed) -> Self {
        Self {
            journal: Journal::default(),
            ledger,
            missed,
            session,
            sequence: 0,
            current: None,
            retry: BTreeMap::new(),
            abandoned: BTreeSet::new(),
            unvoiced: BTreeMap::new(),
            light_cuts: BTreeMap::new(),
            last_cut: Vec::new(),
            next_offer_us: 0,
            cursor: 0,
            recovery: 0,
            outgoing: VecDeque::new(),
            notice_owed: false,
            cannot_ring: None,
            refusing_since: None,
            upcoming: None,
            link_waits: BTreeSet::new(),
        }
    }
    /// With `LAMP_OFFLINE_RINGS=on` (#8632): one page of the store, at most
    /// 8 items, for the soonest timer or reminder set and not yet due; once
    /// the walk reaches the store's end, the voice is told it if it changed.
    /// Only the items' ids and times are read out, never their words.
    /// The change is told by [`Self::upcoming_owed`].
    fn upcoming(&mut self, socket: &Path, due: &ScheduleDue, now: u64, deadline: Instant) {
        let Some(walk) = &mut self.upcoming else {
            return;
        };
        // A new walk at most once a second (the Reviewer-lead's P3).
        if walk.cursor == 0
            && walk
                .ended_at
                .is_some_and(|at| now.saturating_sub(at) < UPCOMING_WALK_EVERY_US)
        {
            return;
        }
        let request = Request::List {
            after_id: walk.cursor,
            limit: 8,
            pending_only: false,
        };
        let Ok(page) = exchange(socket, &request, deadline) else {
            return;
        };
        if page["ok"] != true || page["store_id"].as_str() != Some(&due.store_id) {
            return;
        }
        let Some(items) = page["items"].as_array().filter(|items| items.len() <= 8) else {
            return;
        };
        for item in items {
            // Every item for the clips' sweep, and each reminder's words
            // for its clip (#8708): kept here, never sent to the voice.
            if walk.clips
                && let Some(id) = item["id"].as_u64()
            {
                walk.live.insert(id);
                if item["kind"] != "timer"
                    && let Some(text) = item["text"].as_str()
                {
                    walk.reminders.push((id, text.to_owned()));
                }
            }
            let (Some(id), Some(delivery), Some(due_unix_ms), Some(remaining_ms)) = (
                item["id"].as_u64(),
                item["delivery"].as_u64(),
                item["due_unix_ms"].as_i64(),
                item["remaining_ms"].as_u64(),
            ) else {
                continue;
            };
            if item["state"] != "scheduled" {
                continue;
            }
            let due_at_us = now.saturating_add(remaining_ms.saturating_mul(1_000));
            if walk
                .soonest
                .is_none_or(|(soonest, _)| due_at_us < soonest.due_at_us)
            {
                walk.soonest = Some((
                    super::Upcoming {
                        id,
                        delivery,
                        due_at_us,
                    },
                    due_unix_ms,
                ));
            }
        }
        match page["next_after_id"].as_u64() {
            Some(next) if next > walk.cursor => walk.cursor = next,
            _ => {
                walk.cursor = 0;
                walk.ended_at = Some(now);
                if walk.clips {
                    walk.wanted = Some(crate::ring_clips::Wanted {
                        store_id: due.store_id.clone(),
                        live: std::mem::take(&mut walk.live),
                        reminders: std::mem::take(&mut walk.reminders),
                    });
                }
                let found = walk.soonest.take();
                let key = found.map(|(soonest, at)| (soonest.id, soonest.delivery, at));
                if walk.told != Some(key) {
                    walk.told = Some(key);
                    walk.owed = Some(found.map(|(soonest, _)| soonest));
                }
            }
        }
    }
    /// Keeps [`Self::cannot_ring`]'s file exactly while an item at the
    /// store's revision would be refused for the ledger's own fence,
    /// rewritten each tick so it stays fresh only while this consumer runs
    /// ([`super::CANNOT_RING_FRESH`]).
    fn judge_cannot_ring(&mut self, due: &ScheduleDue, now: u64) -> io::Result<()> {
        if self.cannot_ring.is_none() {
            return Ok(());
        }
        // An armed re-fence is spent on the store's revision at once, not
        // only when an item comes; entries it lets go leave the retry too.
        let before = self.ledger.schedule_revision();
        if let Err(error) = self.ledger.refence_to(&due.store_id, due.revision) {
            self.journal
                .say(format!("the ledger was not re-fenced: {error}"));
        }
        if self.ledger.schedule_revision() != before {
            let ledger = &self.ledger;
            self.retry
                .retain(|key, _| matches!(ledger.view(key), Ok(Some(_))));
        }
        let refuses = self.ledger.refuses(&due.store_id, due.revision);
        if !refuses {
            self.refusing_since = None;
        } else if now.saturating_sub(*self.refusing_since.get_or_insert(now)) >= REARM_US {
            self.refusing_since = None;
            self.ledger.refence_at_start();
            self.journal.say(
                "the ledger refused every item for a minute: its re-fence is armed again".into(),
            );
        }
        let Some((file, kept)) = &mut self.cannot_ring else {
            return Ok(());
        };
        if refuses {
            std::fs::write(&*file, b"")?;
        }
        if *kept == Some(refuses) {
            return Ok(());
        }
        if !refuses
            && let Err(error) = std::fs::remove_file(&*file)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        *kept = Some(refuses);
        self.journal.say(
            if refuses {
                "the ledger refuses every item (its fence is ahead of the store): new timers and reminders are refused"
            } else {
                "the ledger takes items: timers and reminders may be set"
            }
            .into(),
        );
        Ok(())
    }
    fn correlation(&mut self) -> io::Result<Correlation> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| invalid("consumer sequence exhausted"))?;
        Ok(Correlation {
            consumer_session: self.session.clone(),
            sequence: self.sequence,
        })
    }
    fn push(&mut self, message: FromWorker) -> io::Result<()> {
        if matches!(message, FromWorker::Owed { .. }) {
            self.outgoing
                .retain(|old| !matches!(old, FromWorker::Owed { .. }));
            if self.outgoing.len() >= QUEUE {
                return Ok(());
            }
        }
        // A newer lease may replace a queued older lease, never a settlement.
        if matches!(message, FromWorker::Offer { .. }) {
            self.outgoing
                .retain(|old| !matches!(old, FromWorker::Offer { .. }));
        }
        if self.outgoing.len() >= QUEUE {
            return Err(invalid("consumer output queue full"));
        }
        self.outgoing.push_back(message);
        Ok(())
    }
    /// The soonest ring's change still to tell the voice, if any: sent in
    /// place of the tick's `Idle`, with nothing else queued.
    fn upcoming_owed(&mut self) -> Option<FromWorker> {
        let soonest = self.upcoming.as_mut()?.owed.take()?;
        Some(FromWorker::Upcoming { soonest })
    }
    /// What the last walk found for the clips' thread (#8708), once.
    fn clips_owed(&mut self) -> Option<crate::ring_clips::Wanted> {
        self.upcoming.as_mut()?.wanted.take()
    }
    fn withdraw(&mut self) -> io::Result<()> {
        if let Some(current) = &self.current {
            let token = current.token.clone();
            self.outgoing.retain(|old| {
                !matches!(old, FromWorker::Offer { .. } | FromWorker::Withdraw { .. })
            });
            self.push(FromWorker::Withdraw { token })?;
        }
        Ok(())
    }
    fn command(&mut self, command: ToWorker, now: u64) -> io::Result<()> {
        let token = match &command {
            ToWorker::Availability { observation } => {
                self.missed.observe(observation.clone())?;
                return self.push(super::availability::kept(observation.sequence));
            }
            ToWorker::CompleteClosed { token, .. }
            | ToWorker::HoldClosed { token }
            | ToWorker::Complete { token, .. }
            | ToWorker::Retire { token, .. }
            | ToWorker::Abandon { token, .. }
            | ToWorker::RungOffline { token } => token,
            ToWorker::Noticed {} => {
                self.notice_owed = true;
                return Ok(());
            }
            ToWorker::LinkBack {} => {
                self.link_waits.clear();
                return Ok(());
            }
            ToWorker::RingStopped { token } => {
                self.ring_stopped(token.clone());
                return Ok(());
            }
        };
        if self
            .current
            .as_ref()
            .is_none_or(|offer| &offer.token != token)
        {
            return Err(invalid("consumer command has no matching current delivery"));
        }
        let token = token.clone();
        let joined = self
            .current
            .as_ref()
            .map(|offer| offer.also.clone())
            .unwrap_or_default();
        self.last_cut = std::iter::once(token.clone())
            .chain(joined.iter().map(|joined| joined.token.clone()))
            .collect();
        let closed = self
            .current
            .as_ref()
            .is_some_and(|offer| offer.closed_output);
        match command {
            ToWorker::CompleteClosed { proof, .. } if closed && joined.is_empty() => {
                self.ledger
                    .complete_closed(&token, &proof)
                    .map_err(invalid)?;
                self.journal.item(
                    &token.key,
                    "requested tone and line completed; durable Ack owed",
                );
            }
            ToWorker::HoldClosed { .. } if closed => {
                self.journal.item(
                    &token.key,
                    "closed output held; no completion and no replay",
                );
            }
            ToWorker::Retire { .. } | ToWorker::Abandon { .. } if closed => {
                self.journal.item(
                    &token.key,
                    "closed output interrupted; occurrence stays reserved",
                );
            }
            ToWorker::CompleteClosed { .. } | ToWorker::HoldClosed { .. } => {
                return Err(invalid("closed settlement has no closed output attempt"));
            }
            ToWorker::Complete { proof, .. } if !closed => {
                self.ledger.complete(&token, &proof).map_err(invalid)?;
                self.journal.item(
                    &token.key,
                    "said; its completion is kept, to be acknowledged",
                );
                // The others said in the same line, on the same proof:
                // each under its own attempt.
                for joined in joined {
                    let proof = QualifiedCompletion {
                        correlation: joined.token.correlation.clone(),
                        ..proof.clone()
                    };
                    match self.ledger.complete(&joined.token, &proof) {
                        Ok(_) => self.journal.item(
                            &joined.token.key,
                            "said in one line with another late one; its completion is kept, to be acknowledged",
                        ),
                        Err(error) => self
                            .journal
                            .item(&joined.token.key, format!("{HELD} ({error})")),
                    }
                }
            }
            ToWorker::Retire {
                proof,
                heard_some,
                light_cut,
                ..
            } => {
                // Validate the exact correlation now; durable retry validates
                // all qualification fields again before a later admission.
                if proof.correlation != token.correlation
                    || proof.retired_by_session != self.session
                {
                    return Err(invalid("consumer retirement correlation differs"));
                }
                if heard_some || light_cut {
                    self.prune_abandoned();
                }
                for joined in joined {
                    let proof = QualifiedRetirement {
                        correlation: joined.token.correlation.clone(),
                        retired_by_session: proof.retired_by_session.clone(),
                        basis: proof.basis.clone(),
                    };
                    self.retire(joined.token, proof, heard_some, light_cut);
                }
                self.retire(token.clone(), proof, heard_some, light_cut);
            }
            ToWorker::Abandon {
                no_audio, stopped, ..
            } => {
                for joined in joined {
                    self.abandoned(joined.token, no_audio, stopped);
                }
                self.abandoned(token.clone(), no_audio, stopped);
            }
            ToWorker::RungOffline { .. } if !closed => {
                for joined in joined {
                    self.rung_offline(joined.token);
                }
                self.rung_offline(token.clone());
            }
            ToWorker::Complete { .. } | ToWorker::RungOffline { .. } => {
                return Err(invalid("closed output requires its own whole-line proof"));
            }
            ToWorker::Noticed {}
            | ToWorker::RingStopped { .. }
            | ToWorker::LinkBack {}
            | ToWorker::Availability { .. } => {
                unreachable!("answered above")
            }
        }
        self.current = None;
        self.outgoing
            .retain(|old| !matches!(old, FromWorker::Offer { .. } | FromWorker::Withdraw { .. }));
        self.next_offer_us = if self.missed.available(now) {
            now.saturating_add(PACE_US)
        } else {
            now
        };
        self.push(FromWorker::Settled { token })
    }
    /// The voice gave `token`'s attempt up with nothing proven: its reply
    /// ended, cut by talk or otherwise, with no completion and no fenced
    /// retirement, so it may have been heard. The first time, it is offered
    /// once more under a new attempt, after the pacing, as a retired one is
    /// (stable 9980 on lamp-52e6, #5219: a one-minute timer cut by talk was
    /// held and never rang); the second time it is held, so it is said
    /// twice at most. One given up before any of its audio came (`no_audio`:
    /// lamp-9adf, build 10012, a ring whose chat had not begun in 3 s ended
    /// `GaveUp`) was certainly not heard: it is offered again without
    /// counting toward that bound, [`NO_AUDIO_RETRIES`] times, then held.
    /// Counted in this process only: a later voice offers every attempt an
    /// earlier one left again ([`Self::retire_earlier_voices`]), held ones
    /// too.
    /// The person's stop was said for the ring `token`'s attempt, which their
    /// line cut and put on the retry (a cut-in, `Retire`, or a cut by talk,
    /// `Abandon`): they heard it. That attempt and those joined to it, not
    /// offered again yet, are taken off the retry and held. One already
    /// offered again, or a stop for another attempt, changes nothing.
    fn ring_stopped(&mut self, token: PreparedToken) {
        if self.last_cut.first() != Some(&token) {
            return;
        }
        for cut in std::mem::take(&mut self.last_cut) {
            if self
                .retry
                .get(&cut.key)
                .is_some_and(|(waiting, _)| waiting == &cut)
            {
                self.retry.remove(&cut.key);
                self.abandoned.insert(cut.key.clone());
                self.journal.item(&cut.key, STOPPED_HELD);
            }
        }
    }
    /// `token`'s attempt rang with no link from the generic line and its
    /// words were never told (#8708): the ledger marks it "rung, not told",
    /// kept across a restart, and it is offered again as a retired one is,
    /// counting toward no hold, once the voice says the link is back
    /// ([`Self::link_waits`]). Offered with the mark ([`Offer::rung_offline`]),
    /// the voice rings it again only once the link is back, in its words; a
    /// marked one offered with no link (after a restart) the voice sends
    /// back as rung offline again, so it waits too.
    fn rung_offline(&mut self, token: PreparedToken) {
        let line = match self.ledger.mark_rung_untold(&token) {
            Ok(()) => RUNG_UNTOLD.to_owned(),
            Err(error) => format!("{RUNG_UNTOLD} (not marked: {error})"),
        };
        let proof = QualifiedRetirement {
            correlation: token.correlation.clone(),
            retired_by_session: self.session.clone(),
            basis: RetirementBasis::Abandoned {},
        };
        self.journal.item(&token.key, line);
        self.link_waits.insert(token.key.clone());
        self.retry.insert(token.key.clone(), (token, proof));
    }
    /// Only items still waiting to be said are counted, so the counts stay
    /// within the ledger's bound.
    fn prune_abandoned(&mut self) {
        let ledger = &self.ledger;
        let waiting = |key: &DeliveryKey| {
            ledger.view(key).map_or(true, |view| {
                view.is_some_and(|view| view.completion.is_none() && view.resolution.is_none())
            })
        };
        self.abandoned.retain(|key| waiting(key));
        self.unvoiced.retain(|key, _| waiting(key));
        self.light_cuts.retain(|key, _| waiting(key));
    }
    /// A fenced retirement of `token`'s attempt: offered again. One a line
    /// cut in on after some of its audio came (`heard_some`) is offered
    /// once more only, as a repeat ([`Offer::again`]), as an abandon with
    /// audio is: the second such cut holds it (06c1, 5 Nov 17:04).
    /// A light cut (`light_cut`: some audio, under a real share, as an
    /// echo's or a cough's cut makes) never counts toward that hold: it is
    /// offered again as before, at most [`LIGHT_CUT_RETRIES`] times for each
    /// item, then held (Heron's P2 on #5509).
    fn retire(
        &mut self,
        token: PreparedToken,
        proof: QualifiedRetirement,
        heard_some: bool,
        light_cut: bool,
    ) {
        if heard_some && !self.abandoned.insert(token.key.clone()) {
            self.journal.item(&token.key, HELD);
            return;
        }
        if light_cut && !heard_some {
            let tries = self.light_cuts.entry(token.key.clone()).or_default();
            if *tries >= LIGHT_CUT_RETRIES {
                self.journal.item(&token.key, LIGHT_CUT_HELD);
                return;
            }
            *tries += 1;
        }
        self.journal.item(
            &token.key,
            if heard_some {
                CUT_ONCE_MORE
            } else {
                "not completed: this attempt can no longer speak, to be offered again"
            },
        );
        self.retry.insert(token.key.clone(), (token, proof));
    }
    fn abandoned(&mut self, token: PreparedToken, no_audio: bool, stopped: bool) {
        self.prune_abandoned();
        // Stopped by the person over its ring: heard, and not rung again.
        if stopped && !no_audio {
            self.abandoned.insert(token.key.clone());
            self.journal.item(&token.key, STOPPED_HELD);
            return;
        }
        let line = if no_audio {
            let tries = self.unvoiced.entry(token.key.clone()).or_default();
            if *tries >= NO_AUDIO_RETRIES {
                self.journal.item(&token.key, NO_AUDIO_HELD);
                return;
            }
            *tries += 1;
            no_audio_again(*tries)
        } else {
            if !self.abandoned.insert(token.key.clone()) {
                self.journal.item(&token.key, HELD);
                return;
            }
            ONCE_MORE.to_owned()
        };
        let proof = QualifiedRetirement {
            correlation: token.correlation.clone(),
            retired_by_session: self.session.clone(),
            basis: RetirementBasis::Abandoned {},
        };
        self.journal.item(&token.key, line);
        self.retry.insert(token.key.clone(), (token, proof));
    }
    /// Attempts an earlier voice prepared and never completed are offered
    /// again (the first builder, 2026-10-16: ids 12 and 26 on lamp-4ace were
    /// prepared by voices since restarted, and stayed pending for ever).
    /// Call only while holding the consumer claim: the claim goes to the
    /// voice and is released only when it exits, so holding it proves that
    /// every earlier voice, and any sound it could make, has ended.
    /// An attempt that was heard without its completion being proven is
    /// offered again too, and may be said twice; one that is never said
    /// again is worse.
    fn retire_earlier_voices(&mut self) -> io::Result<()> {
        for view in self.ledger.entries().map_err(invalid)? {
            let completed = view.has_completion();
            let token = view.prepared;
            if completed
                || view.closed_reserved
                || view.resolution.is_some()
                || self.missed.contains(&token.key)
                || token.correlation.consumer_session == self.session
            {
                continue;
            }
            let proof = QualifiedRetirement {
                correlation: token.correlation.clone(),
                retired_by_session: self.session.clone(),
                basis: RetirementBasis::PreviousProcessExited {},
            };
            self.journal.item(
                &token.key,
                "prepared by an earlier voice and never said: to be offered again",
            );
            self.retry.insert(token.key.clone(), (token, proof));
        }
        Ok(())
    }
    fn known(&self, key: &DeliveryKey) -> io::Result<bool> {
        Ok(self.ledger.view(key).map_err(invalid)?.is_some() && !self.retry.contains_key(key))
    }
    /// Say why a due item the ledger already knows is not offered.
    fn held(&mut self, key: &DeliveryKey) -> io::Result<()> {
        let Some(view) = self.ledger.view(key).map_err(invalid)? else {
            return Ok(());
        };
        let why = match (&view.completion, &view.ack, &view.resolution) {
            (_, _, Some(resolution)) => format!("resolved ({resolution:?}), not offered"),
            (Some(_), _, None) => "said, waiting to be acknowledged".to_owned(),
            (None, _, None) => HELD.to_owned(),
        };
        self.journal.item(key, why);
        Ok(())
    }
    fn offer(
        &mut self,
        socket: &Path,
        due: &ScheduleDue,
        expected: &DeliveryKey,
        now: u64,
        deadline: Instant,
    ) -> io::Result<()> {
        let request = Request::Get { id: expected.id };
        let value = exchange(socket, &request, deadline)?;
        let pending = PendingEvidence::from_get(&request, &value).map_err(invalid)?;
        if pending.key() != expected
            || pending.key().store_id != due.store_id
            || pending.revision() < due.revision
        {
            return Err(invalid("Schedule store/revision changed before offer"));
        }
        let item = &value["item"];
        let closed_output = self.current.as_ref().map_or_else(
            || !self.missed.available(now) && self.missed.closed_available(now),
            |current| current.closed_output,
        );
        if closed_output && (!pending.explicit() || !self.missed.closed_available(now)) {
            return Err(invalid(
                "no verified closed-slide requested output eligibility",
            ));
        }
        if !closed_output && pending.closed_claim().is_some() {
            return Err(invalid(
                "this occurrence is reserved and cannot replay with the slide open",
            ));
        }
        if self.current.is_none() && pending.closed_claim().is_some() {
            return Err(invalid(
                "reserved closed occurrence cannot be offered again",
            ));
        }
        if let Some(current) = &self.current
            && current.closed_output
            && pending.closed_claim() != Some(&closed_claim(&current.token))
        {
            return Err(invalid("closed reservation identity changed"));
        }
        if self.missed.plan(&pending, item, &self.session)? {
            return Err(invalid("missed repeat has a durable skip intent"));
        }
        let text = item["text"]
            .as_str()
            .ok_or_else(|| invalid("Schedule item has no text"))?
            .to_owned();
        // A timer by Schedule's `kind` (#7642); any other, or none from an
        // older Schedule, is a reminder's.
        let timer = item["kind"] == "timer";
        let late = item["late"]
            .as_bool()
            .ok_or_else(|| invalid("Schedule item has no late flag"))?;
        let late_by_ms = match &item["late_by_ms"] {
            Value::Null => None,
            value => Some(
                value
                    .as_u64()
                    .ok_or_else(|| invalid("Schedule lateness is invalid"))?,
            ),
        };
        let (token, also, due_local) = if let Some(current) = &self.current {
            if &current.token.key != pending.key() || current.text != text {
                return Err(invalid("Schedule occurrence changed during speech"));
            }
            let mut times = current.due_local.clone();
            times.resize(current.also.len() + 1, None);
            times[0] = due_local(item);
            (
                current.token.clone(),
                current.also.clone(),
                compact_due_local(times),
            )
        } else {
            let token = self.prepare(&pending)?;
            if closed_output {
                self.ledger.reserve_closed(&token).map_err(invalid)?;
                ensure_closed_claim(socket, &pending, &token, deadline)?;
            }
            // Said late: the others as late are said with it, in one line
            // (29e7, 2 Nov). Never into one rung offline and not told: it
            // may wait for the link (#8708).
            let room = JOINED_TEXT_BYTES.saturating_sub(json_bytes(&text));
            let one_off = item["repeat"].is_null();
            let join_now = one_off && !timer;
            let (also, mut times) = if !closed_output
                && one_off
                && (join_now || late_line(late, late_by_ms))
                && room > 0
                && !self.ledger.rung_untold(&token.key)
            {
                self.join_late(socket, &token.key, room, join_now, deadline)
            } else {
                (Vec::new(), Vec::new())
            };
            times.insert(0, due_local(item));
            (token, also, compact_due_local(times))
        };
        let expires_at_us = now
            .saturating_add(LEASE_US)
            .min(due.stamp.at_us.saturating_add(DUE_AGE_US));
        // Cut after some of it played and offered once more: a repeat.
        let again = std::iter::once(&token.key)
            .chain(also.iter().map(|joined| &joined.token.key))
            .any(|key| self.abandoned.contains(key));
        // Rung offline from the generic line before (#8708): said in its
        // words once the link is back, never rung offline again.
        let rung_offline = self.ledger.rung_untold(&token.key);
        let offer = Offer {
            closed_output,
            token,
            text,
            late,
            late_by_ms,
            observed_at_us: now,
            expires_at_us,
            also,
            due_local,
            again,
            timer,
            rung_offline,
        };
        // Disk latency cannot refresh the observation that preceded it.
        if !offer.fresh(monotonic_us()) {
            self.journal.item(
                &offer.token.key,
                "withdrawn: its due notice aged while the ledger was written",
            );
            self.current = Some(offer);
            return self.withdraw();
        }
        self.journal.item(
            &offer.token.key,
            format!(
                "due, offered to the voice (attempt {}{}{}{})",
                offer.token.attempt,
                if offer.late { ", late" } else { "" },
                match offer.also.len() {
                    0 => String::new(),
                    joined => format!(", {joined} more as late in the same line"),
                },
                if offer.again {
                    ", said as a repeat"
                } else {
                    ""
                }
            ),
        );
        self.current = Some(offer.clone());
        self.push(FromWorker::Offer { offer })
    }
    /// A new attempt for `pending`: again, under a new correlation, for one
    /// retired before, or a first one.
    fn prepare(&mut self, pending: &PendingEvidence) -> io::Result<PreparedToken> {
        if let Some((previous, proof)) = self.retry.remove(pending.key()) {
            let correlation = self.correlation()?;
            match self
                .ledger
                .retry_interrupted(&previous, pending, &proof, correlation)
            {
                Ok(token) => Ok(token),
                Err(error) => {
                    // Kept for the next tick, not held for ever.
                    self.retry.insert(pending.key().clone(), (previous, proof));
                    Err(invalid(error))
                }
            }
        } else {
            let correlation = self.correlation()?;
            self.ledger.prepare(pending, correlation).map_err(invalid)
        }
    }

    /// Other pending one-offs, oldest first: clock reminders also join on a
    /// short return, without needing [`late_line`]. At most [`MAX_JOINED`] and `room` bytes of text
    /// ([`JOINED_TEXT_BYTES`]), each with its own attempt prepared, to be
    /// said in one line with `main` (29e7, 2 Nov). One the
    /// ledger holds, or that can't be read or prepared now, is left to be
    /// said on its own, as before.
    fn join_late(
        &mut self,
        socket: &Path,
        main: &DeliveryKey,
        mut room: usize,
        join_now: bool,
        deadline: Instant,
    ) -> (Vec<Joined>, Vec<Option<String>>) {
        let request = Request::List {
            after_id: 0,
            limit: 8,
            pending_only: true,
        };
        let Ok(page) = exchange(socket, &request, deadline) else {
            return (Vec::new(), Vec::new());
        };
        if page["ok"] != true || page["store_id"].as_str() != Some(main.store_id.as_str()) {
            return (Vec::new(), Vec::new());
        }
        let mut joined = Vec::new();
        let mut times = Vec::new();
        // Said in the order they were due.
        let mut items: Vec<&Value> = page["items"].as_array().into_iter().flatten().collect();
        items.sort_by_key(|item| item["due_unix_ms"].as_i64());
        for item in items {
            // Never at the cost of the line itself: joining stops while the
            // tick's budget still has room for the offer's own freshness.
            if joined.len() >= MAX_JOINED
                || deadline.saturating_duration_since(Instant::now()) < JOIN_SPARE
            {
                break;
            }
            let (Some(id), Some(delivery)) = (item["id"].as_u64(), item["delivery"].as_u64())
            else {
                continue;
            };
            let late_by_ms = item["late_by_ms"].as_u64();
            if id == main.id
                || item["state"] != "pending"
                || !item["repeat"].is_null()
                || !(join_now && item["kind"] == "reminder"
                    || late_line(item["late"] == true, late_by_ms))
                || (late_by_ms.is_none() && !item["late_by_ms"].is_null())
            {
                continue;
            }
            let key = DeliveryKey {
                store_id: main.store_id.clone(),
                id,
                delivery,
            };
            let unheld = self.retry.contains_key(&key)
                || self.ledger.view(&key).is_ok_and(|view| view.is_none());
            // One rung offline and not told is said on its own (#8708).
            if !unheld || self.link_waits.contains(&key) || self.ledger.rung_untold(&key) {
                continue;
            }
            let request = Request::Get { id };
            let Ok(value) = exchange(socket, &request, deadline) else {
                continue;
            };
            let Ok(pending) = PendingEvidence::from_get(&request, &value) else {
                continue;
            };
            let Some(text) = value["item"]["text"].as_str().map(str::to_owned) else {
                continue;
            };
            if pending.key() != &key
                || !value["item"]["repeat"].is_null()
                || json_bytes(&text) > room
            {
                continue;
            }
            match self.prepare(&pending) {
                Ok(token) => {
                    room -= json_bytes(&text);
                    joined.push(Joined { token, text });
                    times.push(due_local(&value["item"]));
                }
                Err(error) => self
                    .journal
                    .item(&key, format!("not joined to a late line: {error}")),
            }
        }
        (joined, times)
    }

    /// Schedule told a line was heard after a reminder ([`Request::Noticed`]),
    /// once each one said is acknowledged, so the answer finds it kept.
    fn tell_noticed(&mut self, socket: &Path, deadline: Instant) -> io::Result<()> {
        if !self.notice_owed {
            return Ok(());
        }
        let unacknowledged = self
            .ledger
            .entries()
            .map_err(invalid)?
            .iter()
            .any(|view| view.has_completion() && view.resolution.is_none());
        if unacknowledged {
            return Ok(());
        }
        if let Ok(reply) = exchange(socket, &Request::Noticed {}, deadline) {
            // An older Schedule refuses it: it kept none to notice.
            self.notice_owed = false;
            if reply["noticed"].as_u64().is_some_and(|n| n > 0) {
                self.journal.say(format!(
                    "a line was heard after {} reminder(s) said late: noticed",
                    reply["noticed"]
                ));
            }
        }
        Ok(())
    }

    fn tick(&mut self, socket: &Path, due: Option<&ScheduleDue>, now: u64) -> io::Result<()> {
        if self.current.is_none() {
            let deadline = request_deadline();
            self.tell_noticed(socket, deadline)?;
            self.missed_tick(socket, now, deadline)?;
        }
        // Background recovery cannot spend the offer's entire socket budget,
        // nor delay renewal of an already-owned line. Its Get and durable
        // preparation still share one bounded budget of their own.
        let deadline = request_deadline();
        // Maintenance can age availability and pacing. Sample delivery time
        // before its Get and durable prepare; neither may refresh this lease.
        // The original due stamp still caps the offer's lifetime.
        let now = now.max(monotonic_us());
        let Some(due) = due else {
            return self.withdraw();
        };
        self.judge_cannot_ring(due, now)?;
        self.upcoming(socket, due, now, deadline);
        if let Some(current) = &self.current {
            if (current.closed_output && !self.missed.closed_available(now))
                || (!current.closed_output && self.missed.confirmed_unavailable())
            {
                return self.withdraw();
            }
            let key = current.token.key.clone();
            if let Err(error) = self.offer(socket, due, &key, now, deadline) {
                self.journal.item(&key, format!("withdrawn: {error}"));
                self.withdraw()?;
            }
            return Ok(());
        }
        // Completed-but-unacknowledged work always recovers without speech.
        self.recover_one(socket, deadline)?;
        if self.ledger.failed() {
            return Err(invalid("consumer ledger is unavailable"));
        }
        if !self.missed.available(now) && !self.missed.closed_available(now) {
            return Ok(());
        }
        if now < self.next_offer_us {
            return Ok(());
        }
        let Some(oldest) = &due.oldest else {
            return Ok(());
        };
        let key = DeliveryKey {
            store_id: due.store_id.clone(),
            id: oldest.id,
            delivery: oldest.delivery,
        };
        // The oldest is tried first; one that cannot be offered now (refused
        // by the ledger, e.g. `stale_revision`, or by its own evidence) is
        // journaled and passed over like a held one, never allowed to
        // silence every later item (#5498).
        // One waiting for the link is passed over, unjournaled (#8708).
        let tried = if self.link_waits.contains(&key) {
            Some(key)
        } else if self.known(&key)? {
            self.held(&key)?;
            None
        } else if self.offered(socket, due, &key, now, deadline)? {
            return Ok(());
        } else {
            Some(key)
        };
        // A crash-uncertain or unofferable oldest occurrence is not allowed to
        // starve every other pending item. Scan one bounded page per tick; Get
        // still binds the chosen exact current occurrence.
        let request = Request::List {
            after_id: self.cursor,
            limit: 8,
            pending_only: true,
        };
        let Ok(page) = exchange(socket, &request, deadline) else {
            return Ok(());
        };
        if page["ok"] != true || page["store_id"].as_str() != Some(&due.store_id) {
            return Ok(());
        }
        let Some(items) = page["items"].as_array().filter(|items| items.len() <= 8) else {
            return Ok(());
        };
        let mut last = self.cursor;
        for item in items {
            let (Some(id), Some(delivery)) = (item["id"].as_u64(), item["delivery"].as_u64())
            else {
                return Ok(());
            };
            if id <= last || !matches!(item["state"].as_str(), Some("pending" | "closed_output")) {
                return Ok(());
            }
            last = id;
            let key = DeliveryKey {
                store_id: due.store_id.clone(),
                id,
                delivery,
            };
            if tried.as_ref() == Some(&key) || self.link_waits.contains(&key) {
                continue;
            }
            if !self.known(&key)? {
                if self.offered(socket, due, &key, now, deadline)? {
                    return Ok(());
                }
                continue;
            }
            self.held(&key)?;
        }
        self.cursor = page["next_after_id"]
            .as_u64()
            .filter(|id| *id == last && *id > self.cursor)
            .unwrap_or(0);
        Ok(())
    }
    /// Offer `key`; true when this tick is done with offers: it was offered,
    /// or an offer it left current was withdrawn. False when it failed with
    /// nothing current, journaled once per distinct reason, so the scan
    /// moves on to the next due item.
    fn offered(
        &mut self,
        socket: &Path,
        due: &ScheduleDue,
        key: &DeliveryKey,
        now: u64,
        deadline: Instant,
    ) -> io::Result<bool> {
        let Err(error) = self.offer(socket, due, key, now, deadline) else {
            return Ok(true);
        };
        self.journal.item(key, format!("not offered: {error}"));
        if self.current.is_none() {
            return Ok(false);
        }
        self.withdraw()?;
        Ok(true)
    }
    fn reconciled(&mut self, key: &DeliveryKey, reconciled: &Reconciled) {
        if let Reconciled::Resolved(resolution) = reconciled {
            self.journal
                .item(key, format!("resolved ({resolution:?}), not offered"));
        }
    }
    fn recover_one(&mut self, socket: &Path, deadline: Instant) -> io::Result<()> {
        let entries = self.ledger.entries().map_err(invalid)?;
        if entries.is_empty() {
            return Ok(());
        }
        let entry = &entries[self.recovery % entries.len()];
        self.recovery = self.recovery.wrapping_add(1);
        let key = &entry.prepared.key;
        if entry.resolution.is_some() {
            self.ledger.compact_resolved().map_err(invalid)?;
            return Ok(());
        }
        if let Some(ack) = &entry.ack {
            if let Ok(value) = exchange(socket, &ack.request, deadline)
                && let Ok(proof) = AckEvidence::from_reply(ack, &value)
            {
                let reconciled = self
                    .ledger
                    .reconcile(key, &Evidence::Ack(proof))
                    .map_err(invalid)?;
                self.reconciled(key, &reconciled);
                return Ok(());
            }
            if let Ok(value) = exchange(socket, &Request::Status {}, deadline)
                && let Ok(proof) = AckEvidence::from_status(ack, &value)
            {
                let reconciled = self
                    .ledger
                    .reconcile(key, &Evidence::Ack(proof))
                    .map_err(invalid)?;
                self.reconciled(key, &reconciled);
                return Ok(());
            }
        }
        let request = Request::Get { id: key.id };
        let Ok(value) = exchange(socket, &request, deadline) else {
            return Ok(());
        };
        if let Ok(item) = ItemEvidence::from_get(&request, &value) {
            match self.ledger.reconcile(key, &Evidence::Item(item.clone())) {
                Ok(Reconciled::Unresolved) => {
                    if entry.closed_reserved && !entry.has_completion() {
                        // A crash after ledger prepare but before Schedule's
                        // reservation never authorizes another playback try.
                        let pending = item.pending().map_err(invalid)?;
                        let _ = ensure_closed_claim(socket, &pending, &entry.prepared, deadline);
                        return Ok(());
                    }
                    if let Some(completed) = entry.completed_token() {
                        let pending = item.pending().map_err(invalid)?;
                        // Current exact still-pending evidence proves a prior
                        // Ack did not advance this occurrence. Persist any new
                        // revision guard before transmission; retain request_id.
                        let ack = if let Some(existing) = &entry.ack {
                            if pending.revision()
                                == existing
                                    .request
                                    .guard()
                                    .expect("persisted Ack has guard")
                                    .revision
                            {
                                Ok(existing.clone())
                            } else {
                                self.ledger.rebase_ack(key, &pending)
                            }
                        } else {
                            self.ledger.plan_ack(&completed, &pending)
                        }
                        .map_err(invalid)?;
                        if let Ok(reply) = exchange(socket, &ack.request, deadline)
                            && let Ok(proof) = AckEvidence::from_reply(&ack, &reply)
                        {
                            let reconciled = self
                                .ledger
                                .reconcile(key, &Evidence::Ack(proof))
                                .map_err(invalid)?;
                            self.reconciled(key, &reconciled);
                        }
                    }
                }
                Ok(Reconciled::Resolved(resolution)) => {
                    self.journal
                        .item(key, format!("resolved ({resolution:?}), not offered"));
                    self.retry.remove(key);
                }
                Err(_) => {} // Different store/stale evidence never evicts it.
            }
        } else if value["ok"] == false && value["error"] == "not_found" {
            let request = Request::List {
                after_id: key.id - 1,
                limit: 1,
                pending_only: false,
            };
            if let Ok(value) = exchange(socket, &request, deadline)
                && let Ok(absent) = AbsentEvidence::from_list(key, &request, &value)
            {
                let reconciled = self
                    .ledger
                    .reconcile(key, &Evidence::Absent(absent))
                    .map_err(invalid)?;
                self.reconciled(key, &reconciled);
                self.retry.remove(key);
            }
        }
        Ok(())
    }
}

/// The reminders' clips at the consumer's start. With the switch and a
/// speech service, each reminder's own clip is rendered on a thread of its
/// own (#8708); the tick only hands it each walk's end, never waiting on
/// it. Off, every file in `clips` goes (#8894): nothing renders or sweeps
/// them then, and turning the switch off takes a restart.
fn clips_at_start<P: Persistence>(
    consumer: &mut Consumer<P>,
    on: bool,
    clips: &crate::ring_clips::Clips,
) -> Option<std::sync::mpsc::SyncSender<crate::ring_clips::Wanted>> {
    if !on {
        let gone = clips.clear();
        if gone > 0 {
            consumer.journal.say(format!(
                "the offline ring clips were cleared ({gone} files): LAMP_OFFLINE_RINGS is off"
            ));
        }
        return None;
    }
    let renderer = crate::ring_clips::renderer_from_environment();
    consumer.upcoming = Some(UpcomingWalk {
        clips: renderer.is_some(),
        ..UpcomingWalk::default()
    });
    match renderer.map(crate::ring_clips::spawn).transpose() {
        Ok(clips) => clips,
        Err(error) => {
            consumer
                .journal
                .say(format!("the offline ring clips are not rendered: {error}"));
            None
        }
    }
}

pub(super) fn run(ledger_dir: &Path, socket: &Path, root: &Path) -> io::Result<()> {
    client::validate_socket(socket).map_err(invalid)?;
    let mut transport = WorkerTransport::from_stdin()?;
    let session = crate::process::boot_text(crate::process::new_boot()?);
    let clock = lamp_controls::runtime::clock_id(None)?;
    let mut ledger = DeliveryLedger::open(Store::open(ledger_dir)?, &session).map_err(invalid)?;
    let refence = super::refence_on(std::env::var(super::REFENCE_VARIABLE).ok().as_deref());
    if refence {
        ledger.refence_at_start();
    }
    // One left by an earlier consumer is never this one's judgement.
    let _ = std::fs::remove_file(ledger_dir.join(super::CANNOT_RING_FILE));
    let missed = missed::Missed::open(
        Box::new(Store::open(&ledger_dir.join("missed-rounds"))?),
        clock.clone(),
    )?;
    let mut consumer = Consumer::with_missed(ledger, session, missed);
    let clips = clips_at_start(
        &mut consumer,
        crate::offline_rings::on(),
        &crate::ring_clips::Clips::at_dir(),
    );
    if refence {
        consumer.cannot_ring = Some((ledger_dir.join(super::CANNOT_RING_FILE), None));
    }
    consumer.journal.say("started".into());
    // The claim taken above moved to the voice that started this consumer,
    // so every earlier voice has exited.
    consumer.retire_earlier_voices()?;
    let bus = Bus::new(root)?;
    let mut freshness = Freshness::default();
    let mut next = Instant::now();
    loop {
        for _ in 0..QUEUE {
            let Some(command) = transport.receive::<ToWorker>()? else {
                break;
            };
            consumer.command(command, lamp_ipc::monotonic_us())?;
        }
        if Instant::now() >= next {
            let now = lamp_ipc::monotonic_us();
            let due = match freshness.read(&bus, &clock, now) {
                Ok(due) => {
                    consumer.journal.due(None);
                    Some(due)
                }
                Err(error) => {
                    consumer.journal.due(Some(error.to_string()));
                    None
                }
            };
            consumer.tick(socket, due.as_ref(), now)?;
            if let (Some(clips), Some(wanted)) = (&clips, consumer.clips_owed()) {
                // One already waiting: this one is dropped, the next walk's
                // taken in a second.
                let _ = clips.try_send(wanted);
            }
            if consumer.outgoing.is_empty() {
                let message = consumer.upcoming_owed().unwrap_or(FromWorker::Idle {});
                consumer.push(message)?;
            }
            next = Instant::now() + TICK;
        }
        for _ in 0..QUEUE {
            let Some(message) = consumer.outgoing.front() else {
                break;
            };
            if !transport.send(message)? {
                break;
            }
            consumer.outgoing.pop_front();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) mod roundtrip_tests;
