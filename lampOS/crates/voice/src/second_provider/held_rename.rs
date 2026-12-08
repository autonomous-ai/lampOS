//! A face rename the lamp asked about, held for the person's yes and run by
//! the voice itself (`LAMP_NAMES_RENAME_YES`, #5485), as [`super::HeldSave`]
//! is for the first save at setup.
//!
//! On lamp-29e7, 6 Nov, a known face asked six times to be called by a new
//! name. Each time the lamp asked the right question ("Do you want me to
//! know you as A instead?"), and each yes came to nothing: refused for a
//! word outside the yes word list, or answered with no call at all, or with
//! `remember` in place of `remember_my_face`. The lamp then said it would
//! use the new name, while the face still had the old one.
use super::*;
use crate::known_faces::Said;

/// How long a held rename waits for the yes: as long as a held forget.
const HELD_RENAME_FOR: Duration = crate::remember::HELD_FORGET_FOR;

/// How long a rename asked and not run is told to the model on each turn
/// of its session ([`asked_note`]): as long as the thread remembers the
/// conversation it was asked in.
const ASKED_TOLD_FOR: Duration = crate::thread::REMEMBERED_FOR;

/// A `remember_my_face` the lamp answered by asking whether to know the
/// face by the new name instead (`known_faces::rename_asked`), held as
/// `{name, replace: true}` for the asker's yes on the same session's next
/// spoken turn ([`take`]).
pub(super) struct HeldRename {
    call: net::ToolCall,
    request: u64,
    /// The asking line's session and known person ([`rename_asker`]).
    asker: (u64, String),
    at: Instant,
    /// Its question was cut before its name was heard and the model told to
    /// ask it again ([`Taken::AskAgain`]): only once.
    asked_again: bool,
}

/// A rename asked and not run: told to the model on each turn of its
/// session, so it never says the name changed ([`asked_note`]).
struct RenameAsked {
    to: String,
    /// The name the face is kept under, when the eyes said it.
    from: Option<String>,
    session: u64,
    /// The asker's known person: only their turns are told ([`spoke_it`]).
    person: String,
    at: Instant,
}

#[derive(Default)]
pub(super) struct HeldRenames {
    held: Option<HeldRename>,
    /// Who the eyes saw saying the last spoken line read while a rename was
    /// held: its request, the faces seen speaking it and the known person
    /// with their face, as [`HeldForgets`] keeps it.
    sight: Option<SightRead>,
    asked: Option<RenameAsked>,
    /// The rename a held one ran: its request and name, so a model call
    /// after the yes never renames twice.
    ran: Option<(u64, String)>,
}

impl HeldRenames {
    /// Whether a rename waits for its yes now.
    pub(super) fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

/// Whom a rename is held for, or whose yes runs one: the line's session and
/// known person, its own ([`forget_asker`]) or theirs only by their face
/// alone in view with no other voice heard
/// (`memory_scope::ScopeLease::by_one_face`). A line carried into a
/// conversation going on counts only when read as its carried person's
/// ([`carried_one_face`]); any other may be someone else's (the 29e7
/// requests 19 to 24). Never a line held only by a face's gap, nor one
/// whose keep waits for a yes (`saves_carried`, a keep-only carry among
/// them).
fn rename_asker(scope: Option<&crate::memory_scope::ScopeLease>) -> Option<(u64, String)> {
    let lease = scope?;
    if held_by_gap(scope) || lease.saves_carried().is_some() {
        return None;
    }
    if lease.carried_for().is_some() {
        return carried_one_face(lease).map(|person| (lease.key().session, person));
    }
    forget_asker(scope).or_else(|| Some((lease.key().session, lease.kept_by_one_face()?)))
}

/// The carried person a line carried in full into their conversation going
/// on is read and kept as (`LAMP_CONVERSATION_CARRIED_MEMORY`,
/// `ScopeLease::read_carried`): their own face the one face in view through
/// it, none seen saying it, no other voice shown, and no narrow after
/// (`ScopeLease::kept_by_one_face`). Such a line may ask a face rename for
/// them and give their yes to one held for them, the one-face risk accepted
/// for the rename extended to it (the memory owner's OK of 13 Nov on #6859:
/// on lamp-52e6 the yes and the second ask were carried lines, and both
/// were dropped). Never a line whose keep waits for a yes
/// (`saves_carried`), and no forget runs on it (`forgets_need_mouth`).
fn carried_one_face(lease: &crate::memory_scope::ScopeLease) -> Option<String> {
    let carried = lease.carried_for()?;
    if lease.saves_carried().is_some() || !lease.reads_carried() {
        return None;
    }
    lease.kept_by_one_face().filter(|person| person == carried)
}

/// Whether a line is carried and not read as its carried person's
/// ([`carried_one_face`]), or its keep waits for a yes: its yes is refused
/// ([`verdict`]). One read as theirs is left to [`spoke_it`]'s one-face
/// test, which takes it only from the asker.
fn carried_line(scope: Option<&crate::memory_scope::ScopeLease>) -> bool {
    scope.is_some_and(|scope| {
        scope.saves_carried().is_some()
            || (scope.carried_for().is_some() && carried_one_face(scope).is_none())
    })
}

/// What the journal adds for a line carried and read as theirs
/// ([`carried_one_face`]): ids only, so a wrong rename can be traced.
fn on_carried(scope: Option<&crate::memory_scope::ScopeLease>) -> &'static str {
    if scope.and_then(carried_one_face).is_some() {
        ", on a carried line read as theirs, their one face in view and no other voice (LAMP_NAMES_RENAME_YES, LAMP_CONVERSATION_CARRIED_MEMORY)"
    } else {
        " (LAMP_NAMES_RENAME_YES)"
    }
}

