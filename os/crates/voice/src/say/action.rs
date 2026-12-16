//! Private voice/say goals use the existing say queue. Only timing, opaque
//! goal IDs and fixed outcome names may go on the public action topics.
use super::{
    Answer, Asked, CLOUD_UNIT, Caller, Cancel, Folders, MOST_WAITING, Outcome, Recordings, Request,
    STOPPED_BY_ASKER, TURN_SKILL, Watch, Words, owner_seen_alone, parse_from, prepare,
};
use pai_bus::{
    Bus,
    action::{Outcome as ResultKind, Server},
    service::Writer,
};
use serde_json::{Value, json};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const NAME: &str = "voice/say";
const TYPE: &str = "pai_msgs/Say";
const CONTROL: &str = "pai-control.service";
const POLL: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(super) struct Lines {
    pub ask: mpsc::Sender<Asked>,
    pub open: Arc<AtomicUsize>,
    pub recordings: Arc<Recordings>,
    pub folders: Arc<Folders>,
}

pub(super) struct Endpoint {
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Endpoint {
    pub fn start(lines: Lines) -> io::Result<Self> {
        let bus = Bus::from_environment()?;
        let server = Server::bind_private(
            &bus,
            NAME,
            TYPE,
            crate::bus_out::SOURCE,
            &[
                Writer::new(CONTROL, "pai"),
                Writer::new(CLOUD_UNIT, "pai"),
                Writer::new("pai-body.service", "pai"),
                Writer::new("pai-skills.service", "pai"),
                Writer::new("pai-seen.service", "pai"),
                Writer::new("pai-voice.service", "root"),
            ],
        )?;
        Self::serve(server, lines)
    }

    fn serve(mut server: Server, lines: Lines) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::Builder::new()
            .name("voice-say-action".into())
            .spawn(move || {
                let mut active = Vec::<Pending>::new();
                while !stopping.load(Ordering::Acquire) {
                    // One bounded receive per side so a busy caller cannot starve
                    // cancellation or a result. The action server owns retries.
                    if let Ok(Some(cancel)) = server.recv_cancel(Duration::ZERO)
                        && let Some(pending) = active.iter().find(|p| p.id == cancel.goal_id)
                    {
                        pending.cancel.store(true, Ordering::Release);
                    }
                    active.retain(|pending| !pending.finished(&mut server));
                    let wait = if active.is_empty() {
                        Duration::from_millis(100)
                    } else {
                        POLL
                    };
                    match server.recv_goal(wait) {
                        Ok(Some(goal)) => {
                            if let Some(pending) = lines.accept(&mut server, goal) {
                                active.push(pending);
                            }
                        }
                        Ok(None) => {}
                        Err(_) => thread::sleep(POLL),
                    }
                }
                for pending in active {
                    pending.cancel.store(true, Ordering::Release);
                }
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// Sharing the socket's limit prevents a second route from doubling the
// number of outstanding lines and render jobs.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn take(open: &Arc<AtomicUsize>) -> Option<Self> {
        open.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < MOST_WAITING).then_some(n + 1)
        })
        .ok()?;
        Some(Self(open.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn line(body: &Value, unit: &str) -> Result<Request, &'static str> {
    let caller = if unit == CLOUD_UNIT {
        Caller::Cloud
    } else {
        Caller::Other
    };
    let request = parse_from(&body.to_string(), caller).map_err(|_| "invalid say line")?;
    if request.skill == TURN_SKILL && unit != CONTROL {
        return Err("not allowed");
    }
    // This action speaks one line. In particular it never opens a turn,
    // changes a mute, reads a file supplied by a caller or accepts PCM.
    match request.words {
        Words::Note(_)
        | Words::Text(_)
        | Words::Quoted(_)
        | Words::Agent { .. }
        | Words::Made(_)
        | Words::Exact(_) => Ok(request),
        _ => Err("expected a say line"),
    }
}

impl Lines {
    fn accept(&self, server: &mut Server, goal: pai_bus::action::Goal) -> Option<Pending> {
        let read_at_us = pai_ipc::monotonic_us();
        let request = match goal
            .caller
            .unit
            .as_deref()
            .ok_or("not allowed")
            .and_then(|unit| line(&goal.body, unit))
        {
            Ok(request) => request,
            Err(why) => {
                let _ = server.refuse(goal, why);
                return None;
            }
        };
        let expires_at_us = request.expires_at_us(read_at_us);
        if expires_at_us <= read_at_us {
            let _ = server.refuse(goal, "expired");
            return None;
        }
        let Some(slot) = Slot::take(&self.open) else {
            let _ = server.refuse(goal, "busy");
            return None;
        };
        let id = server.accept(goal).ok()?;
        let (answer, events) = mpsc::channel();
        let cancel = Cancel::default();
        let asked = Asked {
            expires_at_us,
            read_at_us,
            request,
            answer,
            cancel: cancel.clone(),
            gone: None,
            guard: None,
        };
        let lines = self.clone();
        // Rendering exact words can take seconds. Never block the action
        // server or the real-time coordinator on that work.
        let (send, receive) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("voice-say-line".into())
            .spawn(move || {
                if let Some(outcome) = lines.speak(asked, events, &send) {
                    let _ = send.send(Answer::Done(outcome));
                }
            });
        Some(Pending {
            id,
            cancel,
            receive,
            _slot: slot,
        })
    }

    fn speak(
        &self,
        mut asked: Asked,
        events: mpsc::Receiver<Answer>,
        send: &mpsc::Sender<Answer>,
    ) -> Option<Outcome> {
        asked.request = match prepare(asked.request, &self.folders, &self.recordings) {
            Ok(request) => request,
            Err(why) => return Some(Outcome::Refused(why)),
        };
        if asked.cancel.load(Ordering::Acquire) {
            return Some(Outcome::Dropped(STOPPED_BY_ASKER.into()));
        }
        let now = pai_ipc::monotonic_us();
        if now >= asked.expires_at_us {
            return Some(Outcome::Expired);
        }
        let mut watch = match Watch::for_request(&asked.request, owner_seen_alone, now) {
            Ok(watch) => watch,
            Err(why) => return Some(Outcome::Refused(why.into())),
        };
        asked.guard = watch.as_ref().map(Watch::guard);
        if self.ask.send(asked).is_err() {
            return None;
        }
        loop {
            let event = if let Some(watch) = &mut watch {
                watch.refresh();
                events.recv_timeout(POLL)
            } else {
                events
                    .recv()
                    .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
            match event {
                Ok(Answer::Done(outcome)) => return Some(outcome),
                Ok(begun @ Answer::Begun(_)) => {
                    let _ = send.send(begun);
                }
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return None;
                }
            }
        }
    }
}

struct Pending {
    id: String,
    cancel: Cancel,
    receive: mpsc::Receiver<Answer>,
    _slot: Slot,
}

impl Pending {
    fn finished(&self, server: &mut Server) -> bool {
        loop {
            let (kind, code) = match self.receive.try_recv() {
                Ok(Answer::Begun(at_us)) => {
                    let _ = server.feedback(&self.id, &json!({"event":"begun","at_us":at_us}));
                    continue;
                }
                Ok(Answer::Done(outcome)) => terminal(&outcome),
                Err(mpsc::TryRecvError::Empty) => return false,
                _ => {
                    if self.cancel.load(Ordering::Acquire) {
                        let _ = server.refuse_cancel(&self.id, "stop unconfirmed");
                    }
                    (ResultKind::Failed, "unavailable")
                }
            };
            // finish also answers a pending cancel. Only the queue or the
            // ticket confirms a stop, never the cancellation flag alone.
            let _ = server.finish(&self.id, kind, &json!({"outcome":code}));
            return true;
        }
    }
}

fn terminal(outcome: &Outcome) -> (ResultKind, &'static str) {
    match outcome {
        Outcome::Spoken => (ResultKind::Succeeded, "spoken"),
        Outcome::Dropped(why) if why == STOPPED_BY_ASKER => (ResultKind::Cancelled, "cancelled"),
        Outcome::Dropped(_) => (ResultKind::Failed, "dropped"),
        Outcome::Expired | Outcome::ReminderExpiredInSpeech => (ResultKind::Failed, "expired"),
        Outcome::Refused(_) => (ResultKind::Failed, "refused"),
        Outcome::Unsaid(_) => (ResultKind::Failed, "unsaid"),
        _ => (ResultKind::Failed, "unavailable"),
    }
}

#[cfg(test)]
mod tests;
