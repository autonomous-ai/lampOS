//! The lamp's own written notes for a look and an ask again, and whether
//! someone is at the lamp.
//!
//! The lamp's hello to someone who comes back to the desk is the Welcome
//! back skill's alone (`lampOS/skills/welcome-back`, said through the say
//! service): the voice's own hello, built here once, is gone (#2825), so
//! one arrival can never get two. What stays here is [`Presence`]: the eyes
//! say the near face's size on `eyes/near` after each look that finds one
//! (#10152: once a file the eyes kept), and from it the voice knows someone is at the lamp, for a reminder
//! or news that waits for a person, and how familiar Mood says that person
//! is (#1670), told with a skill's note ([`crate::person::at_the_lamp`]).
use lamp_bus::{Bus, Message};
use lamp_msgs::{FamiliarLevel, MOOD_STATE_TTL_US, MoodState};

/// What the model is given with the picture when the lamp takes a look,
/// and without one when its eyes are shut.
pub const LOOK_NOTE: &str = "(You are looking now, and this is what your eye sees. Answer what they just asked you in a sentence or two, the way you would tell a friend what you see. It is not a picture or a camera to you: it is what you see.)";
/// The same with a full look (`LAMP_LOOK_FULL=on`, #836): what the lamp
/// cannot make out it says, rather than guess.
pub const LOOK_FULL_NOTE: &str = "(You are looking now, and this is what your eye sees. Answer what they just asked you in a sentence or two, the way you would tell a friend what you see. It is not a picture or a camera to you: it is what you see. If you cannot make out what they are showing you, say so plainly and ask them to hold it a bit closer to you; never guess what it might be.)";
/// The written turn that asks again when what was heard in a conversation
/// made no sense in it (#926): another script, or a number alone. On
/// lamp-4ace (09:42) the model took a softer note as its cue to go on with
/// the story it had been cut off in, so this one says that is over.
pub const ASK_AGAIN_NOTE: &str = "(The person just cut in and you could not make out what they said: it was misheard. What you were saying before is over: do not go on with it, do not finish it, do not sum it up, and do not answer what was misheard. Say only one word, in the language of the conversation, as a question: \"Sorry?\" Then stop and listen.)";
pub const NO_LOOK_NOTE: &str = "(You tried to look, but your eye is shut just now and you saw nothing: you could not see it. Tell them plainly, in a few light words, that you could not see it; never guess what it is or answer as if you had seen it.)";

/// Whether an answer that opens like this is the lamp saying it will look:
/// its own words are how it asks for its eyes. Only "let me look" and its
/// two longer forms; "let me see" is something people say before any answer.
/// The phrase must close where it ends, with `.`, `!`, `…`, `,`, `;`, `:` or
/// a dash, as the character says it ("say exactly \"Let me look.\""): a word
/// after it is something else. On lamp-4ace on 19 Oct the second route's
/// "Let me look that up" before a web search took two pictures, and the
/// model described the desk unasked (#1712). Until the closing mark comes,
/// more words may follow, so it is not yet a look.
pub fn asks_to_look(opening: &str) -> bool {
    matches!(look_opening(opening), LookOpening::Said(_))
}

/// The lamp's words for a look ([`asks_to_look`]), each word lowercased.
const LOOK_PHRASES: [&[&str]; 3] = [
    &["let", "me", "look"],
    &["let", "me", "take", "a", "look"],
    &["let", "me", "have", "a", "look"],
];

/// Where an answer's opening stands against the lamp's words for a look,
/// by the one rule [`asks_to_look`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookOpening {
    /// It says it will look; the byte just past the phrase's closing mark.
    Said(usize),
    /// Not yet: every word so far may still be the phrase's (the last one
    /// perhaps only begun), or the phrase has no closing mark yet.
    Undecided,
    /// It is not the lamp saying it will look, whatever follows.
    Not,
}