/// The journal line for a rename held for its yes ([`after_face_save`]).
fn held_line(request: u64, scope: Option<&crate::memory_scope::ScopeLease>) -> String {
    format!(
        "lamp-voice second: request {request}: held the face rename for the yes to its question{}",
        on_carried(scope)
    )
}

/// The journal line for a yes that runs the rename held in `held` ([`take`]).
fn runs_line(request: u64, held: u64, scope: Option<&crate::memory_scope::ScopeLease>) -> String {
    let carried = scope
        .and_then(carried_one_face)
        .map_or("", |_| on_carried(scope));
    format!(
        "lamp-voice second: request {request}: their yes runs the face rename held in request {held}{carried}"
    )
}

/// The faces seen speaking a line, and the known person with their face.
pub(super) type Seen<'a> = (&'a [String], Option<(String, String)>);

/// What the rename's yes turn was, for [`verdict`].
pub(super) struct YesTurn<'a> {
    /// The held new name.
    pub name: &'a str,
    pub said: &'a Said,
    pub asker: &'a (u64, String),
    /// The turn's session, if it has a scope.
    pub session: Option<u64>,
    /// Held only by a face's gap ([`held_by_gap`]).
    pub gap: bool,
    /// Carried into a conversation going on and not read as its carried
    /// person's, or its keep waiting for a yes ([`carried_line`]).
    pub carried: bool,
    pub too_late: bool,
    /// The faces the eyes saw speaking the line, with the known person and
    /// their face: none when nothing was read.
    pub seen: Option<Seen<'a>>,
    /// Whose the line is by their face alone in view with no other voice
    /// heard (`ScopeLease::kept_by_one_face`).
    pub one_face: Option<&'a str>,
}

/// [`verdict`]'s refusal of a turn that is no yes to the new name.
const NOT_A_YES: &str = "not a yes to the new name";

/// Whether the held rename runs on this turn: `Ok` to run it, else why not,
/// and whether the person said yes all the same, for the model to be told
/// (left untold, it made up a reason on lamp-52e6, Fifth's run B on #5415).
/// Runs only on a yes to the new name (`known_faces::rename_agreed`) from
/// the asker, within [`HELD_RENAME_FOR`], in the same session, on a line
/// neither gap-held nor carried (a carried line read as theirs aside,
/// [`carried_one_face`]), and either their face the one seen saying it, or
/// no face seen saying it and theirs alone in view with no other voice
/// heard (the person's call, 6 Nov).
pub(super) fn verdict(turn: &YesTurn) -> Result<(), (&'static str, bool)> {
    if turn.too_late {
        return Err(("too late", false));
    }
    if turn.gap {
        return Err(("a line held only by a face's gap", false));
    }
    if turn.carried {
        return Err(("a carried line", false));
    }
    if turn.session != Some(turn.asker.0) {
        return Err(("not the same session", false));
    }
    if !crate::known_faces::rename_agreed(turn.name, turn.said) {
        return Err((NOT_A_YES, false));
    }
    spoke_it(&turn.asker.1, turn.seen.as_ref(), turn.one_face).map_err(|why| (why, true))
}

/// Whether `person` said the line: their face the one seen saying it, or no
/// face seen saying it and theirs alone in view with no other voice heard
/// (the person's call, 6 Nov). That second way is a risk accepted while
/// `LAMP_NAMES_RENAME_YES` is off (docs/eyes.md): a voice off camera could
/// pass for the face alone in view. The yes and the asked note both test it.
fn spoke_it(person: &str, seen: Option<&Seen>, one_face: Option<&str>) -> Result<(), &'static str> {
    match seen {
        Some((speakers, known)) if !speakers.is_empty() => {
            if crate::speaking_faces::seen_saying(speakers, person, known.clone()) {
                Ok(())
            } else {
                Err("another face was seen saying the yes")
            }
        }
        _ if one_face == Some(person) => Ok(()),
        _ => Err("their face was not seen saying the yes, and they were not alone in view"),
    }
}

/// Holds a rename after a `remember_my_face` answer that asks about it
/// (`known_faces::rename_asked`), in place of any; any other answer to a
/// face save drops one held, and one that kept a face ends the asked rename
/// told to the model. Only with the switch on, on a spoken turn.
pub(super) fn after_face_save(
    shared: &Shared,
    request: u64,
    heard: bool,
    call: &net::ToolCall,
    told: &Value,
    scope: Option<&crate::memory_scope::ScopeLease>,
) {
    if !shared.rename_yes || call.name != crate::known_faces::REMEMBER {
        return;
    }
    let Ok(mut renames) = shared.held_rename.lock() else {
        return;
    };
    let asked = heard
        .then(|| crate::known_faces::rename_asked(told))
        .flatten();
    let name = call
        .args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty());
    match (asked, name, rename_asker(scope)) {
        (Some(from), Some(name), Some(asker)) => {
            eprintln!("{}", held_line(request, scope));
            let now = (shared.clock)();
            renames.asked = Some(RenameAsked {
                to: name.to_owned(),
                from,
                session: asker.0,
                person: asker.1.clone(),
                at: now,
            });
            renames.held = Some(HeldRename {
                call: net::ToolCall {
                    args: serde_json::json!({"name": name, "replace": true}),
                    ..call.clone()
                },
                request,
                asker,
                at: now,
                asked_again: false,
            });
        }
        (Some(_), _, _) => {
            if let Some(was) = renames.held.take() {
                eprintln!(
                    "lamp-voice second: request {request}: dropped the held face rename (held in request {}): asked again with no one known",
                    was.request
                );
            }
            eprintln!(
                "lamp-voice second: request {request}: the face rename is not held: no one known whose yes would run it"
            );
        }
        (None, _, _) => {
            if let Some(was) = renames.held.take() {
                eprintln!(
                    "lamp-voice second: request {request}: dropped the held face rename (held in request {}): a new save call",
                    was.request
                );
            }
            if told["ok"] == true {
                renames.asked = None;
            }
        }
    }
}

