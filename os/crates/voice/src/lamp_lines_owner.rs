//! The lamp's own lines in its owner's scope (`PAI_LAMP_LINES_OWNER`,
//! #9373): a line the lamp begins itself (a skill's say, a wellbeing nudge,
//! a reminder, an agent's task news) is said to its owner on a personal
//! lamp, so it is read and kept as the owner's, not the room's.
//!
//! - **The owner's**, with the switch and `PAI_DESK_OWNER_HOLD` on, an
//!   owner bound ([`crate::known_faces::owner_snapshot`]'s memory id), and
//!   nobody else at the desk ([`crate::at_desk`]: the owner or nobody).
//! - Else **the room's**, as before: no owner, someone known or unknown
//!   other than the owner at the desk, the desk not held (with the hold off
//!   it always reads nobody, so it can't say who is there), a reminder
//!   another known person set, or the switch off.
//!
//! A written turn that goes on from a person's own line is never the
//! lamp's: a look, a skill's search, an add-on's quoted line, the walk's ask
//! for a name, the ask again after a cut-in and a holding answer's go-on
//! ([`written_own`]). The scope is a sticky one
//! (`memory_scope::ScopeSnapshot::lamp_line_of`): read and kept as the
//! owner's, but no forget, correction, rule or yes runs on it, since no one
//! said it. Telling it to the next turn is #9364's.
use std::sync::OnceLock;

use crate::at_desk::AtDesk;
use crate::provider_worker::ProviderInput;

/// Only the exact value `on`.
pub const ENVIRONMENT: &str = "PAI_LAMP_LINES_OWNER";

