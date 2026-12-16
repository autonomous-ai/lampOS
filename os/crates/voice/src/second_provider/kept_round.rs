//! A spoken line's round 1, kept past a cut (#9697, lamp-dbda on 11 Dec: in
//! an office of people talking, 55 of 165 answers written were never played,
//! 37 of them cut by a newer line with no words).
//!
//! A newer line's sound takes the turn before anyone knows it has words, and
//! the older line's words are carried to it (`cut_short`). When it has none
//! (room sound), it answers the carried words in its place; before, with a
//! chat round of its own, which the next sound in a busy room cut again. Now
//! a spoken line's round 1 runs in a task of its own, every event kept
//! ([`start`]), and the line's own answer reads it back. A cut doesn't stop
//! it: the held line answering the words in its place takes it as its
//! [`Prepared`] round ([`take_for`]), which `answer` keeps only where it fits
//! ([`Prepared::misfit`]: the same words, conversation and notes), and asks
//! again otherwise, as before.
//!
//! One is kept at a time: a newer one stops the older. Never taken once it
//! asked a function (the cut turn may have run it), nor past [`KEPT_FOR`].
//! Let go with the words it answers: a Stop, a forget, the words let go.

use super::{ChatEvent, Message, Prepared, Shared, net};
use futures_util::{StreamExt, stream::BoxStream};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    task::{AbortHandle, JoinHandle},
};

/// The longest a kept round may stand for a line that answers its words in
/// their place: the window a line begun after the lamp's words is let out in
/// ([`crate::follows_on::WITHIN_US`], 20 s).
pub(super) const KEPT_FOR: Duration = Duration::from_secs(20);

/// What round 1 is asked with, known before it is asked: the words and the
/// notes beside them, as a [`Prepared`] round keeps them, and the memory
/// scope it is asked in.
pub(super) struct Begun {
    pub(super) words: String,
    pub(super) notes: Vec<String>,
    pub(super) scope: Scope,
}

/// Whose memory scope a round is asked in: the person its lease is for (none:
/// the room's) and whether it is read as carried. A kept round stands only
/// for a line answering its words in the same scope (#9697, the PM's
/// c7627661409 point 3: a known face at the desk, the main case), so no
/// person's memory ever reaches another person's or the room's line. Only
/// the person and the carried read are compared here: a held, sticky or
/// eyes-held scope differs in its context, and [`Prepared::misfit`]'s
/// "conversation changed" (the same base messages) is the second guard for
/// those (Reviewer-lead's P3 on #10315).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Scope {
    person: Option<String>,
    carried: bool,
}

impl Scope {
    pub(super) fn of(lease: Option<&crate::memory_scope::ScopeLease>) -> Self {
        Self {
            person: lease
                .and_then(crate::memory_scope::ScopeLease::scope)
                .and_then(|snapshot| snapshot.person().map(str::to_owned)),
            carried: lease.is_some_and(crate::memory_scope::ScopeLease::reads_carried),
        }
    }
}

/// A round's events as they came, and how many with whether it has ended.
struct RoundLog {
    events: Mutex<Vec<net::Result<ChatEvent>>>,
    state: watch::Sender<(usize, bool)>,
}

impl RoundLog {
    fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            state: watch::Sender::new((0, false)),
        }
    }

    fn event(&self, at: usize) -> Option<net::Result<ChatEvent>> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(at)
            .cloned()
    }

    fn end(&self) {
        let count = self.events.lock().unwrap_or_else(|e| e.into_inner()).len();
        self.state.send_replace((count, true));
    }
}

/// Round 1 of `request`, kept ([`Shared::kept_round`]).
pub(super) struct KeptRound {
    request: u64,
    words: String,
    notes: Vec<String>,
    scope: Scope,
    messages: Vec<Message>,
    at: Instant,
    log: Arc<RoundLog>,
    task: Option<JoinHandle<()>>,
    /// Set when its line is cut ([`cut`]): from then its line's own reader
    /// dropping no longer stops it.
    cut: Arc<AtomicBool>,
}

