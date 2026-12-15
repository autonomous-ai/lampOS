//! Additive bus front end. Only the owner mutates the store. No worker
//! or agent is awaited on the bus thread.
use super::*;
use crate::{
    protocol::Guard,
    skill_task::{self, SkillJob, SkillPort},
};
use lamp_bus::{
    action::{self, Outcome},
    service::{self, Writer},
};
use std::collections::VecDeque;

// The agent grant route in lamp-control uses only these public reads.
// Its gated prepare, confirm and private result reads stay on its app path.
const CONTROL: &str = "lamp-control.service";
const CONTROL_READS: &[&str] = &["status", "targets"];
const VOICE: &str = "lamp-voice.service";
const SKILLS: &str = skill_task::CALLER_UNIT;
const READS: &[&str] = &[
    "status",
    "targets",
    "list",
    "get_task",
    "get_observation",
    "get_progress",
    "tasks_now",
    "work",
    "work_list",
];
const VOICE_OPS: &[&str] = &[
    "prepare",
    "session",
    "forget_sessions",
    "cancel",
    "stop",
    "observe",
    "claim_speech",
    "ack_speech",
    "told",
    "remote_default",
    "remote_default_clear",
];
const APP: &[&str] = &["app_engine_default", "app_engine_default_state"];

struct Endpoint {
    op: &'static str,
    server: service::Server,
}
struct Waiting {
    rx: Receiver<Result<Value, EngineError>>,
    reply_by: Option<Instant>,
    _slot: Option<StopReply>,
}
impl Waiting {
    fn submit(
        owner: &SyncSender<Work>,
        request: Request,
        route: Route,
        caller_deadline: Instant,
    ) -> Result<Self, &'static str> {
        let slot = if matches!(request, Request::Stop { .. }) {
            Some(StopReply::take().ok_or("busy")?)
        } else {
            None
        };
        let now = Instant::now();
        if caller_deadline <= now {
            return Err("expired");
        }
        let deadline = caller_deadline.min(now + request_bound(&request));
        // The owner checks deadline immediately before starting. A confirm
        // that passed that check may be committing after the client times
        // out. Keep the goal and receiver until the owner answers, so the
        // same call_id can recover the accepted goal on retry.
        let reply_by = (!matches!(request, Request::Confirm { .. })).then_some(deadline);
        let (response, rx) = mpsc::sync_channel(1);
        owner
            .try_send(Work {
                request,
                route,
                deadline,
                response,
            })
            .map_err(|_| "busy")?;
        Ok(Self {
            rx,
            reply_by,
            _slot: slot,
        })
    }
    fn take(&self) -> Option<Result<Value, String>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result.map_err(|e| e.code.into())),
            Err(mpsc::TryRecvError::Empty)
                if self.reply_by.is_none_or(|end| Instant::now() < end) =>
            {
                None
            }
            Err(_) => Some(Err("uncertain".into())),
        }
    }
}
struct Confirmation {
    goal: action::Goal,
    id: u64,
    wait: Waiting,
}
enum Active {
    Task {
        id: u64,
        last: Value,
        stop: Option<Waiting>,
    },
    Skill {
        job: SkillJob,
        stopping: bool,
        reported: bool,
    },
}
pub(super) struct Bridge {
    services: Vec<Endpoint>,
    run: action::Server,
    watch: bool,
    port: Option<SkillPort>,
    calls: Vec<(usize, service::Request, Waiting)>,
    confirmations: Vec<Confirmation>,
    active: BTreeMap<String, Active>,
    answers: VecDeque<(String, Value)>,
}

fn parse(op: &str, body: &Value) -> Result<Request, &'static str> {
    let mut fields = body.as_object().ok_or("bad_request")?.clone();
    fields.entry("op").or_insert(json!(op));
    let request = Request::parse(&Value::Object(fields).to_string().into_bytes())?;
    if request.name() != op {
        return Err("wrong_operation");
    }
    Ok(request)
}

fn route(request: &Request, unit: Option<&str>) -> Result<Route, &'static str> {
    match unit {
        Some(VOICE) if !request.app() => Ok(if request.trusted() {
            Route::Voice
        } else {
            Route::Public
        }),
        Some(APP_CALLER_UNIT) if request.app() => Ok(Route::App),
        Some(u) if UPDATE_CALLER_UNITS.contains(&u) && update_read_may(request) => {
            Ok(Route::UpdateRead)
        }
        Some(CONTROL) if CONTROL_READS.contains(&request.name()) => Ok(Route::Public),
        _ => Err("untrusted"),
    }
}

