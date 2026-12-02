//! The eyes' identity decision for one recognition check, made a function of
//! its inputs so that a replay of recorded looks runs the same code as the
//! lamp (scholes-P1, `docs/vision-eval.md`, "Replay").
//!
//! [`check`] takes the decision's state ([`State`], borrowed from the eyes'
//! own or owned by a replay), the check's print and near face, and the
//! check's time, and decides who is held after it: matched, matched again at
//! the lower bar, held through a miss, held with nobody near at their place,
//! let go, or cleared. It changes the state and returns what was decided
//! ([`Decision`]); the look loop (`run()` in `main.rs`) does the side effects
//! from it: the known file, the bus's familiar level, the faces from photos,
//! and the recording's path. The decision's own journal lines are said here,
//! in the order the loop said them; the one said after the known file is
//! written comes back as [`Printed::gap`].
//!
//! No clock is read here: `now` is the check's time, so a replay drives it
//! from the recorded looks. What else the loop does to the hold on every look
//! and before a check (`Held::looked`, `Held::saw_near_at`, `Held::follow`,
//! `Held::follow_near`) stays where it is, in that order, as library calls a
//! replay makes the same way.

use std::time::Instant;

use crate::who::{self, Held, People, Recent, Rematch, StickyLook, Takeover, Uncounted, Unprinted};

/// Who is held: their name, the likeness of the match, and when it was last
/// renewed.
pub type Known = (String, f32, Instant);

/// The state the decision reads and changes.
pub struct State<'a> {
    pub people: &'a People,
    pub recent: &'a mut Recent,
    pub held: &'a mut Held,
    pub takeover: &'a mut Takeover,
    pub known: &'a mut Option<Known>,
}

/// The check's near face: its passing id while speaking is judged, the
/// detector's score, and its box's centre across, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near<'a> {
    pub id: Option<&'a str>,
    pub score: f32,
    pub center: f32,
}

/// One recognition check, as the decision reads it.
#[derive(Clone, Copy, Debug)]
pub struct Check<'a> {
    /// The near face's print, none when none was read (turned, covered, or
    /// nobody near).
    pub print: Option<&'a [f32]>,
    pub near: Option<Near<'a>>,
    /// The check's time: a match is stamped with it.
    pub now: Instant,
    /// `LAMP_FACE_TAKEOVER_SCORE` (`who::takeover_score_on`).
    pub takeover_score: bool,
}

/// The way the check went, as the recording names it (`--record on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// A print: nobody matched near the held face's place, kept as nobody near.
    Away,
    /// A print: the one held kept through a miss or a takeover's first look.
    Held,
    /// The same, the hold carried to a followed passing id.
    Carried,
    /// A print matched again at the lower bar (T7).
    Rematched,
    /// A print matched at the bar.
    Found,
    /// A print that matched nobody: the one held let go.
    LetGo,
    /// No print, the one held kept.
    UnprintedSure,
    /// No print, the one held kept but unsure.
    UnprintedUnsure,
    /// No print and nobody kept: nobody known at the lamp.
    Cleared,
}

impl Path {
    /// The name the recording writes.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Away => "away",
            Self::Held => "held",
            Self::Carried => "carried",
            Self::Rematched => "rematched",
            Self::Found => "found",
            Self::LetGo => "let_go",
            Self::UnprintedSure => "unprinted_sure",
            Self::UnprintedUnsure => "unprinted_unsure",
            Self::Cleared => "cleared",
        }
    }
}

/// What a check with a print decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub path: Path,
    /// The one held kept (held, carried or away): the known file is kept, not
    /// rewritten, and no visit is counted.
    pub held: bool,
    /// Matched again at the lower bar: written as held, never as a match.
    pub rematched: bool,
    /// The hold carried to a followed passing id.
    pub carried: bool,
    /// A face from a photo the print matched, when nobody else did.
    pub matched: Option<String>,
    /// The journal line after a gap (`who::gap_told`), said once the known
    /// file is written.
    pub gap: Option<String>,
}

/// What a check decided.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Printed(Printed),
    /// No print, the one held kept: [`Unprinted::Sure`] or
    /// [`Unprinted::Unsure`], never [`Unprinted::LetGo`].
    Unprinted(Unprinted),
    /// No print and nobody kept.
    Cleared,
}

