//! "Stop that task": the voice's half (`stop_agent_task`).
//!
//! The person asks the lamp to stop a piece of work handed over that is
//! still going ("stop that task", "cancel the poem one"). The model calls
//! [`STOP`] with the person's words for it (`which`) or its work id
//! (`task`). The voice finds the one meant among the work going now (the
//! tasks part's `tasks_now` record and each task's ask), and sends the
//! tasks part's `stop`:
//!
//! - request `{"op":"stop","guard":<as cancel>,"id":<task id>}`;
//! - answer `{"id":<id>,"stop":"stopped"|"unconfirmed"|"unresolved"|"not_started"|"remote"|"cannot_stop"|"not_running"}`,
//!   at the top level and again in `data`; `busy` while the task is being
//!   handed over. The tasks part waits up to 30 s for the engine's
//!   confirmation (`direct::STOP_CONFIRM_MOST`; `unconfirmed` past it) and
//!   answers within 32 s: the lamp speaks within [`STOP_WAIT`], and the
//!   answer is read on by itself.
//!
//! "That one", or no words, means the only work going. Several going, and
//! words that don't single one out: the model is told to ask which one,
//! naming each by its own ask, shortened, never by its agent. None going:
//! nothing is running. What the lamp says is one short line for the
//! answer, from [`crate::skill_words`], said once: the model is told those
//! words and nothing else, so no claim is made the tasks part did not make.
//!
//! Work the person stopped ends with `stopped_by_person`. Its stop line
//! was said already, so the task news never tells it as stopped, and never
//! again ([`ended_quietly`], [`hand_over_ended_quietly`]). Work whose stop
//! was never confirmed and that then failed, or ended `stopped`, is told. The
//! task is kept as stopped here before its stop is sent, so its end is never
//! told in the window before the answer ([`keep_stopped`]), and let go again
//! if the answer says no stop happened ([`kept_as_asked`]).
//!
//! At most one stop per task is in flight ([`InFlight`]): another for it
//! meanwhile answers `unconfirmed` from the first, with no thread or
//! exchange of its own, and at most [`MOST_IN_FLIGHT`] stops wait at once.
//! The `stop` goes on the tasks part's trusted `voice.sock`: no other
//! client may stop a task.
use crate::agent_tasks::{Place, ask, guard, label_of, nonce};
use crate::skill_words::{
    STOP_BUSY_LINE, STOP_CANNOT_STOP_LINE, STOP_COULD_NOT_LINE, STOP_NOT_KNOWN_LINE,
    STOP_NOT_RUNNING_LINE, STOP_NOT_STARTED_LINE, STOP_NOTHING_OF_YOURS_LINE,
    STOP_NOTHING_RUNNING_LINE, STOP_REMOTE_LINE, STOP_STOPPED_LINE, STOP_UNCONFIRMED_LINE,
    STOP_UNSURE_LINE,
};
use lamp_gemini::Tool;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

/// The model's function.
pub const STOP: &str = "stop_agent_task";
/// [`STOP`]'s parameter for the person's words for the work.
pub const WHICH: &str = "which";
/// [`STOP`]'s parameter for the work's id, as its hand-over answered it.
pub const TASK: &str = "task";
/// The reason, or code, a task the person stopped ends with (lamp-tasks).
pub const STOPPED_BY_PERSON: &str = "stopped_by_person";

/// The longest the person waits for the stop's answer before the lamp
/// speaks. The tasks part answers `stopped` only once the engine confirmed
/// it, and answers `unconfirmed` past its own `STOP_CONFIRM_MOST` (30 s):
/// the voice never holds the turn longer than this. Past this, the lamp says the stop was
/// asked and is not confirmed yet ([`STOP_UNCONFIRMED_LINE`]), and the
/// exchange goes on by itself on its own thread.
pub const STOP_WAIT: Duration = Duration::from_secs(3);
/// How long that thread reads the `stop` answer: past the longest the
/// tasks part takes (32 s, its `STOP_REQUEST_DEADLINE`), so its reply is
/// never cut off and a stop is never left half-asked.
pub const STOP_READ: Duration = Duration::from_secs(33);
/// Time between one try and the next while the tasks part is not sure.
const AGAIN_AFTER: Duration = Duration::from_millis(100);

/// The work this voice started, each by its store and id, with the memory
/// id of the person whose yes started it (`agent_tasks::Asker::person`:
/// the lamp's owner, heard), or none (#8995), and what they asked for, as
/// "<agent>: <task>", with the request they asked it in (#10672,
/// [`asked_by`]). A stop sees only the speaker's own ([`handed_by`]).
// ponytail: memory only, the last HANDED_BY_MOST; work started before a
// restart, or from elsewhere, is nobody's to stop by voice. Keep it on
// disk if that matters.
type HandedBy = (String, u64, Option<String>, (String, u64));
static HANDED_BY: Mutex<VecDeque<HandedBy>> = Mutex::new(VecDeque::new());
const HANDED_BY_MOST: usize = 64;

/// Work `id` of `store` was started on `person`'s yes (none: not the
/// owner's, or not heard), asking for `asked` in the request `asked_in`.
pub(crate) fn keep_handed_by(
    store: &str,
    id: u64,
    person: Option<&str>,
    (asked, asked_in): (&str, u64),
) {
    if let Ok(mut all) = HANDED_BY.lock() {
        all.retain(|(kept, kept_id, _, _)| !(kept == store && *kept_id == id));
        if all.len() >= HANDED_BY_MOST {
            all.pop_front();
        }
        all.push_back((
            store.to_owned(),
            id,
            person.map(str::to_owned),
            (asked.to_owned(), asked_in),
        ));
    }
}

/// Whether work `id` of `store` was started on `speaker`'s own yes: a
/// known speaker only, and only their own work.
pub(crate) fn handed_by(store: &str, id: u64, speaker: Option<&str>) -> bool {
    speaker.is_some_and(|speaker| asked_by(store, id, speaker).is_some())
}

/// What `person` asked for in work `id` of `store`, and the request they
/// asked it in, when it was started on their own yes (#10672): the one
/// record [`handed_by`] reads too.
pub(crate) fn asked_by(store: &str, id: u64, person: &str) -> Option<(String, u64)> {
    HANDED_BY.lock().ok().and_then(|all| {
        all.iter()
            .find(|(kept, kept_id, by, _)| {
                kept == store && *kept_id == id && by.as_deref() == Some(person)
            })
            .map(|(_, _, _, asked)| asked.clone())
    })
}

/// The states of `tasks_now` (each entry's `state`) in which work is still
/// going and can be stopped: at work, starting, waiting for the person,
/// handed over and not looked at yet, or confirmed and waiting in the
/// tasks part's dispatch queue (`queued`, the Reviewer's P2 5 on #8996:
/// its stop answers `not_started`, and it is never launched).
const GOING: [&str; 6] = [
    "working",
    "starting",
    "installing",
    "needs_input",
    "unknown",
    "queued",
];

/// Whether `tasks_now` entry `task` is work going: its `state` one of
/// [`GOING`]. Any other state (`idle`, `failed`, a word not known here), or
/// none, is not.
fn is_going(task: &Value) -> bool {
    task["state"]
        .as_str()
        .is_some_and(|state| GOING.contains(&state))
}

/// Words that never single out a piece of work: "stop that one", "cancel
/// the task", "the one I asked for", "hey lamp", and the agents' names (work is never
/// named by its agent).
const NOT_NAMING: [&str; 49] = [
    "the", "that", "this", "these", "those", "one", "ones", "task", "tasks", "work", "job", "stop",
    "cancel", "please", "and", "for", "with", "what", "which", "thing", "you", "your", "doing",
    "running", "agent", "can", "could", "just", "about", "now", "it's", "claude", "code", "codex",
    "devin", "opencode", "hermes", "openclaw", "harness", "lamp", "asked", "gave", "started",
    "handed", "over", "going", "earlier", "all", "hey",
];

/// The tasks the voice asked to stop lately, by store and id: their end is
/// never told as news ([`ended_quietly`]). At most this many are kept.
const MOST_KEPT: usize = 64;
static STOPPED_HERE: Mutex<VecDeque<(String, u64)>> = Mutex::new(VecDeque::new());

/// How long after the lamp said a stop was not confirmed yet its
/// confirmed end is still told, once, as [`crate::skill_words::NewsWords::stopped_as_asked`]
/// (the lamp row on #8996: Hermes confirmed 3.74 s after the call, past
/// the 3 s budget, and the lamp then said nothing). Past it, quiet.
pub(crate) const TOLD_AGAIN_WITHIN: Duration = Duration::from_secs(30);
/// A task the lamp told "not confirmed yet" (`unconfirmed`, `unsure` or
/// `unresolved`): its store and id, when, and the one end of it news may
/// tell ([`EndSeen::observation`], the first one read in the window).
struct ToldUnconfirmed {
    store: String,
    id: u64,
    at: Instant,
    end: Option<u64>,
}
/// The [`ToldUnconfirmed`] marks, at most [`MOST_KEPT`].
static TOLD_UNCONFIRMED: Mutex<VecDeque<ToldUnconfirmed>> = Mutex::new(VecDeque::new());

/// The most stops in flight at once, of different tasks: past it a stop
/// is refused at once, so the threads waiting on the tasks part stay few.
pub(crate) const MOST_IN_FLIGHT: usize = 4;
/// The stops in flight, by the tasks part's socket, store and task id.
static IN_FLIGHT: Mutex<BTreeSet<(PathBuf, String, u64)>> = Mutex::new(BTreeSet::new());

/// One stop in flight for a task (the Reviewer-lead's P3 1 on #8996): held
/// by its stop's thread, and let go when that thread ends (or is never
/// started). Per task rather than one for all, so a stop of one piece of
/// work never waits on another's slow engine; [`MOST_IN_FLIGHT`] bounds
/// them all. Nothing joins its thread at shutdown: it holds only a socket
/// read bounded by [`STOP_READ`], the tasks part finishes a stop sent
/// whether or not its answer is read, and the stop stays kept here.
struct InFlight((PathBuf, String, u64));

impl InFlight {
    /// The stop of task `id` of `store` on `socket` may go; or the outcome
    /// to answer at once: `unconfirmed` while one for it is in flight (its
    /// answer is not in yet), `refused` with [`MOST_IN_FLIGHT`] in flight.
    fn take(socket: &std::path::Path, store: &str, id: u64) -> Result<Self, &'static str> {
        let key = (socket.to_path_buf(), store.to_owned(), id);
        let Ok(mut flying) = IN_FLIGHT.lock() else {
            return Err("refused");
        };
        if flying.contains(&key) {
            return Err("unconfirmed");
        }
        if flying.len() >= MOST_IN_FLIGHT {
            return Err("refused");
        }
        flying.insert(key.clone());
        Ok(Self(key))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        if let Ok(mut flying) = IN_FLIGHT.lock() {
            flying.remove(&self.0);
        }
    }
}

/// Whether a stop that answered `outcome` stays kept as asked here: one
/// that stopped, was sent and is not confirmed yet, or dropped a task not
/// begun. Any other (it had ended, cannot be stopped from here, a refusal)
/// stopped nothing, so the task's end is news as any.
fn kept_as_asked(outcome: &str) -> bool {
    matches!(
        outcome,
        "stopped" | "unconfirmed" | "not_started" | UNSURE | UNRESOLVED
    )
}

/// A piece of work going now: its id and its ask, shortened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Going {
    pub id: u64,
    pub label: String,
}

/// Which work a stop is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// No work is going.
    Nothing,
    /// This one.
    One(u64),
    /// The person must say which of these.
    AskWhich(Vec<Going>),
}