fn writers(op: &str) -> Vec<Writer> {
    if op == "answer" {
        return vec![Writer::new(SKILLS, "lampos")];
    }
    let mut writers = if APP.contains(&op) {
        vec![Writer::new(APP_CALLER_UNIT, "lampos")]
    } else {
        vec![Writer::new(VOICE, "root")]
    };
    if op == "app_engine_default_state" {
        writers.extend(UPDATE_CALLER_UNITS.map(|unit| Writer::new(unit, "root")));
    }
    if CONTROL_READS.contains(&op) {
        writers.push(Writer::new(CONTROL, "lampos"));
    }
    writers
}
fn stem(op: &str) -> String {
    let mut name = String::from("lamp_msgs/Tasks");
    for word in op.strip_prefix("app_").unwrap_or(op).split('_') {
        name.push_str(&word[..1].to_ascii_uppercase());
        name.push_str(&word[1..]);
    }
    name
}

impl Bridge {
    pub(super) fn bind(
        bus: &Bus,
        app: bool,
        watch: bool,
        port: Option<SkillPort>,
    ) -> io::Result<Self> {
        let mut services = Vec::new();
        let mut allowed = writers("confirm");
        if port.is_some() {
            allowed.extend(writers("answer"))
        }
        for &op in READS
            .iter()
            .chain(VOICE_OPS)
            .chain(if app { APP } else { &[] })
            .chain(if port.is_some() { &["answer"][..] } else { &[] })
        {
            let server = service::Server::bind_private(
                bus,
                &format!("tasks/{op}"),
                &stem(op),
                "tasks",
                &writers(op),
            )?;
            services.push(Endpoint { op, server });
        }
        let run = action::Server::bind_private(
            bus,
            "tasks/run",
            "lamp_msgs/TasksRun",
            "tasks",
            &allowed,
        )?;
        Ok(Self {
            services,
            run,
            watch,
            port,
            calls: vec![],
            confirmations: vec![],
            active: BTreeMap::new(),
            answers: VecDeque::new(),
        })
    }

    fn services(&mut self, owner: &SyncSender<Work>) {
        for i in (0..self.calls.len()).rev() {
            if let Some(result) = self.calls[i].2.take() {
                let (index, req, _) = self.calls.swap_remove(i);
                let _ = self.services[index].server.reply(req, result);
            }
        }
        // One poll for all short services on an idle tick. Never wait
        // for a request while a socket or action could need attention.
        let ready = {
            let mut fds: Vec<_> = self
                .services
                .iter()
                .map(|ep| PollFd::new(&ep.server, PollFlags::IN))
                .collect();
            let zero = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            if !matches!(poll(&mut fds, Some(&zero)), Ok(n) if n > 0) {
                return;
            }
            fds.iter()
                .enumerate()
                .filter_map(|(i, fd)| fd.revents().contains(PollFlags::IN).then_some(i))
                .collect::<Vec<_>>()
        };
        for index in ready {
            let endpoint = &mut self.services[index];
            let Ok(Some(req)) = endpoint.server.recv(Duration::ZERO) else {
                continue;
            };
            if endpoint.op == "answer" {
                let answer = self
                    .answers
                    .iter()
                    .find(|(id, _)| Some(id.as_str()) == req.body["goal_id"].as_str())
                    .map(|(_, body)| body.clone())
                    .ok_or_else(|| "not_found".to_owned());
                let _ = endpoint.server.reply(req, answer);
                continue;
            }
            let result = (|| {
                if self.calls.len() >= REQUEST_QUEUE {
                    return Err("busy");
                }
                let request = parse(endpoint.op, &req.body)?;
                let route = route(&request, req.caller.unit.as_deref())?;
                Waiting::submit(owner, request, route, req.deadline)
            })();
            match result {
                Ok(wait) => self.calls.push((index, req, wait)),
                Err(e) => {
                    let _ = endpoint.server.reply(req, Err(e.into()));
                }
            }
        }
    }