impl Drop for KeptRound {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        // A reader still waiting ends with what came, as a round whose
        // stream ended.
        self.log.end();
    }
}

/// What a replay holds: the round itself, when no one else does, or, for
/// its line's own answer, what stops it when that answer lets it go before
/// its line was cut: as a round
/// asked in the answer's own task stopped.
enum Guard {
    /// Held only to be dropped with the stream.
    Round { _round: KeptRound },
    Own {
        abort: AbortHandle,
        cut: Arc<AtomicBool>,
    },
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Guard::Own { abort, cut } = self
            && !cut.load(Ordering::Acquire)
        {
            abort.abort();
        }
    }
}

/// Round 1 of spoken `request`, asked with `messages` (`begun`'s words and
/// notes beside the turn's system message and history) as `chat`: kept in
/// [`Shared::kept_round`], in place of any kept before, and read back for
/// the line's own answer. The stage clocks (`wire`) are taken as it is read
/// in its own task, as the answer's own reading would take them.
pub(super) fn start(
    shared: &Shared,
    request: u64,
    begun: Begun,
    messages: Vec<Message>,
    wire: Option<&super::stage_clocks::Wire>,
    chat: BoxStream<'static, net::Result<ChatEvent>>,
) -> BoxStream<'static, net::Result<ChatEvent>> {
    let chat = super::stage_clocks::Wire::observing(wire, chat);
    let log = Arc::new(RoundLog::new());
    let writer = Arc::clone(&log);
    let task = tokio::spawn(drain(chat, writer));
    let abort = task.abort_handle();
    let cut = Arc::new(AtomicBool::new(false));
    let kept = KeptRound {
        request,
        words: begun.words,
        notes: begun.notes,
        scope: begun.scope,
        messages,
        at: Instant::now(),
        log: Arc::clone(&log),
        task: Some(task),
        cut: Arc::clone(&cut),
    };
    match shared.kept_round.lock() {
        Ok(mut slot) => {
            // The older one, dropped here, stops.
            *slot = Some(kept);
            replay(log, Some(Guard::Own { abort, cut }))
        }
        // Not kept: the line's own answer holds it, as before a cut could.
        Err(_) => replay(log, Some(Guard::Round { _round: kept })),
    }
}

/// The round's events into its log, as they come, until its Done or an error:
/// the round is over there, as the answer reading it stops there. Read on, the
/// stream (and its connection) would be held until the next round replaced it,
/// and a worker's stop waited on it (#9697, the host repro on 12 Dec: "second
/// worker did not stop within 300 ms").
async fn drain(mut chat: BoxStream<'static, net::Result<ChatEvent>>, writer: Arc<RoundLog>) {
    while let Some(event) = chat.next().await {
        let last = matches!(event, Ok(ChatEvent::Done) | Err(_));
        let count = {
            let mut events = writer.events.lock().unwrap_or_else(|e| e.into_inner());
            events.push(event);
            events.len()
        };
        writer.state.send_replace((count, false));
        if last {
            break;
        }
    }
    writer.end();
}

/// `request`'s line was cut: its kept round goes on past its own answer.
pub(super) fn cut(shared: &Shared, request: u64) {
    if let Ok(slot) = shared.kept_round.lock()
        && let Some(kept) = slot.as_ref().filter(|kept| kept.request == request)
    {
        kept.cut.store(true, Ordering::Release);
    }
}

/// The kept round's events from the first, as they come; `guard` goes with
/// the stream, so dropping it stops the round when it is the stream's own.
fn replay(log: Arc<RoundLog>, guard: Option<Guard>) -> BoxStream<'static, net::Result<ChatEvent>> {
    let state = log.state.subscribe();
    futures_util::stream::unfold(
        (log, state, 0usize, guard),
        |(log, mut state, at, guard)| async move {
            loop {
                if let Some(event) = log.event(at) {
                    return Some((event, (log, state, at + 1, guard)));
                }
                let (count, ended) = *state.borrow_and_update();
                if at < count {
                    continue;
                }
                if ended || state.changed().await.is_err() {
                    // The last events may have come in between.
                    return log
                        .event(at)
                        .map(|event| (event, (log, state, at + 1, guard)));
                }
            }
        },
    )
    .boxed()
}