/// [`asks_to_look`]'s rule, read as an answer streams: whether `opening`
/// says it will look, may yet, or never will; and where the phrase ends
/// (`LAMP_LOOK_BEFORE_WORDS`, [`crate::look_first`]).
pub fn look_opening(opening: &str) -> LookOpening {
    // Each word, lowercased, with where it ends in `opening`.
    let mut words: Vec<(String, usize)> = Vec::new();
    let mut began = None;
    for (at, c) in opening.char_indices() {
        if c.is_alphabetic() {
            began.get_or_insert(at);
        } else if let Some(from) = began.take() {
            words.push((opening[from..at].to_lowercase(), at));
        }
    }
    if let Some(from) = began {
        words.push((opening[from..].to_lowercase(), opening.len()));
    }
    let closes = |c: char| matches!(c, '.' | '!' | '…' | ',' | ';' | ':' | '—' | '–' | '-');
    let last = words.len().checked_sub(1);
    let mut undecided = false;
    for phrase in LOOK_PHRASES {
        // The opening's last word, still being written, may be one of the
        // phrase's only begun.
        let fits = words
            .iter()
            .zip(phrase.iter())
            .enumerate()
            .all(|(at, ((word, end), said))| {
                word == said
                    || (Some(at) == last
                        && *end == opening.len()
                        && said.starts_with(word.as_str()))
            });
        if !fits {
            continue;
        }
        let Some((word, end)) = words.get(phrase.len() - 1) else {
            undecided = true;
            continue;
        };
        if word != phrase[phrase.len() - 1] {
            undecided = true;
            continue;
        }
        let rest = opening[*end..].trim_start();
        match rest.chars().next() {
            Some(mark) if closes(mark) => {
                return LookOpening::Said(opening.len() - rest.len() + mark.len_utf8());
            }
            Some(_) => {}
            None => undecided = true,
        }
    }
    if undecided {
        LookOpening::Undecided
    } else {
        LookOpening::Not
    }
}

const THERE_FOR_US: u64 = 3_000_000;
/// How long a face must stay gone before it counts as having left
/// ([`Presence::left_since`]): a lost frame or two is no leaving.
const LEFT_FOR_US: u64 = 1_000_000;
/// `eyes/near` is read this often.
const READ_EVERY_US: u64 = 250_000;
/// A face smaller than this share of the picture's height is across the
/// room. People at the lamp were 0.12 to 0.27 on lamp-4ace.
const NEAR: f32 = 0.14;

/// Whether someone is at the lamp, from `eyes/near`.
pub struct Presence {
    /// The bus `eyes/near` is read on: none, and nobody is ever known to be
    /// at the lamp from the eyes.
    eyes: Option<Bus>,
    read_us: u64,
    /// Whether the eyes have a near face, or `None` while `eyes/near` is
    /// unsaid or run out (the eyes not running, the camera shut): not known.
    near: Option<bool>,
    /// Since when someone has been there without a break.
    there_since: Option<u64>,
    /// The face that was there and left, seen leaving by fresh eyes: since
    /// when it had been there, and since when it has been gone without a
    /// break.
    gone: Option<(u64, u64)>,
    /// The bus Mood's state is read from, and how familiar the remembered
    /// person at the lamp is by it (#1670): none without a fresh level.
    mood: Option<Bus>,
    familiar: Option<FamiliarLevel>,
}

/// How familiar Mood says the remembered person at the lamp is (#1670): only
/// from source `mood`, unexpired, checked, stamped no later than now on the
/// voice's monotonic clock and within its 2.5 s; else `None`.
pub fn familiar_in(message: Option<Message>, now_us: u64) -> Option<FamiliarLevel> {
    let message = message.filter(|message| !message.expired && message.header.source == "mood")?;
    let state = message.parse::<MoodState>().ok()?;
    state.check().ok()?;
    let since = now_us.checked_sub(state.stamp.at_us)?;
    (since < MOOD_STATE_TTL_US).then_some(state.familiar)?
}

impl Presence {
    /// On the bus the environment names: none without one.
    pub fn from_environment() -> Option<Self> {
        let eyes = Bus::from_environment().ok()?;
        Some(Self {
            // How familiar the person at the lamp is, where Mood says it
            // (#1670), from the same bus.
            mood: Bus::from_environment().ok(),
            ..Self::new(Some(eyes))
        })
    }

    fn new(eyes: Option<Bus>) -> Self {
        Self {
            eyes,
            read_us: 0,
            near: None,
            there_since: None,
            gone: None,
            mood: None,
            familiar: None,
        }
    }

    /// How familiar the remembered person at the lamp is, as Mood last said
    /// (#1670), for a skill's note while someone is here.
    pub fn familiar(&self) -> Option<FamiliarLevel> {
        self.familiar
    }