    fn goal(&mut self, owner: &SyncSender<Work>, goal: action::Goal) -> io::Result<()> {
        if goal.caller.unit.as_deref() == Some(SKILLS) {
            let job = self
                .port
                .as_ref()
                .ok_or("disabled")
                .and_then(|port| port.reserve(goal.body.clone()));
            return match job {
                Ok(job) => {
                    let key = self.run.accept(goal)?;
                    job.begin();
                    self.active.insert(
                        key,
                        Active::Skill {
                            job,
                            stopping: false,
                            reported: false,
                        },
                    );
                    Ok(())
                }
                Err(e) => self.run.refuse(goal, e),
            };
        }
        let result = (|| {
            if !self.watch {
                return Err("watch_disabled");
            }
            let request = parse("confirm", &goal.body)?;
            let route = route(&request, goal.caller.unit.as_deref())?;
            let Request::Confirm { id, .. } = request else {
                return Err("bad_request");
            };
            if self.confirmations.len() >= REQUEST_QUEUE
                || self.confirmations.iter().any(|c| c.id == id)
                || self
                    .active
                    .values()
                    .any(|a| matches!(a,Active::Task{id:other,..} if *other==id))
            {
                return Err("busy");
            }
            Ok((id, Waiting::submit(owner, request, route, goal.deadline)?))
        })();
        match result {
            Ok((id, wait)) => self.confirmations.push(Confirmation { goal, id, wait }),
            Err(reason) => self.run.refuse(goal, reason)?,
        }
        Ok(())
    }