/// Whether `event` asks a function, or names one about to be asked.
fn calls(event: &net::Result<ChatEvent>) -> bool {
    matches!(event, Ok(ChatEvent::ToolCalls(_) | ChatEvent::Calling(_)))
}

/// Change owners before publishing the wordless successor in flight (#10730).
/// Its predecessor's reader keeps the old, already-set cut flag. A retirement
/// now marks the successor even if it has not yet attached its reader.
pub(super) fn transfer(shared: &Shared, previous: u64, successor: u64) {
    if let Ok(mut slot) = shared.kept_round.lock()
        && let Some(kept) = slot.as_mut().filter(|kept| kept.request == previous)
    {
        kept.request = successor;
        kept.cut = Arc::new(AtomicBool::new(false));
    }
}

/// The kept round of `request`, taken as a [`Prepared`] round for the line
/// that answers its words in their place, in `scope`: `Err` with why when
/// there is none for it, it was asked in another scope, it asked a function,
/// or it was begun past [`KEPT_FOR`] ago.
pub(super) fn take_for(
    shared: &Shared,
    request: u64,
    scope: &Scope,
) -> Result<Prepared, &'static str> {
    let mut slot = shared.kept_round.lock().map_err(|_| "round unavailable")?;
    // Check and attach under cut's lock. A late reader must leave the
    // round in place for the next owner, without resetting its cut flag.
    let kept = slot
        .take_if(|kept| kept.request == request && !kept.cut.load(Ordering::Acquire))
        .ok_or("none was kept for them")?;
    if kept.scope != *scope {
        return Err("it was asked in another memory scope");
    }
    if kept.at.elapsed() > KEPT_FOR {
        return Err("it was begun too long ago");
    }
    if kept
        .log
        .events
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(calls)
    {
        return Err("it asked a function");
    }
    let (words, notes, messages, at) = (
        kept.words.clone(),
        kept.notes.clone(),
        kept.messages.clone(),
        kept.at,
    );
    let (sent, events) = mpsc::unbounded_channel();
    let log = Arc::clone(&kept.log);
    let guard = Guard::Own {
        abort: kept
            .task
            .as_ref()
            .ok_or("round unavailable")?
            .abort_handle(),
        cut: Arc::clone(&kept.cut),
    };
    *slot = Some(kept);
    drop(slot);
    let task = tokio::spawn(async move {
        let mut round = replay(log, Some(guard));
        while let Some(event) = round.next().await {
            if sent.send(event).is_err() {
                break;
            }
        }
    });
    Ok(Prepared {
        words,
        exact_user_text: false,
        notes,
        remembered: None,
        messages,
        events,
        wire: None,
        at,
        task: Some(task),
        in_place: true,
    })
}