    /// Whether the eyes have a near face now, from `eyes/near`; `None` while
    /// it is unsaid or run out.
    fn near_now(&mut self, now_us: u64) -> Option<bool> {
        if now_us.saturating_sub(self.read_us) < READ_EVERY_US {
            return self.near;
        }
        self.read_us = now_us;
        if let Some(bus) = self.mood.as_ref() {
            self.familiar = familiar_in(bus.latest(MoodState::TOPIC).ok().flatten(), now_us);
        }
        self.near = self.eyes.as_ref().and_then(|bus| {
            let said = bus.latest(lamp_msgs::EyesNear::TOPIC).ok().flatten();
            lamp_msgs::EyesNear::size_in(said.as_ref()).map(|size| size >= NEAR)
        });
        self.near
    }

    /// Call every tick: takes in whether someone is there.
    pub fn watch(&mut self, now_us: u64) {
        let near = self.near_now(now_us);
        self.note(near, now_us);
    }

    /// Takes in whether a near face is there, `None` when not known: no one
    /// counts as there then, and no face as having left, since the eyes
    /// didn't see it go (a stale file is the eyes stopped, not a person
    /// turning away).
    fn note(&mut self, near: Option<bool>, now_us: u64) {
        match near {
            Some(true) => {
                self.there_since.get_or_insert(now_us);
                self.gone = None;
            }
            Some(false) => {
                if let Some(there) = self.there_since.take() {
                    self.gone = Some((there, now_us));
                }
            }
            None => {
                self.there_since = None;
                self.gone = None;
            }
        }
    }

    /// Whether the face at the lamp at `since_us` left its view after, as
    /// the eyes saw, and has stayed gone [`LEFT_FOR_US`] by `now_us`: a note
    /// that may end unsaid is let go then (#6543,
    /// [`crate::say::moment_passed`]). Nobody there when it was asked, a
    /// face that came only after, or eyes gone stale is no leaving.
    pub fn left_since(&self, since_us: u64, now_us: u64) -> bool {
        self.gone.is_some_and(|(there, gone)| {
            there <= since_us && gone >= since_us && now_us.saturating_sub(gone) >= LEFT_FOR_US
        })
    }

    /// Whether the eyes, fresh, see nobody near the lamp now: a room known
    /// empty (#10683: a due reminder is held for the person's return, never
    /// said to nobody). Eyes not known are no empty room.
    pub fn known_empty(&self) -> bool {
        self.near == Some(false)
    }

    /// A presence whose fresh eyes see nobody near (`empty`) or someone,
    /// for a test of what an empty room holds.
    #[cfg(test)]
    pub(crate) fn known_empty_for_test(empty: bool) -> Self {
        let mut presence = Self::new(None);
        presence.near = Some(!empty);
        presence
    }

    /// Whether someone has been at the lamp for a moment now.
    pub fn present(&self, now_us: u64) -> bool {
        self.there_since
            .is_some_and(|since| now_us.saturating_sub(since) >= THERE_FOR_US)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, time::Duration};

    const S: u64 = 1_000_000;

    /// #10683: only fresh eyes that see nobody near make a room known empty;
    /// someone near, or eyes not known, never do.
    #[test]
    fn a_room_is_known_empty_only_by_fresh_eyes_seeing_nobody() {
        let mut presence = Presence::new(None);
        assert!(!presence.known_empty(), "eyes not known");
        presence.near = Some(false);
        assert!(presence.known_empty());
        presence.near = Some(true);
        assert!(!presence.known_empty());
    }