/// Whether a rename waits for a yes, or one asked is still told: the line's
/// sight is then read ([`keep_sight`]), for the yes and for whom the note is
/// told ([`asked_note`]).
pub(super) fn waits(shared: &Shared) -> bool {
    shared.rename_yes
        && shared
            .held_rename
            .lock()
            .is_ok_and(|renames| renames.held.is_some() || renames.asked.is_some())
}

/// Where the short yes is read again ([`yes_speakers`]): `on` only, and
/// only with `LAMP_NAME_LEARN_FIX` (#7419). Off in the product until its
/// ROW with a person: a kiosk face is never read speaking, so no rig can
/// show it (row-7422a's LIVE-READ on lamp-52e6, 17 Nov: `no` in 12 of 12).
pub const SHORT_YES_ENVIRONMENT: &str = super::RENAME_SHORT_YES_ENVIRONMENT;

/// Whether [`SHORT_YES_ENVIRONMENT`] is `on`, and nothing else.
pub(super) fn short_yes_from_environment() -> bool {
    std::env::var(SHORT_YES_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Who the eyes saw saying a line from `from` to `to` while a rename waits
/// ([`keep_sight`]): [`crate::speaking_faces::SpeakingFaces::speakers_with_boot`].
/// With `LAMP_NAME_LEARN_FIX` and [`SHORT_YES_ENVIRONMENT`] (`fix`), a line
/// with no face read so is read
/// again by the short-line rule (`LAMP_VOICE_SHORT_LINE_SPEAKER`'s,
/// [`crate::speaking_faces::SpeakingFaces::short_line_speakers_with_boot`]):
/// a one- or two-word yes spans under the three looks a line needs, so on
/// lamp-52e6 the asker's yes was nobody's and the rename was dropped twice
/// (#7419). Only the held rename's yes and its asked note read this; every
/// other speaking read is as before.
pub(super) fn yes_speakers(
    eyes: &crate::speaking_faces::SpeakingFaces,
    from: Instant,
    to: Instant,
    fix: bool,
) -> crate::speaking_faces::Speakers {
    let speakers = eyes.speakers_with_boot(from, to);
    if fix && speakers.is_empty() {
        return eyes.short_line_speakers_with_boot(from, to);
    }
    speakers
}

/// Keeps who the eyes saw saying `request`'s line for the held rename and
/// the asked note.
pub(super) fn keep_sight(shared: &Shared, sight: SightRead) {
    if let Ok(mut renames) = shared.held_rename.lock()
        && (renames.held.is_some() || renames.asked.is_some())
    {
        renames.sight = Some(sight);
    }
}

/// What became of a held rename on a turn ([`take`]).
pub(super) enum Taken {
    Nothing,
    /// Their yes runs exactly this call.
    Runs(net::ToolCall),
    /// A yes to the new name that did not count, and why: the model is
    /// told so.
    Dropped(String, &'static str),
    /// Kept: its question was cut before its name was heard, so the model
    /// is told to ask it again (`LAMP_NAME_LEARN_FIX`, #7331).
    AskAgain(String),
}

/// Whether the held rename's question, `held`'s answer, was cut before its
/// name was heard: the thread holds it as the answer cut last, and what
/// was played of it does not say `name` (`LAMP_SAID_AS_HEARD`). The lamp-74ff
/// trace on #7331: a line began over the question, none of it played, and
/// the hold was dropped as "not a yes to the new name".
fn question_cut(shared: &Shared, held: u64, name: &str) -> bool {
    super::cut_played(shared, held)
        .is_some_and(|played| !crate::known_faces::said_by_them(name, &played))
}

/// The held rename `request` runs, if any. Every later spoken turn takes the
/// hold ([`verdict`]); a turn the lamp wrote leaves it as it is. With
/// `LAMP_NAME_LEARN_FIX`, a turn that is no yes to it only because its
/// question was cut before its name was heard ([`question_cut`]) keeps it,
/// once, and the model is told to ask again; every other guard stands. The
/// journal never has the words or the names.
pub(super) fn take(
    shared: &Shared,
    request: u64,
    heard: bool,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) -> Taken {
    if !shared.rename_yes {
        return Taken::Nothing;
    }
    let Ok(mut renames) = shared.held_rename.lock() else {
        return Taken::Nothing;
    };
    // The sight stays for the same turn's asked note ([`asked_note`]).
    let sight = renames.sight.clone();
    let Some(held) = renames.held.take() else {
        return Taken::Nothing;
    };
    if !heard || held.request >= request {
        renames.held = Some(held);
        return Taken::Nothing;
    }
    drop(renames);
    let name = held
        .call
        .args
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let said = said_window(shared);
    // With `LAMP_NAME_LEARN_FIX`, a name heard as its letter is the same
    // name for the yes (`known_faces::as_said`, #7331).
    let (yes_name, said) = if shared.name_learn_fix {
        crate::known_faces::as_said(&name, &said)
    } else {
        (name.clone(), said)
    };
    let seen = sight
        .as_ref()
        .filter(|(seen, _, _)| *seen == request)
        .map(|(_, speakers, known)| (speakers.as_slice(), known.clone()));
    let one_face = scope.and_then(crate::memory_scope::ScopeLease::kept_by_one_face);
    let turn = YesTurn {
        name: &yes_name,
        said: &said,
        asker: &held.asker,
        session: scope.map(|scope| scope.key().session),
        gap: held_by_gap(scope),
        carried: carried_line(scope),
        too_late: now.saturating_duration_since(held.at) > HELD_RENAME_FOR,
        seen,
        one_face: one_face.as_deref(),
    };
    match verdict(&turn) {
        Ok(()) => {
            eprintln!("{}", runs_line(request, held.request, scope));
            Taken::Runs(held.call)
        }
        Err((NOT_A_YES, _))
            if shared.name_learn_fix
                && !held.asked_again
                && question_cut(shared, held.request, &name) =>
        {
            eprintln!(
                "lamp-voice second: request {request}: kept the held face rename (held in request {}): its question was cut before its name was heard, asked again (LAMP_NAME_LEARN_FIX)",
                held.request
            );
            // Never over a rename held since the lock was let go.
            if let Ok(mut renames) = shared.held_rename.lock()
                && renames.held.is_none()
            {
                renames.held = Some(HeldRename {
                    asked_again: true,
                    ..held
                });
            }
            Taken::AskAgain(name)
        }
        Err((why, told)) => {
            eprintln!(
                "lamp-voice second: request {request}: dropped the held face rename (held in request {}): {why}",
                held.request
            );
            if told {
                Taken::Dropped(name, why)
            } else {
                Taken::Nothing
            }
        }
    }
}

/// Marks the held rename as run for `request` under `name`, the face's new
/// name now: the asked rename is no longer told, and a model call after
/// the yes never renames twice ([`renamed_already`]).
pub(super) fn ran(shared: &Shared, request: u64, name: &str) {
    if let Ok(mut renames) = shared.held_rename.lock() {
        renames.asked = None;
        renames.ran = Some((request, name.to_owned()));
    }
}

/// A forget was admitted on `request` (`forget`, `forget_everything` or
/// `forget_my_face`, [`crate::remember::is_forget`]): a memory forget's
/// chat starts again from static instructions ([`super::after_forget`]),
/// and a forgotten face takes the name proposed for it with it, so a rename
/// asked before it is discarded too (Jarvis on #5792 for the face). Neither the held rename nor its asked
/// note outlives it, on this turn or any later (Reviewer-three on #5586: the
/// forgotten proposed name came back in the next prompt). Called before the
/// forget is awaited, so a revoked scope at its return or the turn dropped
/// mid-await cannot skip it (Reviewer-three on #5792).
pub(super) fn forgot(shared: &Shared, request: u64) {
    let Ok(mut renames) = shared.held_rename.lock() else {
        return;
    };
    let held = renames.held.take().is_some();
    let asked = renames.asked.take().is_some();
    if held || asked {
        eprintln!(
            "lamp-voice second: request {request}: a memory forget ended the asked face rename"
        );
    }
    renames.sight = None;
}

/// The answer of a rename a held one already ran for `name` in `request`,
/// for a model call after the yes: never a second.
pub(super) fn renamed_already(
    shared: &Shared,
    request: u64,
    call: &net::ToolCall,
) -> Option<Value> {
    if !shared.rename_yes || call.name != crate::known_faces::REMEMBER {
        return None;
    }
    let name = call.args.get("name").and_then(Value::as_str)?.trim();
    let renames = shared.held_rename.lock().ok()?;
    let (at, renamed) = renames.ran.as_ref()?;
    (*at == request && renamed.eq_ignore_ascii_case(name)).then(|| {
        serde_json::json!({"ok": true, "remembered": renamed, "note": "Already renamed on their yes; nothing more to do."})
    })
}

/// Whose a turn of the asked rename's session is, for [`asked_note`].
#[derive(Debug, PartialEq)]
enum Whose {
    /// The asker's, by the yes's own test ([`spoke_it`]).
    Theirs,
    /// Not proven theirs, nor proven someone else's: no face seen speaking
    /// it and not theirs alone in view (two faces, or another voice heard),
    /// their face seen speaking it beside another, or faces seen speaking
    /// it with the eyes knowing no one in view to tell them by.
    Unproven,
    /// Proven someone else's: faces seen speaking it while the eyes know
    /// who is in view and none is the asker's, or no face seen speaking it
    /// and another known face alone in view.
    SomeoneElse,
}

/// Whose `person`'s asked rename's turn is ([`Whose`]).
fn whose(person: &str, seen: Option<&Seen>, one_face: Option<&str>) -> Whose {
    if spoke_it(person, seen, one_face).is_ok() {
        return Whose::Theirs;
    }
    match seen {
        Some((speakers, known)) if !speakers.is_empty() => {
            let theirs = known
                .as_ref()
                .filter(|(name, _)| crate::known_faces::memory_person(name) == person)
                .map(|(_, face)| face);
            match (known, theirs) {
                (_, Some(face)) if speakers.contains(face) => Whose::Unproven,
                (Some(_), _) => Whose::SomeoneElse,
                (None, _) => Whose::Unproven,
            }
        }
        _ if one_face.is_some() => Whose::SomeoneElse,
        _ => Whose::Unproven,
    }
}

/// What a turn of the asked rename's session is told while it has not run,
/// so the lamp never says the name changed when it did not (lamp-29e7, 6
/// Nov: "That's what I'll use.", the face still under the old name). Only
/// within [`ASKED_TOLD_FOR`]; a turn of another session ends it. Told in
/// full only on the asker's own turn, by the yes's test ([`spoke_it`]); a
/// turn not proven theirs is told no rename has run without the old name,
/// which can't be shown to whoever is speaking (the Reviewer-lead on
/// #5586); one proven someone else's is told nothing ([`whose`]).
pub(super) fn asked_note(
    shared: &Shared,
    request: u64,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) -> Option<String> {
    if !shared.rename_yes {
        return None;
    }
    let mut renames = shared.held_rename.lock().ok()?;
    let asked = renames.asked.as_ref()?;
    let session = scope.map(|scope| scope.key().session);
    if now.saturating_duration_since(asked.at) > ASKED_TOLD_FOR
        || session.is_some_and(|session| session != asked.session)
    {
        renames.asked = None;
        return None;
    }
    // A turn with no scope is told nothing, and ends nothing.
    session?;
    // The old name only on the asker's turn, by the yes's own test; a turn
    // proven someone else's is told nothing and leaves it for the asker's
    // next.
    let seen = renames
        .sight
        .as_ref()
        .filter(|(seen, _, _)| *seen == request)
        .map(|(_, speakers, known)| (speakers.as_slice(), known.clone()));
    let one_face = scope.and_then(crate::memory_scope::ScopeLease::kept_by_one_face);
    match whose(&asked.person, seen.as_ref(), one_face.as_deref()) {
        Whose::Theirs => Some(not_renamed_note(&asked.to, asked.from.as_deref())),
        Whose::Unproven => Some(unproven_note(&asked.to)),
        Whose::SomeoneElse => None,
    }
}

/// The note [`asked_note`] tells a turn not proven the asker's: no rename
/// has run, never the old name.
fn unproven_note(to: &str) -> String {
    format!(
        "(For you to know, not to answer: no rename has run, and nothing was renamed. Never say the name was changed or that you will call anyone {to}. Only remember_my_face with replace true, answered ok, renames it.)"
    )
}

/// The note [`asked_note`] tells.
fn not_renamed_note(to: &str, from: Option<&str>) -> String {
    let kept = match from {
        Some(from) => format!("the face is still saved as {from}"),
        None => "the face still has the name it had".to_owned(),
    };
    format!(
        "(For you to know, not to answer: you asked whether this face should be known as {to} instead, and no rename has run: {kept}, and nothing was renamed. Never say the name was changed or that you will call them {to}. Only remember_my_face with replace true, answered ok, renames it.)"
    )
}

/// What the model is told when the held rename ran on their yes.
pub(super) fn ran_note(name: &str, result: &Value) -> String {
    format!(
        "(For you to know: they said yes to being known as {name}, so this face is renamed now, with this result: {result}. Say in a few words that you will call them {name}, and do not call remember_my_face again for it.)"
    )
}

/// What the model is told when the held rename ran and renamed nothing.
pub(super) fn not_ran_note(name: &str, why: &str) -> String {
    format!(
        "(For you to know: they said yes to being known as {name}, but the face was not renamed: {why}. The face keeps the name it had: do not say it changed.)"
    )
}

/// What the model is told when the held rename's question was cut before
/// its name was heard ([`Taken::AskAgain`]).
pub(super) fn ask_again_note(name: &str) -> String {
    format!(
        "(For you to know, not to answer: your question whether to know them as {name} was cut before they heard it, so nothing was renamed and their words were no answer to it. Ask it again, in a few words: whether you should know them as {name} instead.)"
    )
}

/// What the model is told when their yes to the held rename did not count.
pub(super) fn dropped_note(name: &str, why: &str) -> String {
    format!(
        "(For you to know: their yes to being known as {name} did not count: {why}. Nothing was renamed, and the face keeps the name it had: do not say it changed; you may ask them to look at you and say it again.)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(this: &str, lamp: &str) -> Said {
        Said {
            this: this.into(),
            before: vec![("Can you call me Marisol instead?".into(), lamp.into())],
        }
    }

    const ASKED: &str = "I know this face as Tove. Do you want me to know you as Marisol instead?";

    /// The asker: the face kept as Tove, by its memory id.
    fn asker() -> (u64, String) {
        (7, crate::known_faces::memory_person("Tove"))
    }

    /// A yes seen said by the asker's own face, in the asker's session.
    fn seen_turn<'a>(
        said: &'a Said,
        asker: &'a (u64, String),
        speakers: &'a [String],
    ) -> YesTurn<'a> {
        YesTurn {
            name: "Marisol",
            said,
            asker,
            session: Some(asker.0),
            gap: false,
            carried: false,
            too_late: false,
            seen: Some((speakers, Some(("Tove".into(), "eyes/f1".into())))),
            one_face: None,
        }
    }

    /// The person's call, 6 Nov: the one speaker seen is the asker, or
    /// with no face seen speaking, they are alone in view and no other
    /// voice was heard; a second face seen speaking the yes drops it.
    #[test]
    fn a_rename_runs_on_the_askers_seen_or_lone_yes_only() {
        let yes = said("Yes, please.", ASKED);
        let asker = asker();
        let theirs = vec!["eyes/f1".to_owned()];
        assert_eq!(verdict(&seen_turn(&yes, &asker, &theirs)), Ok(()));
        // A second face seen speaking it.
        let two = vec!["eyes/f1".to_owned(), "eyes/f2".to_owned()];
        assert_eq!(
            verdict(&seen_turn(&yes, &asker, &two)),
            Err(("another face was seen saying the yes", true))
        );
        // Someone else's face alone seen speaking it.
        let other = vec!["eyes/f2".to_owned()];
        assert!(verdict(&seen_turn(&yes, &asker, &other)).is_err());
        // No face seen speaking it: alone in view, no other voice.
        let alone = YesTurn {
            seen: None,
            one_face: Some(asker.1.as_str()),
            ..seen_turn(&yes, &asker, &theirs)
        };
        assert_eq!(verdict(&alone), Ok(()));
        let empty: Vec<String> = Vec::new();
        let alone_read = YesTurn {
            seen: Some((&empty, None)),
            one_face: Some(asker.1.as_str()),
            ..seen_turn(&yes, &asker, &theirs)
        };
        assert_eq!(verdict(&alone_read), Ok(()));
        // No face seen speaking it and not alone in view (or another voice
        // heard): the one-face rule took no one.
        let unseen = YesTurn {
            seen: None,
            one_face: None,
            ..seen_turn(&yes, &asker, &theirs)
        };
        assert_eq!(verdict(&unseen).map_err(|(_, told)| told), Err(true));
        // Alone in view, but someone else's face.
        let someone_else = YesTurn {
            seen: None,
            one_face: Some("p-other"),
            ..seen_turn(&yes, &asker, &theirs)
        };
        assert!(verdict(&someone_else).is_err());
    }

    /// The eyes' looks every 250 ms over 2 s under boot `b`, each the faces
    /// `at(ms)` gives with their mouth reads; the line is the last 0.4 s, a
    /// one-word "yes" spanning two looks.
    fn short_yes_seen(
        at: &dyn Fn(u64) -> Vec<(&'static str, lamp_msgs::SpeakingState)>,
    ) -> (crate::speaking_faces::SpeakingFaces, Instant, Instant) {
        let eyes = crate::speaking_faces::SpeakingFaces::default();
        let start = Instant::now();
        for (seq, ms) in (0..=2000u64).step_by(250).enumerate() {
            let faces = lamp_msgs::Faces {
                faces: at(ms)
                    .into_iter()
                    .map(|(id, state)| lamp_msgs::Face {
                        id: id.to_owned(),
                        xmin: 0.1,
                        ymin: 0.1,
                        xmax: 0.3,
                        ymax: 0.4,
                        confidence: 1.0,
                        yaw: None,
                        facing: Some(true),
                        pitch: None,
                        looking: None,
                        speaking: Some(lamp_msgs::Speaking {
                            state,
                            score: 0.9,
                            from: None,
                        }),
                        follows: None,
                    })
                    .collect(),
            };
            eyes.look(
                start + Duration::from_millis(ms),
                Some((("b", seq as u64 + 1), &faces)),
            );
        }
        (
            eyes,
            start + Duration::from_millis(1600),
            start + Duration::from_millis(2000),
        )
    }

    /// #7419: on lamp-52e6 the asker's one- or two-word yes was read with
    /// no face speaking it (two looks, under the three a line needs) and
    /// not by the one-face count either, so the held rename was dropped and
    /// ran only on the third try. With `LAMP_NAME_LEARN_FIX` their face
    /// still before it and read speaking in it says it, by the short-line
    /// rule, and the rename runs on the first yes; another face's yes, or
    /// nobody in view, still runs nothing.
    #[test]
    fn a_short_yes_from_the_askers_face_runs_the_rename_with_the_fix() {
        use lamp_msgs::SpeakingState::{No, Yes};
        let yes = said("Yes.", ASKED);
        let asker = asker();
        let known = || Some(("Tove".to_owned(), "b/f1".to_owned()));
        let turn = |speakers: &crate::speaking_faces::Speakers| {
            verdict(&YesTurn {
                seen: Some((speakers, known())),
                ..seen_turn(&yes, &asker, &[])
            })
        };
        let in_line = |ms: u64| ms >= 1600;
        // The asker, still through the lamp's question, says "yes".
        let (eyes, from, to) =
            short_yes_seen(&|ms| vec![("f1", if in_line(ms) { Yes } else { No })]);
        let off = yes_speakers(&eyes, from, to, false);
        assert!(off.is_empty(), "off: two looks, nobody's");
        assert!(turn(&off).is_err(), "off: dropped, the #7419 failure");
        let on = yes_speakers(&eyes, from, to, true);
        assert_eq!(on, ["b/f1"]);
        assert_eq!(turn(&on), Ok(()), "on: the rename runs on the first yes");
        // Another face says the short yes, the asker still beside it.
        let (eyes, from, to) =
            short_yes_seen(&|ms| vec![("f1", No), ("f2", if in_line(ms) { Yes } else { No })]);
        let other = yes_speakers(&eyes, from, to, true);
        assert_eq!(other, ["b/f2"]);
        assert_eq!(
            turn(&other),
            Err(("another face was seen saying the yes", true))
        );
        // Nobody in view: nobody's, and not alone in view either.
        let (eyes, from, to) = short_yes_seen(&|_| Vec::new());
        let nobody = yes_speakers(&eyes, from, to, true);
        assert!(nobody.is_empty());
        assert!(turn(&nobody).is_err());
    }

    /// Carried lines not read as theirs stay refused (the 29e7 requests 19
    /// to 24, the person's call): a yes on a line carried into a
    /// conversation going on and not read as the asker's, a
    /// gap-held line, another session or too late runs nothing, and the
    /// model is not told it was a yes.
    #[test]
    fn a_carried_gap_held_late_or_other_session_yes_runs_nothing() {
        let yes = said("Yes.", ASKED);
        let asker = asker();
        let theirs = vec!["eyes/f1".to_owned()];
        let base = || seen_turn(&yes, &asker, &theirs);
        for (turn, why) in [
            (
                YesTurn {
                    carried: true,
                    seen: None,
                    one_face: None,
                    ..base()
                },
                "a carried line",
            ),
            (
                YesTurn {
                    gap: true,
                    ..base()
                },
                "a line held only by a face's gap",
            ),
            (
                YesTurn {
                    too_late: true,
                    ..base()
                },
                "too late",
            ),
            (
                YesTurn {
                    session: Some(8),
                    ..base()
                },
                "not the same session",
            ),
            (
                YesTurn {
                    session: None,
                    ..base()
                },
                "not the same session",
            ),
        ] {
            assert_eq!(verdict(&turn), Err((why, false)));
        }
    }

    /// A lease of the asker's session 7 for `request`, admitted as `admitted`.
    fn scope_of(
        request: u64,
        admitted: crate::memory_scope::ScopeSnapshot,
    ) -> crate::memory_scope::RequestScope {
        crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([45; 16]).unwrap(),
                session: 7,
                request,
            },
            admitted,
        )
    }

    /// A line carried in full into Tove's conversation going on and read as
    /// theirs (`LAMP_CONVERSATION_CARRIED_MEMORY`, `ScopeLease::read_carried`):
    /// their one face in view, no other voice shown.
    fn carried_read_as(name: &str, request: u64) -> crate::memory_scope::RequestScope {
        let person = crate::known_faces::memory_person(name);
        let scope = scope_of(request, crate::memory_scope::ScopeSnapshot::room());
        assert!(scope.lease().carry_conversation(&person));
        assert!(scope.lease().read_carried());
        scope
    }

    /// The yes turn [`take`] builds for `lease`, with no face seen saying it.
    fn carried_turn<'a>(
        said: &'a Said,
        asker: &'a (u64, String),
        lease: &crate::memory_scope::ScopeLease,
        one_face: &'a Option<String>,
    ) -> YesTurn<'a> {
        YesTurn {
            name: "Marisol",
            said,
            asker,
            session: Some(lease.key().session),
            gap: held_by_gap(Some(lease)),
            carried: carried_line(Some(lease)),
            too_late: false,
            seen: None,
            one_face: one_face.as_deref(),
        }
    }

    /// #6859, lamp-52e6, 13 Nov (u4): the yes came on a carried line read as
    /// the asker's, their one face in view and no other voice; it runs the
    /// rename (the memory owner's OK, 13 Nov), and the journal says it ran
    /// on a carried one-face yes, with ids only.
    #[test]
    fn a_carried_line_read_as_the_askers_gives_the_yes() {
        let yes = said("Yes.", ASKED);
        let asker = asker();
        let scope = carried_read_as("Tove", 19_811);
        let lease = scope.lease();
        let one_face = lease.kept_by_one_face();
        assert_eq!(one_face.as_deref(), Some(asker.1.as_str()));
        assert_eq!(
            verdict(&carried_turn(&yes, &asker, &lease, &one_face)),
            Ok(())
        );
        let line = runs_line(19_811, 19_810, Some(&lease));
        assert_eq!(
            line,
            "lamp-voice second: request 19811: their yes runs the face rename held in request 19810, on a carried line read as theirs, their one face in view and no other voice (LAMP_NAMES_RENAME_YES, LAMP_CONVERSATION_CARRIED_MEMORY)"
        );
        assert!(
            !line.contains("Tove") && !line.contains("Marisol"),
            "{line}"
        );
        // A line not carried says nothing of it.
        assert!(!runs_line(19_811, 19_810, None).contains("carried"));
    }

    /// #6859 (u1): a carried line read as theirs asking a rename holds it for
    /// their yes, as their own line's ask does.
    #[test]
    fn a_carried_line_read_as_theirs_holds_the_ask() {
        let scope = carried_read_as("Tove", 19_820);
        let lease = scope.lease();
        assert_eq!(rename_asker(Some(&lease)), Some(asker()));
        let line = held_line(19_820, Some(&lease));
        assert!(line.contains("on a carried line read as theirs"), "{line}");
        assert!(!line.contains("Tove"), "{line}");
    }

    /// Still refused (the memory owner's bounds, 13 Nov, #6859): a keep-only
    /// carry or one whose keep waits for a yes (`saves_carried`), a gap-held
    /// line, a carried line with `LAMP_CONVERSATION_CARRIED_MEMORY` off (not
    /// read as theirs), a carried line narrowed after (another voice), and
    /// another person's carried line. A forget on a carried line read as
    /// theirs stays refused (`forgets_need_mouth`).
    #[test]
    fn other_carried_lines_still_take_no_rename_and_no_forget() {
        let yes = said("Yes.", ASKED);
        let asker = asker();
        let tove = crate::known_faces::memory_person("Tove");
        let room = crate::memory_scope::ScopeSnapshot::room;
        // Carried for a keep only, its keep held for a yes.
        let keep_only = scope_of(19_830, room());
        assert!(keep_only.lease().carry_keep_only(&tove));
        assert!(keep_only.lease().save_carried());
        // Carried in full, its keep held for a yes (CARRIED_SAVES).
        let saves = scope_of(19_831, room());
        assert!(saves.lease().carry_conversation(&tove));
        assert!(saves.lease().save_carried());
        // Admitted held only by a face's gap, then carried.
        let gap = scope_of(19_832, crate::memory_scope::ScopeSnapshot::held_of("Tove"));
        assert!(gap.lease().carry_conversation(&tove));
        assert!(!gap.lease().read_carried());
        // Carried in full with CARRIED_MEMORY off: never read.
        let unread = scope_of(19_833, room());
        assert!(unread.lease().carry_conversation(&tove));
        // Read as theirs, then another voice narrowed it to the room's.
        let narrowed = carried_read_as("Tove", 19_834);
        narrowed.lease().narrow_to_room();
        // Another person's carried line, read as theirs.
        let other = carried_read_as("Kim", 19_835);
        for (what, scope) in [
            ("keep only", &keep_only),
            ("saves", &saves),
            ("gap", &gap),
            ("unread", &unread),
            ("narrowed", &narrowed),
        ] {
            let lease = scope.lease();
            assert_eq!(rename_asker(Some(&lease)), None, "{what}: no ask held");
            let one_face = lease.kept_by_one_face();
            assert!(
                verdict(&carried_turn(&yes, &asker, &lease, &one_face)).is_err(),
                "{what}: no yes"
            );
            assert!(!runs_line(1, 0, Some(&lease)).contains("carried"), "{what}");
        }
        let lease = other.lease();
        assert_ne!(
            rename_asker(Some(&lease)).map(|(_, person)| person),
            Some(tove.clone()),
            "another person's line is never Tove's ask"
        );
        let one_face = lease.kept_by_one_face();
        assert!(verdict(&carried_turn(&yes, &asker, &lease, &one_face)).is_err());
        // A forget on a carried line read as theirs: still no one's.
        let carried = carried_read_as("Tove", 19_836);
        assert!(carried.lease().forgets_need_mouth());
        assert_eq!(forget_asker(Some(&carried.lease())), None);
        // A room's line kept for the owner away (`LAMP_OWNER_AWAY_KEEP`,
        // #9374): its keep only, never a rename's ask or yes.
        let away = scope_of(19_837, room());
        let lease = away.lease();
        assert!(lease.keep_for_owner_away(&tove));
        assert_eq!(rename_asker(Some(&lease)), None, "away: no ask held");
        let one_face = lease.kept_by_one_face();
        assert!(
            verdict(&carried_turn(&yes, &asker, &lease, &one_face)).is_err(),
            "away: no yes"
        );
    }

    /// A no, another name or a lamp answer that said no new name drops it,
    /// untold as a yes.
    #[test]
    fn a_no_another_name_or_no_question_drops_the_rename() {
        let asker = asker();
        let theirs = vec!["eyes/f1".to_owned()];
        for turn in [
            said("No, keep Tove.", ASKED),
            said("Yes, but it's Marisa.", ASKED),
            said("Yes, my name is Marisa.", ASKED),
            said("Yes, M, A, R, I, S, A.", ASKED),
            said("Yes?", ASKED),
            said("Yes.", "Sure, what should I do?"),
        ] {
            assert_eq!(
                verdict(&seen_turn(&turn, &asker, &theirs)),
                Err((NOT_A_YES, false)),
                "{}",
                turn.this
            );
        }
    }

    /// Whose an asked rename's turn is: the asker's by the yes's test; not
    /// proven with two faces in view and none seen speaking, or their face
    /// seen speaking beside another, or faces seen speaking with no one
    /// known in view; someone else's when the eyes know who is in view and
    /// none speaking is the asker, or another known face is alone in view.
    #[test]
    fn whose_an_asked_renames_turn_is() {
        let person = crate::known_faces::memory_person("Tove");
        let tove = Some(("Tove".to_owned(), "eyes/f1".to_owned()));
        let kim = Some(("Kim".to_owned(), "eyes/f2".to_owned()));
        let f1 = vec!["eyes/f1".to_owned()];
        let f2 = vec!["eyes/f2".to_owned()];
        let both = vec!["eyes/f1".to_owned(), "eyes/f2".to_owned()];
        let empty: Vec<String> = Vec::new();
        for (seen, one_face, expected) in [
            (Some((f1.as_slice(), tove.clone())), None, Whose::Theirs),
            (None, Some(person.as_str()), Whose::Theirs),
            (None, None, Whose::Unproven),
            (
                Some((empty.as_slice(), tove.clone())),
                None,
                Whose::Unproven,
            ),
            (Some((both.as_slice(), tove.clone())), None, Whose::Unproven),
            (Some((f2.as_slice(), None)), None, Whose::Unproven),
            (
                Some((f2.as_slice(), tove.clone())),
                None,
                Whose::SomeoneElse,
            ),
            (Some((f2.as_slice(), kim.clone())), None, Whose::SomeoneElse),
            (None, Some("p-other"), Whose::SomeoneElse),
        ] {
            assert_eq!(
                whose(&person, seen.as_ref(), one_face),
                expected,
                "{seen:?} {one_face:?}"
            );
        }
        let note = unproven_note("Marisol");
        assert!(note.contains("no rename has run"), "{note}");
        assert!(note.contains("Never say the name was changed"), "{note}");
        assert!(
            !note.contains("Tove") && !note.contains("saved as"),
            "{note}"
        );
    }

    /// No claim the lamp can't back: the note says the old name is still
    /// saved and that nothing was renamed, and forbids saying it changed.
    #[test]
    fn an_unrun_rename_is_never_claimed() {
        let note = not_renamed_note("Marisol", Some("Tove"));
        assert!(note.contains("still saved as Tove"), "{note}");
        assert!(note.contains("nothing was renamed"), "{note}");
        assert!(note.contains("Never say the name was changed"), "{note}");
        let note = not_renamed_note("Marisol", None);
        assert!(note.contains("still has the name it had"), "{note}");
        for note in [
            not_ran_note("Marisol", "no face"),
            dropped_note("Marisol", "a carried line"),
        ] {
            assert!(note.contains("do not say it changed"), "{note}");
        }
    }
}