    fn cancel(
        &mut self,
        key: &str,
        owner: &SyncSender<Work>,
        current: &Mutex<Report>,
    ) -> io::Result<()> {
        match self.active.get_mut(key) {
            Some(Active::Skill { stopping, .. }) => *stopping = true,
            Some(Active::Task { id, stop, .. }) if stop.is_none() => {
                let guard = {
                    let report = current
                        .lock()
                        .map_err(|_| io::Error::other("tasks report"))?;
                    Guard {
                        store_id: report.summary["store_id"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        revision: report.summary["revision"].as_u64().unwrap_or_default(),
                        request_id: random_id()?,
                    }
                };
                match Waiting::submit(
                    owner,
                    Request::Stop { guard, id: *id },
                    Route::Voice,
                    Instant::now() + STOP_REQUEST_DEADLINE,
                ) {
                    Ok(wait) => *stop = Some(wait),
                    Err(e) => self.run.refuse_cancel(key, e)?,
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn tick(&mut self, owner: &SyncSender<Work>, current: &Mutex<Report>) {
        self.services(owner);
        if let Ok(Some(goal)) = self.run.recv_goal(Duration::ZERO) {
            let _ = self.goal(owner, goal);
        }
        for i in (0..self.confirmations.len()).rev() {
            if let Some(answer) = self.confirmations[i].wait.take() {
                let Confirmation { goal, id, .. } = self.confirmations.swap_remove(i);
                match answer {
                    Ok(v) if v["ok"] == true => {
                        if let Ok(key) = self.run.accept(goal) {
                            self.active.insert(
                                key,
                                Active::Task {
                                    id,
                                    last: Value::Null,
                                    stop: None,
                                },
                            );
                        }
                    }
                    Err(code) => {
                        let _ = self.run.refuse(goal, &code);
                    }
                    _ => {
                        let _ = self.run.refuse(goal, "not_confirmed");
                    }
                }
            }
        }
        if let Ok(Some(cancel)) = self.run.recv_cancel(Duration::ZERO) {
            let _ = self.cancel(&cancel.goal_id, owner, current);
        }
        self.active.retain(|key, active| {
            let Some((outcome, body)) =
                active.advance(key, &mut self.run, current, &mut self.answers)
            else {
                return true;
            };
            let _ = self.run.finish(key, outcome, &body);
            false
        });
    }
}

impl Active {
    fn advance(
        &mut self,
        key: &str,
        run: &mut action::Server,
        current: &Mutex<Report>,
        answers: &mut VecDeque<(String, Value)>,
    ) -> Option<(Outcome, Value)> {
        match self {
            Self::Skill {
                job,
                stopping,
                reported,
            } => {
                // The runner registers its lane only after validation and
                // setup. Keep looking if the cancel beat registration.
                if *stopping {
                    job.cancel();
                }
                if !*reported && job.ready.load(Ordering::Acquire) {
                    *reported = true;
                    let _ = run.feedback(key, &json!({"state":"getting_ready"}));
                }
                let answer = match job.answer.try_recv() {
                    Ok(answer) => answer,
                    Err(mpsc::TryRecvError::Empty) => return None,
                    Err(_) => json!({"ok":false,"error":"unavailable"}),
                };
                let outcome = if answer[skill_task::STOPPED] == true {
                    Outcome::Cancelled
                } else if answer["ok"] == true {
                    Outcome::Succeeded
                } else {
                    Outcome::Failed
                };
                if answers.len() >= REQUEST_QUEUE {
                    answers.pop_front();
                }
                answers.push_back((key.to_owned(), answer));
                Some((outcome, json!({"answer":"tasks/answer"})))
            }
            Self::Task { id, last, stop } => {
                if let Some(wait) = stop {
                    let result = wait.take()?;
                    *stop = None;
                    if matches!(result,Ok(ref v) if matches!(v["stop"].as_str(),Some("stopped"|"not_started")))
                    {
                        return Some((Outcome::Cancelled, json!({"state":"cancelled"})));
                    }
                    let _ = run.refuse_cancel(key, "stop_unconfirmed");
                }
                let report = current.lock().ok()?;
                let (state, observation) =
                    report.actions.get(id).copied().unwrap_or(("missing", None));
                let progress = report
                    .status
                    .as_ref()
                    .and_then(|(_, s)| s.tasks.iter().find(|t| t.task == *id));
                let body = json!({
                    "state":state,"id":*id,"observation_id":observation,
                    "changes":progress.map(|p|p.changes),"working_s":progress.and_then(|p|p.working_s)
                });
                drop(report);
                match state {
                    "answered" => Some((Outcome::Succeeded, body)),
                    "failed" | "missing" => Some((Outcome::Failed, body)),
                    "cancelled" => Some((Outcome::Cancelled, body)),
                    _ => {
                        if *last != body && run.feedback(key, &body).is_ok() {
                            *last = body;
                        }
                        None
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_and_authority_are_separate() {
        assert!(parse("status", &json!({"op":"forget_sessions"})).is_err());
        assert!(parse("status", &json!({"caller":VOICE})).is_err());
        assert_eq!(route(&Request::Status {}, Some(CONTROL)), Ok(Route::Public));
        assert!(
            route(
                &Request::GetObservation {
                    id: 1,
                    observation_id: 1
                },
                Some(CONTROL)
            )
            .is_err()
        );
        let trusted = parse("forget_sessions", &json!({})).unwrap();
        assert_eq!(route(&trusted, Some(VOICE)), Ok(Route::Voice));
        for unit in [
            None,
            Some(SKILLS),
            Some(APP_CALLER_UNIT),
            Some("lamp-peek.service"),
        ] {
            assert!(route(&trusted, unit).is_err());
        }
        let read = parse("app_engine_default_state", &json!({})).unwrap();
        for unit in UPDATE_CALLER_UNITS {
            assert_eq!(route(&read, Some(unit)), Ok(Route::UpdateRead));
        }
        assert_eq!(route(&read, Some(APP_CALLER_UNIT)), Ok(Route::App));
        assert!(route(&read, Some(VOICE)).is_err());
        for op in READS.iter().chain(VOICE_OPS).chain(APP) {
            assert!(!op.contains("sign_in"));
            assert!(stem(op).strip_prefix("lamp_msgs/").unwrap().len() <= 25);
        }
    }

    #[test]
    fn admission_is_bounded_and_owner_errors_are_codes_only() {
        let (tx, rx) = mpsc::sync_channel(1);
        let submit = || {
            Waiting::submit(
                &tx,
                Request::Status {},
                Route::Public,
                Instant::now() + Duration::from_secs(5),
            )
        };
        let pending = submit().unwrap();
        assert!(pending.take().is_none());
        assert!(matches!(submit(), Err("busy")));
        let work = rx.recv().unwrap();
        assert!(work.deadline <= Instant::now() + REQUEST_DEADLINE);
        work.response
            .send(Err(EngineError {
                code: "stale_session",
                message: "private words",
            }))
            .unwrap();
        assert_eq!(pending.take(), Some(Err("stale_session".into())));
    }
}

#[cfg(test)]
#[path = "bus_transport_tests.rs"]
mod bus_transport_tests;