/// [`STOP`] as the model is given it.
pub fn tool() -> Tool {
    Tool {
        name: STOP.into(),
        description: "Stop a piece of work you handed over that is still going, when the \
                      person asks to stop or cancel it (\"stop that task\", \"cancel the poem \
                      one\", \"never mind the parser one\"). Call it for such an ask even when \
                      you are not sure any is going: its answer says when nothing is, so never \
                      guess at other work instead. Never on your own, and never to stop your \
                      own speech. Say only what its answer tells you to, once."
            .into(),
        parameters: Some(json!({
            "type": "object",
            "properties": {
                WHICH: {
                    "type": "string",
                    "description": "Their words for the work, if they named it (\"the poem one\"). Leave it out for \"that one\" or \"it\"."
                },
                TASK: {
                    "type": "string",
                    "description": "The work_id of the work, if its hand-over gave you one and they mean that work."
                }
            }
        })),
        silent: false,
    }
}

/// What the model is told to say: `line`, once, and nothing more.
pub(crate) fn say(line: &str) -> String {
    format!(
        "Say only this, once, in the conversation's language: \"{line}\" Add nothing else, and call nothing more."
    )
}

/// The line said for the tasks part's answer `outcome` to a stop; the
/// line for a refusal for any other.
pub(crate) fn line_for(outcome: &str) -> &'static str {
    match outcome {
        "stopped" => STOP_STOPPED_LINE,
        "unconfirmed" => STOP_UNCONFIRMED_LINE,
        UNSURE | UNRESOLVED => STOP_UNSURE_LINE,
        "not_started" => STOP_NOT_STARTED_LINE,
        "remote" => STOP_REMOTE_LINE,
        "cannot_stop" => STOP_CANNOT_STOP_LINE,
        "not_running" => STOP_NOT_RUNNING_LINE,
        "busy" => STOP_BUSY_LINE,
        // Nothing was sent, as any refusal: the could-not line.
        _ => STOP_COULD_NOT_LINE,
    }
}

/// What the model is told for the tasks part's answer `outcome`.
pub(crate) fn told(outcome: &str) -> Value {
    json!({"stop": outcome, "next": say(line_for(outcome))})
}

/// What the model is told when no work is going.
fn nothing_running() -> Value {
    json!({"stop": "nothing_running", "next": say(STOP_NOTHING_RUNNING_LINE)})
}

/// What the model is told when work is going but none is the speaker's.
fn nothing_of_yours() -> Value {
    json!({"stop": "nothing_of_yours", "next": say(STOP_NOTHING_OF_YOURS_LINE)})
}

/// What the model is told when the speaker is not known (#8995).
fn not_known() -> Value {
    json!({"stop": "not_known", "next": say(STOP_NOT_KNOWN_LINE)})
}

/// What the model is told when the person must say which work: each by
/// its own ask, never by its agent, and its work id, so the call after
/// their answer names the one they chose by id (words that did not single
/// it out would only ask again).
pub(crate) fn ask_which(works: &[Going]) -> Value {
    let labels: Vec<&str> = works.iter().map(|work| work.label.as_str()).collect();
    let ids: Vec<String> = works.iter().map(|work| work.id.to_string()).collect();
    let named = labels
        .iter()
        .map(|label| format!("\"{label}\""))
        .collect::<Vec<_>>()
        .join(" or ");
    let next = match works {
        [only] => format!(
            "Ask them in one short question whether they mean the work {named}. Name it only by those words, never by its agent. Stop nothing until they say; if they say yes, call stop_agent_task again with task \"{}\".",
            only.id
        ),
        _ => {
            let by_id = works
                .iter()
                .map(|work| format!("\"{}\" is task \"{}\"", work.label, work.id))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Ask them in one short question which one to stop: {named}. Name each only by those words, never by its agent. Stop nothing until they say; then call stop_agent_task again with the task of the one they chose ({by_id})."
            )
        }
    };
    json!({"which": labels, "work_ids": ids, "next": next})
}

/// The content words of `text`: lowercase, three letters or more, none of
/// [`NOT_NAMING`].
fn content_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|word| word.trim_matches('\'').to_lowercase())
        .filter(|word| word.chars().count() >= 3 && !NOT_NAMING.contains(&word.as_str()))
        .collect()
}

/// `word` (lowercase) without its common English inflection, so either
/// form of a word stems alike (the lamp row on #8996: "battery" for
/// "batteries"): a possessive 's, a plural -s, -es or -ies (as -y), and
/// -ing, -ed or -ied (as -y), with a doubled last letter after -ing or -ed
/// made single ("planning", "plan"). Never a stem under three letters.
fn stem(word: &str) -> String {
    let word = word
        .strip_suffix("'s")
        .or_else(|| word.strip_suffix('\''))
        .unwrap_or(word);
    let long = |rest: &str| rest.len() >= 3;
    if let Some(rest) = word.strip_suffix("ies").filter(|rest| long(rest)) {
        return format!("{rest}y");
    }
    if let Some(rest) = word.strip_suffix("ied").filter(|rest| long(rest)) {
        return format!("{rest}y");
    }
    if let Some(rest) = word.strip_suffix("es").filter(|rest| {
        long(rest)
            && ["s", "x", "z", "ch", "sh"]
                .iter()
                .any(|end| rest.ends_with(end))
    }) {
        return rest.to_owned();
    }
    if let Some(rest) = word
        .strip_suffix("ing")
        .or_else(|| word.strip_suffix("ed"))
        .filter(|rest| long(rest))
    {
        let mut letters = rest.chars().rev();
        return match (letters.next(), letters.next()) {
            (Some(last), Some(before))
                if last == before && rest.len() > 3 && !"aeioulsz".contains(last) =>
            {
                rest[..rest.len() - last.len_utf8()].to_owned()
            }
            _ => rest.to_owned(),
        };
    }
    if let Some(rest) = word
        .strip_suffix('s')
        .filter(|rest| long(rest) && !["s", "u", "i"].iter().any(|end| rest.ends_with(end)))
    {
        return rest.to_owned();
    }
    word.to_owned()
}

/// How many of `said` words the work's `label` holds: a word alike, one
/// beginning the other ("poem", "poems") from four letters, or two alike
/// once stemmed ([`stem`]: "battery", "batteries"). A stem is never taken
/// as a prefix: "planning" stems to "plan", which "Planet" begins.
fn score(said: &[String], label: &str) -> usize {
    let asked = content_words(label);
    let stems: Vec<String> = asked.iter().map(|word| stem(word)).collect();
    said.iter()
        .filter(|word| {
            asked.iter().any(|known| {
                known == *word
                    || (known.len().min(word.len()) >= 4
                        && (known.starts_with(word.as_str()) || word.starts_with(known.as_str())))
            }) || stems.contains(&stem(word))
        })
        .count()
}

/// The work a stop is for, among `going`, from the person's words `which`.
/// Only work every one of their words names is taken: a word that names
/// none of it ("the Paris trip" for "Plan the London trip", the Reviewer's
/// P2 1 on #8996) asks, never stops the best match.
pub(crate) fn choose(going: &[Going], which: Option<&str>) -> Choice {
    if going.is_empty() {
        return Choice::Nothing;
    }
    let said = content_words(which.unwrap_or_default());
    let labels =
        |chosen: &[&Going]| -> Vec<Going> { chosen.iter().map(|&work| work.clone()).collect() };
    if said.is_empty() {
        return match going {
            [only] => Choice::One(only.id),
            _ => Choice::AskWhich(going.to_vec()),
        };
    }
    let scored: Vec<(usize, &Going)> = going
        .iter()
        .map(|work| (score(&said, &work.label), work))
        .collect();
    let best = scored.iter().map(|(score, _)| *score).max().unwrap_or(0);
    if best == 0 {
        return Choice::AskWhich(going.to_vec());
    }
    let top: Vec<&Going> = scored
        .iter()
        .filter(|(score, _)| *score == best)
        .map(|(_, work)| *work)
        .collect();
    match top.as_slice() {
        [only] if best == said.len() => Choice::One(only.id),
        _ => Choice::AskWhich(labels(&top)),
    }
}

/// The ids of the tasks `record` (`tasks_now`) gives as going.
fn going_ids(record: &Value) -> Vec<u64> {
    record["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| is_going(task))
        .filter_map(|task| task["task"].as_u64())
        .collect()
}

/// The asks of tasks `ids` (`get_task`'s `text`) on `socket`, all asked at
/// once, each within `deadline`: the stop's wait is one exchange, never
/// one per task going.
fn asks_of(socket: &std::path::Path, ids: &[u64], deadline: Duration) -> BTreeMap<u64, String> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = ids
            .iter()
            .map(|&id| {
                let handle = scope.spawn(move || {
                    ask(socket, &json!({"op":"get_task","id":id}), deadline)
                        .filter(|got| got.get("ok") == Some(&json!(true)))
                        .and_then(|got| got["text"].as_str().map(str::to_owned))
                });
                (id, handle)
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|(id, handle)| Some((id, handle.join().ok()??)))
            .collect()
    })
}

/// The work going now, from the tasks part's `tasks_now` `record`, each
/// with its ask as `asked_of` gives it. A make handed to the lamp's agent is
/// not the person's work. One whose ask could not be read (None) is left
/// out: it may be a make brief, so it is never offered or stopped.
pub(crate) fn going_in(record: &Value, asked_of: impl Fn(u64) -> Option<String>) -> Vec<Going> {
    record["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| is_going(task))
        .filter_map(|task| {
            let id = task["task"].as_u64()?;
            let asked = asked_of(id)?;
            if crate::made_skill::is_brief(&asked) {
                return None;
            }
            let label = label_of(&asked);
            Some(Going {
                id,
                label: if label.is_empty() {
                    "the work you handed over".to_owned()
                } else {
                    label
                },
            })
        })
        .collect()
}

/// What the model's [`TASK`] names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Named {
    /// No `task`: left out, null, or blank.
    Unnamed,
    /// A work id.
    Id(u64),
    /// A `task` given that is no work id ("not-a-work-id", -7, 7.5, true):
    /// never taken as [`Named::Unnamed`] (the Reviewer's P2 4 on #8996).
    Malformed,
}

/// The [`TASK`] in `args`, as [`Named`].
pub(crate) fn named_in(args: &Value) -> Named {
    match args.get(TASK) {
        None | Some(Value::Null) => Named::Unnamed,
        Some(Value::String(said)) if said.trim().is_empty() => Named::Unnamed,
        Some(Value::String(said)) => said.trim().parse().map_or(Named::Malformed, Named::Id),
        Some(Value::Number(said)) => said.as_u64().map_or(Named::Malformed, Named::Id),
        Some(_) => Named::Malformed,
    }
}

/// Run [`STOP`] at `place`. Whether the tasks part answered.
///
/// One foreground budget, [`STOP_WAIT`] (or `deadline`, if shorter), holds
/// the reads and the wait for the stop's answer together (the Reviewer's
/// P2 7 on #8996): the stop's answer is waited for only what the reads
/// left of it, then read on by itself ([`stop_aside`], [`STOP_READ`]).
///
/// On the way to the stop: `tasks_now`, then every going task's ask at
/// once ([`asks_of`]), then the stop, guarded from `tasks_now`'s own reply
/// (a stop needs no fresh revision, so no `status` read before it). A work
/// id from the model counts only when it is one of the work going: never a
/// make brief or work already over, and never another task in its place
/// (the Reviewer's P2 1 on #8996): the person is asked.
///
/// Only the `speaker`'s own work is seen (#8995): work this voice started
/// on their yes ([`handed_by`]). Another person's is never read, named,
/// asked about or stopped, and a speaker not known (none: not the lamp's
/// owner, heard) is told so with nothing read.
pub fn run(
    place: &Place,
    args: &Value,
    request: u64,
    speaker: Option<&str>,
    deadline: Duration,
) -> (Value, bool) {
    if speaker.is_none() {
        eprintln!(
            "lamp-voice: tasks: request {request}: {STOP}: the speaker is not known, nothing read"
        );
        return (not_known(), true);
    }
    run_among(
        place,
        args,
        request,
        &|store, id| handed_by(store, id, speaker),
        deadline,
    )
}

