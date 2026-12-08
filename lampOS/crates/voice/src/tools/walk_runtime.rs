//! Current-turn adapters for the existing walk-v2 skill exercises.
//! One bounded in-process make survives its original tool call, but never a
//! worker restart. No model response alone grants a new identity or walk scope.
use crate::{
    memory_scope::{RequestKey, ScopeLease},
    onboarding::{
        self, Step,
        walk_v2::{self, EvidenceContext, MakeEvidence, MakeReply, MakeUpdate, StateLines},
    },
};
use lamp_gemini::ToolCall;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Instant;

const MAX_ARGS: usize = 16 * 1024;
const MAX_CALL_ID: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Current {
    walk_id: u64,
    generation: u64,
    key: RequestKey,
    person: String,
    face_target: [u8; 32],
    which: String,
    step: Step,
    heard: bool,
}
impl Current {
    fn evidence(&self) -> EvidenceContext {
        EvidenceContext {
            walk_id: self.walk_id,
            request: self.key.request,
            step: self.step,
            active: true,
            current: true,
            heard: self.heard,
        }
    }
    fn same_walk_person(&self, other: &Self) -> bool {
        self.walk_id == other.walk_id
            && self.generation == other.generation
            && self.person == other.person
            && self.face_target == other.face_target
            && self.key.worker == other.key.worker
            && self.which == other.which
            && self.step == other.step
    }
}
#[derive(Clone, Debug)]
enum Kind {
    Blue,
    Original,
    Approval(String),
}
#[derive(Clone, Debug)]
pub(crate) struct Ticket {
    current: Current,
    call_id: String,
    kind: Kind,
}
#[derive(Clone)]
struct Record {
    original: Current,
    call_id: String,
    args: Value,
    evidence: MakeEvidence,
    package: Option<String>,
    original_scope: Option<crate::memory_scope::ScopeSnapshot>,
    news_request: Option<u64>,
    posting: bool,
}

