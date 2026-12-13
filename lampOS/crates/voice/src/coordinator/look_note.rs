//! Track a skill's search across the person's turn and its look turns.
use super::{ProviderInput, VecDeque};

/// The most looks one search takes, its first included: past them its look
/// turns are no longer its own, so a look asked there is dropped as in any
/// turn the lamp wrote (#1146). It mirrors lamp-skills' bound on a skill's
/// `[search]` looks (`SEARCH_LOOKS_AT_MOST`, "1 to 8", in
/// `crates/skills/src/lib.rs` on lamp-voice): a backstop for an older
/// lamp-skills, or a skill answering `"look": true` with no `[search]`,
/// that would otherwise chain pictures with nobody speaking.
pub(super) const SEARCH_LOOKS_AT_MOST: u32 = 8;

/// A skill's search: begun by a skill's look in a turn the person spoke,
/// and gone on by looks in the lamp's own turns after it.
#[derive(Clone, Debug, Default)]
struct Search {
    /// Its newest look's turn (`lamp_looks`).
    look_turn: Option<u64>,
    /// The looks it has taken.
    looks: u32,
    /// The look's turn left as the lamp's own once it took its looks.
    spent_turn: Option<u64>,
    turns: Vec<u64>,
}

impl Search {
    /// `turn` goes on with the search. Bounded: a search takes at most
    /// [`SEARCH_LOOKS_AT_MOST`] looks, each with a turn or two.
    fn took(&mut self, turn: u64) {
        if !self.turns.contains(&turn) {
            self.turns.push(turn);
        }
    }
}

#[derive(Default)]
pub(super) struct LookNote {
    /// The turn whose skill's look is held, until its look's turn goes.
    held: Option<u64>,
    search: Option<Search>,
}

impl LookNote {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    /// With the walk on (`LAMP_SECOND_LOOK_WALK`): only with the note.
    pub fn with_walk(mut self, on: bool) -> Self {
        self.walking = self.enabled && on;
        self
    }

    /// Where a search's note and walk are read ([`skills_walks`]).
    pub fn with_walks(mut self, walks: SearchWalks) -> Self {
        self.walks = Some(walks);
        self
    }

    /// The second route asked a skill's look for `turn` and it is held. A
    /// turn the person spoke begins a new search, which may have its own
    /// note; a look in the lamp's own turn (a look's or the note's answer
    /// calling the next place, or the walk's) goes on with the search in
    /// hand. `call` is the skill's call that asked it, with its place.
    pub fn asked(&mut self, turn: u64, heard: bool, call: Option<SearchCall>) {
        self.held = Some(turn);
        if heard {
            self.search = Some(Search {
                turns: vec![turn],
                ..Search::default()
            });
        } else if let Some(search) = self.search.as_mut() {
            search.took(turn);
        }
    }

    /// The held look of `of` went as the look's turn `look_turn`: whether
    /// that turn goes on with a search. Its last look's turn
    /// ([`SEARCH_LOOKS_AT_MOST`]) does not: a look asked there is dropped.
    pub fn looked(&mut self, of: u64, look_turn: u64) -> bool {
        if self.held.take_if(|held| *held == of).is_some()
            && let Some(search) = self.search.as_mut()
        {
            search.look_turn = Some(look_turn);
            search.took(look_turn);
            search.looks += 1;
            if search.looks >= SEARCH_LOOKS_AT_MOST {
                search.spent_turn = Some(look_turn);
                return false;
            }
            return true;
        }
        false
    }

    /// Whether `turn` is one of the search's turns (the one the person
    /// spoke, its looks'): a look of one is the
    /// search's, which a push ends, held or not.
    pub fn is_search_turn(&self, turn: u64) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| search.turns.contains(&turn))
    }

    /// `LAMP_LOOK_ANSWER_OUTLASTS`: the search's newest look, whose turn
    /// `before` a line cut before any of its answer played, went again as
    /// the turn `look_turn`. That turn takes the cut one's place, the same
    /// look counted once: whether it goes on with the search, as
    /// [`Self::looked`] answers. Any other turn is no search's (the
    /// Reviewer-lead's P2 on #9896: a cut search's look went on in a turn
    /// that took no skill's look, so its search stopped there).
    pub fn looked_again(&mut self, before: u64, look_turn: u64) -> bool {
        let Some(search) = self
            .search
            .as_mut()
            .filter(|search| search.look_turn == Some(before))
        else {
            return false;
        };
        search.look_turn = Some(look_turn);
        search.took(look_turn);
        if search.spent_turn == Some(before) {
            search.spent_turn = Some(look_turn);
            return false;
        }
        true
    }

    /// Whether `turn` is a search's look's turn left as the lamp's own
    /// because the search took its looks: a look dropped there says so.
    pub fn took_its_looks(&self, turn: u64) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| search.spent_turn == Some(turn))
    }

    pub fn clear(&mut self) {
        self.held = None;
        self.search = None;
    }

    /// A push on the body (`body/hand`, #2904) ends the search as a stop by
    /// hand does. `None` with no search begun; else the turn whose skill's
    /// look is held, if one (its picture is not to go), and whether the
    /// turn in hand, `in_hand`, is the search's (the look's answer, or
    /// the one that asked the look): it is cut as a spoken stop cuts it.
    pub fn pushed(&mut self, in_hand: Option<u64>) -> Option<(Option<u64>, bool)> {
        if self.search.is_none() && self.held.is_none() {
            return None;
        }
        let held = self.held;
        let its_turn = in_hand.is_some_and(|turn| {
            held == Some(turn)
                || self
                    .search
                    .as_ref()
                    .is_some_and(|search| search.turns.contains(&turn))
        });
        self.clear();
        Some((held, its_turn))
    }
}

/// Marks the written turn `turn` just queued as one going on with a skill's
/// search: the second route takes the skill's next look asked in it, which
/// in every other turn the lamp wrote it drops (#1146).
pub(super) fn mark_search(queue: &mut VecDeque<ProviderInput>, turn: u64) {
    if let Some(ProviderInput::Written { search, .. }) = queue
        .iter_mut()
        .rev()
        .find(|input| matches!(input, ProviderInput::Written { request, .. } if *request == turn))
    {
        *search = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `LAMP_LOOK_ANSWER_OUTLASTS` (the Reviewer-lead's P2 on #9896): a
    /// search's look whose turn was cut before any of its answer played goes
    /// on in the turn sent again in its place, which is the search's as the
    /// cut one was, the look counted once; a turn that was no search's
    /// newest look's is none.
    #[test]
    fn a_search_s_look_sent_again_for_its_cut_answer_goes_on_with_it() {
        let mut state = LookNote::default();
        state.asked(1, true);
        assert!(state.looked(1, 2));
        // Turn 2 was cut: its look goes again as turn 4.
        assert!(state.looked_again(2, 4));
        // The look is counted once, the search's turns are its own.
        assert_eq!(state.search.as_ref().map(|search| search.looks), Some(1));
        assert_eq!(state.pushed(Some(4)), Some((None, true)));
        // No search, or not its newest look's turn: nothing.
        let mut state = LookNote::default();
        assert!(!state.looked_again(2, 4));
        state.asked(1, true);
        state.looked(1, 2);
        assert!(!state.looked_again(3, 4));
    }
}