/// Lets the kept round go, with the words it answers.
pub(super) fn let_go(shared: &Shared) {
    if let Ok(mut slot) = shared.kept_round.lock() {
        slot.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(words: &str) -> net::Result<ChatEvent> {
        Ok(ChatEvent::Text(words.to_owned()))
    }

    /// A reader sees every event, those before it began reading and those
    /// after, and ends when the round does.
    #[tokio::test]
    async fn a_replay_reads_every_event_from_the_first_and_ends_with_the_round() {
        let log = Arc::new(RoundLog::new());
        log.events.lock().unwrap().push(text("Sure,"));
        log.state.send_replace((1, false));
        let mut round = replay(Arc::clone(&log), None);
        assert_eq!(round.next().await, Some(text("Sure,")));
        let writer = Arc::clone(&log);
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            writer.events.lock().unwrap().push(text(" it's ten."));
            writer.state.send_replace((2, false));
            writer.events.lock().unwrap().push(Ok(ChatEvent::Done));
            writer.end();
        });
        assert_eq!(round.next().await, Some(text(" it's ten.")));
        assert_eq!(round.next().await, Some(Ok(ChatEvent::Done)));
        assert_eq!(round.next().await, None);
    }

    /// Two readers, the line's own and the one in its place, each read it
    /// whole.
    #[tokio::test]
    async fn two_readers_each_read_the_whole_round() {
        let log = Arc::new(RoundLog::new());
        let mut first = replay(Arc::clone(&log), None);
        let mut second = replay(Arc::clone(&log), None);
        for words in ["One.", "Two."] {
            log.events.lock().unwrap().push(text(words));
            let count = log.events.lock().unwrap().len();
            log.state.send_replace((count, false));
        }
        log.end();
        let read = |round: BoxStream<'static, net::Result<ChatEvent>>| round.collect::<Vec<_>>();
        assert_eq!(first.next().await, Some(text("One.")));
        assert_eq!(read(first).await, vec![text("Two.")]);
        assert_eq!(second.next().await, Some(text("One.")));
        assert_eq!(read(second).await, vec![text("Two.")]);
    }

    /// A kept round in a held line's place fits with the held line's notes
    /// among the cut line's, fewer or the same; one it wasn't asked with
    /// asks again. The words and the conversation are judged as before.
    #[test]
    fn in_a_held_lines_place_a_kept_round_fits_with_no_note_it_wasnt_asked_with() {
        let base = vec![Message::system("You are a lamp.")];
        let notes = vec![
            "(the cut line was a call)".to_owned(),
            "(said to you)".to_owned(),
        ];
        let mut messages = base.clone();
        messages.extend(notes.iter().cloned().map(Message::system));
        messages.push(Message::user("What time is it?"));
        let kept = Prepared {
            words: "What time is it?".to_owned(),
            exact_user_text: false,
            notes: notes.clone(),
            remembered: None,
            messages,
            events: mpsc::unbounded_channel().1,
            wire: None,
            at: Instant::now(),
            task: None,
            in_place: true,
        };
        assert_eq!(kept.misfit(&base, &[], "What time is it?"), None);
        assert_eq!(kept.misfit(&base, &notes[..1], "what time is it"), None);
        assert_eq!(
            kept.misfit(
                &base,
                &["(another person said first)".to_owned()],
                "What time is it?"
            ),
            Some("a note goes beside the words it wasn't asked with")
        );
        assert_eq!(
            kept.misfit(&base, &[], "What day is it?"),
            Some("the final words are not the early ones")
        );
        assert_eq!(
            kept.misfit(
                &[Message::system("Another conversation.")],
                &[],
                "What time is it?"
            ),
            Some("the conversation changed")
        );
    }

    /// A round is over at its Done, as the answer reading it stops there:
    /// its task ends and lets the stream go even when the stream itself would
    /// never end (a connection held open), so a reader ends too.
    #[tokio::test]
    async fn a_round_ends_at_its_done_though_its_stream_goes_on() {
        let chat = futures_util::stream::iter([text("Ten."), Ok(ChatEvent::Done)])
            .chain(futures_util::stream::pending())
            .boxed();
        let log = Arc::new(RoundLog::new());
        let task = tokio::spawn(drain(chat, Arc::clone(&log)));
        let round = replay(Arc::clone(&log), None).collect::<Vec<_>>();
        let read = tokio::time::timeout(Duration::from_secs(2), round)
            .await
            .expect("the round ends at its Done");
        assert_eq!(read, vec![text("Ten."), Ok(ChatEvent::Done)]);
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("its task ends")
            .unwrap();
    }

    #[test]
    fn a_call_or_a_called_name_is_a_function_asked() {
        assert!(calls(&Ok(ChatEvent::Calling("volume_step".to_owned()))));
        assert!(calls(&Ok(ChatEvent::ToolCalls(Vec::new()))));
        assert!(!calls(&text("Sure.")));
        assert!(!calls(&Ok(ChatEvent::Done)));
    }
}