    /// #2825: the hello on an arrival is Welcome back's alone. Fails if the
    /// voice grows a hello of its own again, which could speak to the same
    /// arrival as the skill, or if the skill stops greeting.
    #[test]
    fn only_welcome_back_says_hello_on_an_arrival() {
        let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // Built from pieces, so this test's own text is not what it finds.
        let own_hello = [
            ["lamp_speaks", "_first"].concat(),
            ["has just come ", "and sat down"].concat(),
            ["LAMP_SPEAK", "_FIRST"].concat(),
            ["LAMP_HELLO", "_ASKS_POLICY"].concat(),
        ];
        let mut folders = vec![crate_dir.join("src")];
        let mut read = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    read += 1;
                    for needle in &own_hello {
                        assert!(
                            !text.contains(needle.as_str()),
                            "{} has a hello of the voice's own ({needle})",
                            path.display()
                        );
                    }
                }
            }
        }
        assert!(read > 100, "the voice's sources were read: {read}");
        // And the skill greets: a face appearing after five minutes away,
        // the Policy asked, said through the voice by a note.
        let skill = std::fs::read_to_string(crate_dir.join("../../skills/welcome-back/skill.toml"))
            .unwrap();
        for line in [
            "topic = \"humans/faces/tracked\"",
            "when = \"appears\"",
            "absent_for = \"5m\"",
            "cooldown = \"20m\"",
            "who = true",
            "policy = \"hello\"",
            "say = ",
        ] {
            assert!(skill.contains(line), "welcome-back lacks {line}");
        }
    }

    #[test]
    fn someone_is_present_after_three_seconds_and_gone_at_once() {
        let mut presence = Presence::new(None);
        presence.note(Some(true), S);
        assert!(!presence.present(3 * S));
        assert!(presence.present(4 * S));
        presence.note(Some(true), 4 * S);
        assert!(presence.present(4 * S), "still the same sitting");
        presence.note(Some(false), 5 * S);
        assert!(!presence.present(5 * S));
    }

    /// #6543: a face that was there and left after a note was asked, and
    /// stayed gone a second, has left since then; a lost frame, a face
    /// gone before the ask, a face that came only after it, eyes gone stale,
    /// or nobody there at all has not.
    #[test]
    fn a_face_left_since_an_ask_only_once_gone_a_second() {
        let mut presence = Presence::new(None);
        presence.note(Some(false), S);
        assert!(!presence.left_since(0, 10 * S), "nobody was there");
        presence.note(Some(true), 2 * S);
        presence.note(Some(false), 5 * S);
        assert!(
            !presence.left_since(4 * S, 5 * S + S / 2),
            "gone half a second"
        );
        assert!(presence.left_since(4 * S, 6 * S));
        assert!(!presence.left_since(6 * S, 7 * S), "gone before the ask");
        presence.note(Some(false), 6 * S);
        assert!(presence.left_since(4 * S, 6 * S), "still gone since 5 s");
        presence.note(Some(true), 7 * S);
        assert!(!presence.left_since(4 * S, 9 * S), "back again");
        presence.note(Some(false), 9 * S);
        assert!(
            !presence.left_since(6 * S + S / 2, 11 * S),
            "came only after the ask"
        );
        presence.note(Some(true), 12 * S);
        presence.note(Some(false), 14 * S);
        assert!(presence.left_since(13 * S, 15 * S));
        presence.note(None, 15 * S);
        assert!(
            !presence.left_since(13 * S, 16 * S),
            "the eyes went stale: not seen leaving"
        );
        presence.note(Some(true), 17 * S);
        presence.note(None, 18 * S);
        assert!(!presence.present(21 * S), "nobody known there while stale");
    }

    /// #1670: Mood's familiar level is read from source `mood` only, fresh,
    /// valid and within its 2.5 s.
    #[test]
    fn the_familiar_level_is_read_from_moods_fresh_state_only() {
        let (bus, root) = bus("familiar");
        let latest = || bus.latest(MoodState::TOPIC).unwrap();
        assert_eq!(familiar_in(latest(), 5_000_000), None);
        let state = |familiar| MoodState {
            stamp: lamp_msgs::ClockStamp {
                clock_id: "boot".into(),
                at_us: 5_000_000,
                sequence: 1,
            },
            session_id: "s".into(),
            awake: 0.7,
            energy: 0.3,
            warmth: 0.6,
            asleep: false,
            attention: None,
            familiarity: lamp_msgs::Familiarity::Unknown,
            familiar,
            felt: None,
            breath: None,
        };
        let mut mood = bus
            .publisher_declared(MoodState::TOPIC, &MoodState::declaration(), "mood")
            .unwrap();
        mood.publish_json(1, &state(Some(FamiliarLevel::Close)))
            .unwrap();
        assert_eq!(familiar_in(latest(), 5_000_000), Some(FamiliarLevel::Close));
        assert_eq!(familiar_in(latest(), 4_999_999), None);
        assert_eq!(familiar_in(latest(), 5_000_000 + MOOD_STATE_TTL_US), None);
        bus.publisher_declared(MoodState::TOPIC, &MoodState::declaration(), "replay")
            .unwrap()
            .publish_json(2, &state(Some(FamiliarLevel::Close)))
            .unwrap();
        assert_eq!(familiar_in(latest(), 5_000_000), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn bus(name: &str) -> (Bus, PathBuf) {
        let root = PathBuf::from(format!("/tmp/lvh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        (
            Bus::new(&root)
                .unwrap()
                .rescan_every(Duration::from_millis(20)),
            root,
        )
    }

    #[test]
    fn only_saying_it_will_look_asks_for_a_look() {
        for (opening, asks) in [
            ("Let me look.", true),
            ("Let me look... okay.", true),
            ("let me take a look.", true),
            ("Let me have a look!", true),
            ("Let me look, one moment.", true),
            ("Let me look — okay.", true),
            // Not closed yet: more words may follow.
            ("Let me look", false),
            ("let me take a look", false),
            // #1712: a word after it is something else, never a look.
            ("Let me look that up.", false),
            ("Let me look that up for you.", false),
            ("Let me look into it.", false),
            ("Let me look it up.", false),
            ("Let me look up the weather.", false),
            ("Let me look for that.", false),
            ("Let me take a look at the forecast.", false),
            ("Let me see... that's four!", false),
            ("Let me think.", false),
            ("Let", false),
            ("Let me", false),
            ("I'll let me look.", false),
            ("Look, it's simple.", false),
            ("", false),
        ] {
            assert_eq!(asks_to_look(opening), asks, "{opening:?}");
        }
    }

    /// `LAMP_LOOK_BEFORE_WORDS`: the same rule read as an answer streams,
    /// with where the lamp's words for a look end.
    #[test]
    fn a_streaming_opening_says_where_the_look_ends_or_that_it_may_yet() {
        for (opening, stands) in [
            ("Let me look.", LookOpening::Said(12)),
            (
                "Let me look. It says \"Tuesday\" across the top.",
                LookOpening::Said(12),
            ),
            ("let me take a look, one moment", LookOpening::Said(19)),
            ("\"Let me have a look!\" A dog.", LookOpening::Said(20)),
            ("Let me look — a dog.", LookOpening::Said(15)),
            ("Let me look ... okay.", LookOpening::Said(13)),
            ("", LookOpening::Undecided),
            ("  ", LookOpening::Undecided),
            ("L", LookOpening::Undecided),
            ("Let me", LookOpening::Undecided),
            ("Let me lo", LookOpening::Undecided),
            ("Let me look", LookOpening::Undecided),
            ("Let me look ", LookOpening::Undecided),
            ("Let me ta", LookOpening::Undecided),
            ("let me take a look", LookOpening::Undecided),
            ("Let me look that up.", LookOpening::Not),
            ("Let me looks.", LookOpening::Not),
            ("Let me check.", LookOpening::Not),
            ("Let me see.", LookOpening::Not),
            ("Your middle monitor shows a dog.", LookOpening::Not),
            ("Sure, let me look.", LookOpening::Not),
            ("Lo", LookOpening::Not),
        ] {
            assert_eq!(look_opening(opening), stands, "{opening:?}");
            if let LookOpening::Said(end) = stands {
                assert!(asks_to_look(&opening[..end]), "{opening:?}");
            }
        }
    }

    /// #10152: `eyes/near` (once the eyes' file): a near face counts, read at most
    /// four times a second; a far one doesn't; unsaid is not known.
    #[test]
    fn the_eyes_near_face_counts_only_when_said_and_near() {
        let (bus, root) = bus("near");
        let mut out = bus
            .publisher_declared(
                lamp_msgs::EyesNear::TOPIC,
                &lamp_msgs::EyesNear::declaration(),
                "eyes",
            )
            .unwrap();
        let mut say = |size: f32| {
            out.publish_json(1, &lamp_msgs::EyesNear { size }).unwrap();
        };
        let mut arrival = Presence::new(Some(Bus::new(&root).unwrap()));
        assert_eq!(arrival.near_now(S), None, "nothing said: not known");
        say(0.21);
        assert_eq!(
            arrival.near_now(S + 1),
            None,
            "read at most four times a second"
        );
        assert_eq!(arrival.near_now(2 * S), Some(true));
        say(0.09);
        assert_eq!(
            arrival.near_now(3 * S),
            Some(false),
            "a face across the room"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