impl Decision {
    /// The way it went, as the recording names it.
    pub fn path(&self) -> Path {
        match self {
            Self::Printed(printed) => printed.path,
            Self::Unprinted(Unprinted::Unsure) => Path::UnprintedUnsure,
            Self::Unprinted(_) => Path::UnprintedSure,
            Self::Cleared => Path::Cleared,
        }
    }
}

/// Decide one check. `photo` says whose face from a photo the print is, if
/// anyone's; it is asked only when nobody known matched.
pub fn check(
    state: &mut State<'_>,
    look: Check<'_>,
    photo: impl FnOnce(&[f32]) -> Option<String>,
) -> Decision {
    let near_id = look.near.and_then(|near| near.id);
    if let Some(print) = look.print {
        return Decision::Printed(printed(state, look, print, near_id, photo));
    }
    if let Some(unprinted) = state
        .known
        .is_some()
        .then(|| state.held.unprinted(look.now, look.near.is_some(), near_id))
        .filter(|unprinted| *unprinted != Unprinted::LetGo)
    {
        // No print, within the hold (`LAMP_FACE_FULL_CROP` or
        // `LAMP_FACE_KNOWN_HOLD` on): the one known stays, as they were, only
        // if nobody is near or the near face has their passing id
        // (`who::Held::keeps_unprinted`, #3285). With `LAMP_FACE_KNOWN_UNSURE`
        // on, any near face holds too, and nobody near, but unsure: the voice
        // waits for a print before a line is theirs (`who::Held::unprinted`,
        // #5738).
        if let Some(known) = state.known.as_mut() {
            known.2 = look.now;
        }
        // Their face on its id, unprinted (turned, covered): the sticky hold
        // counts from here (T3). Nobody near renews nothing.
        if look.near.is_some() && unprinted == Unprinted::Sure {
            state.held.seen_theirs(look.now);
        }
        return Decision::Unprinted(unprinted);
    }
    // Nobody near: nobody known at the lamp.
    if state.held.on() {
        state.held.let_go();
        state.takeover.reset();
        *state.known = None;
    }
    Decision::Cleared
}

