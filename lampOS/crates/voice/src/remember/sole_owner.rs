//! An unplaced asker is the sole enrolled owner
//! (`LAMP_MEMORY_UNPLACED_SOLE_OWNER`, Leo's ruling of 9 Nov, "loosen checks
//! that protect little: one private room, one owner", restated by the Lead
//! on 7 Dec for #4196 and #9674).
//!
//! With the switch on, a spoken line nobody could place (no known face or
//! name) is the owner's for recall and for kept things when the eyes know
//! exactly one person and that person is the owner: the room is theirs, so
//! the asker is them. It never applies to a guest line (#8903,
//! [`super::guest::line`]), to a line a face was seen saying (a face the eyes
//! did not place is an unknown one), to a call with no request (a typed text
//! from the app, whose memory is the room's by design), or with two or more
//! enrolled, the eyes' names not read yet, or no owner known: those stay as
//! before (`UNPLACED_SELF_NOTE`, the room's scope). Off, nothing changes.
//!
//! The enrolled names are the eyes' own list (`{"list":true}`, the source
//! `known_faces::names_kept` keeps, read about once a minute with this
//! switch on) and the owner is `known_faces::owner_snapshot` (the setup's
//! owner while the eyes still know them, read every 10 s): both are read
//! again for every request, never kept here.

/// Only the exact value `on`; off unless set.
pub const ENVIRONMENT: &str = "LAMP_MEMORY_UNPLACED_SOLE_OWNER";

/// The journal's line when a line is taken as the owner's: no name, no word.
pub const LINE: &str = "lamp-voice provider: an asker nobody placed is the sole enrolled owner, in the owner's scope (LAMP_MEMORY_UNPLACED_SOLE_OWNER)";

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the switch is on.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = ON_FOR_TEST.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// This thread's [`ENVIRONMENT`], for a test; `None` reads the environment
/// again.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: Option<bool>) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// The owner's memory id when the switch is on and the eyes know exactly
/// one person, the owner. Nothing else is checked.
pub fn sole_owner() -> Option<String> {
    if !on() {
        return None;
    }
    let owner = crate::known_faces::owner_snapshot()?.person?;
    match &super::guest::enrolled()[..] {
        [one] if crate::known_faces::memory_person(one) == owner => Some(owner),
        _ => None,
    }
}

/// Whose scope an unplaced asker's `request` (`person` `None`) is read and
/// kept in: the [`sole_owner`]'s, unless the line is a guest's or a face
/// was seen saying it. `None` for a placed asker, no request, or the rule
/// not holding: the caller's scope stays.
pub fn asker(person: Option<&str>, request: Option<u64>) -> Option<String> {
    let request = request.filter(|request| *request != 0)?;
    if person.is_some() || super::guest::line(request) {
        return None;
    }
    let unknown_face_seen =
        crate::speaking_faces::line_seen(request).is_some_and(|seen| !seen.speakers.is_empty());
    if unknown_face_seen {
        return None;
    }
    sole_owner()
}