/// [`run`] over the work going that `owns` (store, id) holds as the
/// speaker's.
fn run_among(
    place: &Place,
    args: &Value,
    request: u64,
    owns: &dyn Fn(&str, u64) -> bool,
    deadline: Duration,
) -> (Value, bool) {
    let started = Instant::now();
    let budget = deadline.min(STOP_WAIT);
    let left = || budget.saturating_sub(started.elapsed());
    let socket = place.directory.join("request.sock");
    let named = named_in(args);
    let Some(record) = ask(&socket, &json!({"op":"tasks_now"}), left()) else {
        return (unreached(place), false);
    };
    if record.get("ok") != Some(&json!(true)) {
        eprintln!("lamp-voice: tasks: request {request}: {STOP} could not read the work going");
        return (told("refused"), true);
    }
    let store = record["store_id"].as_str().unwrap_or_default().to_owned();
    let all_going = going_ids(&record);
    let ids: Vec<u64> = all_going
        .iter()
        .copied()
        .filter(|&id| owns(&store, id))
        .collect();
    let asks = asks_of(&socket, &ids, left());
    let going = going_in(&record, |id| asks.get(&id).cloned());
    let unread = ids.iter().any(|id| !asks.contains_key(id));
    // Work going whose ask could not be read: never "nothing is running".
    if going.is_empty() && unread {
        eprintln!("lamp-voice: tasks: request {request}: {STOP} could not read the work going");
        return (told("refused"), true);
    }
    let which = args.get(WHICH).and_then(Value::as_str);
    // `which` given but not words (`{"which":7}`, an id in the wrong field):
    // never read as no words, which would take the only work going.
    let which_malformed = !matches!(args.get(WHICH), None | Some(Value::Null | Value::String(_)));
    let only_this =
        |id: u64| -> Vec<Going> { going.iter().filter(|work| work.id == id).cloned().collect() };
    // Never another task stopped in place of the one named, whatever the
    // words match: the person is asked about the work that is going.
    let ask_instead = || match choose(&going, which) {
        Choice::One(only) => Choice::AskWhich(only_this(only)),
        choice => choice,
    };
    let choice = match named {
        Named::Id(id) if going.iter().any(|work| work.id == id) => Choice::One(id),
        // Not one of the work going (over, a make brief, unread, unknown).
        Named::Id(id) => {
            eprintln!("lamp-voice: tasks: request {request}: {STOP}: task {id} is not work going");
            ask_instead()
        }
        // Given but no work id at all (the Reviewer's P2 4 on #8996): never
        // taken as no id, so never the only work going in its place.
        Named::Malformed => {
            eprintln!("lamp-voice: tasks: request {request}: {STOP}: a task that is no work id");
            ask_instead()
        }
        Named::Unnamed if which_malformed => {
            eprintln!("lamp-voice: tasks: request {request}: {STOP}: a which that is no words");
            ask_instead()
        }
        Named::Unnamed => choose(&going, which),
    };
    // Work going whose ask could not be read beside the one chosen by words
    // alone (the Reviewer-lead's P3 3 and the Reviewer's P2 1 on #8996):
    // the person may mean the one not seen, so they are asked whether they
    // mean the one that reads. Its id, from that question, still stops it.
    let choice = match choice {
        Choice::One(id) if unread && named != Named::Id(id) => {
            eprintln!(
                "lamp-voice: tasks: request {request}: {STOP}: work going whose ask could not be read, asked which"
            );
            Choice::AskWhich(only_this(id))
        }
        choice => choice,
    };
    let id = match choice {
        Choice::Nothing if all_going.len() > ids.len() => return (nothing_of_yours(), true),
        Choice::Nothing => return (nothing_running(), true),
        Choice::AskWhich(labels) => {
            eprintln!(
                "lamp-voice: tasks: request {request}: {STOP}: {} pieces of work going, asked which",
                labels.len()
            );
            return (ask_which(&labels), true);
        }
        Choice::One(id) => id,
    };
    let Some(guard) = guard(&record, format!("voice-{request}-stop-{}", nonce())) else {
        return (told("refused"), true);
    };
    let line = json!({"op":"stop","guard":guard,"id":id});
    // On the trusted route: the tasks part takes a stop from the voice only.
    let voice = place.directory.join("voice.sock");
    let flight = match InFlight::take(&voice, &store, id) {
        Ok(flight) => flight,
        Err(outcome) => {
            eprintln!(
                "lamp-voice: tasks: request {request}: {STOP}: task {id}: a stop already in flight or too many: {outcome}"
            );
            return (told(outcome), true);
        }
    };
    // Kept before the stop is sent (the Reviewer-lead's P3 2 on #8996):
    // the task part may write the task stopped before its answer comes, and
    // its end is never news in that window. Let go if nothing was stopped.
    keep_stopped(&store, id);
    let kept = store.clone();
    // What the reads left of the foreground budget, never a fresh one.
    let outcome = stop_aside(voice, line, left(), move |outcome| {
        if !kept_as_asked(outcome) {
            let_go_stopped(&store, id);
        }
        eprintln!("lamp-voice: tasks: request {request}: {STOP}: task {id}: {outcome}");
        drop(flight);
    });
    // Its thread never started, or the trusted socket could not be reached
    // (`unsent`): nothing was sent, so it is let go and never "I asked it".
    if !kept_as_asked(&outcome) {
        let_go_stopped(&kept, id);
    }
    // Said "not confirmed yet": its end, if confirmed within
    // [`TOLD_AGAIN_WITHIN`], is told once (the lamp row on #8996). Marked
    // after the answer, never before: a stop confirmed in the budget is
    // never told twice.
    // Any other answer drops an earlier stop's mark: a second stop
    // confirmed in the budget is never told again.
    if matches!(outcome.as_str(), "unconfirmed" | UNSURE | UNRESOLVED) {
        keep_told_unconfirmed(&kept, id, Instant::now());
    } else {
        drop_told_unconfirmed(&kept, id);
    }
    if outcome == UNSENT {
        eprintln!(
            "lamp-voice: tasks: request {request}: {STOP}: task {id}: the trusted socket could not be reached, nothing sent"
        );
    }
    (told(&outcome), true)
}

/// The tasks part's `stop` answer `answer` as one outcome: `stop` read at
/// the top level, else inside `data`. One it doesn't say, or a refusal, is
/// `refused`; `busy` (the task is being handed over right now) is its own;
/// a store not yet sure is `unconfirmed`. None (no answer in time) is
/// `unconfirmed`: the stop was sent.
pub(crate) fn outcome_of(answer: Option<&Value>) -> String {
    let Some(answer) = answer else {
        return "unconfirmed".to_owned();
    };
    let outcome = if answer.get("ok") == Some(&json!(true)) {
        answer
            .get("stop")
            .or_else(|| answer.get("data").and_then(|data| data.get("stop")))
            .and_then(Value::as_str)
            .unwrap_or("refused")
    } else {
        match answer["error"].as_str() {
            Some("busy") => "busy",
            Some("uncertain" | "timeout") => "unconfirmed",
            _ => "refused",
        }
    };
    if line_for(outcome) == STOP_COULD_NOT_LINE {
        "refused".to_owned()
    } else {
        outcome.to_owned()
    }
}

/// The outcome of a stop never sent: the tasks part's trusted socket is
/// missing or nobody listens on it (the Reviewer's P3 on #8996). Said with
/// the could-not line, never "I asked it to stop".
pub(crate) const UNSENT: &str = "unsent";
/// The outcome of a stop whose socket did not connect within the wait: it
/// may yet be sent, or not. Kept as asked (its thread lets it go if the
/// connect then fails), and said with [`STOP_UNSURE_LINE`], never "I asked
/// it to stop".
pub(crate) const UNSURE: &str = "unsure";
/// The tasks part's answer for a stop it took but could not yet resolve,
/// with nothing sent to the engine: said and kept as [`UNSURE`].
pub(crate) const UNRESOLVED: &str = "unresolved";

/// A connect held this long on `socket`, for a test only: a tasks part
/// whose listen backlog is full, which on Linux blocks a unix-socket
/// connect with no timeout.
#[cfg(test)]
static SLOW_CONNECT: Mutex<Option<(PathBuf, Duration)>> = Mutex::new(None);

/// Connect to the tasks part's trusted `socket` for a stop: blocking, so
/// only ever on the stop's own thread ([`stop_aside`]).
fn connect_stop(socket: &std::path::Path) -> std::io::Result<std::os::unix::net::UnixStream> {
    #[cfg(test)]
    if let Some(slow) = SLOW_CONNECT.lock().ok().and_then(|slow| {
        slow.as_ref()
            .filter(|(known, _)| known == socket)
            .map(|(_, slow)| *slow)
    }) {
        std::thread::sleep(slow);
    }
    std::os::unix::net::UnixStream::connect(socket)
}

/// Send `line` (a `stop`) on a thread of its own, which reads its answer
/// for up to [`STOP_READ`] and asks again while the store is not sure
/// (`uncertain`, `timeout`), never on `busy`. A `conflict` (a tasks part
/// from before a stop needed no fresh revision, its guard stale) is asked
/// once more with a fresh guard from `status`. `done` gets the outcome
/// there. The outcome comes back here if it came within `wait`, else
/// `unconfirmed` at once: the voice's turn is never held for the engine.
/// The socket is connected on that thread too, never the caller's (on
/// Linux a connect to a socket whose listen backlog is full blocks with no
/// timeout), and the thread says first whether it connected. One that
/// can't be is [`UNSENT`], as nothing was sent; no word within `wait` is
/// [`UNSURE`]: it may yet be sent.
fn stop_aside(
    socket: std::path::PathBuf,
    line: Value,
    wait: Duration,
    done: impl FnOnce(&str) + Send + 'static,
) -> String {
    let began = Instant::now();
    let (reached, connecting) = std::sync::mpsc::channel();
    let (sent, answered) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("lamp-voice-task-stop".into())
        .spawn(move || {
            let Ok(connected) = connect_stop(&socket) else {
                let _ = reached.send(false);
                done(UNSENT);
                return;
            };
            let _ = reached.send(true);
            let started = Instant::now();
            let left = || STOP_READ.saturating_sub(started.elapsed());
            let mut line = line;
            let mut fresh = false;
            let mut connected = Some(connected);
            let answer = loop {
                let answer = match connected.take() {
                    Some(stream) => crate::tools::exchange_on(
                        stream,
                        &line,
                        left(),
                        crate::tools::MAX_TASKS_ANSWER_BYTES,
                    ),
                    None => ask(&socket, &line, left()),
                };
                let conflict = answer
                    .as_ref()
                    .is_some_and(|answer| answer["error"] == "conflict");
                if conflict && !fresh {
                    fresh = true;
                    let renewed =
                        ask(&socket, &json!({"op":"status"}), left()).and_then(|status| {
                            let id = line["guard"]["request_id"].as_str().unwrap_or("voice-stop");
                            guard(&status, format!("{id}-again"))
                        });
                    if let Some(renewed) = renewed {
                        line["guard"] = renewed;
                        continue;
                    }
                }
                let again = answer
                    .as_ref()
                    .and_then(|answer| answer["error"].as_str())
                    .is_some_and(|code| matches!(code, "uncertain" | "timeout"));
                if !again || left() <= AGAIN_AFTER {
                    break answer;
                }
                std::thread::sleep(AGAIN_AFTER);
            };
            let outcome = outcome_of(answer.as_ref());
            done(&outcome);
            let _ = sent.send(outcome);
        });
    if spawned.is_err() {
        return "refused".to_owned();
    }
    match connecting.recv_timeout(wait) {
        Ok(true) => {}
        Ok(false) => return UNSENT.to_owned(),
        Err(_) => return UNSURE.to_owned(),
    }
    answered
        .recv_timeout(wait.saturating_sub(began.elapsed()))
        .unwrap_or_else(|_| "unconfirmed".to_owned())
}