fn printed(
    state: &mut State<'_>,
    look: Check<'_>,
    print: &[f32],
    near_id: Option<&str>,
    photo: impl FnOnce(&[f32]) -> Option<String>,
) -> Printed {
    let now = look.now;
    let mut found = state
        .people
        .who(print)
        .map(|(name, likeness)| (name, likeness, now));
    // A T7 rematch is written held, never as a real match (Friday's P1 on
    // #7933).
    let mut rematched = false;
    // A rematch of another than the one held: its likeness, not taken
    // (`who::held_rematch`).
    let mut refused: Option<f32> = None;
    let held_name: Option<String> = state.known.as_ref().map(|known| known.0.clone());
    if state.held.is_sticky() {
        match found.as_ref() {
            Some((name, ..)) => state.recent.matched(name, now),
            // T7: someone matched in the last ten minutes, again at the lower
            // bar when nobody else scores higher; while someone is held, only
            // them. No name in the journal.
            None => {
                let people = state.people;
                let rematch = state.recent.rematch(
                    now,
                    |name| people.likeness_to(name, print),
                    people.best_likeness(print).map(|(how, _)| how),
                );
                match who::held_rematch(rematch, held_name.as_deref()) {
                    Some(Rematch::Taken(name, likeness)) => {
                        rematched = true;
                        eprintln!(
                            "lamp-eyes: matched again at {likeness:.3}, someone matched within {} min (bar {})",
                            who::REMATCH_WITHIN.as_secs() / 60,
                            who::REMATCH_LIKENESS
                        );
                        found = Some((name, likeness, now));
                    }
                    Some(Rematch::Refused(likeness)) => refused = Some(likeness),
                    None => {}
                }
            }
        }
    }
    // T4: another enrolled person on the held face takes the name only on a
    // second look within `who::TAKEOVER_WITHIN`, each over the held person's
    // likeness; the first keeps the one held, as a held check does
    // (`who::sticky_look`).
    let sticky = who::sticky_look(
        &*state.held,
        &mut *state.takeover,
        now,
        held_name.as_deref(),
        found
            .as_ref()
            .map(|(name, likeness, _)| (name.as_str(), *likeness)),
        held_name
            .as_deref()
            .and_then(|held_name| state.people.likeness_to(held_name, print)),
        near_id,
        // A rematch never counts; with LAMP_FACE_TAKEOVER_SCORE, nor a
        // poorly seen face (`who::takeover_uncounted`).
        who::takeover_uncounted(
            rematched,
            look.near.map(|near| near.score),
            look.takeover_score,
        ),
    );
    let waits_takeover = matches!(sticky, StickyLook::KeepsHeld | StickyLook::NotALook(_));
    match sticky {
        StickyLook::KeepsHeld => eprintln!(
            "lamp-eyes: another known face on one look: the one held stays until a second (within {} s)",
            who::TAKEOVER_WITHIN.as_secs()
        ),
        StickyLook::SecondLook => {
            eprintln!("lamp-eyes: another known face on two looks: the name moves")
        }
        StickyLook::NotALook(Uncounted::Rematch) => eprintln!(
            "lamp-eyes: another known face on a rematch at the lower bar: not a look, the one held stays"
        ),
        StickyLook::NotALook(Uncounted::Score) => eprintln!(
            "lamp-eyes: another known face on a face scored {} (a look needs {}, LAMP_FACE_TAKEOVER_SCORE): not a look, the one held stays",
            look.near
                .map_or_else(|| "none".to_owned(), |near| format!("{:.2}", near.score)),
            who::TAKEOVER_SCORE
        ),
        StickyLook::AsFound => {}
    }
    if waits_takeover {
        found = None;
    }
    // Nobody who asked: a face from a photo, maybe, never named, only noted
    // so the voice can ask.
    let matched = if found.is_none() { photo(print) } else { None };
    // After a gap, only this print reading the held face keeps the hold, on
    // their id or a new one (`who::Held::printed`, #5546): journaled with
    // numbers only, never a name, once the check has decided (`who::gap_told`).
    let gap_read = state
        .held
        .printed(print, near_id)
        .filter(|_| state.known.is_some());
    // With the hold on (`LAMP_FACE_FULL_CROP` or `LAMP_FACE_KNOWN_HOLD`), a
    // miss within the hold keeps the one known, as they were, only while the
    // face still looks like them (`who::Held::keeps_print`): a stranger's face
    // lets them go at once (#3285).
    let held = waits_takeover
        || (found.is_none()
            && matched.is_none()
            && state.known.as_ref().is_some_and(|known| {
                state
                    .held
                    .keeps_print(now, state.people.likeness_to(&known.0, print), near_id)
            }));
    // Sticky T3: a new unknown face away from the held face's box is nobody
    // near at their place (`who::Held::keeps_away`): held, with nothing
    // renewed, followed or carried.
    let matched_any = found.is_some() || matched.is_some();
    let away = !held
        && state.known.is_some()
        && state.held.keeps_away(
            now,
            matched_any,
            near_id.zip(look.near.map(|near| near.center)),
        );
    if away && let Some(near) = look.near {
        eprintln!("{}", state.held.away_told(near.center));
    }
    let held = held || away;
    if let Some(likeness) = refused {
        eprintln!("{}", who::rematch_refused_told(likeness, held));
    }
    let mut carried = false;
    let path = if away {
        // As a check with nobody near: the name and the held mark stay, the
        // 30 s from their last sighting runs on.
        if let Some(known) = state.known.as_mut() {
            known.2 = now;
        }
        Path::Away
    } else if held {
        if let Some(known) = state.known.as_mut() {
            known.2 = now;
        }
        state.held.printed_theirs();
        // Their face on its id: the sticky hold counts from here (T3);
        // another person's first look renews nothing. A look that does not
        // count is theirs (row 5).
        if sticky != StickyLook::KeepsHeld {
            state.held.seen_theirs(now);
        }
        // A followed id carried by this print (`who::Held::carry`, #4885).
        carried = state.held.carry(near_id);
        if carried { Path::Carried } else { Path::Held }
    } else {
        let path = match (found.is_some(), rematched) {
            (true, true) => Path::Rematched,
            (true, false) => Path::Found,
            (false, _) => Path::LetGo,
        };
        if found.is_some() {
            state
                .held
                .matched_print(now, near_id.map(str::to_owned), print);
        } else {
            state.held.let_go();
        }
        state.takeover.reset();
        *state.known = found;
        path
    };
    let gap = gap_read.map(|(alike, same)| {
        let alike = alike.map_or_else(|| "none".to_owned(), |alike| format!("{alike:.3}"));
        format!(
            "lamp-eyes: known hold: after a gap the near face is {alike} to the last held print (same face at {}): {}",
            who::SAME_PERSON,
            who::gap_told(same, held, carried, matched_any, away)
        )
    });
    Printed {
        path,
        held,
        rematched,
        carried,
        matched,
        gap,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::who::{PRINT, REMATCH_LIKENESS, SAME_PERSON};

    /// A unit print alike to `axis`'s by `likeness` (cosine), and to no other
    /// axis but the one beside it.
    fn print(axis: usize, likeness: f32) -> Vec<f32> {
        let mut print = vec![0.0; PRINT];
        print[axis] = likeness;
        print[(axis + 64) % PRINT] = (1.0 - likeness * likeness).max(0.0).sqrt();
        print
    }

    fn people(label: &str, names: &[(&str, usize)]) -> People {
        let directory =
            std::env::temp_dir().join(format!("lamp-eyes-identity-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let mut people = People::open(directory.join("people.json")).unwrap();
        for (name, axis) in names {
            people.remember(name, vec![print(*axis, 1.0)], 0).unwrap();
        }
        people
    }

    /// The decision's state, owned, as a replay keeps it.
    struct Owned {
        people: People,
        recent: Recent,
        held: Held,
        takeover: Takeover,
        known: Option<Known>,
    }

    impl Owned {
        fn new(people: People, held: Held) -> Self {
            Self {
                people,
                recent: Recent::default(),
                held,
                takeover: Takeover::default(),
                known: None,
            }
        }

        fn check(
            &mut self,
            print: Option<&[f32]>,
            near: Option<Near<'_>>,
            now: Instant,
        ) -> Decision {
            check(
                &mut State {
                    people: &self.people,
                    recent: &mut self.recent,
                    held: &mut self.held,
                    takeover: &mut self.takeover,
                    known: &mut self.known,
                },
                Check {
                    print,
                    near,
                    now,
                    takeover_score: false,
                },
                |_| None,
            )
        }

        fn name(&self) -> Option<&str> {
            self.known.as_ref().map(|known| known.0.as_str())
        }
    }

    fn near(id: &str) -> Option<Near<'_>> {
        Some(Near {
            id: Some(id),
            score: 0.9,
            center: 320.0,
        })
    }

    #[test]
    fn a_match_is_found_and_a_stranger_lets_go_without_the_hold() {
        let mut lamp = Owned::new(people("plain", &[("Ann", 0)]), Held::new(false));
        let start = Instant::now();
        let decided = lamp.check(Some(&print(0, 0.8)), near("f1"), start);
        assert_eq!(decided.path(), Path::Found);
        assert_eq!(lamp.name(), Some("Ann"));
        // Under the bar, with no hold: let go at once.
        let decided = lamp.check(Some(&print(0, SAME_PERSON - 0.05)), near("f1"), start);
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(lamp.name(), None);
        // No print and nobody held: cleared; the hold off keeps nothing.
        assert_eq!(lamp.check(None, None, start), Decision::Cleared);
    }

    #[test]
    fn the_hold_keeps_a_miss_on_their_face_and_lets_a_stranger_go() {
        let mut lamp = Owned::new(people("hold", &[("Ann", 0)]), Held::new(true));
        let start = Instant::now();
        assert_eq!(
            lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
            Path::Found
        );
        // A miss still like them, within the hold: held, the name kept.
        let later = start + Duration::from_secs(1);
        let decided = lamp.check(Some(&print(0, 0.32)), near("f1"), later);
        assert_eq!(decided.path(), Path::Held);
        assert!(matches!(
            decided,
            Decision::Printed(Printed { held: true, .. })
        ));
        assert_eq!(lamp.name(), Some("Ann"));
        assert_eq!(lamp.known.as_ref().unwrap().2, later);
        // A face like nobody: let go at once (#3285).
        let decided = lamp.check(Some(&print(1, 1.0)), near("f2"), later);
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(lamp.name(), None);
    }

    #[test]
    fn no_print_keeps_the_one_held_until_the_hold_ends() {
        let mut lamp = Owned::new(people("unprinted", &[("Ann", 0)]), Held::new(true));
        let start = Instant::now();
        lamp.check(Some(&print(0, 0.9)), near("f1"), start);
        // Turned away, nobody near: kept, as they were.
        let decided = lamp.check(None, None, start + Duration::from_secs(1));
        assert_eq!(decided, Decision::Unprinted(Unprinted::Sure));
        assert_eq!(decided.path(), Path::UnprintedSure);
        assert_eq!(lamp.name(), Some("Ann"));
        // Long after their last match: let go, so cleared.
        let decided = lamp.check(None, None, start + Duration::from_secs(60));
        assert_eq!(decided, Decision::Cleared);
        assert_eq!(lamp.name(), None);
    }

    #[test]
    fn a_sticky_hold_rematches_at_the_lower_bar_and_waits_a_second_look() {
        let mut lamp = Owned::new(
            people("sticky", &[("Ann", 0), ("Bo", 1)]),
            Held::new(true).sticky(true),
        );
        let start = Instant::now();
        assert_eq!(
            lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
            Path::Found
        );
        // Under the bar, over the rematch bar, Ann held: matched again,
        // written held, not a match.
        let at = start + Duration::from_secs(1);
        let decided = lamp.check(Some(&print(0, REMATCH_LIKENESS + 0.02)), near("f1"), at);
        assert_eq!(decided.path(), Path::Rematched);
        assert!(matches!(
            decided,
            Decision::Printed(Printed {
                rematched: true,
                held: false,
                ..
            })
        ));
        assert_eq!(lamp.name(), Some("Ann"));
        // Bo on Ann's face, once: Ann stays; twice within the takeover's
        // bound: the name moves.
        let at = start + Duration::from_secs(2);
        let decided = lamp.check(Some(&print(1, 0.9)), near("f1"), at);
        assert_eq!(decided.path(), Path::Held);
        assert_eq!(lamp.name(), Some("Ann"));
        let at = start + Duration::from_secs(3);
        let decided = lamp.check(Some(&print(1, 0.9)), near("f1"), at);
        assert_eq!(decided.path(), Path::Found);
        assert_eq!(lamp.name(), Some("Bo"));
    }

    #[test]
    fn a_photos_face_is_asked_only_when_nobody_matched() {
        let mut lamp = Owned::new(people("photo", &[("Ann", 0)]), Held::new(false));
        let now = Instant::now();
        let mut asked = 0;
        let (ann, stranger) = (print(0, 0.9), print(2, 1.0));
        let mut state = State {
            people: &lamp.people,
            recent: &mut lamp.recent,
            held: &mut lamp.held,
            takeover: &mut lamp.takeover,
            known: &mut lamp.known,
        };
        let look = |print| Check {
            print: Some(print),
            near: None,
            now,
            takeover_score: false,
        };
        let decided = check(&mut state, look(&ann), |_| {
            asked += 1;
            Some("Cy".into())
        });
        assert!(matches!(
            decided,
            Decision::Printed(Printed { matched: None, .. })
        ));
        let decided = check(&mut state, look(&stranger), |_| {
            asked += 1;
            Some("Cy".into())
        });
        assert_eq!(asked, 1);
        let Decision::Printed(printed) = decided else {
            panic!("a print")
        };
        assert_eq!(printed.matched.as_deref(), Some("Cy"));
        assert_eq!(printed.path, Path::LetGo);
    }

    #[test]
    fn every_path_has_the_recordings_name() {
        let names: Vec<&str> = [
            Path::Away,
            Path::Held,
            Path::Carried,
            Path::Rematched,
            Path::Found,
            Path::LetGo,
            Path::UnprintedSure,
            Path::UnprintedUnsure,
            Path::Cleared,
        ]
        .into_iter()
        .map(Path::as_str)
        .collect();
        assert_eq!(
            names,
            [
                "away",
                "held",
                "carried",
                "rematched",
                "found",
                "let_go",
                "unprinted_sure",
                "unprinted_unsure",
                "cleared"
            ]
        );
        assert_eq!(
            Decision::Unprinted(Unprinted::Unsure).path(),
            Path::UnprintedUnsure
        );
    }
}
