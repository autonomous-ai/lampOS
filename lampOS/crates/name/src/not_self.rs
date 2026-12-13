//! A call's first sound, shared by the name and near hearings.
use std::time::{Duration, Instant};

/// How long before the name's own hearing a near hearing (`--near`) may
/// have begun and still be the same call (#6114): a call's score climbs
/// past the near bar a step or a few before the name's.
pub const CALL_LEAD: Duration = Duration::from_millis(500);

/// When the call a name hearing that began at `name` heard began (#6114):
/// the near hearing's start, when one is going on and began up to
/// [`CALL_LEAD`] before it, else the name's own. One call is judged from
/// its first sound by both bars: on 52e6 on 12 Nov the near hearing, begun
/// before the lamp spoke, went out at 0.972 while the name's, begun a step
/// later inside the lamp's speech, was passed over, and no request opened.
pub fn call_began(name: Instant, near: Option<Instant>) -> Instant {
    match near {
        Some(near) if near <= name && name.saturating_duration_since(near) <= CALL_LEAD => near,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// #6114, cause 2 (the lamp began to speak inside the call): the near
    /// bar's hearing begins at the call's first sound, before the lamp
    /// spoke; the name's begins later, at its first score over 0.9, after
    /// the lamp began. One call is let through or passed over as one.
    #[test]
    fn issue_6114_one_call_is_judged_once_whichever_bar_it_began_at() {
        let start = Instant::now();
        let near_began = start + ms(1_000);
        let name_began = start + ms(1_160);
        assert_eq!(call_began(name_began, Some(near_began)), near_began);
        // A near begun long before, or none, leaves the name's own start.
        assert_eq!(call_began(name_began, Some(start)), name_began);
        assert_eq!(call_began(name_began, None), name_began);
        assert_eq!(call_began(near_began, Some(name_began)), near_began);
    }
}