/// What the model is told when the tasks part did not answer: not set up
/// only while the file it needs is missing, as `check_agent_task` says.
fn unreached(place: &Place) -> Value {
    match &place.needs {
        Some(needs) if !needs.exists() => json!({"error": crate::agent_tasks::NOT_SET_UP}),
        _ => crate::tools::unavailable(),
    }
}

/// Keep task `id` of `store` as one the voice asked to stop.
pub(crate) fn keep_stopped(store: &str, id: u64) {
    if let Ok(mut kept) = STOPPED_HERE.lock() {
        if kept
            .iter()
            .any(|(known, kept_id)| known == store && *kept_id == id)
        {
            return;
        }
        if kept.len() >= MOST_KEPT {
            kept.pop_front();
        }
        kept.push_back((store.to_owned(), id));
    }
}

/// Task `id` of `store` is no longer one the voice asked to stop: its stop
/// stopped nothing.
fn let_go_stopped(store: &str, id: u64) {
    if let Ok(mut kept) = STOPPED_HERE.lock() {
        kept.retain(|(known, kept_id)| !(known == store && *kept_id == id));
    }
}

/// Whether the voice asked to stop task `id` of `store`.
fn stopped_here(store: &str, id: u64) -> bool {
    STOPPED_HERE.lock().is_ok_and(|kept| {
        kept.iter()
            .any(|(known, kept_id)| known == store && *kept_id == id)
    })
}

/// Mark task `id` of `store` as told its stop was not confirmed yet, at
/// `at`: replacing any mark it had.
pub(crate) fn keep_told_unconfirmed(store: &str, id: u64, at: Instant) {
    if let Ok(mut kept) = TOLD_UNCONFIRMED.lock() {
        kept.retain(|mark| !(mark.store == store && mark.id == id));
        if kept.len() >= MOST_KEPT {
            kept.pop_front();
        }
        kept.push_back(ToldUnconfirmed {
            store: store.to_owned(),
            id,
            at,
            end: None,
        });
    }
}

/// Drop task `id` of `store`'s told-unconfirmed mark: a later stop of it
/// was answered otherwise ("Okay, I stopped it.", or nothing stopped), so
/// its end is never told again as [`crate::skill_words::NewsWords::stopped_as_asked`].
fn drop_told_unconfirmed(store: &str, id: u64) {
    if let Ok(mut kept) = TOLD_UNCONFIRMED.lock() {
        kept.retain(|mark| !(mark.store == store && mark.id == id));
    }
}

/// Whether task `id` of `store` holds a told-unconfirmed mark, for tests.
#[cfg(test)]
pub(crate) fn told_unconfirmed(store: &str, id: u64) -> bool {
    TOLD_UNCONFIRMED
        .lock()
        .is_ok_and(|kept| kept.iter().any(|mark| mark.store == store && mark.id == id))
}

/// Whether `end` of task `id` of `store` is the end of a stop told "not
/// confirmed yet": seen within [`TOLD_AGAIN_WITHIN`] of the mark, by the
/// end's own time, never the read's. Never used up by a read: an end news
/// read but did not say yet (someone talking, a gate) is told at a later
/// read, and the news key (`<store>:<id>:<observation>`, kept as told and
/// offered) says it once. The first end seen holds the mark, so no other
/// end of that task is ever told this way.
fn told_again(store: &str, id: u64, end: EndSeen) -> bool {
    let Ok(mut kept) = TOLD_UNCONFIRMED.lock() else {
        return false;
    };
    let Some(mark) = kept
        .iter_mut()
        .find(|mark| mark.store == store && mark.id == id)
    else {
        return false;
    };
    let apart = end
        .at
        .saturating_duration_since(mark.at)
        .max(mark.at.saturating_duration_since(end.at));
    if apart > TOLD_AGAIN_WITHIN {
        return false;
    }
    *mark.end.get_or_insert(end.observation) == end.observation
}

/// Whether `value` says it ended for [`STOPPED_BY_PERSON`]: its `code` or
/// `reason`, or the end's words.
pub(crate) fn says_stopped_by_person(value: &Value) -> bool {
    ["code", "reason", "answer"]
        .iter()
        .any(|key| value[*key].as_str().map(str::trim) == Some(STOPPED_BY_PERSON))
}

/// Whether the settled look `data` at task `id` of `store` is the end of
/// a stop the person asked for: news never tells it, or again. That is
/// only a task ended `stopped_by_person`, the tasks part's word that the
/// person's stop ended it. Work the voice asked to stop that ended
/// `stopped` without it (its stop never confirmed, the Reviewer's P2 3 on
/// #8996) is told as stopped, work that failed anyway as a failure, and
/// work that finished anyway as done. The voice's own mark
/// ([`keep_stopped`]) never hides an end. A `stopped_by_person` end of a
/// stop the lamp told "not confirmed yet", `end` seen within
/// [`TOLD_AGAIN_WITHIN`] of that ([`told_again`]), is not quiet: the news
/// says [`crate::skill_words::NewsWords::stopped_as_asked`] only, once by
/// its key.
pub fn ended_quietly(store: &str, id: u64, data: &Value, end: Option<EndSeen>) -> bool {
    says_stopped_by_person(data) && !end.is_some_and(|end| told_again(store, id, end))
}

/// A settled look at a task, as news reads it: its observation and when
/// it was seen (the read's time less its age).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndSeen {
    pub observation: u64,
    pub at: Instant,
}