/// The walk permits two actual unsuccessful attempts. Retain both call keys
/// so duplicate results cannot consume the budget twice, including A/B/A.
#[derive(Default)]
struct FailureLedger {
    scope: Option<Current>,
    reported: Vec<(RequestKey, String)>,
    posting: Option<(RequestKey, String)>,
}
#[cfg(not(test))]
static FAILURES: std::sync::Mutex<FailureLedger> = std::sync::Mutex::new(FailureLedger {
    scope: None,
    reported: Vec::new(),
    posting: None,
});
#[cfg(test)]
thread_local! {
    static FAILURES:std::cell::RefCell<FailureLedger>=const { std::cell::RefCell::new(FailureLedger {
        scope: None,
        reported: Vec::new(),
        posting: None,
    }) };
}
fn with_failures<T>(f: impl FnOnce(&mut FailureLedger) -> T) -> T {
    #[cfg(not(test))]
    {
        f(&mut FAILURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
    }
    #[cfg(test)]
    {
        FAILURES.with(|r| f(&mut r.borrow_mut()))
    }
}
#[cfg(not(test))]
static RECORD: std::sync::Mutex<Option<Record>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! { static RECORD:std::cell::RefCell<Option<Record>>=const {std::cell::RefCell::new(None)}; }
fn with_record<T>(f: impl FnOnce(&mut Option<Record>) -> T) -> T {
    #[cfg(not(test))]
    {
        f(&mut RECORD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
    }
    #[cfg(test)]
    {
        RECORD.with(|r| f(&mut r.borrow_mut()))
    }
}
thread_local! {
    static MAKING: std::cell::RefCell<Option<(RequestKey,String)>> = const { std::cell::RefCell::new(None) };
}
/// Only the actual call producer can bind a delayed package to its call ID.
pub(crate) fn with_make<T>(ticket: Option<&Ticket>, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<(RequestKey, String)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            MAKING.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let next = ticket
        .filter(|t| matches!(t.kind, Kind::Original))
        .map(|t| (t.current.key, t.call_id.clone()));
    let _restore = Restore(MAKING.with(|slot| slot.replace(next)));
    run()
}
pub(crate) fn invalidate() {
    with_record(|r| *r = None);
    with_failures(|r| *r = FailureLedger::default());
}
pub(crate) fn state_changed(lines: Option<&StateLines>) {
    if lines.is_none_or(|s| s.paused || s.walk_id.is_none() || s.evidence_generation == 0) {
        invalidate();
        return;
    }
    with_record(|slot| {
        if slot.as_ref().is_some_and(|r| {
            !lines.is_some_and(|s| {
                !s.paused
                    && s.walk_id == Some(r.original.walk_id)
                    && s.evidence_generation == r.original.generation
                    && s.which == r.original.which
            })
        }) {
            *slot = None;
        }
    });
    with_failures(|ledger| {
        if ledger.scope.as_ref().is_some_and(|c| {
            !lines.is_some_and(|s| {
                s.walk_id == Some(c.walk_id)
                    && s.evidence_generation == c.generation
                    && s.which == c.which
            })
        }) {
            *ledger = FailureLedger::default();
        }
    });
}
fn current(request: u64, heard: bool, lease: Option<&ScopeLease>) -> Option<Current> {
    if !walk_v2::on() || !onboarding::under_way_now() || request == 0 {
        return None;
    }
    let lease = lease?;
    let state = walk_v2::state()?;
    let file = onboarding::file_from_environment()?;
    let exercise = walk_v2::exercise_now(&file, onboarding::installed_order())?;
    current_in(request, heard, lease, state, exercise)
}
fn current_in(
    request: u64,
    heard: bool,
    lease: &ScopeLease,
    state: StateLines,
    exercise: walk_v2::Exercise,
) -> Option<Current> {
    let person = current_person(request, lease)?;
    if !exercise.matches_state(&state)
        || lamp_msgs::required_face::PersonId::new(person)
            .ok()?
            .target_digest()
            != exercise.face_target
    {
        return None;
    }
    Some(Current {
        walk_id: exercise.walk_id,
        generation: exercise.generation,
        key: lease.key(),
        person: person.to_owned(),
        face_target: exercise.face_target,
        which: state.which,
        step: exercise.step,
        heard,
    })
}
fn current_person(request: u64, lease: &ScopeLease) -> Option<&str> {
    if lease.key().request != request || !lease.is_current() {
        return None;
    }
    let scope = lease.scope()?;
    // Room, held, narrowed and newly guessed identities are not the asker.
    let person = scope
        .person()
        .filter(|p| Some(*p) == lease.admitted_person() && !scope.held())?;
    (lamp_msgs::known::is_person_id(person) && person.len() <= 32).then_some(person)
}

fn blue_args(call: &ToolCall) -> bool {
    call.name == "light_colour"
        && call
            .args
            .as_object()
            .is_some_and(|a| a.len() == 1 && a.get("colour") == Some(&json!("blue")))
}
fn blue_asked(words: &str) -> bool {
    walk_v2::blue_try_words(words)
}
fn begin_in(c: Current, call: &ToolCall, words: Option<&str>) -> Option<Ticket> {
    if !c.heard
        || call.id.is_empty()
        || call.id.len() > MAX_CALL_ID
        || serde_json::to_vec(&call.args).ok()?.len() > MAX_ARGS
    {
        return None;
    }
    let kind = if c.step == Step::TrySkill && blue_args(call) && words.is_some_and(blue_asked) {
        Kind::Blue
    } else if c.step == Step::MakeSkill && call.name == crate::made_skill::MAKE {
        if let Some(id) = call.args[crate::skill_write_yes::APPROVE_ID]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        {
            if !with_record(|r| r.as_ref().is_some_and(|r| r.original.same_walk_person(&c))) {
                return None;
            }
            Kind::Approval(id.to_owned())
        } else if crate::make_skill_local::asks_a_new_make(&call.args)
            && call.args.get("change").is_none()
        {
            let evidence = MakeEvidence::begin(c.evidence())?;
            with_record(|slot| {
                let same = slot.as_ref().is_some_and(|r| {
                    r.original == c && r.call_id == call.id && r.args == call.args
                });
                if !same {
                    *slot = Some(Record {
                        original: c.clone(),
                        call_id: call.id.clone(),
                        args: call.args.clone(),
                        evidence,
                        package: None,
                        original_scope: None,
                        news_request: None,
                        posting: false,
                    });
                }
            });
            Kind::Original
        } else {
            return None;
        }
    } else {
        return None;
    };
    Some(Ticket {
        current: c,
        call_id: call.id.clone(),
        kind,
    })
}
pub(crate) fn begin(
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: Option<&ScopeLease>,
) -> Option<Ticket> {
    let c = current(request, heard, lease)?;
    let words = crate::thread::THREAD
        .lock()
        .ok()?
        .heard_for(request, Instant::now());
    let ticket = begin_in(c, call, words.as_deref())?;
    if matches!(ticket.kind, Kind::Original) {
        with_record(|slot| {
            if let Some(r) = slot
                .as_mut()
                .filter(|r| r.original == ticket.current && r.call_id == ticket.call_id)
                && r.original_scope.is_none()
            {
                r.original_scope = lease.and_then(ScopeLease::scope).cloned();
            }
        });
    }
    Some(ticket)
}

/// Second-route integration fixture: replace only the installed walk snapshot
/// and mailbox I/O, retaining person admission, blue recognition and publication.
#[cfg(test)]
pub(crate) fn blue_completion_for_test(
    call: &ToolCall,
    (request, heard, lease): (u64, bool, &ScopeLease),
    exercise: walk_v2::Exercise,
    before_finish: impl FnOnce(),
) -> Option<Value> {
    let first = current_in(request, heard, lease, walk_v2::state()?, exercise.clone())?;
    let words = crate::thread::THREAD
        .lock()
        .ok()?
        .heard_for(request, Instant::now());
    let ticket = begin_in(first, call, words.as_deref())?;
    before_finish();
    let current = current_in(request, heard, lease, walk_v2::state()?, exercise)?;
    let mut told = json!({"ok": true});
    let line = observe_in(&ticket, &current, &told, true)?;
    publish(
        &ticket,
        &current,
        &mut told,
        &line,
        || lease.is_current(),
        |_| true,
    )
    .then_some(line)
}
fn completion(mut line: Value, c: &Current) -> Value {
    line["walk_id"] = json!(c.walk_id);
    line["evidence_generation"] = json!(c.generation);
    line["face_target"] = json!(c.face_target);
    line
}
#[cfg(test)]
fn observe_in(ticket: &Ticket, c: &Current, told: &Value, answered: bool) -> Option<Value> {
    observe_with_package(ticket, c, told, answered, None)
}
fn observe_with_package(
    ticket: &Ticket,
    c: &Current,
    told: &Value,
    answered: bool,
    package: Option<&ReadyPackage>,
) -> Option<Value> {
    if !answered || ticket.current != *c {
        return None;
    }
    match &ticket.kind {
        Kind::Blue => (told.get("error").is_none() && told["ok"] == true).then(|| {
            completion(
                json!({"step":walk_v2::TRY_SKILL,"outcome":"done","by":"light_colour"}),
                c,
            )
        }),
        Kind::Original | Kind::Approval(_) => with_record(|slot| {
            let r = slot.as_mut()?;
            if !r.original.same_walk_person(c) || r.posting {
                return None;
            }
            let reply = match &ticket.kind {
                Kind::Original if r.original.key == c.key && r.call_id == ticket.call_id => {
                    MakeReply::Original {
                        request: c.key.request,
                    }
                }
                Kind::Approval(id) => MakeReply::Approval { approve_id: id },
                _ => return None,
            };
            if matches!(
                r.evidence.observe(c.evidence(), reply, told),
                MakeUpdate::Stale | MakeUpdate::Duplicate
            ) {
                return None;
            }
            // A response omitting `needs_link` does not clear the sticky
            // dependency wait. Only this positive native package observation
            // may do so, after its exact reply attribution has passed.
            if package.is_some_and(|package| r.package.as_ref() == Some(&package.sha)) {
                r.evidence
                    .dependencies_satisfied(c.evidence(), r.original.key.request);
            }
            let line = r.evidence.ready(c.evidence())?;
            if package.is_some_and(|package| line["made"] != package.name) {
                return None;
            }
            r.posting = true;
            Some(completion(line, c))
        }),
    }
}
fn ack(ticket: &Ticket, c: &Current, posted: bool) {
    if matches!(ticket.kind, Kind::Blue) {
        return;
    }
    with_record(|slot| {
        if let Some(r) = slot.as_mut().filter(|r| r.original.same_walk_person(c)) {
            r.posting = false;
            if posted {
                r.evidence.acknowledge(c.evidence());
            }
        }
    });
}

fn failed_attempt(ticket: &Ticket, c: &Current, told: &Value, answered: bool) -> Option<Value> {
    if !answered || ticket.current != *c {
        return None;
    }
    let attempted = match &ticket.kind {
        Kind::Blue => told["ok"] == false || told.get("error").is_some(),
        Kind::Original => {
            // A native package was made and its actual install failed. A
            // broad maker refusal, link/approval wait or transport silence
            // does not establish an unsuccessful task execution.
            told["on"] == false
                && told["not_on"].as_str().is_some_and(|why| !why.is_empty())
                && told["made"].as_str().is_some_and(|name| !name.is_empty())
                && told.get("error").is_none()
                && told.get("approve_id").is_none()
                && told.get("dropped").is_none()
                && ![
                    "writes_wait_for_yes",
                    "code_waits_for_yes",
                    "task_waits_for_yes",
                ]
                .iter()
                .any(|key| told.get(key).is_some_and(|v| v != &Value::Bool(false)))
                && told
                    .get("needs_link")
                    .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
                && with_record(|slot| {
                    slot.as_ref().is_some_and(|r| {
                        r.original == *c && r.call_id == ticket.call_id && r.package.is_some()
                    })
                })
        }
        Kind::Approval(_) => false,
    };
    if !attempted {
        return None;
    }
    let attempt = (c.key, ticket.call_id.clone());
    with_failures(|ledger| {
        if ledger
            .scope
            .as_ref()
            .is_none_or(|old| !old.same_walk_person(c))
        {
            *ledger = FailureLedger {
                scope: Some(c.clone()),
                ..Default::default()
            };
        }
        if ledger.reported.len() >= 2
            || ledger.reported.contains(&attempt)
            || ledger.posting.is_some()
        {
            return None;
        }
        ledger.posting = Some(attempt);
        let by = if matches!(ticket.kind, Kind::Blue) {
            "light_colour"
        } else {
            crate::made_skill::MAKE
        };
        Some(completion(
            json!({"step":c.step.name(),"outcome":"failed","by":by,
                "attempt_key":format!("{:x}", Sha256::digest(serde_json::to_vec(
                    &json!([c.key.worker,c.key.session,c.key.request,ticket.call_id])
                ).ok()?))}),
            c,
        ))
    })
}

fn failure_posted(ticket: &Ticket, c: &Current, posted: bool) {
    let attempt = (c.key, ticket.call_id.clone());
    with_failures(|ledger| {
        if ledger
            .scope
            .as_ref()
            .is_some_and(|old| old.same_walk_person(c))
            && ledger.posting.as_ref() == Some(&attempt)
        {
            ledger.posting = None;
            if posted && ledger.reported.len() < 2 {
                ledger.reported.push(attempt);
            }
        }
    });
}
fn publish_failure(
    ticket: &Ticket,
    c: &Current,
    line: &Value,
    final_check: impl FnOnce() -> bool,
    post: impl FnOnce(&Value) -> bool,
) -> bool {
    let posted = final_check() && post(line);
    failure_posted(ticket, c, posted);
    posted
}
/// Proof that an exact producer-bound package was observed installed while
/// the original request was still current. A later speech cut cannot undo
/// that durable action; this receipt grants no further tool execution.
pub(crate) struct CommittedMake {
    ticket: Ticket,
    current: Current,
    line: Value,
    package: ReadyPackage,
    original: (RequestKey, String),
}

fn commit_in(
    ticket: &Ticket,
    c: &Current,
    told: &Value,
    package: ReadyPackage,
    still_current: impl FnOnce() -> bool,
) -> Option<CommittedMake> {
    if !matches!(ticket.kind, Kind::Original) {
        return None;
    }
    if !with_record(|slot| {
        slot.as_ref().is_some_and(|r| {
            r.original == ticket.current
                && r.call_id == ticket.call_id
                && r.package.as_deref() == Some(&package.sha)
        })
    }) {
        return None;
    }
    let line = observe_with_package(ticket, c, told, true, Some(&package))?;
    if line["made"] != package.name || !still_current() {
        ack(ticket, c, false);
        return None;
    }
    let original = with_record(|slot| {
        slot.as_ref()
            .filter(|r| {
                r.original == ticket.current
                    && r.call_id == ticket.call_id
                    && r.package.as_deref() == Some(&package.sha)
                    && r.posting
            })
            .map(|r| (r.original.key, r.call_id.clone()))
    })?;
    Some(CommittedMake {
        original,
        ticket: ticket.clone(),
        current: c.clone(),
        line,
        package,
    })
}

/// Called at the native maker's return boundary, before postprocessing or
/// the final reply fence. An already revoked result cannot create a receipt.
pub(crate) fn committed_make(
    ticket: Option<&Ticket>,
    request: u64,
    heard: bool,
    lease: Option<&ScopeLease>,
    told: &Value,
) -> Option<CommittedMake> {
    let ticket = ticket?;
    if !matches!(ticket.kind, Kind::Original) {
        return None;
    }
    let c = current(request, heard, lease)?;
    let package = installed_package_ready(&c)?;
    commit_in(ticket, &c, told, package, || {
        current(request, heard, lease).as_ref() == Some(&c)
    })
}

fn committed_record(receipt: &CommittedMake) -> bool {
    with_record(|slot| {
        slot.as_ref().is_some_and(|r| {
            r.original.same_walk_person(&receipt.current)
                && (r.original.key, r.call_id.clone()) == receipt.original
                && r.package.as_deref() == Some(&receipt.package.sha)
                && r.posting
        })
    })
}

fn publish_committed(
    receipt: CommittedMake,
    told: &mut Value,
    still_same_walk: impl FnOnce() -> bool,
    post: impl FnOnce(&Value) -> bool,
) -> bool {
    let allowed = still_same_walk() && committed_record(&receipt);
    publish(
        &receipt.ticket,
        &receipt.current,
        told,
        &receipt.line,
        || allowed,
        post,
    )
}

fn same_committed_walk(c: &Current, state: &StateLines, exercise: &walk_v2::Exercise) -> bool {
    !state.explicit_start_required
        && !state.setup_done
        && !state.step_closed
        && state.step == c.step.name()
        && exercise.matches_state(state)
        && exercise.walk_id == c.walk_id
        && exercise.generation == c.generation
        && exercise.face_target == c.face_target
        && exercise.step == c.step
        && state.which == c.which
}

/// Revalidate the durable owner/walk generation, package and cancellation
/// fences. Ordinary speech cancellation is irrelevant to the past action;
/// pause, forget, privacy, redo or a changed enrollment invalidate its walk.
pub(crate) fn finish_committed(receipt: CommittedMake, told: &mut Value) -> bool {
    let c = receipt.current.clone();
    let sha = receipt.package.sha.clone();
    publish_committed(
        receipt,
        told,
        || {
            let Some(state) = walk_v2::state() else {
                return false;
            };
            let Some(file) = onboarding::file_from_environment() else {
                return false;
            };
            let Some(exercise) = walk_v2::exercise_now(&file, onboarding::installed_order()) else {
                return false;
            };
            same_committed_walk(&c, &state, &exercise)
                && installed_package_ready(&c).is_some_and(|p| p.sha == sha)
                // Package verification can read storage; compare the latest
                // desired state again after it, not only persisted progress.
                && walk_v2::state().is_some_and(|latest| same_committed_walk(&c, &latest, &exercise))
        },
        |line| walk_v2::post_evidence(line).is_ok(),
    )
}

fn make_refused(told: &Value) -> bool {
    told.get("error").is_some()
        || (told["on"] == false && told["not_on"].as_str().is_some_and(|why| !why.is_empty()))
}

fn refused_example(ticket: &Ticket, c: &Current, told: &Value, answered: bool) -> Option<Value> {
    (answered
        && ticket.current == *c
        && matches!(ticket.kind, Kind::Original)
        && c.step == Step::MakeSkill
        && make_refused(told))
    .then(|| {
        completion(
            json!({"step":walk_v2::MAKE_SKILL,"by":crate::made_skill::MAKE,"example_refused":true}),
            c,
        )
    })
}

/// Recheck immediately before the mailbox append, not just before slow tools.
/// The runner also rejects a row from an obsolete persisted walk generation.
pub(crate) fn finish(
    ticket: Option<Ticket>,
    call: &ToolCall,
    (request, heard, lease): (u64, bool, Option<&ScopeLease>),
    told: &mut Value,
    answered: bool,
    final_check: impl FnOnce() -> bool,
) {
    let Some(ticket) = ticket else {
        return;
    };
    if call.id != ticket.call_id {
        return;
    }
    let Some(c) = current(request, heard, lease) else {
        return;
    };
    if let Some(example) = refused_example(&ticket, &c, told, answered) {
        if !final_check() || current(request, heard, lease).as_ref() != Some(&c) {
            return;
        }
        walk_v2::note_make_refused(c.walk_id, c.generation);
        // This round's context was built before the refusal. Put the
        // fallback on the result too, while preserving its own explanation.
        told["next"] = json!(walk_v2::make_refused_note(
            told["next"].as_str().unwrap_or_default().to_owned(),
        ));
        // Metadata only: no outcome and no failure-budget debit. The
        // runner validates this same walk generation and enrolled face.
        let _ = walk_v2::post_evidence(&example);
        if let Some(line) = failed_attempt(&ticket, &c, told, answered) {
            publish_failure(
                &ticket,
                &c,
                &line,
                || current(request, heard, lease).as_ref() == Some(&c),
                |line| walk_v2::post_evidence(line).is_ok(),
            );
        } else {
            let _ = observe_with_package(&ticket, &c, told, answered, None);
        }
        return;
    }
    if let Some(line) = failed_attempt(&ticket, &c, told, answered) {
        publish_failure(
            &ticket,
            &c,
            &line,
            || final_check() && current(request, heard, lease).as_ref() == Some(&c),
            |line| walk_v2::post_evidence(line).is_ok(),
        );
        return;
    }
    let package = (!matches!(ticket.kind, Kind::Blue))
        .then(|| installed_package_ready(&c))
        .flatten();
    let Some(line) = observe_with_package(&ticket, &c, told, answered, package.as_ref()) else {
        return;
    };
    let package_ok = matches!(ticket.kind, Kind::Blue)
        || package
            .as_ref()
            .is_some_and(|package| line["made"] == package.name);
    publish(
        &ticket,
        &c,
        told,
        &line,
        || package_ok && final_check() && current(request, heard, lease).as_ref() == Some(&c),
        |line| walk_v2::post_evidence(line).is_ok(),
    );
}
fn publish(
    ticket: &Ticket,
    c: &Current,
    told: &mut Value,
    line: &Value,
    final_check: impl FnOnce() -> bool,
    post: impl FnOnce(&Value) -> bool,
) -> bool {
    let posted = final_check() && post(line);
    ack(ticket, c, posted);
    if posted {
        // Close the worker's view at validated evidence publication, before
        // the runner's next state update. The reply cannot re-ask this step.
        if let Some(mut state) = walk_v2::state()
            && !state.paused
            && state.walk_id == Some(c.walk_id)
            && state.evidence_generation == c.generation
            && state.step == c.step.name()
        {
            state.step_closed = true;
            if !state.closed_steps.iter().any(|step| step == c.step.name()) {
                state.closed_steps.push(c.step.name().to_owned());
            }
            walk_v2::set_state(Some(state));
        }
    }
    if posted && !matches!(ticket.kind, Kind::Blue) {
        told["next"] = json!(walk_v2::MAKE_READ_BACK_NEXT);
    }
    posted
}

fn dependencies_ready(needs: Option<&[Value]>) -> bool {
    needs.is_some_and(<[Value]>::is_empty)
}
struct ReadyPackage {
    sha: String,
    name: String,
}
fn installed_package_ready(c: &Current) -> Option<ReadyPackage> {
    let package = with_record(|slot| {
        slot.as_ref()
            .filter(|r| r.original.same_walk_person(c))
            .and_then(|r| r.package.clone())
    });
    let package = package?;
    let keeping = crate::made_skill::Keeping::from_environment()?;
    let made = crate::made_skill::kept_by_sha256(&keeping.directory, &package)?;
    if !crate::made_skill::is_on(&keeping.directory, &package)
        || (made.uses.code && !crate::skill_task_yes::on())
    {
        return None;
    }
    let needs = crate::made_skill::needs_link(&made.uses, || {
        crate::services::linked_codes(std::path::Path::new(crate::services::FOLDER))
    });
    dependencies_ready(needs.as_deref()).then_some(ReadyPackage {
        sha: package,
        name: made.name,
    })
}
/// Exact frozen package metadata from the producer, never guessed by name.
/// A later approval must still match its retained original request and ID.
pub(crate) fn package_kept(request: u64, made: &crate::made_skill::Made) {
    if made.sha256.len() != 64
        || !made
            .sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return;
    }
    let producer = MAKING.with(|slot| slot.borrow().clone());
    with_record(|slot| {
        if let Some(r) = slot.as_mut().filter(|r| {
            r.original.key.request == request
                && producer.as_ref() == Some(&(r.original.key, r.call_id.clone()))
        }) {
            if r.package.as_ref().is_none_or(|sha| sha == &made.sha256) {
                r.package = Some(made.sha256.clone());
            } else {
                r.evidence.invalidate();
            }
        }
    });
}

/// Source-stage binding only: the package is still OFF. No completion is sent.
pub(crate) fn long_settled(request: u64, made: &crate::made_skill::Made) {
    if made.sha256.len() != 64
        || !made
            .sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return;
    }
    let producer = MAKING.with(|slot| slot.borrow().clone());
    let state = walk_v2::state();
    with_record(|slot| {
        let Some(r) = slot.as_mut().filter(|r| {
            r.original.key.request == request
                && producer.as_ref() == Some(&(r.original.key, r.call_id.clone()))
        }) else {
            return;
        };
        if !state.as_ref().is_some_and(|s| {
            !s.paused
                && s.walk_id == Some(r.original.walk_id)
                && s.evidence_generation == r.original.generation
        }) {
            return;
        }
        let told = json!({"made":made.name,"description":made.description,"on":false});
        r.evidence.observe(
            r.original.evidence(),
            MakeReply::Original { request },
            &told,
        );
        r.package = Some(made.sha256.clone());
    });
}
/// Exact existing long-news mark found by the producer before its Written
/// request begins. The carried scope remains the original speaker's immutable
/// attribution, never the identity of an arbitrary visible face.
pub(crate) fn news_started(request: u64, sha: &str) {
    let state = walk_v2::state();
    with_record(|slot| {
        if let Some(r) = slot.as_mut().filter(|r| {
            r.package.as_deref() == Some(sha)
                && state.as_ref().is_some_and(|s| {
                    !s.paused
                        && s.walk_id == Some(r.original.walk_id)
                        && s.evidence_generation == r.original.generation
                })
        }) {
            r.news_request = Some(request);
        }
    });
}
pub(crate) fn news_asker(request: u64) -> Option<crate::memory_scope::ScopeSnapshot> {
    if !walk_v2::on() || !onboarding::under_way_now() {
        return None;
    }
    let state = walk_v2::state()?;
    with_record(|slot| {
        let r = slot.as_ref().filter(|r| {
            r.news_request == Some(request)
                && !state.paused
                && state.walk_id == Some(r.original.walk_id)
                && state.evidence_generation == r.original.generation
        })?;
        r.original_scope.clone()
    })
}
/// A code wait created by this exact long package retains its original asker.
/// It is merely pending metadata; a later current scoped approval must pass.
pub(crate) fn long_approval(sha: &str, id: &str) {
    with_record(|slot| {
        let Some(r) = slot.as_mut().filter(|r| r.package.as_deref() == Some(sha)) else {
            return;
        };
        let told = json!({"approve_id":id,"on":false,"code_waits_for_yes":true});
        r.evidence.observe(
            r.original.evidence(),
            MakeReply::Long {
                request: r.original.key.request,
            },
            &told,
        );
    });
}
fn long_context(request: u64, key: &str, lease: &ScopeLease) -> Option<(Current, String)> {
    let c = current(request, false, Some(lease))?;
    let sha = key.strip_prefix("ready ")?;
    if sha.len() != 64 {
        return None;
    }
    with_record(|slot| {
        let r = slot.as_ref()?;
        (r.original.same_walk_person(&c)
            && r.package.as_deref() == Some(sha)
            && r.news_request == Some(request))
        .then(|| (c, sha.to_owned()))
    })
}
#[derive(Default)]
struct Flights {
    active: Option<(u64, String)>,
    finished: Option<(u64, String)>,
}
static FLIGHTS: std::sync::Mutex<Flights> = std::sync::Mutex::new(Flights {
    active: None,
    finished: None,
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flight {
    Start,
    Pending,
    Refused,
}
fn claim_flight(flights: &mut Flights, key: &(u64, String)) -> Flight {
    if flights.active.as_ref() == Some(key) {
        return Flight::Pending;
    }
    if flights.active.is_some() || flights.finished.as_ref() == Some(key) {
        return Flight::Refused;
    }
    flights.active = Some(key.clone());
    Flight::Start
}
struct FlightGuard((u64, String));
impl Drop for FlightGuard {
    fn drop(&mut self) {
        let mut flights = FLIGHTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if flights.active.as_ref() == Some(&self.0) {
            flights.active = None;
            flights.finished = Some(self.0.clone());
        }
    }
}
struct Finished<F: FnOnce()>(Option<F>);
impl<F: FnOnce()> Drop for Finished<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

/// Typed whole-playback acknowledgement from the coordinator. No file journal
/// can manufacture the original provider's request binding after restart.
pub(crate) fn long_heard(
    request: u64,
    key: String,
    lease: Option<ScopeLease>,
    finished: impl FnOnce() + Send + 'static,
) -> bool {
    let Some(lease) = lease else {
        return false;
    };
    if key.is_empty()
        || key.len() > 160
        || key.chars().any(char::is_control)
        || lease.key().request != request
        || !lease.is_current()
    {
        return false;
    }
    let before = long_context(request, &key, &lease);
    let flight = (request, key.clone());
    let claimed = claim_flight(
        &mut FLIGHTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        &flight,
    );
    match claimed {
        Flight::Pending => return true,
        Flight::Refused => return false,
        Flight::Start => {}
    }
    let in_thread = flight.clone();
    let spawned=std::thread::Builder::new().name("lamp-walk-long-made".into()).spawn(move || {
        let _flight=FlightGuard(in_thread);
        // Ack is owed on every return, even an unknown/refused activation.
        let _finished=Finished(Some(finished));
        let Some(keeping)=crate::made_skill::Keeping::from_environment() else {return;};
        if !lease.is_current() {return;}
        crate::long_make::heard(&keeping,&key,crate::app_make::now_unix_ms(),|made| {
            if !lease.is_current() || before.as_ref().is_some_and(|(c,sha)| made.sha256!=*sha
                || long_context(request,&key,&lease).as_ref()!=Some(&(c.clone(),sha.clone()))) {
                return Err("the long make request is no longer current".to_owned());
            }
            if made.uses.code {crate::make_skill_local::code_on_at_once(&keeping,made).map(|_|())}
            else {crate::made_skill::put_on(&keeping,made)}
        });
        // Ordinary activation/mark cleanup remains available for a current
        // Room news turn; only an attributable original make can finish setup.
        let Some((before,sha))=before else {return;};
        let Some((c,_))=long_context(request,&key,&lease) else {return;};
        if c!=before {return;}
        let Some(made)=crate::made_skill::kept_by_sha256(&keeping.directory,&sha) else {return;};
        if !crate::made_skill::is_on(&keeping.directory,&sha) {return;}
        let needs=crate::made_skill::needs_link(&made.uses,||crate::services::linked_codes(std::path::Path::new(crate::services::FOLDER)));
        let Some(needs)=needs else {return;};
        // Long write/agent-task paths need a separately retained approval;
        // merely installing a package does not establish that permission.
        let runnable_task=!made.uses.agent_task && made.uses.writes.is_empty() && !made.uses.messages
            && (!made.uses.code || crate::skill_task_yes::on());
        let told=json!({"made":made.name,"description":made.description,"on":true,"task":runnable_task,"needs_link":needs});
        let line=with_record(|slot| {
            let r=slot.as_mut().filter(|r|r.original.same_walk_person(&c)&&r.package.as_deref()==Some(sha.as_str())&&!r.posting)?;
            let reply=MakeReply::Long {request:r.original.key.request};
            if matches!(r.evidence.observe(c.evidence(),reply,&told),MakeUpdate::Stale|MakeUpdate::Duplicate) {return None;}
            if needs.is_empty() {
                r.evidence.dependencies_satisfied(c.evidence(),r.original.key.request);
            }
            let line=r.evidence.ready(c.evidence())?;r.posting=true;Some(completion(line,&c))
        });
        let Some(line)=line else {return;};
        let posted=long_context(request,&key,&lease).as_ref()==Some(&(c.clone(),sha)) && walk_v2::post_evidence(&line).is_ok();
        with_record(|slot| {if let Some(r)=slot.as_mut().filter(|r|r.original.same_walk_person(&c)) {r.posting=false;if posted {r.evidence.acknowledge(c.evidence());}}});
    });
    if spawned.is_err() {
        drop(FlightGuard(flight));
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_turn_owner::BootId;
    const ASKER: &str = "generated-asker";
    fn c(step: Step, request: u64) -> Current {
        Current {
            walk_id: 7,
            generation: 4,
            key: RequestKey {
                worker: BootId::new([1; 16]).unwrap(),
                session: 2,
                request,
            },
            person: crate::remember::person_id(ASKER),
            face_target: lamp_msgs::required_face::PersonId::new(&crate::remember::person_id(
                ASKER,
            ))
            .unwrap()
            .target_digest(),
            which: step.name().into(),
            step,
            heard: true,
        }
    }
    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall {
            id: "call-a".into(),
            name: name.into(),
            args,
        }
    }
    fn make() -> (Current, ToolCall, Ticket) {
        invalidate();
        let c = c(Step::MakeSkill, 10);
        let call = call(
            crate::made_skill::MAKE,
            json!({"request":"a generated local timer skill"}),
        );
        let t = begin_in(c.clone(), &call, None).unwrap();
        (c, call, t)
    }
    fn approval(c: &Current, id: &str) -> (Current, Ticket) {
        let later = Current {
            key: RequestKey {
                request: c.key.request + 1,
                ..c.key
            },
            ..c.clone()
        };
        let ticket = begin_in(
            later.clone(),
            &call(crate::made_skill::MAKE, json!({"approve_id":id})),
            Some("yes"),
        )
        .unwrap();
        (later, ticket)
    }
    #[test]
    fn refused_example_metadata_never_grants_completion_or_debits_attempts() {
        let (c, _, ticket) = make();
        let refused = json!({"error":"could not make it", "next":"Please try again."});
        let line = refused_example(&ticket, &c, &refused, true).unwrap();
        assert_eq!(
            line,
            json!({"step":"make_skill","by":"make_skill","example_refused":true,
            "walk_id":c.walk_id,"evidence_generation":c.generation,"face_target":c.face_target})
        );
        assert!(line.get("outcome").is_none());
        assert!(line.get("call_key").is_none());
        assert!(failed_attempt(&ticket, &c, &refused, true).is_none());
        assert!(refused_example(&ticket, &c, &refused, false).is_none());
        assert!(
            refused_example(
                &ticket,
                &Current {
                    generation: c.generation + 1,
                    ..c.clone()
                },
                &refused,
                true
            )
            .is_none()
        );
        for pending in [
            json!({"approve_id":"a","on":false}),
            json!({"needs_link":["calendar"]}),
            json!({"making":true}),
            json!({"made":"stand-up-reminder","on":true}),
        ] {
            assert!(refused_example(&ticket, &c, &pending, true).is_none());
        }
    }

    #[test]
    fn committed_make_needs_latest_desired_and_durable_owner_generation() {
        let c = c(Step::MakeSkill, 1);
        let s = StateLines {
            step: c.step.name().into(),
            which: c.which.clone(),
            walk_id: Some(c.walk_id),
            evidence_generation: c.generation,
            ..Default::default()
        };
        let e = walk_v2::Exercise {
            walk_id: c.walk_id,
            generation: c.generation,
            face_target: c.face_target,
            step: c.step,
        };
        assert!(same_committed_walk(&c, &s, &e));
        for changed in [
            StateLines {
                evidence_generation: c.generation + 1,
                ..s.clone()
            },
            StateLines {
                walk_id: Some(c.walk_id + 1),
                ..s.clone()
            },
            StateLines {
                paused: true,
                ..s.clone()
            },
            StateLines {
                explicit_start_required: true,
                ..s.clone()
            },
            StateLines {
                step_closed: true,
                ..s.clone()
            },
            StateLines {
                setup_done: true,
                ..s.clone()
            },
        ] {
            assert!(!same_committed_walk(&c, &changed, &e));
        }
        for changed in [
            walk_v2::Exercise {
                generation: c.generation + 1,
                ..e.clone()
            },
            walk_v2::Exercise {
                face_target: [8; 32],
                ..e.clone()
            },
            walk_v2::Exercise {
                step: Step::TrySkill,
                ..e.clone()
            },
        ] {
            assert!(!same_committed_walk(&c, &s, &changed));
        }
    }

    #[test]
    fn validated_blue_success_closes_worker_state_before_runner_update() {
        let c = c(Step::TrySkill, 1);
        walk_v2::set_on_for_test(true);
        walk_v2::set_state(Some(StateLines {
            step: Step::TrySkill.name().into(),
            walk_id: Some(c.walk_id),
            evidence_generation: c.generation,
            which: c.which.clone(),
            ..Default::default()
        }));
        let t = begin_in(
            c.clone(),
            &call("light_colour", json!({"colour":"blue"})),
            Some("Hang on. Turn blue."),
        )
        .unwrap();
        let mut told = json!({"ok":true});
        let line = observe_in(&t, &c, &told, true).unwrap();
        assert!(publish(&t, &c, &mut told, &line, || true, |_| true));
        assert!(walk_v2::state().unwrap().step_closed);
        assert!(!walk_v2::try_words("Hang on. Turn blue."));
        assert_eq!(walk_v2::after_its_step("Let's try a skill."), Some(None));
        walk_v2::set_state(None);
        walk_v2::set_on_for_test(false);
    }

    #[test]
    fn run_19_only_actual_refusal_selects_fallback_not_pending_or_success() {
        assert!(make_refused(
            &json!({"error":"The lamp's agent couldn't make it just now; try again."})
        ));
        assert!(make_refused(
            &json!({"made":"water-reminder", "on":false, "not_on":"install failed"})
        ));
        for told in [
            json!({"made":"stand-up-reminder", "on":true}),
            json!({"making":true}),
            json!({"approve_id":"a", "on":false}),
            json!({"needs_link":["calendar"], "on":false}),
            json!({"queued":true}),
            json!({"dropped":true}),
        ] {
            assert!(!make_refused(&told), "{told}");
        }
    }

    #[test]
    fn run_19_committed_stand_up_skill_survives_later_im_here_cut() {
        let (c, _, t) = make();
        let sha = "a".repeat(64);
        with_record(|r| r.as_mut().unwrap().package = Some(sha.clone()));
        let owner = crate::memory_scope::RequestScope::new(
            c.key,
            crate::memory_scope::ScopeSnapshot::of(ASKER),
        );
        let lease = owner.lease();
        let mut told = json!({"made":"stand-up-reminder", "on":true,
            "description":"Tells you to stand up every hour."});
        let receipt = commit_in(
            &t,
            &c,
            &told,
            ReadyPackage {
                sha,
                name: "stand-up-reminder".into(),
            },
            || lease.is_current(),
        )
        .unwrap();
        // Run 19's stray "I'm here." cuts playback after the durable result.
        owner.revoke();
        assert!(!lease.is_current());
        let mut rows = Vec::new();
        assert!(publish_committed(
            receipt,
            &mut told,
            || true,
            |line| {
                rows.push(line.clone());
                true
            }
        ));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["made"], "stand-up-reminder");
        assert_eq!(rows[0]["walk_id"], c.walk_id);
        assert_eq!(rows[0]["face_target"], json!(c.face_target));
        assert!(observe_in(&t, &c, &told, true).is_none());
    }

    #[test]
    fn run_19_stale_success_and_changed_owner_walk_never_make_receipts() {
        for stale in [false, true] {
            let (c, _, t) = make();
            let sha = "a".repeat(64);
            with_record(|r| r.as_mut().unwrap().package = Some(sha.clone()));
            let mut told = json!({"made":"stand-up-reminder", "on":true});
            let receipt = commit_in(
                &t,
                &c,
                &told,
                ReadyPackage {
                    sha,
                    name: "stand-up-reminder".into(),
                },
                || !stale,
            );
            if stale {
                assert!(receipt.is_none());
            } else {
                assert!(!publish_committed(
                    receipt.unwrap(),
                    &mut told,
                    || false,
                    |_| panic!("changed owner/walk appended")
                ));
                assert!(told.get("next").is_none());
            }
        }
        let (c, _, t) = make();
        let sha = "a".repeat(64);
        with_record(|r| r.as_mut().unwrap().package = Some(sha.clone()));
        let mut told = json!({"made":"stand-up-reminder", "on":true});
        let receipt = commit_in(
            &t,
            &c,
            &told,
            ReadyPackage {
                sha,
                name: "stand-up-reminder".into(),
            },
            || true,
        )
        .unwrap();
        invalidate();
        assert!(!publish_committed(
            receipt,
            &mut told,
            || true,
            |_| panic!("invalidated receipt appended")
        ));
    }

    #[test]
    fn run_17_misheard_blue_admission_keeps_exact_arguments_and_owner_ticket() {
        let c = c(Step::TrySkill, 1);
        for words in [
            "Hang on. Turn blue.",
            "Hey, ma'am. Turn blue.",
            "Hang on. Turn blue. What do you feel about the office?",
        ] {
            let call = call("light_colour", json!({"colour":"blue"}));
            let ticket = begin_in(c.clone(), &call, Some(words)).unwrap();
            let other = Current {
                person: "p-0000000000000002".into(),
                ..c.clone()
            };
            assert!(observe_in(&ticket, &other, &json!({"ok":true}), true).is_none());
            assert!(observe_in(&ticket, &c, &json!({"ok":true}), true).is_some());
        }
    }

    #[test]
    fn news_carries_only_immutable_original_scope_for_exact_package_and_generation() {
        let (c, _, t) = make();
        walk_v2::set_on_for_test(true);
        onboarding::set_under_way(true);
        walk_v2::set_state(Some(StateLines {
            walk_id: Some(7),
            evidence_generation: 4,
            which: c.which.clone(),
            ..Default::default()
        }));
        let made = crate::made_skill::Made {
            name: "generated-skill".into(),
            version: "1".into(),
            sha256: "a".repeat(64),
            description: "generated".into(),
            uses: crate::made_skill::Uses::default(),
            package: "generated-only".into(),
        };
        with_record(|s| {
            s.as_mut().unwrap().original_scope = Some(crate::memory_scope::ScopeSnapshot::of(ASKER))
        });
        with_make(Some(&t), || long_settled(c.key.request, &made));
        news_started(20, &"b".repeat(64));
        assert!(news_asker(20).is_none());
        news_started(20, &made.sha256);
        assert_eq!(news_asker(20).unwrap().person(), Some(c.person.as_str()));
        assert!(news_asker(21).is_none());
        walk_v2::set_state(Some(StateLines {
            walk_id: Some(7),
            evidence_generation: 5,
            which: c.which.clone(),
            ..Default::default()
        }));
        assert!(news_asker(20).is_none());
        walk_v2::set_state(None);
        walk_v2::set_on_for_test(false);
        onboarding::set_under_way(false);
    }
    #[test]
    fn typed_news_ack_round_trips_without_granting_a_result() {
        use crate::provider_worker::{ProviderInput, ProviderOutput};
        let key = format!("ready {}", "a".repeat(64));
        let input = ProviderInput::LongMakeHeard {
            request: 20,
            privacy_generation: 3,
            key: key.clone(),
        };
        let input: ProviderInput =
            serde_json::from_slice(&serde_json::to_vec(&input).unwrap()).unwrap();
        assert!(matches!(
            input,
            ProviderInput::LongMakeHeard {
                request: 20,
                privacy_generation: 3,
                ..
            }
        ));
        let output = ProviderOutput::LongMakeFinished { request: 20, key };
        let value = serde_json::to_value(&output).unwrap();
        assert!(value.get("done").is_none());
        assert!(value.get("success").is_none());
        let output: ProviderOutput = serde_json::from_value(value).unwrap();
        assert!(matches!(
            output,
            ProviderOutput::LongMakeFinished { request: 20, .. }
        ));
    }
    #[test]
    fn one_long_activation_deduplicates_pending_and_completed_keys() {
        let mut f = Flights::default();
        let key = (1, "ready generated".to_owned());
        assert_eq!(claim_flight(&mut f, &key), Flight::Start);
        assert_eq!(claim_flight(&mut f, &key), Flight::Pending);
        assert_eq!(
            claim_flight(&mut f, &(2, "ready another".into())),
            Flight::Refused
        );
        f.active = None;
        f.finished = Some(key.clone());
        assert_eq!(claim_flight(&mut f, &key), Flight::Refused);
        assert_eq!(
            claim_flight(&mut f, &(2, "ready another".into())),
            Flight::Start
        );
    }
    #[test]
    fn long_ack_callback_is_owed_on_refusal_and_early_return() {
        let called = std::cell::Cell::new(false);
        {
            let _ack = Finished(Some(|| called.set(true)));
        }
        assert!(called.get());
    }
    #[test]
    fn missing_dependency_state_is_not_an_empty_successful_list() {
        assert!(!dependencies_ready(None));
        assert!(dependencies_ready(Some(&[])));
        assert!(!dependencies_ready(Some(&[json!({"code":"generated"})])));
    }
    #[test]
    fn exact_package_positive_dependencies_release_a_matched_approval_only() {
        let (c, _, t) = make();
        let sha = "a".repeat(64);
        with_record(|slot| slot.as_mut().unwrap().package = Some(sha.clone()));
        let original = json!({"made":"generated-skill","on":true,"approve_id":"approve-a","needs_link":["generated"],"writes_wait_for_yes":true});
        assert!(observe_in(&t, &c, &original, true).is_none());
        let package = ReadyPackage {
            sha,
            name: "generated-skill".into(),
        };
        let (later, wrong) = approval(&c, "approve-b");
        assert!(
            observe_with_package(
                &wrong,
                &later,
                &json!({"approved":true}),
                true,
                Some(&package)
            )
            .is_none()
        );
        let (_, right) = approval(&c, "approve-a");
        let line = observe_with_package(
            &right,
            &later,
            &json!({"approved":true}),
            true,
            Some(&package),
        )
        .unwrap();
        assert_eq!(line["made"], "generated-skill");
    }
    #[test]
    fn wrong_package_or_refusal_cannot_clear_a_dependency_or_approval_boundary() {
        for wrong in [true, false] {
            let (c, _, t) = make();
            with_record(|slot| slot.as_mut().unwrap().package = Some("a".repeat(64)));
            let original = json!({"made":"generated-skill","on":true,"needs_link":["generated"]});
            assert!(observe_in(&t, &c, &original, true).is_none());
            let package = ReadyPackage {
                sha: if wrong {
                    "b".repeat(64)
                } else {
                    "a".repeat(64)
                },
                name: "generated-skill".into(),
            };
            let told = if wrong {
                json!({"made":"generated-skill","on":true})
            } else {
                json!({"error":"refused","next":"keep this refusal"})
            };
            assert!(observe_with_package(&t, &c, &told, true, Some(&package)).is_none());
        }
    }
    #[test]
    fn failure_rows_are_current_deduplicated_bounded_and_final_fenced() {
        invalidate();
        let c = c(Step::TrySkill, 1);
        let call = call("light_colour", json!({"colour":"blue"}));
        let first = begin_in(c.clone(), &call, Some("turn blue")).unwrap();
        let failed = json!({"ok":false,"next":"original failure"});
        assert!(failed_attempt(&first, &c, &failed, false).is_none());
        assert!(
            failed_attempt(
                &first,
                &Current {
                    generation: 5,
                    ..c.clone()
                },
                &failed,
                true
            )
            .is_none()
        );
        let row = failed_attempt(&first, &c, &failed, true).unwrap();
        assert_eq!(row["outcome"], "failed");
        assert_eq!(row["by"], "light_colour");
        assert_eq!(row["walk_id"], 7);
        assert_eq!(row["evidence_generation"], 4);
        assert!(!publish_failure(
            &first,
            &c,
            &row,
            || false,
            |_| panic!("revoked failure post")
        ));
        let row = failed_attempt(&first, &c, &failed, true).unwrap();
        assert!(publish_failure(&first, &c, &row, || true, |_| true));
        assert!(failed_attempt(&first, &c, &failed, true).is_none());
        let second = Ticket {
            call_id: "call-b".into(),
            ..first.clone()
        };
        let row = failed_attempt(&second, &c, &failed, true).unwrap();
        assert!(publish_failure(&second, &c, &row, || true, |_| true));
        assert!(failed_attempt(&first, &c, &failed, true).is_none());
        let third = Ticket {
            call_id: "call-c".into(),
            ..first
        };
        assert!(failed_attempt(&third, &c, &failed, true).is_none());
        assert_eq!(with_failures(|ledger| ledger.reported.len()), 2);
        assert_eq!(failed["next"], "original failure");
    }
    #[test]
    fn make_failure_requires_actual_retained_package_install_not_pending_or_refused() {
        let (c, _, t) = make();
        let failed = json!({"made":"generated-skill","on":false,"not_on":"native install failed","next":"retain"});
        assert!(failed_attempt(&t, &c, &failed, true).is_none());
        with_record(|slot| slot.as_mut().unwrap().package = Some("a".repeat(64)));
        for extra in [
            json!({"approve_id":"a"}),
            json!({"needs_link":["generated"]}),
            json!({"code_waits_for_yes":true}),
            json!({"dropped":true}),
            json!({"error":"refused"}),
        ] {
            let mut waiting = failed.clone();
            waiting
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert!(failed_attempt(&t, &c, &waiting, true).is_none());
        }
        let row = failed_attempt(&t, &c, &failed, true).unwrap();
        assert_eq!(row["step"], walk_v2::MAKE_SKILL);
        assert_eq!(row["by"], crate::made_skill::MAKE);
        assert!(publish_failure(&t, &c, &row, || true, |_| true));
        assert_eq!(failed["next"], "retain");
    }
    #[test]
    fn only_exact_blue_arguments_and_attributable_blue_ask_start_try() {
        let c = c(Step::TrySkill, 1);
        for words in [
            "Hey Lamp, turn blue.",
            "turn your light blue",
            "Please make it blue!",
        ] {
            assert!(
                begin_in(
                    c.clone(),
                    &call("light_colour", json!({"colour":"blue"})),
                    Some(words)
                )
                .is_some()
            );
        }
        for (name, args, words) in [
            ("light_colour", json!({"colour":"red"}), "turn blue"),
            ("light_off", json!({}), "turn blue"),
            ("light_on", json!({}), "turn blue"),
            (
                "light_colour",
                json!({"colour":"blue","extra":true}),
                "turn blue",
            ),
            ("light_colour", json!({"colour":"blue"}), "don't turn blue"),
            (
                "light_colour",
                json!({"colour":"blue"}),
                "why is the sky blue?",
            ),
            (
                "light_colour",
                json!({"colour":"blue"}),
                "turn red then blue",
            ),
        ] {
            assert!(begin_in(c.clone(), &call(name, args), Some(words)).is_none());
        }
        assert!(
            begin_in(
                Current {
                    heard: false,
                    ..c.clone()
                },
                &call("light_colour", json!({"colour":"blue"})),
                Some("turn blue")
            )
            .is_none()
        );
        assert!(begin_in(c, &call("light_colour", json!({"colour":"blue"})), None).is_none());
    }
    #[test]
    fn blue_completion_needs_success_and_identical_current_ticket() {
        let c = c(Step::TrySkill, 1);
        let call = call("light_colour", json!({"colour":"blue"}));
        let t = begin_in(c.clone(), &call, Some("turn blue")).unwrap();
        for told in [
            json!({"ok":false}),
            json!({"ok":true,"error":"failed"}),
            json!({}),
            json!({"light":"blue"}),
        ] {
            assert!(observe_in(&t, &c, &told, true).is_none());
        }
        assert!(observe_in(&t, &c, &json!({"ok":true}), false).is_none());
        for changed in [
            Current {
                generation: 5,
                ..c.clone()
            },
            Current {
                walk_id: 8,
                ..c.clone()
            },
            Current {
                person: "p-0000000000000002".into(),
                ..c.clone()
            },
            Current {
                step: Step::MakeSkill,
                ..c.clone()
            },
        ] {
            assert!(observe_in(&t, &changed, &json!({"ok":true}), true).is_none());
        }
        let line = observe_in(&t, &c, &json!({"ok":true}), true).unwrap();
        assert_eq!(line["walk_id"], 7);
        assert_eq!(line["evidence_generation"], 4);
        assert_eq!(line["step"], walk_v2::TRY_SKILL);
    }
    #[test]
    fn final_revocation_precedes_any_mailbox_write_and_preserves_next() {
        let (c, _, t) = make();
        let mut told = json!({"made":"generated-skill","description":"generated","on":true,"next":"original next"});
        let line = observe_in(&t, &c, &told, true).unwrap();
        assert!(!publish(
            &t,
            &c,
            &mut told,
            &line,
            || false,
            |_| panic!("revoked append")
        ));
        assert_eq!(told["next"], "original next");
        let retry = observe_in(&t, &c, &told, true).unwrap();
        assert!(publish(&t, &c, &mut told, &retry, || true, |_| true));
        assert_eq!(told["next"], walk_v2::MAKE_READ_BACK_NEXT);
        assert!(observe_in(&t, &c, &told, true).is_none());
    }
    #[test]
    fn failed_append_keeps_retryable_make_and_does_not_replace_next() {
        let (c, _, t) = make();
        let mut told = json!({"made":"generated-skill","on":true,"next":"retain"});
        let line = observe_in(&t, &c, &told, true).unwrap();
        assert!(!publish(&t, &c, &mut told, &line, || true, |_| false));
        assert_eq!(told["next"], "retain");
        assert!(observe_in(&t, &c, &told, true).is_some());
    }
    #[test]
    fn write_and_code_approval_require_the_original_id_and_current_person() {
        for code in [false, true] {
            let (c, _, t) = make();
            let original = json!({"made":"generated-skill","on":!code,"approve_id":"approve-a","writes_wait_for_yes":!code,"code_waits_for_yes":code,"next":"must read back"});
            assert!(observe_in(&t, &c, &original, true).is_none());
            let (later, wrong) = approval(&c, "approve-b");
            assert!(
                observe_in(
                    &wrong,
                    &later,
                    &json!({"approved":true,"on":"generated-skill","task":true}),
                    true
                )
                .is_none()
            );
            let (_, right) = approval(&c, "approve-a");
            let told = if code {
                json!({"on":"generated-skill","task":true})
            } else {
                json!({"approved":true})
            };
            assert!(
                observe_in(
                    &right,
                    &Current {
                        person: "p-0000000000000002".into(),
                        ..later.clone()
                    },
                    &told,
                    true
                )
                .is_none()
            );
            assert!(observe_in(&right, &later, &told, true).is_some());
        }
    }
    #[test]
    fn blocked_links_failed_tasks_and_refusals_never_complete_or_change_next() {
        for blocked in [
            json!({"needs_link":[{"service":"generated"}]}),
            json!({"task":false}),
            json!({"error":"refused"}),
            json!({"approved":false}),
            json!({"code_waits_for_yes":true}),
        ] {
            let (c, _, t) = make();
            let mut told =
                json!({"made":"generated-skill","on":true,"next":"retain required explanation"});
            for (k, v) in blocked.as_object().unwrap() {
                told[k] = v.clone();
            }
            let before = told.clone();
            assert!(observe_in(&t, &c, &told, true).is_none());
            assert_eq!(told, before);
        }
        let (c, _, t) = make();
        assert!(observe_in(&t,&c,&json!({"made":"generated-skill","on":true,"approve_id":"a","needs_link":["generated"]}),true).is_none());
        let (later, a) = approval(&c, "a");
        assert!(observe_in(&a, &later, &json!({"approved":true}), true).is_none());
    }
    #[test]
    fn changed_generation_pause_missing_state_or_new_make_fence_old_work() {
        for state in [
            None,
            Some(StateLines {
                walk_id: Some(7),
                evidence_generation: 5,
                which: Step::MakeSkill.name().into(),
                ..Default::default()
            }),
            Some(StateLines {
                walk_id: Some(7),
                evidence_generation: 4,
                paused: true,
                which: Step::MakeSkill.name().into(),
                ..Default::default()
            }),
        ] {
            let (c, _, t) = make();
            state_changed(state.as_ref());
            assert!(
                observe_in(&t, &c, &json!({"made":"generated-skill","on":true}), true).is_none()
            );
        }
        let (c, _, old) = make();
        let newer = Current {
            key: RequestKey {
                request: 12,
                ..c.key
            },
            ..c.clone()
        };
        begin_in(
            newer,
            &call(
                crate::made_skill::MAKE,
                json!({"request":"different generated skill"}),
            ),
            None,
        )
        .unwrap();
        assert!(observe_in(&old, &c, &json!({"made":"generated-skill","on":true}), true).is_none());
    }
    #[test]
    fn stable_issuer_known_scope_is_required_and_drop_narrow_room_revoke() {
        use crate::memory_scope::{RequestScope, ScopeSnapshot};
        let c = c(Step::MakeSkill, 10);
        let owner = RequestScope::new(c.key, ScopeSnapshot::of(ASKER));
        let lease = owner.lease();
        assert_eq!(current_person(10, &lease), Some(c.person.as_str()));
        assert_eq!(current_person(11, &lease), None);
        lease.narrow_to_room();
        assert_eq!(current_person(10, &lease), None);
        let room = RequestScope::new(c.key, ScopeSnapshot::room());
        assert_eq!(current_person(10, &room.lease()), None);
        let owner = RequestScope::new(c.key, ScopeSnapshot::of(ASKER));
        let lease = owner.lease();
        drop(owner);
        assert_eq!(current_person(10, &lease), None);
    }
    #[test]
    fn skill_admission_requires_the_enrolled_person_and_one_current_walk_snapshot() {
        use crate::memory_scope::{RequestScope, ScopeSnapshot};
        let expected = c(Step::TrySkill, 10);
        let owner = RequestScope::new(expected.key, ScopeSnapshot::of(ASKER));
        let state = StateLines {
            walk_id: Some(expected.walk_id),
            evidence_generation: expected.generation,
            which: expected.which.clone(),
            ..Default::default()
        };
        let exercise = walk_v2::Exercise {
            walk_id: expected.walk_id,
            generation: expected.generation,
            face_target: expected.face_target,
            step: expected.step,
        };
        assert_eq!(
            current_in(10, true, &owner.lease(), state.clone(), exercise.clone()),
            Some(expected.clone())
        );
        let other = RequestScope::new(expected.key, ScopeSnapshot::of("generated-other-person"));
        assert!(
            current_person(10, &other.lease()).is_some(),
            "B is otherwise admitted"
        );
        assert!(current_in(10, true, &other.lease(), state.clone(), exercise.clone()).is_none());
        for changed in [
            StateLines {
                walk_id: Some(8),
                ..state.clone()
            },
            StateLines {
                evidence_generation: 5,
                ..state.clone()
            },
            StateLines {
                paused: true,
                ..state.clone()
            },
        ] {
            assert!(current_in(10, true, &owner.lease(), changed, exercise.clone()).is_none());
        }
        for face_target in [[0; 32], [8; 32]] {
            assert!(
                current_in(
                    10,
                    true,
                    &owner.lease(),
                    state.clone(),
                    walk_v2::Exercise {
                        face_target,
                        ..exercise.clone()
                    }
                )
                .is_none()
            );
        }
        let row = completion(
            json!({"step":walk_v2::TRY_SKILL,"outcome":"done"}),
            &expected,
        );
        assert_eq!(row["face_target"], json!(expected.face_target));
        let changed = Current {
            face_target: [8; 32],
            ..expected.clone()
        };
        assert!(!expected.same_walk_person(&changed));
    }
    #[test]
    fn long_staging_and_activation_are_separate_and_exact_package_bound() {
        let (c, _, t) = make();
        let made = crate::made_skill::Made {
            name: "generated-skill".into(),
            version: "1".into(),
            sha256: "a".repeat(64),
            description: "generated fixture".into(),
            uses: crate::made_skill::Uses::default(),
            package: std::path::PathBuf::from("generated-only"),
        };
        walk_v2::set_state(Some(StateLines {
            walk_id: Some(7),
            evidence_generation: 4,
            which: c.which.clone(),
            ..Default::default()
        }));
        long_settled(c.key.request, &made);
        assert!(with_record(|s| s.as_ref().unwrap().package.is_none()));
        with_make(Some(&t), || long_settled(c.key.request, &made));
        assert_eq!(
            with_record(|s| s.as_ref().unwrap().package.clone()),
            Some(made.sha256)
        );
        assert!(with_record(|s| s.as_ref().unwrap().evidence.ready(c.evidence())).is_none());
        let later = Current {
            key: RequestKey {
                request: 20,
                ..c.key
            },
            heard: false,
            ..c.clone()
        };
        with_record(|s| {
            let r = s.as_mut().unwrap();
            assert_eq!(
                r.evidence.observe(
                    later.evidence(),
                    MakeReply::Long { request: 999 },
                    &json!({"made":"generated-skill","on":true})
                ),
                MakeUpdate::Stale
            );
            assert_eq!(
                r.evidence.observe(
                    later.evidence(),
                    MakeReply::Long {
                        request: c.key.request
                    },
                    &json!({"made":"generated-skill","on":true,"task":false})
                ),
                MakeUpdate::Waiting
            );
            assert_eq!(
                r.evidence.observe(
                    later.evidence(),
                    MakeReply::Long {
                        request: c.key.request
                    },
                    &json!({"made":"generated-skill","on":true,"task":true})
                ),
                MakeUpdate::Ready
            );
        });
        walk_v2::set_state(None);
    }
}