static ON: OnceLock<bool> = OnceLock::new();

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the switch is on in this process, read once.
pub fn on() -> bool {
    #[cfg(test)]
    if ON_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    *ON.get_or_init(|| pai_env::var(ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// The switch on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: bool) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// Whether a written turn is the lamp's own line, not one going on from a
/// person's: see the module's list.
pub fn written_own(text: &str, look: bool, search: bool, quoted: bool) -> bool {
    !(look
        || search
        || quoted
        || text == crate::speak_up::NO_LOOK_NOTE
        || text == crate::speak_up::ASK_AGAIN_NOTE
        || text == crate::second_look::note()
        || text == crate::holding_answer::NOTE
        || crate::onboarding::learn_later::is_ask(text))
}

/// Whose a line is: `owner`'s memory id for the lamp's own line (`own`)
/// with the owner or nobody at the desk, else `None`, the room's.
fn whose_of(own: bool, owner: Option<String>, desk: AtDesk) -> Option<String> {
    match desk {
        AtDesk::Owner(_) | AtDesk::Nobody => owner.filter(|_| own),
        AtDesk::Known(_) | AtDesk::Unknown => None,
    }
}

/// The owner's memory id for `input` when it is the lamp's own line (a
/// written turn by [`written_own`], or a reminder no other known person
/// set) and the switch is on with the desk held; `None`, the room's as
/// before, otherwise. The one rule every keeper of a lamp line asks, so the
/// thread's note and the answer's scope agree.
pub fn of(input: &ProviderInput) -> Option<String> {
    // With `PAI_DESK_OWNER_HOLD` off the desk always reads nobody, so the
    // owner's memory would be read whoever is there (the Reviewer-lead's
    // P2 on #9383): the room's, as before.
    if !on() || !crate::at_desk::on() {
        return None;
    }
    let own = match input {
        ProviderInput::Written {
            text,
            look,
            search,
            quoted,
            ..
        } => written_own(text, *look, *search, *quoted),
        ProviderInput::Reminder { .. } => true,
        _ => return None,
    };
    if !own {
        return None;
    }
    let owner = crate::known_faces::owner_snapshot().and_then(|owner| owner.person);
    // A reminder another known person set is theirs, not the owner's: the
    // room's, as before (the Reviewer-lead's P2 on #9383). One with no
    // known creator stays the owner's.
    if let ProviderInput::Reminder { ids, .. } = input {
        let creator = crate::service_records::reminder_rows::creator(ids);
        if creator.is_some_and(|creator| owner.as_deref() != Some(creator.as_str())) {
            return None;
        }
    }
    whose_of(own, owner, crate::at_desk::now())
}

/// For tests: `PAI_DESK_OWNER_HOLD` on for the calling thread, with the
/// process-wide desk held and emptied (nobody at it) while the guard lives.
#[cfg(test)]
pub(crate) fn desk_held_for_test() -> std::sync::MutexGuard<'static, ()> {
    let desk = crate::at_desk::TEST_DESK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::at_desk::forget();
    crate::at_desk::set_on_for_test(true);
    desk
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "p-owner";

    fn written(text: &str) -> ProviderInput {
        ProviderInput::Written {
            moment: false,
            request: 3,
            session: 1,
            privacy_generation: 1,
            text: text.into(),
            look: false,
            search: false,
            quoted: false,
            news: false,
            look_of: None,
        }
    }

    fn reminder() -> ProviderInput {
        reminder_of(Vec::new())
    }

    fn reminder_of(ids: Vec<u64>) -> ProviderInput {
        ProviderInput::Reminder {
            request: 4,
            session: 1,
            privacy_generation: 1,
            text: "Call the dentist".into(),
            late: false,
            late_by_ms: None,
            also: Vec::new(),
            again: false,
            ids,
            timer: false,
        }
    }

    /// One of each kind the lamp begins itself: a skill's say, a wellbeing
    /// nudge, an agent's task news, and a reminder.
    fn kinds() -> Vec<ProviderInput> {
        vec![
            written("(A skill says: the plants on the desk need water.)"),
            written("(Sip of water: it has been an hour; suggest a glass of water.)"),
            written("(Your agent finished the task: the report is in your folder.)"),
            reminder(),
        ]
    }

    #[test]
    fn each_kind_is_the_owners_with_an_owner_and_the_rooms_without() {
        let _desk = desk_held_for_test();
        set_on_for_test(true);
        for input in kinds() {
            crate::known_faces::owner_for_test(Some(Some("Ann".into())));
            let owner = crate::known_faces::owner_snapshot().and_then(|owner| owner.person);
            assert!(owner.is_some());
            assert_eq!(of(&input), owner, "{input:?}");
            // A lamp with no owner: the room's, as today.
            crate::known_faces::owner_for_test(Some(None));
            assert_eq!(of(&input), None, "{input:?}");
        }
        crate::known_faces::owner_for_test(None);
        set_on_for_test(false);
        crate::at_desk::set_on_for_test(false);
    }

    #[test]
    fn off_each_kind_is_the_rooms_even_with_an_owner() {
        let _desk = desk_held_for_test();
        set_on_for_test(false);
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        for input in kinds() {
            assert_eq!(of(&input), None, "{input:?}");
        }
        crate::known_faces::owner_for_test(None);
        crate::at_desk::set_on_for_test(false);
    }

    /// The Reviewer-lead's P2 on #9383: with `PAI_DESK_OWNER_HOLD` off the
    /// desk can't say who is there, so each kind stays the room's, owner or
    /// not.
    #[test]
    fn without_the_desk_hold_each_kind_is_the_rooms() {
        crate::at_desk::set_on_for_test(false);
        set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        for input in kinds() {
            assert_eq!(of(&input), None, "{input:?}");
        }
        crate::known_faces::owner_for_test(None);
        set_on_for_test(false);
    }

    /// The Reviewer-lead's P2 on #9383: a reminder another known person set
    /// stays the room's; one the owner set, or with no known creator, is the
    /// owner's.
    #[test]
    fn a_reminder_another_person_set_stays_the_rooms() {
        let _desk = desk_held_for_test();
        set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        let owner = crate::known_faces::owner_snapshot()
            .and_then(|owner| owner.person)
            .unwrap();
        let other = crate::remember::person_id("Other Bea");
        crate::service_records::on_for_test(true);
        crate::service_records::reminder_rows::on_for_test(true);
        for (id, setter) in [(31, &owner), (32, &other)] {
            crate::service_records::reminder_rows::after_call(
                "set_reminder",
                &serde_json::json!({"text": "Take the pills.", "time": "18:00"}),
                Some(&serde_json::json!({"setter": setter})),
                &serde_json::json!({"status": "committed", "id": id}),
                1_000,
            );
        }
        let theirs = Some(owner.as_str());
        assert_eq!(of(&reminder_of(vec![31])).as_deref(), theirs);
        assert_eq!(of(&reminder_of(vec![32])), None, "another person's");
        assert_eq!(of(&reminder_of(vec![99])).as_deref(), theirs);
        assert_eq!(of(&reminder_of(Vec::new())).as_deref(), theirs);
        crate::service_records::reminder_rows::on_for_test(false);
        crate::service_records::on_for_test(false);
        crate::known_faces::owner_for_test(None);
        set_on_for_test(false);
        crate::at_desk::set_on_for_test(false);
    }

    #[test]
    fn a_turn_going_on_from_a_persons_line_is_never_the_lamps_own() {
        for text in [
            crate::speak_up::NO_LOOK_NOTE,
            crate::speak_up::ASK_AGAIN_NOTE,
            crate::second_look::NOTE,
            crate::holding_answer::NOTE,
        ] {
            assert!(!written_own(text, false, false, false), "{text}");
        }
        let note = "(A skill says: time to stretch.)";
        assert!(written_own(note, false, false, false));
        assert!(!written_own(note, true, false, false), "a look");
        assert!(!written_own(note, false, true, false), "a skill's search");
        assert!(
            !written_own(note, false, false, true),
            "an add-on's quoted line"
        );
        let _desk = desk_held_for_test();
        set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        assert_eq!(of(&written(crate::speak_up::ASK_AGAIN_NOTE)), None);
        crate::known_faces::owner_for_test(None);
        set_on_for_test(false);
        crate::at_desk::set_on_for_test(false);
    }

    #[test]
    fn someone_else_at_the_desk_keeps_it_the_rooms() {
        let owner = || Some(OWNER.to_owned());
        assert_eq!(
            whose_of(true, owner(), AtDesk::Owner(OWNER.into())),
            owner()
        );
        assert_eq!(whose_of(true, owner(), AtDesk::Nobody), owner());
        assert_eq!(
            whose_of(true, owner(), AtDesk::Known("p-elvis".into())),
            None
        );
        assert_eq!(whose_of(true, owner(), AtDesk::Unknown), None);
        assert_eq!(whose_of(true, None, AtDesk::Nobody), None);
        assert_eq!(whose_of(false, owner(), AtDesk::Owner(OWNER.into())), None);
    }
}