/// Whether the hand-over of list `item` of `store` ended because the
/// person stopped it: never told as a hand-over that failed.
pub fn hand_over_ended_quietly(store: &str, item: &Value) -> bool {
    says_stopped_by_person(&item["dispatch"])
        || item["id"]
            .as_u64()
            .is_some_and(|id| stopped_here(store, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_tasks::tests::tasks_part;
    use std::path::Path;

    const ENGINE_NAMES: [&str; 8] = [
        "Claude", "Codex", "Devin", "OpenCode", "Hermes", "OpenClaw", "Harness", "engine",
    ];

    fn going(id: u64, label: &str) -> Going {
        Going {
            id,
            label: label.into(),
        }
    }

    /// [`super::run`] over all the work going, as the tests before #8995's
    /// speaker rule: whose work it is is [`stop_only_the_speakers_own_work`]'s.
    fn run(place: &Place, args: &Value, request: u64, deadline: Duration) -> (Value, bool) {
        run_among(place, args, request, &|_, _| true, deadline)
    }

    fn place(directory: &Path) -> Place {
        let flags: Vec<String> = ["--tasks-dir".to_owned(), directory.display().to_string()].into();
        crate::agent_tasks::take(&flags).unwrap().0.unwrap()
    }

    /// The person's words name the work across common inflections, either
    /// way round ("the solar battery one" for "solar batteries", "fixing"
    /// for "Fix"), from the lamp row on #8996; a word that really differs
    /// ("Paris" for "London") still asks.
    #[test]
    fn stop_words_match_across_inflection_and_a_different_word_asks() {
        let solar = crate::agent_tasks::label_of(
            "Research home solar batteries across several review sites and write me a short report.",
        );
        let only = [going(4, &solar)];
        for which in [
            "the solar battery one",
            "Hey Lamp, stop the solar battery one.",
            "the battery's research",
        ] {
            assert_eq!(choose(&only, Some(which)), Choice::One(4), "{which}");
        }
        let fix = [going(9, "Fix the parser")];
        for which in ["the one fixing parsers", "the fixed parser's one"] {
            assert_eq!(choose(&fix, Some(which)), Choice::One(9), "{which}");
        }
        let battery = [going(3, "Compare one solar battery")];
        assert_eq!(
            choose(&battery, Some("the solar batteries")),
            Choice::One(3)
        );
        // A stem is never a prefix of another word: "planning" is no "Planet".
        let planet = [going(8, "Planet facts for my kid")];
        for which in ["the planning one", "the reading one", "the parsing one"] {
            assert!(
                matches!(choose(&planet, Some(which)), Choice::AskWhich(_)),
                "{which}"
            );
        }
        let ready = [going(6, "Get the ready list and the parsnip soup")];
        for which in ["the reading one", "the parsing one"] {
            assert!(
                matches!(choose(&ready, Some(which)), Choice::AskWhich(_)),
                "{which}"
            );
        }
        let trip = [going(7, "Plan the London trip")];
        for which in ["the Paris trip", "the Paris trips", "planning Paris"] {
            assert!(
                matches!(choose(&trip, Some(which)), Choice::AskWhich(_)),
                "{which}"
            );
        }
    }

    /// "Stop that task" with one piece of work going: that one, whatever
    /// words name nothing in particular.
    #[test]
    fn stop_one_running_task_is_that_task() {
        let only = [going(9, "Fix the parser")];
        for which in [None, Some("that one"), Some("stop it"), Some("the task")] {
            assert_eq!(choose(&only, which), Choice::One(9), "{which:?}");
        }
        // Its words single out one of several.
        let two = [
            going(9, "Fix the parser"),
            going(7, "Write a short poem about tea"),
        ];
        assert_eq!(choose(&two, Some("the poem one")), Choice::One(7));
        assert_eq!(choose(&two, Some("cancel the parser")), Choice::One(9));
        assert_eq!(choose(&[], None), Choice::Nothing);
    }

    /// Several going and no words that single one out: ask which, each by
    /// its own words, never by its agent.
    #[test]
    fn stop_several_running_asks_which_by_their_words() {
        let two = [
            going(9, "Fix the parser"),
            going(7, "Write a short poem about tea"),
        ];
        for which in [
            None,
            Some("that one"),
            Some("the Claude one"),
            Some("the garden"),
        ] {
            let Choice::AskWhich(works) = choose(&two, which) else {
                panic!("{which:?}: not asked which");
            };
            assert_eq!(works, two);
            let told = ask_which(&works);
            assert_eq!(told["work_ids"], json!(["9", "7"]));
            let next = told["next"].as_str().unwrap();
            assert!(next.contains("\"Fix the parser\""), "{next}");
            assert!(next.contains("\"Write a short poem about tea\""), "{next}");
            assert!(next.contains("never by its agent"), "{next}");
            for engine in ENGINE_NAMES {
                assert!(!next.contains(engine), "{engine}: {next}");
            }
        }
    }

    /// Each answer of the tasks part's `stop` is its one line, and the
    /// model is told to say only that, once.
    #[test]
    fn stop_each_outcome_maps_to_its_one_line() {
        for (outcome, line) in [
            ("stopped", "Okay, I stopped it."),
            (
                "unconfirmed",
                "I asked it to stop, but I couldn't confirm it yet.",
            ),
            ("not_started", "Okay, I won't start it."),
            (
                "remote",
                "That one is running on your computer, and I can't stop it from here yet.",
            ),
            ("not_running", "That one had already finished."),
            (
                "cannot_stop",
                "Sorry, I can't stop that one right now. It'll keep going until it's done.",
            ),
            (
                "busy",
                "I can't stop it just this second. Ask me again in a moment.",
            ),
            ("something_new", "I couldn't stop it just now."),
            (UNSENT, "I couldn't stop it just now."),
            (
                UNSURE,
                "I tried to stop it, but I can't tell yet whether it worked.",
            ),
        ] {
            assert_eq!(line_for(outcome), line, "{outcome}");
            let told = told(outcome);
            let next = told["next"].as_str().unwrap();
            assert!(next.contains(&format!("\"{line}\"")), "{next}");
            assert!(next.contains("Say only this, once"), "{next}");
            assert_eq!(next.matches(line).count(), 1, "{next}");
        }
    }

    /// The tasks part's `unresolved` (nothing was sent to the engine, and it
    /// can't yet tell): said as unsure, kept as asked like `unsure`; an
    /// answer it doesn't know is still a refusal.
    #[test]
    fn stop_unresolved_is_unsure_and_kept() {
        assert_eq!(UNRESOLVED, "unresolved");
        let answer = json!({"ok":true,"id":7,"stop":"unresolved"});
        assert_eq!(outcome_of(Some(&answer)), "unresolved");
        let in_data = json!({"ok":true,"data":{"id":7,"stop":"unresolved"}});
        assert_eq!(outcome_of(Some(&in_data)), "unresolved");
        assert_eq!(line_for("unresolved"), STOP_UNSURE_LINE);
        assert!(kept_as_asked("unresolved"));
        assert!(
            told("unresolved")["next"]
                .as_str()
                .unwrap()
                .contains(STOP_UNSURE_LINE)
        );
        let unknown = json!({"ok":true,"id":7,"stop":"unresolvable"});
        assert_eq!(outcome_of(Some(&unknown)), "refused");
        assert!(!kept_as_asked("refused"));
    }

    /// No line the lamp says names an agent or a technical word.
    #[test]
    fn stop_no_line_names_an_engine() {
        let lines = [
            STOP_STOPPED_LINE,
            STOP_UNCONFIRMED_LINE,
            STOP_NOT_STARTED_LINE,
            STOP_REMOTE_LINE,
            STOP_CANNOT_STOP_LINE,
            STOP_NOT_RUNNING_LINE,
            STOP_NOTHING_RUNNING_LINE,
            STOP_NOTHING_OF_YOURS_LINE,
            STOP_NOT_KNOWN_LINE,
            STOP_COULD_NOT_LINE,
            STOP_BUSY_LINE,
            STOP_UNSURE_LINE,
        ];
        for line in lines {
            for word in
                ENGINE_NAMES
                    .iter()
                    .chain(&["task", "engine", "agent", "stopped_by_person", "_"])
            {
                assert!(
                    !line.to_lowercase().contains(&word.to_lowercase()),
                    "{word}: {line}"
                );
            }
        }
    }

    /// End to end against a fake tasks part: one piece of work going, a
    /// stop sent for it with its guard, and the answer said; several
    /// going, nothing sent; none, nothing running.
    #[test]
    fn stop_against_the_tasks_part_sends_stop_for_the_one_going() {
        let directory = std::env::temp_dir().join(format!("task-stop-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let seen = tasks_part(
            &directory,
            vec![
                (
                    "request.sock",
                    json!({"ok":true,"store_id":"s-stop","revision":4,"tasks":[
                        {"task":9,"agent":"claude","target":"office","state":"working"},
                        {"task":7,"agent":"codex","target":"office","state":"idle"}]}),
                ),
                (
                    "request.sock",
                    json!({"ok":true,"text":"Fix the parser","target":{"engine":"claude"}}),
                ),
                // The stop on the trusted route only.
                (
                    "voice.sock",
                    json!({"ok":true,"data":{"id":9,"stop":"stopped"}}),
                ),
            ],
        );
        let (answered, ok) = run(&place(&directory), &json!({}), 5, Duration::from_secs(10));
        assert!(ok, "{answered}");
        assert_eq!(answered["stop"], "stopped");
        let sent: Vec<Value> = seen.try_iter().collect();
        assert_eq!(sent[0], json!({"op":"tasks_now"}));
        assert_eq!(sent[1], json!({"op":"get_task","id":9}));
        // The guard is `tasks_now`'s own: no `status` read before the stop.
        assert_eq!(sent[2]["op"], "stop");
        assert_eq!(sent[2]["id"], 9);
        assert_eq!(sent[2]["guard"]["store_id"], "s-stop");
        assert_eq!(sent[2]["guard"]["revision"], 4);
        // Its end is never news.
        assert!(stopped_here("s-stop", 9));
        std::fs::remove_dir_all(&directory).unwrap();

        let directory = std::env::temp_dir().join(format!("task-stop-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let _seen = tasks_part(
            &directory,
            vec![(
                "request.sock",
                json!({"ok":true,"tasks":[{"task":7,"agent":"codex","target":"office","state":"idle"}]}),
            )],
        );
        // #8995 B1 (lamp-b028, 4 Dec 00:56): with nothing handed over the
        // model skipped the tool and guessed at an app's workout; it is told
        // to call it even then, and the call says nothing is going.
        assert!(
            tool().description.contains(
                "even when you are not sure any is going: its answer says when nothing is"
            )
        );
        let (answered, _) = run(&place(&directory), &json!({}), 6, Duration::from_secs(10));
        assert_eq!(answered["stop"], "nothing_running");
        assert!(
            answered["next"]
                .as_str()
                .unwrap()
                .contains(STOP_NOTHING_RUNNING_LINE)
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// #8995 (RL's P2 on #9685): a stop sees only the speaker's own work,
    /// started on their yes. Another person's going work is never read,
    /// named, asked about or stopped: not by no words, not by "that one",
    /// not by its own words, not by its work id. The speaker's own still
    /// stops; a speaker not known reads nothing.
    #[test]
    fn stop_only_the_speakers_own_work() {
        const STORE: &str = "s-own-8995";
        keep_handed_by(
            STORE,
            9,
            Some("p-me"),
            ("Claude Code: plan the London trip", 1),
        );
        keep_handed_by(STORE, 7, Some("p-other"), ("Claude Code: book a table", 2));
        keep_handed_by(STORE, 5, None, ("Claude Code: tidy the notes", 3));
        assert!(handed_by(STORE, 9, Some("p-me")));
        assert!(!handed_by(STORE, 7, Some("p-me")));
        assert!(!handed_by(STORE, 5, None), "no speaker owns nothing");
        let record = |ids: &[u64]| {
            let tasks: Vec<Value> = ids
                .iter()
                .map(|id| json!({"task":id,"agent":"claude","target":"office","state":"working"}))
                .collect();
            json!({"ok":true,"store_id":STORE,"revision":4,"tasks":tasks})
        };
        let mine = json!({"ok":true,"text":"Plan the London trip","target":{"engine":"claude"}});
        let stopped = json!({"ok":true,"data":{"id":9,"stop":"stopped"}});
        // One stop on its own tasks part: what it was sent, and its answer.
        let stop =
            |tag: &str, answers: Vec<(&'static str, Value)>, args: Value, speaker: Option<&str>| {
                let directory =
                    std::env::temp_dir().join(format!("ts-own-{tag}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&directory);
                std::fs::create_dir_all(&directory).unwrap();
                let seen = tasks_part(&directory, answers);
                let (answered, _) = super::run(
                    &place(&directory),
                    &args,
                    8,
                    speaker,
                    Duration::from_secs(5),
                );
                let sent: Vec<Value> = seen.try_iter().collect();
                std::fs::remove_dir_all(&directory).unwrap();
                (answered, sent)
            };
        let never_theirs = |answered: &Value, sent: &[Value]| {
            assert!(!answered.to_string().contains("parser"), "{answered}");
            for line in sent {
                assert_ne!(
                    line["id"], 7,
                    "another person's work read or stopped: {line}"
                );
                assert_ne!(line["id"], 5, "nobody's work read or stopped: {line}");
            }
        };
        let theirs_and_mine = || {
            vec![
                ("request.sock", record(&[7, 9, 5])),
                ("request.sock", mine.clone()),
                ("voice.sock", stopped.clone()),
            ]
        };
        // No words, and "that one": the speaker's own only, stopped.
        for (tag, args) in [("none", json!({})), ("that", json!({"which":"that one"}))] {
            let (answered, sent) = stop(tag, theirs_and_mine(), args, Some("p-me"));
            assert_eq!(answered["stop"], "stopped", "{tag}: {answered}");
            assert_eq!(sent.last().unwrap()["op"], "stop");
            assert_eq!(sent.last().unwrap()["id"], 9);
            never_theirs(&answered, &sent);
        }
        // Another person's work by its words, or by its id: never named or
        // stopped; the speaker is asked only about their own.
        for (tag, args) in [
            ("words", json!({"which":"the parser one"})),
            ("id", json!({"task":"7"})),
        ] {
            let answers = vec![
                ("request.sock", record(&[7, 9, 5])),
                ("request.sock", mine.clone()),
            ];
            let (answered, sent) = stop(tag, answers, args, Some("p-me"));
            assert_eq!(
                answered["which"],
                json!(["Plan the London trip"]),
                "{tag}: {answered}"
            );
            assert!(
                sent.iter().all(|line| line["op"] != "stop"),
                "{tag}: {sent:?}"
            );
            never_theirs(&answered, &sent);
        }
        // Only another person's work going: nothing of theirs, nothing read.
        let (answered, sent) = stop(
            "other",
            vec![("request.sock", record(&[7, 5]))],
            json!({}),
            Some("p-me"),
        );
        assert_eq!(answered["stop"], "nothing_of_yours", "{answered}");
        assert_eq!(sent, [json!({"op":"tasks_now"})]);
        never_theirs(&answered, &sent);
        // The other person stops their own, never the speaker's.
        let answers = vec![
            ("request.sock", record(&[9, 7])),
            (
                "request.sock",
                json!({"ok":true,"text":"Fix the parser","target":{"engine":"claude"}}),
            ),
            (
                "voice.sock",
                json!({"ok":true,"data":{"id":7,"stop":"stopped"}}),
            ),
        ];
        let (answered, sent) = stop("theirs", answers, json!({}), Some("p-other"));
        assert_eq!(answered["stop"], "stopped", "{answered}");
        assert!(sent.iter().all(|line| line["id"] != 9), "{sent:?}");
        // A speaker not known: told so, nothing asked of the tasks part.
        let (answered, sent) = stop("unknown", theirs_and_mine(), json!({}), None);
        assert_eq!(answered["stop"], "not_known", "{answered}");
        assert!(sent.is_empty(), "{sent:?}");
    }

    /// The tasks part's answer: `stop` at the top level first, else in
    /// `data`; `busy` (being handed over) is its own line, never stopped;
    /// a store not sure, or no answer in time, is not confirmed.
    #[test]
    fn stop_answer_reads_the_top_level_then_data_and_busy_is_never_stopped() {
        let both = json!({"ok":true,"id":9,"stop":"not_running","data":{"id":9,"stop":"stopped"}});
        assert_eq!(outcome_of(Some(&both)), "not_running");
        let in_data = json!({"ok":true,"data":{"id":9,"stop":"remote"}});
        assert_eq!(outcome_of(Some(&in_data)), "remote");
        let busy = json!({"ok":false,"error":"busy"});
        assert_eq!(outcome_of(Some(&busy)), "busy");
        assert_ne!(line_for("busy"), STOP_STOPPED_LINE);
        let unsure = json!({"ok":false,"error":"uncertain"});
        assert_eq!(outcome_of(Some(&unsure)), "unconfirmed");
        assert_eq!(outcome_of(None), "unconfirmed");
        let refused = json!({"ok":false,"error":"bad_request"});
        assert_eq!(outcome_of(Some(&refused)), "refused");
        let unknown = json!({"ok":true,"stop":"exploded"});
        assert_eq!(outcome_of(Some(&unknown)), "refused");
    }

    /// The tasks part may take 32 s to answer a stop (up to 30 s for the
    /// engine's confirmation): its answer is read for
    /// at least 33 s, on a thread of its own, and the lamp speaks within
    /// the wait, saying the stop is not confirmed yet; the late answer is
    /// still read whole.
    #[test]
    fn stop_never_holds_the_turn_for_a_slow_engine() {
        assert!(STOP_READ >= Duration::from_secs(33));
        assert!(STOP_WAIT < STOP_READ);
        let directory = std::env::temp_dir().join(format!("task-stop-slow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let socket = directory.join("request.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            use std::io::{BufRead, Write};
            let mut stream = listener.incoming().next().unwrap().unwrap();
            let mut line = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap();
            std::thread::sleep(Duration::from_millis(800));
            writeln!(stream, "{}", json!({"ok":true,"id":4,"stop":"stopped"})).unwrap();
        });
        let (late, heard) = std::sync::mpsc::channel();
        let started = Instant::now();
        let said = stop_aside(
            socket,
            json!({"op":"stop","id":4}),
            Duration::from_millis(100),
            move |outcome| late.send(outcome.to_owned()).unwrap(),
        );
        assert!(
            started.elapsed() < Duration::from_millis(600),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(said, "unconfirmed");
        assert_eq!(
            heard.recv_timeout(Duration::from_secs(5)).unwrap(),
            "stopped"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A stop the person asked for ends quietly: its end is never told as
    /// a stop or a failure; an ordinary stop still is, and work stopped
    /// here that finished anyway is told as done.
    #[test]
    fn stop_news_stays_silent_on_stopped_by_person() {
        let by_person = json!({"state":"failed","code":STOPPED_BY_PERSON,"answer":""});
        assert!(ended_quietly("s1", 41, &by_person, None));
        let by_reason = json!({"state":"stopped","reason":STOPPED_BY_PERSON});
        assert!(ended_quietly("s1", 41, &by_reason, None));
        let ordinary = json!({"state":"stopped","answer":"I could not reach the repository."});
        assert!(!ended_quietly("s1", 42, &ordinary, None));
        // Asked to stop here, but ended `stopped` with no word that the
        // person's stop did it (its stop unconfirmed): told.
        keep_stopped("s1", 43);
        assert!(!ended_quietly("s1", 43, &ordinary, None));
        assert!(!ended_quietly("s2", 43, &ordinary, None));
        assert!(!ended_quietly(
            "s1",
            43,
            &json!({"state":"idle","answer":"Done."}),
            None,
        ));
        assert!(hand_over_ended_quietly(
            "s1",
            &json!({"id":50,"dispatch":{"state":"not_sent","code":STOPPED_BY_PERSON}})
        ));
        assert!(!hand_over_ended_quietly(
            "s1",
            &json!({"id":51,"dispatch":{"state":"not_sent","code":"expired"}})
        ));
    }

    /// A stop the engine never confirmed, then the task really failed: that
    /// failure is told as any failure, never dropped; one that finished is
    /// told as done; and one that ended `stopped` with no
    /// `stopped_by_person` (the Reviewer's P2 3 on #8996: its stop never
    /// confirmed) is told as stopped. Only the person's confirmed stop
    /// stays quiet.
    #[test]
    fn stop_a_failure_after_an_unconfirmed_stop_is_told() {
        keep_stopped("s-unconfirmed", 44);
        let failed = json!({"state":"failed","answer":"I could not reach the repository."});
        assert!(!ended_quietly("s-unconfirmed", 44, &failed, None));
        assert!(!ended_quietly(
            "s-unconfirmed",
            44,
            &json!({"state":"stopped","answer":""}),
            None,
        ));
        assert!(ended_quietly(
            "s-unconfirmed",
            44,
            &json!({"state":"stopped","answer":STOPPED_BY_PERSON}),
            None,
        ));
        assert!(!ended_quietly(
            "s-unconfirmed",
            44,
            &json!({"state":"idle","answer":"Done."}),
            None,
        ));
    }

    /// A stop told "not confirmed yet" whose `stopped_by_person` end comes
    /// within [`TOLD_AGAIN_WITHIN`] of the mark, by the end's own time, is
    /// told (the lamp row on #8996: Hermes confirmed 3.74 s after the
    /// call): for that one end only, as often as news reads it until its
    /// key is told, so a news item not yet said is never lost. An end 25 s
    /// after the mark read at 35 s is told; one past 30 s, or with no mark
    /// (confirmed in the budget), is quiet; an end of any other kind is
    /// news as any.
    #[test]
    fn stop_told_unconfirmed_then_confirmed_is_told_once_within_30_s() {
        let by_person = json!({"state":"stopped","code":STOPPED_BY_PERSON,"answer":""});
        let ago = |secs: u64| {
            Instant::now()
                .checked_sub(Duration::from_secs(secs))
                .unwrap()
        };
        let seen = |observation: u64, at: Instant| Some(EndSeen { observation, at });
        keep_told_unconfirmed("s-late", 1, Instant::now());
        assert!(!ended_quietly(
            "s-late",
            1,
            &by_person,
            seen(1, Instant::now())
        ));
        // Read again before it was said: still told; never another end.
        assert!(!ended_quietly(
            "s-late",
            1,
            &by_person,
            seen(1, Instant::now())
        ));
        assert!(ended_quietly(
            "s-late",
            1,
            &by_person,
            seen(2, Instant::now())
        ));
        // Ended 25 s after the mark, read 35 s after it: told.
        keep_told_unconfirmed("s-late", 5, ago(35));
        assert!(!ended_quietly("s-late", 5, &by_person, seen(1, ago(10))));
        // Ended 31 s after the mark: quiet.
        keep_told_unconfirmed("s-late", 2, ago(31));
        assert!(ended_quietly(
            "s-late",
            2,
            &by_person,
            seen(1, Instant::now())
        ));
        assert!(ended_quietly(
            "s-late",
            3,
            &by_person,
            seen(1, Instant::now())
        ));
        keep_told_unconfirmed("s-late", 4, Instant::now());
        let failed = json!({"state":"failed","answer":"I could not reach the repository."});
        assert!(!ended_quietly(
            "s-late",
            4,
            &failed,
            seen(1, Instant::now())
        ));
        assert!(!ended_quietly(
            "s-late",
            4,
            &json!({"state":"idle","answer":"Done."}),
            seen(1, Instant::now())
        ));
    }

    /// A first stop said "couldn't confirm", then a second one confirmed in
    /// the budget ("Okay, I stopped it."): its mark is dropped, so the end
    /// is never told again as "It's stopped now.".
    #[test]
    fn stop_a_second_stop_confirmed_in_budget_drops_the_mark() {
        keep_told_unconfirmed("s-second", 7, Instant::now());
        let record = json!({"ok":true,"store_id":"s-second","revision":3,"tasks":[
            {"task":7,"agent":"hermes","target":"lamp","state":"working"}]});
        let directory = fresh("task-stop-second");
        let _seen = by_op(
            &directory,
            record,
            vec![(7, "Plan the London trip")],
            Duration::ZERO,
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
        );
        let (answered, _) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
        assert_eq!(answered["stop"], "stopped", "{answered}");
        let by_person = json!({"state":"stopped","code":STOPPED_BY_PERSON,"answer":""});
        let end = Some(EndSeen {
            observation: 1,
            at: Instant::now(),
        });
        assert!(ended_quietly("s-second", 7, &by_person, end));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// End to end: a stop past the budget (said unconfirmed) is marked; one
    /// confirmed in it ("Okay, I stopped it.") is not.
    #[test]
    fn stop_past_the_budget_is_marked_and_one_in_it_is_not() {
        let record = json!({"ok":true,"store_id":"s-told-late","revision":3,"tasks":[
            {"task":7,"agent":"hermes","target":"lamp","state":"working"}]});
        let directory = fresh("task-stop-told-late");
        let _seen = by_op_slow(
            &directory,
            record.clone(),
            vec![(7, "Plan the London trip")],
            Duration::ZERO,
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            Duration::from_millis(1_500),
        );
        let (answered, _) = run(
            &place(&directory),
            &json!({}),
            8,
            Duration::from_millis(500),
        );
        assert_eq!(answered["stop"], "unconfirmed", "{answered}");
        assert!(told_unconfirmed("s-told-late", 7));
        std::fs::remove_dir_all(&directory).unwrap();
        let record = json!({"ok":true,"store_id":"s-told-in-time","revision":3,"tasks":[
            {"task":7,"agent":"hermes","target":"lamp","state":"working"}]});
        let directory = fresh("task-stop-told-in-time");
        let _seen = by_op(
            &directory,
            record,
            vec![(7, "Plan the London trip")],
            Duration::ZERO,
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
        );
        let (answered, _) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
        assert_eq!(answered["stop"], "stopped", "{answered}");
        assert!(!told_unconfirmed("s-told-in-time", 7));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A fake tasks part answering each line by its op, each connection on
    /// a thread of its own (so asks sent at once are answered at once):
    /// `tasks_now` with `record`, `get_task` with `asks` after `slow`,
    /// `status` with the store, and each `stop` with the next of `stops`.
    /// Both sockets answer alike; a `stop` on `request.sock` is refused
    /// `untrusted`, as the tasks part refuses it.
    fn by_op(
        directory: &Path,
        record: Value,
        asks: Vec<(u64, &'static str)>,
        slow: Duration,
        stops: Vec<Value>,
    ) -> std::sync::mpsc::Receiver<(Value, Instant)> {
        by_op_slow(directory, record, asks, slow, stops, Duration::ZERO)
    }

    /// [`by_op`], each `stop` answered after `stop_slow`.
    fn by_op_slow(
        directory: &Path,
        record: Value,
        asks: Vec<(u64, &'static str)>,
        slow: Duration,
        stops: Vec<Value>,
        stop_slow: Duration,
    ) -> std::sync::mpsc::Receiver<(Value, Instant)> {
        use std::io::{BufRead, Write};
        let (sent, seen) = std::sync::mpsc::channel();
        let stops = std::sync::Arc::new(Mutex::new(VecDeque::from(stops)));
        for name in ["request.sock", "voice.sock"] {
            let listener = std::os::unix::net::UnixListener::bind(directory.join(name)).unwrap();
            let (record, asks, stops, sent) =
                (record.clone(), asks.clone(), stops.clone(), sent.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let (record, asks, stops, sent) =
                        (record.clone(), asks.clone(), stops.clone(), sent.clone());
                    std::thread::spawn(move || {
                        let mut line = String::new();
                        std::io::BufReader::new(&stream)
                            .read_line(&mut line)
                            .unwrap();
                        let asked: Value = serde_json::from_str(&line).unwrap();
                        let _ = sent.send((asked.clone(), Instant::now()));
                        let answer = match asked["op"].as_str().unwrap() {
                            "tasks_now" => record,
                            "get_task" => {
                                std::thread::sleep(slow);
                                asks.iter()
                                    .find(|(id, _)| Some(*id) == asked["id"].as_u64())
                                    .map_or(
                                        json!({"ok":false,"error":"not_found"}),
                                        |(_, text)| json!({"ok":true,"text":text}),
                                    )
                            }
                            "status" => json!({"ok":true,"store_id":"s-by-op","revision":9}),
                            "stop" if name == "request.sock" => {
                                json!({"ok":false,"error":"untrusted"})
                            }
                            "stop" => {
                                std::thread::sleep(stop_slow);
                                stops
                                    .lock()
                                    .unwrap()
                                    .pop_front()
                                    .unwrap_or(json!({"ok":false,"error":"bad_request"}))
                            }
                            _ => json!({"ok":false,"error":"bad_request"}),
                        };
                        let _ = writeln!(stream, "{answer}");
                    });
                }
            });
        }
        seen
    }

    fn fresh(name: &str) -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("voice-task-stop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// A work id from the model stops only work in the voice's own going
    /// set: never a make brief, never work already over. Named so, the
    /// person is asked about the work that is going; nothing is stopped.
    #[test]
    fn stop_a_named_id_only_among_the_work_going() {
        let record = json!({"ok":true,"store_id":"s-by-op","revision":3,"tasks":[
            {"task":9,"agent":"openclaw","target":"lamp","state":"working"},
            {"task":7,"agent":"claude","target":"office","state":"working"},
            {"task":5,"agent":"codex","target":"office","state":"idle"}]});
        let asks = vec![
            (9, "Write one lamp skill (lampOS lamp-skills): a timer"),
            (7, "Fix the parser"),
            (5, "Write a short poem about tea"),
        ];
        for named in ["9", "5", "404"] {
            let directory = fresh(&format!("task-stop-named-{named}"));
            let seen = by_op(
                &directory,
                record.clone(),
                asks.clone(),
                Duration::ZERO,
                vec![],
            );
            let (answered, ok) = run(
                &place(&directory),
                &json!({"task": named}),
                8,
                Duration::from_secs(5),
            );
            assert!(ok, "{answered}");
            assert_eq!(
                answered["which"],
                json!(["Fix the parser"]),
                "{named}: {answered}"
            );
            let ops: Vec<Value> = seen
                .try_iter()
                .map(|(line, _)| line["op"].clone())
                .collect();
            assert!(!ops.contains(&json!("stop")), "{named}: {ops:?}");
            std::fs::remove_dir_all(&directory).unwrap();
        }
        // The one going, named: stopped, its guard from `tasks_now`'s reply.
        let directory = fresh("task-stop-named-7");
        let seen = by_op(
            &directory,
            record,
            asks,
            Duration::ZERO,
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
        );
        let (answered, _) = run(
            &place(&directory),
            &json!({"task":7}),
            8,
            Duration::from_secs(5),
        );
        assert_eq!(answered["stop"], "stopped", "{answered}");
        let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
        let stop = sent.iter().find(|line| line["op"] == "stop").unwrap();
        assert_eq!(stop["id"], 7);
        assert_eq!(stop["guard"]["store_id"], "s-by-op");
        assert_eq!(stop["guard"]["revision"], 3);
        assert!(!sent.iter().any(|line| line["op"] == "status"), "{sent:?}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A `task` given but not a work id (the Reviewer's P2 4 on #8996) is
    /// never taken as no id: with one task going, it stops nothing and the
    /// person is asked about that task, as for an id of no work going. So
    /// is a `which` that is no words. No id, or a blank or null one, still
    /// stops the only work going.
    #[test]
    fn stop_a_malformed_work_id_stops_nothing_and_asks() {
        let record = json!({"ok":true,"store_id":"s-by-op","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let asks = vec![(7, "Plan the London trip")];
        let malformed = [
            json!({"task":"not-a-work-id"}),
            json!({"task":"not-a-work-id","which":"that task"}),
            json!({"task":"-7"}),
            json!({"task":-7}),
            json!({"task":7.5}),
            json!({"task":true}),
            json!({"task":["7"]}),
            json!({"which":7}),
            json!({"which":{"task":"7"}}),
        ];
        for (n, args) in malformed.iter().enumerate() {
            let directory = fresh(&format!("task-stop-malformed-{n}"));
            let seen = by_op(
                &directory,
                record.clone(),
                asks.clone(),
                Duration::ZERO,
                vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            );
            let (answered, ok) = run(&place(&directory), args, 8, Duration::from_secs(5));
            assert!(ok, "{args}: {answered}");
            assert_eq!(
                answered["which"],
                json!(["Plan the London trip"]),
                "{args}: {answered}"
            );
            assert_eq!(answered["work_ids"], json!(["7"]), "{args}: {answered}");
            let ops: Vec<Value> = seen
                .try_iter()
                .map(|(line, _)| line["op"].clone())
                .collect();
            assert!(!ops.contains(&json!("stop")), "{args}: {ops:?}");
            std::fs::remove_dir_all(&directory).unwrap();
        }
        // Control: no id, a blank one or a null one stops the only one going.
        for (n, args) in [json!({}), json!({"task":"  "}), json!({"task":null})]
            .iter()
            .enumerate()
        {
            let directory = fresh(&format!("task-stop-unnamed-{n}"));
            let seen = by_op(
                &directory,
                record.clone(),
                asks.clone(),
                Duration::ZERO,
                vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            );
            let (answered, _) = run(&place(&directory), args, 8, Duration::from_secs(5));
            assert_eq!(answered["stop"], "stopped", "{args}: {answered}");
            let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
            let stop = sent.iter().find(|line| line["op"] == "stop").unwrap();
            assert_eq!(stop["id"], 7, "{args}");
            std::fs::remove_dir_all(&directory).unwrap();
        }
    }

    /// A going task whose `get_task` fails may be a make brief: it is never
    /// offered or stopped, even named by id. Beside work that reads, the
    /// person is asked about that, unless they named it; alone, the lamp
    /// says it could not stop it, never that nothing is running.
    #[test]
    fn stop_a_task_whose_ask_cannot_be_read_is_never_offered() {
        let record = json!({"ok":true,"store_id":"s-by-op","revision":3,"tasks":[
            {"task":9,"agent":"openclaw","target":"lamp","state":"working"},
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        // Task 9's ask is unreadable (`not_found`); task 7's reads.
        for named in [
            json!({"task":9}),
            json!({}),
            json!({"which":"that task"}),
            json!({"which":"the parser one"}),
            json!({"task":7}),
        ] {
            let directory = fresh("task-stop-unread-beside");
            let seen = by_op(
                &directory,
                record.clone(),
                vec![(7, "Fix the parser")],
                Duration::ZERO,
                vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            );
            let (answered, _) = run(&place(&directory), &named, 8, Duration::from_secs(5));
            let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
            let stops: Vec<&Value> = sent.iter().filter(|line| line["op"] == "stop").collect();
            // Named by id: that one. Otherwise (the Reviewer-lead's P3 3 and
            // the Reviewer's P2 1 on #8996) the words may mean the one not
            // read, so the person is asked about the one that reads, its id
            // given for the call after their answer.
            let names_it = named == json!({"task":7});
            if names_it {
                assert_eq!(answered["stop"], "stopped", "{named}: {answered}");
                assert_eq!(stops.len(), 1, "{sent:?}");
                assert_eq!(stops[0]["id"], 7);
            } else {
                assert_eq!(
                    answered["which"],
                    json!(["Fix the parser"]),
                    "{named}: {answered}"
                );
                assert_eq!(answered["work_ids"], json!(["7"]), "{named}: {answered}");
                assert!(stops.is_empty(), "{named}: {sent:?}");
            }
            std::fs::remove_dir_all(&directory).unwrap();
        }
        // Only the unreadable one going: not stopped, not "nothing running".
        let directory = fresh("task-stop-unread-alone");
        let seen = by_op(&directory, record, vec![], Duration::ZERO, vec![]);
        let (answered, ok) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
        assert!(ok, "{answered}");
        assert_eq!(answered["stop"], "refused", "{answered}");
        assert!(
            answered["next"]
                .as_str()
                .unwrap()
                .contains(STOP_COULD_NOT_LINE)
        );
        let ops: Vec<Value> = seen
            .try_iter()
            .map(|(line, _)| line["op"].clone())
            .collect();
        assert!(!ops.contains(&json!("stop")), "{ops:?}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// Latency: the asks of the work going are read at once, not one after
    /// another, and the guard comes from `tasks_now`'s own reply, so the
    /// stop leaves within one `get_task`'s time of the record, whatever the
    /// number of tasks going.
    #[test]
    fn stop_reads_the_asks_of_the_work_going_at_once() {
        let slow = Duration::from_millis(150);
        let record = json!({"ok":true,"store_id":"s-by-op","revision":3,"tasks":[
            {"task":1,"agent":"claude","target":"office","state":"working"},
            {"task":2,"agent":"codex","target":"office","state":"working"},
            {"task":3,"agent":"hermes","target":"lamp","state":"working"}]});
        let directory = fresh("task-stop-at-once");
        let seen = by_op(
            &directory,
            record,
            vec![
                (1, "Fix the parser"),
                (2, "Write a poem about tea"),
                (3, "Plan my trip"),
            ],
            slow,
            vec![json!({"ok":true,"id":2,"stop":"stopped"})],
        );
        let started = Instant::now();
        let (answered, _) = run(
            &place(&directory),
            &json!({"which":"the poem one"}),
            8,
            Duration::from_secs(5),
        );
        let took = started.elapsed();
        assert_eq!(answered["stop"], "stopped", "{answered}");
        let sent: Vec<(Value, Instant)> = seen.try_iter().collect();
        let (_, stop_at) = sent.iter().find(|(line, _)| line["op"] == "stop").unwrap();
        let to_stop = stop_at.duration_since(started);
        eprintln!("task_stop latency: to the stop {to_stop:?}, whole call {took:?}");
        assert!(
            to_stop < slow * 2,
            "the asks were read one by one: {to_stop:?}"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A tasks part from before a stop needed no fresh revision answers a
    /// stale guard `conflict`: the voice reads `status` and asks once more,
    /// with a fresh guard and request id, and says what that answers.
    #[test]
    fn stop_a_conflict_is_asked_again_once_with_a_fresh_guard() {
        let record = json!({"ok":true,"store_id":"s-by-op","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let directory = fresh("task-stop-conflict");
        let seen = by_op(
            &directory,
            record,
            vec![(7, "Fix the parser")],
            Duration::ZERO,
            vec![
                json!({"ok":false,"error":"conflict"}),
                json!({"ok":true,"id":7,"stop":"stopped"}),
                json!({"ok":false,"error":"conflict"}),
            ],
        );
        let (answered, _) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
        assert_eq!(answered["stop"], "stopped", "{answered}");
        let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
        let stops: Vec<&Value> = sent.iter().filter(|line| line["op"] == "stop").collect();
        assert_eq!(stops.len(), 2, "{sent:?}");
        assert_eq!(stops[0]["guard"]["revision"], 3);
        assert_eq!(stops[1]["guard"]["revision"], 9);
        assert_ne!(
            stops[0]["guard"]["request_id"],
            stops[1]["guard"]["request_id"]
        );
        assert!(sent.iter().any(|line| line["op"] == "status"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The Reviewer-lead's P3 1 and 2 on #8996: one stop per task in
    /// flight. A second stop of the same task while the first waits on a
    /// slow engine answers `unconfirmed` at once, with no stop sent; once
    /// the first ended, a stop goes again. And the task is kept as stopped
    /// here from before its stop is sent, so its end is never news while
    /// the answer is awaited.
    #[test]
    fn stop_one_at_a_time_per_task_and_kept_before_it_is_sent() {
        let record = json!({"ok":true,"store_id":"s-one-flight","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let directory = fresh("task-stop-one-flight");
        let seen = by_op_slow(
            &directory,
            record,
            vec![(7, "Fix the parser")],
            Duration::ZERO,
            vec![
                json!({"ok":true,"id":7,"stop":"stopped"}),
                json!({"ok":true,"id":7,"stop":"stopped"}),
            ],
            Duration::from_millis(800),
        );
        let here = place(&directory);
        let first = {
            let here = here.clone();
            std::thread::spawn(move || run(&here, &json!({}), 8, Duration::from_secs(5)))
        };
        // The first stop is out, its answer not in.
        let started = Instant::now();
        while !seen_stop(&seen) {
            assert!(started.elapsed() < Duration::from_secs(3), "no stop sent");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(stopped_here("s-one-flight", 7), "kept before");
        let again = Instant::now();
        let (answered, ok) = run(&here, &json!({}), 9, Duration::from_secs(5));
        assert!(ok, "{answered}");
        assert_eq!(answered["stop"], "unconfirmed", "{answered}");
        assert!(again.elapsed() < Duration::from_millis(400), "waited");
        let (answered, _) = first.join().unwrap();
        assert_eq!(answered["stop"], "stopped", "{answered}");
        let ops: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
        assert!(!ops.iter().any(|line| line["op"] == "stop"), "{ops:?}");
        // The first let go: a stop goes again.
        let (answered, _) = run(&here, &json!({}), 10, Duration::from_secs(5));
        assert_eq!(answered["stop"], "stopped", "{answered}");
        assert!(seen.try_iter().any(|(line, _)| line["op"] == "stop"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// Whether a `stop` is among the lines `seen` so far.
    fn seen_stop(seen: &std::sync::mpsc::Receiver<(Value, Instant)>) -> bool {
        seen.try_iter().any(|(line, _)| line["op"] == "stop")
    }

    /// The Reviewer-lead's P3 2 on #8996: kept before the stop is sent, the
    /// task is let go again when the answer says nothing was stopped (it
    /// had ended, it can't be stopped from here, a refusal), so its end is
    /// told as any.
    #[test]
    fn stop_that_stopped_nothing_is_let_go() {
        for (outcome, kept) in [
            ("not_running", false),
            ("cannot_stop", false),
            ("remote", false),
            // `busy`: being handed over, or the tasks part's stops are at
            // their cap. Nothing was asked: never "I asked it to stop".
            ("busy", false),
            ("refused", false),
            ("stopped", true),
            ("not_started", true),
        ] {
            let store = format!("s-let-go-{outcome}");
            let record = json!({"ok":true,"store_id":store,"revision":3,"tasks":[
                {"task":7,"agent":"claude","target":"office","state":"working"}]});
            let directory = fresh(&format!("task-stop-let-go-{outcome}"));
            let answer = if outcome == "refused" {
                json!({"ok":false,"error":"bad_request"})
            } else if outcome == "busy" {
                json!({"ok":false,"error":"busy"})
            } else {
                json!({"ok":true,"id":7,"stop":outcome})
            };
            let _seen = by_op(
                &directory,
                record,
                vec![(7, "Fix the parser")],
                Duration::ZERO,
                vec![answer],
            );
            let (answered, _) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
            assert_eq!(answered["stop"], outcome, "{answered}");
            if !kept {
                let next = answered["next"].as_str().unwrap();
                assert!(!next.contains(STOP_UNCONFIRMED_LINE), "{outcome}: {next}");
            }
            assert_eq!(stopped_here(&store, 7), kept, "{outcome}");
            std::fs::remove_dir_all(&directory).unwrap();
        }
    }

    /// At most [`MOST_IN_FLIGHT`] stops in flight at once: past it a stop
    /// is refused at once, never a thread more.
    #[test]
    fn stop_in_flight_is_bounded() {
        let socket = std::path::Path::new("/nonexistent/task-stop-bounded.sock");
        let held: Vec<InFlight> = (0..MOST_IN_FLIGHT as u64)
            .map_while(|id| InFlight::take(socket, "s-bounded", id).ok())
            .collect();
        // Another test's stop may hold a place meanwhile.
        if held.len() == MOST_IN_FLIGHT {
            assert_eq!(
                InFlight::take(socket, "s-bounded", 99).err(),
                Some("refused")
            );
        }
        assert_eq!(
            InFlight::take(socket, "s-bounded", 0).err(),
            Some(if held.is_empty() {
                "refused"
            } else {
                "unconfirmed"
            })
        );
        drop(held);
        assert!(InFlight::take(socket, "s-bounded", 0).is_ok());
    }

    /// The Reviewer's P2 1 on #8996: only task 7, "Plan the London trip",
    /// going. An id that is not going (9) never stops 7 in its place,
    /// whatever the words match; words that name it only in part ("the
    /// Paris trip") ask, never stop the best match; its own words stop it.
    #[test]
    fn stop_an_unavailable_id_or_unmatched_words_never_stop_another_task() {
        let record = json!({"ok":true,"store_id":"s-paris","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        for (args, stops) in [
            (json!({"task":"9","which":"the Paris trip"}), false),
            (json!({"task":"9","which":"the London trip"}), false),
            (json!({"task":9}), false),
            (json!({"which":"the Paris trip"}), false),
            (json!({"which":"the London trip"}), true),
        ] {
            let directory = fresh("task-stop-paris");
            let seen = by_op(
                &directory,
                record.clone(),
                vec![(7, "Plan the London trip")],
                Duration::ZERO,
                vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            );
            let (answered, ok) = run(&place(&directory), &args, 8, Duration::from_secs(5));
            assert!(ok, "{answered}");
            let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
            let sent_stop = sent.iter().any(|line| line["op"] == "stop");
            assert_eq!(sent_stop, stops, "{args}: {sent:?}");
            if stops {
                assert_eq!(answered["stop"], "stopped", "{args}: {answered}");
            } else {
                assert_eq!(
                    answered["which"],
                    json!(["Plan the London trip"]),
                    "{args}: {answered}"
                );
                assert_eq!(answered["work_ids"], json!(["7"]), "{args}: {answered}");
            }
            std::fs::remove_dir_all(&directory).unwrap();
        }
        // Words alone, two going, one matched in part: asked, never stopped.
        let two = [going(7, "Plan the London trip"), going(8, "Fix the parser")];
        assert_eq!(
            choose(&two, Some("the Paris trip")),
            Choice::AskWhich(vec![going(7, "Plan the London trip")])
        );
    }

    /// The Reviewer's P2 5 on #8996: confirmed work still in the tasks
    /// part's dispatch queue (`"state":"queued"`) is stoppable, by words
    /// and by id, with the same `stop`; its `not_started` answer is "I
    /// won't start it". A state not known here, or none, is not going.
    #[test]
    fn stop_a_queued_task_is_stoppable_and_never_started() {
        let record = json!({"ok":true,"store_id":"s-queued","revision":3,"tasks":[
            {"task":12,"agent":"claude","target":"office","state":"queued"}]});
        for args in [
            json!({}),
            json!({"task":"12"}),
            json!({"which":"the poem one"}),
        ] {
            let directory = fresh("task-stop-queued");
            let seen = by_op(
                &directory,
                record.clone(),
                vec![(12, "Write a short poem about tea")],
                Duration::ZERO,
                vec![json!({"ok":true,"id":12,"stop":"not_started"})],
            );
            let (answered, _) = run(&place(&directory), &args, 8, Duration::from_secs(5));
            assert_eq!(answered["stop"], "not_started", "{args}: {answered}");
            assert!(
                answered["next"]
                    .as_str()
                    .unwrap()
                    .contains(STOP_NOT_STARTED_LINE)
            );
            let sent: Vec<Value> = seen.try_iter().map(|(line, _)| line).collect();
            let stop = sent.iter().find(|line| line["op"] == "stop").unwrap();
            assert_eq!(stop["id"], 12, "{sent:?}");
            std::fs::remove_dir_all(&directory).unwrap();
        }
        assert!(is_going(&json!({"task":1,"state":"queued"})));
        assert!(is_going(&json!({"task":1,"state":"working"})));
        assert!(!is_going(&json!({"task":1})));
        assert!(!is_going(&json!({"task":1,"state":"idle"})));
        assert!(!is_going(&json!({"task":1,"state":"something_new"})));
    }

    /// The Reviewer's P2 7 on #8996: one 3 s foreground budget for the reads
    /// and the stop's wait together. A 1 s `get_task` and a 4 s stop answer
    /// are said within about 3.1 s (not 1 s + 3 s), as not confirmed yet,
    /// and the late answer is still read.
    #[test]
    fn stop_reads_and_wait_share_one_foreground_budget() {
        let record = json!({"ok":true,"store_id":"s-budget","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let directory = fresh("task-stop-budget");
        let _seen = by_op_slow(
            &directory,
            record,
            vec![(7, "Fix the parser")],
            Duration::from_secs(1),
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
            Duration::from_secs(4),
        );
        let started = Instant::now();
        let (answered, _) = run(
            &place(&directory),
            &json!({}),
            8,
            Duration::from_millis(3_500),
        );
        let took = started.elapsed();
        eprintln!("task_stop latency: slow reads and stop, whole call {took:?}");
        assert_eq!(answered["stop"], "unconfirmed", "{answered}");
        assert!(took < Duration::from_millis(3_100), "{took:?}");
        assert!(took >= Duration::from_millis(2_900), "{took:?}");
        // Kept as asked: the stop was sent and is read on.
        assert!(stopped_here("s-budget", 7));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The Reviewer's P3 on #8996: no `voice.sock` (nothing listening), so
    /// nothing is sent. The lamp says it couldn't stop it, never "I asked
    /// it to stop", and the task is let go, its end news as any.
    #[test]
    fn stop_never_says_it_asked_when_the_trusted_socket_is_missing() {
        let record = json!({"ok":true,"store_id":"s-unsent","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let directory = fresh("task-stop-unsent");
        let _seen = by_op(
            &directory,
            record,
            vec![(7, "Fix the parser")],
            Duration::ZERO,
            vec![],
        );
        std::fs::remove_file(directory.join("voice.sock")).unwrap();
        let started = Instant::now();
        let (answered, ok) = run(&place(&directory), &json!({}), 8, Duration::from_secs(5));
        assert!(ok, "{answered}");
        assert_eq!(answered["stop"], UNSENT, "{answered}");
        let next = answered["next"].as_str().unwrap();
        assert!(next.contains(STOP_COULD_NOT_LINE), "{next}");
        assert!(!next.contains(STOP_UNCONFIRMED_LINE), "{next}");
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(!stopped_here("s-unsent", 7));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The Reviewer's P3 on #8996, a wedged tasks part: its socket's connect
    /// is held (on Linux, a full listen backlog blocks it with no timeout).
    /// The connect is on the stop's own thread, so the lamp still answers
    /// within about 3.1 s, and says it can't tell yet, never that it asked
    /// and never that nothing was sent; the task stays kept as asked.
    #[test]
    fn stop_a_connect_that_hangs_never_holds_the_turn() {
        let record = json!({"ok":true,"store_id":"s-slow-connect","revision":3,"tasks":[
            {"task":7,"agent":"claude","target":"office","state":"working"}]});
        let directory = fresh("task-stop-slow-connect");
        let _seen = by_op(
            &directory,
            record,
            vec![(7, "Fix the parser")],
            Duration::ZERO,
            vec![json!({"ok":true,"id":7,"stop":"stopped"})],
        );
        *SLOW_CONNECT.lock().unwrap() =
            Some((directory.join("voice.sock"), Duration::from_secs(5)));
        let started = Instant::now();
        let (answered, ok) = run(
            &place(&directory),
            &json!({}),
            8,
            Duration::from_millis(3_500),
        );
        let took = started.elapsed();
        *SLOW_CONNECT.lock().unwrap() = None;
        eprintln!("task_stop latency: a connect held, whole call {took:?}");
        assert!(ok, "{answered}");
        assert_eq!(answered["stop"], UNSURE, "{answered}");
        let next = answered["next"].as_str().unwrap();
        assert!(next.contains(STOP_UNSURE_LINE), "{next}");
        assert!(!next.contains(STOP_UNCONFIRMED_LINE), "{next}");
        assert!(took < Duration::from_millis(3_100), "{took:?}");
        assert!(stopped_here("s-slow-connect", 7));
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
