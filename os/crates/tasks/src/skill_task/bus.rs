//! Bus handovers share both admission slots and the socket's cancellation lanes.
use super::*;
use std::sync::{Arc, atomic::AtomicBool, mpsc};

#[derive(Clone)]
pub(crate) struct SkillPort {
    pub(super) this: Arc<HandOvers>,
    pub(super) running: Arc<AtomicBool>,
    pub(super) running_direct: Arc<AtomicBool>,
    pub(super) lanes: Arc<Lanes>,
}

struct Reservation(Arc<AtomicBool>);
impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(crate) struct SkillJob {
    port: SkillPort,
    skill: String,
    direct: bool,
    // Hold until *both* the worker and action have gone. A late cancel
    // must never reach a later run of the same skill.
    _place: Arc<Reservation>,
    begin: mpsc::SyncSender<()>,
    pub ready: Arc<AtomicBool>,
    pub answer: mpsc::Receiver<Value>,
}

impl SkillJob {
    /// Until acceptance, dropping the job releases its slot without minting a token.
    pub fn begin(&self) {
        let _ = self.begin.try_send(());
    }

    pub fn cancel(&self) {
        let lane = self.port.lane(self.direct);
        if let Some((run, _, _, Some(cancel))) = lane.stop(&self.skill) {
            stop_run(self.port.this.tokens.clone(), run, cancel);
        }
    }
}

impl SkillPort {
    fn lane(&self, direct: bool) -> &Lane {
        if direct {
            &self.lanes.direct
        } else {
            &self.lanes.task
        }
    }

    pub fn reserve(&self, mut body: Value) -> Result<SkillJob, &'static str> {
        if let Some(fields) = body.as_object_mut() {
            fields.remove(TELL_GETTING_READY);
        }
        let line = body.to_string().into_bytes();
        let (skill, direct) =
            if body["op"] == "skill_write" && crate::hermes_config::agent_services_on() {
                (
                    WriteHandOver::parse(&line, &self.this.skills)
                        .map_err(|e| e.0)?
                        .skill,
                    false,
                )
            } else {
                let hand = HandOver::parse_with(&line, &self.this.skills, self.this.net.is_some())
                    .map_err(|e| e.0)?;
                (hand.skill, hand.op == Op::SkillRun)
            };
        let slot = if direct {
            &self.running_direct
        } else {
            &self.running
        };
        slot.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "busy")?;
        let place = Arc::new(Reservation(slot.clone()));
        let (tx, answer) = mpsc::sync_channel(1);
        let ready = Arc::new(AtomicBool::new(false));
        let (begin, accepted) = mpsc::sync_channel(1);
        let job = SkillJob {
            begin,
            port: self.clone(),
            skill,
            direct,
            _place: place.clone(),
            ready: ready.clone(),
            answer,
        };
        let port = self.clone();
        std::thread::Builder::new()
            .name("tasks-bus-skill".into())
            .spawn(move || {
                let _place = place;
                if accepted.recv().is_err() {
                    return;
                }
                let notice = Box::new(move || ready.store(true, Ordering::Release));
                let _ = tx.send(port.this.execute(line, Some(notice), port.lane(direct)));
            })
            .map_err(|_| "unavailable")?;
        Ok(job)
    }
}
