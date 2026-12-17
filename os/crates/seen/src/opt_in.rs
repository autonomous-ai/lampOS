//! The owner's opt-in for `pai-seen` (#6543, phase 0's first line): off by
//! default, given in the app or by the owner's spoken yes, and off again on
//! any forget or a redo of setup.
//!
//! The yes is kept as room sounds and face expressions are (#5500,
//! `pai_msgs::consent`): [`FILE`] in the consent folder,
//! `{"version":1,"seen_activity":"yes","at_unix_s":N,"by":"voice"|"app"}`,
//! present only while the yes stands (Fourteen's design on #6543), and
//! with `PAI_NOTICING_BY_DEFAULT=on` (#7767) a missing file is a yes
//! nobody gave and a kept `"no"` stays no. That folder is the voice's and
//! root's helper's own store: `pai-seen` never reads or writes it. It takes
//! the opt-in from `consent/state` ([`Topic`], `pai_msgs::ConsentState`'s
//! `seen_activity`), said by the voice's service alone at each change and
//! every second, each message good for 3 s, as the voice reads the file by
//! `pai_msgs::consent::read_or`, the one rule every reader kept. No message,
//! one that has run out or one that can't be read is no
//! ([`Topic::now`] says none), and a no reaches the gate within a second.
//!
//! What the lamp last said back (phase 0's seventh line,
//! [`crate::said_back`]) is kept in `pai-seen`'s own state folder
//! ([`Record`], [`SAID_FILE`]), never under `consent/`, so a restart says
//! neither again. A record left over after a removed yes means nothing,
//! because the yes is what the gate reads.
use pai_msgs::ConsentFollow;
use pai_msgs::consent::{self, Kept};
use serde_json::{Value, json};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The yes's key in its file.
pub const KEY: &str = "seen_activity";

/// The yes's file in the consent folder, the voice's and root's helper's
/// own: never read here.
pub const FILE: &str = "seen-activity.json";

/// `pai-seen`'s subscriber's name on `consent/state`.
pub const CONSENT_SUBSCRIBER: &str = "seen_consent";

/// `pai-seen`'s own state folder on the product (systemd's
/// `StateDirectory=pai-seen`).
pub const STATE_FOLDER: &str = "/var/lib/pai-seen";

/// The said-back record's file in the state folder: on, with the yes's
/// `at_unix_s` (`null` for a yes with no time) and whether the line said
/// named posture and tiredness, desk work and celebrating, or off.
pub const SAID_FILE: &str = "said-back.json";

/// Where the opt-in is kept.
pub trait Reader {
    /// What the kept opt-in says now. Anything missing or unreadable is
    /// [`Kept::default`]: no yes.
    fn read(&self) -> Kept;
}

/// What the lamp last said back of the opt-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// That it is on, for the kept yes with this `at_unix_s` (`None` for a
    /// yes with no time), and whether the line said named posture
    /// ([`crate::said_back::POSTURE_ON_LINE`]): posture sends no frame for
    /// a yes whose line did not name it; and whether it named tiredness,
    /// desk work and celebrating ([`crate::said_back::MORE_ON_LINE`]):
    /// `humans/doing_more` is said for no yes whose line did not name them.
    On {
        for_at_unix_s: Option<u64>,
        posture: bool,
        more: bool,
    },
    /// That it is off.
    Off,
}

impl Said {
    /// The on said back for `kept`, naming posture or not, and tiredness,
    /// desk work and celebrating or not.
    pub fn on_for(kept: &Kept, posture: bool, more: bool) -> Self {
        Self::On {
            for_at_unix_s: kept.at_unix_s,
            posture,
            more,
        }
    }

    /// Whether this is the on said back for `kept`, whichever line it was.
    pub fn is_on_for(&self, kept: &Kept) -> bool {
        kept.yes
            && matches!(self, Self::On { for_at_unix_s, .. } if *for_at_unix_s == kept.at_unix_s)
    }

    /// Whether this is the on said back for `kept` with the line that named
    /// posture.
    pub fn names_posture_for(&self, kept: &Kept) -> bool {
        self.is_on_for(kept) && matches!(self, Self::On { posture: true, .. })
    }

    /// Whether this is the on said back for `kept` with a line that named
    /// tiredness, desk work and celebrating.
    pub fn names_more_for(&self, kept: &Kept) -> bool {
        self.is_on_for(kept) && matches!(self, Self::On { more: true, .. })
    }
}

/// Where what was last said back is kept.
pub trait Store {
    /// What was last said back, if anything. Missing or unreadable is none.
    fn said(&self) -> Option<Said>;
    /// Keep what was said back.
    fn set_said(&self, said: Said) -> io::Result<()>;
}

/// The opt-in as `consent/state` says it ([`pai_msgs::ConsentFollow`]): from
/// the voice's service alone, as the kernel names each message's sender,
/// held on a thread of its own. Read only, and never the consent folder.
#[derive(Clone, Debug, Default)]
pub struct Topic {
    follow: ConsentFollow,
}

impl Topic {
    /// The opt-in as `follow` holds it: the product's ([`Topic::start`]) or
    /// a test's own.
    pub fn following(follow: ConsentFollow) -> Self {
        Self { follow }
    }

    /// `consent/state` on `bus`, from the voice's service alone.
    pub fn start(bus: &pai_bus::Bus) -> io::Result<Self> {
        ConsentFollow::start(bus, CONSENT_SUBSCRIBER).map(Self::following)
    }

    /// The opt-in as the newest good message says it, as `pai_msgs::consent`'s
    /// one rule reads the file ([`consent::read_or`]): a kept `"no"` is no, a
    /// missing file is the default's yes with `PAI_NOTICING_BY_DEFAULT` on
    /// ([`consent::BY_DEFAULT`], with no time), a file that can't be read is
    /// no; and whether there is no file at all. None while there is no good
    /// message: none heard yet, the last run out, or one that can't be read.
    pub fn now(&self) -> Option<(Kept, bool)> {
        self.follow.state().map(|state| {
            let seen = &state.seen_activity;
            (seen.kept(), seen.gone)
        })
    }
}

impl Reader for Topic {
    /// [`Topic::now`]'s opt-in; no good message is no yes.
    fn read(&self) -> Kept {
        self.now().map(|(kept, _)| kept).unwrap_or_default()
    }
}

/// The opt-in as the loop takes it at each step, from what `consent/state`
/// says now ([`Topic::now`]): the gate fails closed, the line said back
/// waits. With no good message (none heard yet, the last run out, or one
/// that can't be read) the gate is closed at once, but nothing is said
/// back: the line said back follows the last opt-in known, and nothing at
/// all before the first. A voice restarting, or a start before its first
/// message, is no person's off.
#[derive(Clone, Debug, Default)]
pub struct Known {
    last: Option<Kept>,
}

/// One step's opt-in ([`Known::step`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The last opt-in known (none known yet: no yes).
    pub kept: Kept,
    /// Whether the gate may open: a good message now, and its yes one the
    /// latch takes ([`OptIn::on`]).
    pub gate: bool,
    /// Whether the line said back is owed as on (the latch's answer for the
    /// last opt-in known); none before the first good message.
    pub said_back: Option<bool>,
}

impl Known {
    /// This step's opt-in from `now`, the latch told when the file is gone.
    pub fn step(&mut self, now: Option<(Kept, bool)>, latch: &mut OptIn) -> Step {
        let fresh = now.is_some();
        if let Some((kept, gone)) = now {
            if gone {
                latch.gone();
            }
            self.last = Some(kept);
        }
        let kept = self.last.clone().unwrap_or_default();
        let on = latch.on(&kept);
        Step {
            gate: fresh && on,
            said_back: self.last.is_some().then_some(on),
            kept,
        }
    }
}

/// The said-back record, as a file in `pai-seen`'s own state folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub path: PathBuf,
}

impl Record {
    /// The product's: [`SAID_FILE`] in [`STATE_FOLDER`].
    pub fn product() -> Self {
        Self::in_folder(Path::new(STATE_FOLDER))
    }

    /// [`SAID_FILE`] in `folder`.
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join(SAID_FILE),
        }
    }
}

/// The said-back file's bytes: `{"version":1,"said":"on","for_at_unix_s":N|null}`,
/// with `"posture":true` when the line named posture and `"more":true`
/// when it named tiredness, desk work and celebrating, or
/// `{"version":1,"said":"off"}`. A record with no `posture` (one kept
/// before posture) is a line that did not name it, and the same for
/// `more`.
pub fn said_bytes(said: Said) -> Vec<u8> {
    let value = match said {
        Said::On {
            for_at_unix_s,
            posture,
            more,
        } => {
            let mut value = json!({"version": 1, "said": "on", "for_at_unix_s": for_at_unix_s});
            if posture {
                value["posture"] = json!(true);
            }
            if more {
                value["more"] = json!(true);
            }
            value
        }
        Said::Off => json!({"version": 1, "said": "off"}),
    };
    serde_json::to_vec(&value).unwrap_or_default()
}

impl Store for Record {
    fn said(&self) -> Option<Said> {
        let file = std::fs::File::open(&self.path).ok()?;
        let mut text = String::new();
        file.take(consent::MOST_BYTES + 1)
            .read_to_string(&mut text)
            .ok()?;
        if text.len() as u64 > consent::MOST_BYTES {
            return None;
        }
        let Value::Object(value) = serde_json::from_str::<Value>(&text).ok()? else {
            return None;
        };
        // Only `true` names posture: anything else is the plain line.
        let posture = value.get("posture").and_then(Value::as_bool) == Some(true);
        let more = value.get("more").and_then(Value::as_bool) == Some(true);
        match value.get("said")?.as_str()? {
            "off" => Some(Said::Off),
            "on" => match value.get("for_at_unix_s")? {
                Value::Null => Some(Said::On {
                    for_at_unix_s: None,
                    posture,
                    more,
                }),
                at => at.as_u64().map(|at| Said::On {
                    for_at_unix_s: Some(at),
                    posture,
                    more,
                }),
            },
            _ => None,
        }
    }

    /// Written whole: to a file beside it, then renamed over it.
    fn set_said(&self, said: Said) -> io::Result<()> {
        let mut next = self.path.clone().into_os_string();
        next.push(".next");
        let next = PathBuf::from(next);
        std::fs::write(&next, said_bytes(said))?;
        std::fs::rename(&next, &self.path)
    }
}

/// The opt-in as the gate takes it: a kept yes, and no forget since it was
/// given.
///
/// Forget everything (`memory/forgot`) turns the opt-in off (phase 0's
/// fifth line). The voice removes the kept yes; `pai-seen` does not. This
/// latch holds it off in the running process from the forget on, however
/// slow that removal is: a yes whose `at_unix_s` is not later than the
/// forget is refused, until the file is gone ([`OptIn::gone`]) or replaced
/// by a later yes. A yes with no time cannot be shown to be later, so it
/// stays off while the latch holds. The latch holds only an explicit yes
/// (#7767): the default's (no file at all, with `PAI_NOTICING_BY_DEFAULT`
/// on, read as [`consent::Kept::by_default`], never from a file's text) is
/// no yes a forget takes back, since a forget never turns noticing off when
/// nobody turned it on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptIn {
    /// When the last forget came, in Unix seconds, if one has since start
    /// and its file has not been seen gone since.
    forgot_at_unix_s: Option<u64>,
}

impl OptIn {
    /// A forget came at `now_unix_s`: the opt-in is off from now on until a
    /// later yes, or until the file is gone.
    pub fn forgot(&mut self, now_unix_s: u64) {
        self.forgot_at_unix_s = Some(
            self.forgot_at_unix_s
                .map_or(now_unix_s, |at| at.max(now_unix_s)),
        );
    }

    /// The file was read gone: the yes the forget refused is removed, so
    /// the latch has nothing left to hold.
    pub fn gone(&mut self) {
        self.forgot_at_unix_s = None;
    }

    /// Whether `kept` is a yes the gate takes.
    pub fn on(&self, kept: &Kept) -> bool {
        if !kept.yes {
            return false;
        }
        if kept.by_default {
            return true;
        }
        match self.forgot_at_unix_s {
            None => true,
            Some(forgot) => kept.at_unix_s.is_some_and(|given| given > forgot),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::{Consent, ConsentState};
    use std::time::{Duration, Instant};

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("seen-opt-in-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// What `consent/state` says of a consent folder, as the voice reads it
    /// (`ConsentState::read`): the opt-in a reader of the topic is given.
    struct Voiced {
        path: PathBuf,
        folder: PathBuf,
        by_default: bool,
    }

    impl Voiced {
        fn in_folder(folder: &Path) -> Self {
            Self {
                path: folder.join(FILE),
                folder: folder.to_path_buf(),
                by_default: false,
            }
        }

        fn by_default(self, by_default: bool) -> Self {
            Self { by_default, ..self }
        }

        fn read(&self) -> Kept {
            ConsentState::read(&self.folder, self.by_default)
                .seen_activity
                .kept()
        }

        fn gone(&self) -> bool {
            ConsentState::read(&self.folder, self.by_default)
                .seen_activity
                .gone
        }
    }

    /// The opt-in on the topic, from a test's publisher in the voice's
    /// place: no message, one said long ago, a no, and a yes; then the
    /// file's going said as gone, and the voice stopping is no within 3 s.
    #[test]
    fn the_opt_in_is_the_topics_and_no_without_a_good_message() {
        let root = folder("topic");
        let bus = pai_bus::Bus::new(&root)
            .unwrap()
            .boot_id(Some("consent-test"));
        let topic = Topic::following(
            ConsentFollow::hear(
                bus.subscribe_typed(ConsentState::TOPIC, CONSENT_SUBSCRIBER, ConsentState::TYPE)
                    .unwrap(),
            )
            .unwrap(),
        );
        assert_eq!(topic.now(), None, "no message");
        assert_eq!(topic.read(), Kept::default());
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        let yes = ConsentState {
            seen_activity: Consent {
                allowed: true,
                by: Some(consent::BY_APP.into()),
                at_unix_s: Some(7),
                ..Consent::default()
            },
            ..ConsentState::default()
        };
        out.publish_json(pai_bus::monotonic_us().saturating_sub(5_000_000), &yes)
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(topic.now(), None, "a stale message");
        let mut until = |state: &ConsentState, done: &dyn Fn(Option<(Kept, bool)>) -> bool| {
            let began = Instant::now();
            while !done(topic.now()) {
                out.publish_json(pai_bus::monotonic_us(), state).unwrap();
                assert!(began.elapsed() < Duration::from_secs(2), "{state:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        until(&yes, &|now| now.is_some_and(|(kept, _)| kept.yes));
        let latch = OptIn::default();
        let (kept, gone) = topic.now().unwrap();
        assert!(latch.on(&kept) && !gone);
        assert_eq!(kept.at_unix_s, Some(7));
        assert_eq!(kept.by.as_deref(), Some(consent::BY_APP));
        // A no, then the file gone.
        let no = ConsentState {
            seen_activity: Consent {
                no: true,
                by: Some(consent::BY_VOICE.into()),
                at_unix_s: Some(8),
                ..Consent::default()
            },
            face_expressions: yes.seen_activity.clone(),
            room_sounds: yes.seen_activity.clone(),
        };
        until(&no, &|now| now.is_some_and(|(kept, _)| kept.no));
        assert!(!latch.on(&topic.read()));
        let gone = ConsentState {
            seen_activity: Consent {
                gone: true,
                ..Consent::default()
            },
            ..ConsentState::default()
        };
        until(&gone, &|now| now.is_some_and(|(_, gone)| gone));
        // A yes, and then nothing more said: none within 3 s.
        until(&yes, &|now| now.is_some_and(|(kept, _)| kept.yes));
        let quiet = Instant::now();
        while topic.now().is_some() {
            assert!(
                quiet.elapsed() < Duration::from_millis(3_200),
                "not run out"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!latch.on(&topic.read()));
        let _ = std::fs::remove_dir_all(root);
    }

    /// #7767: off, a missing file is no, as before; with
    /// `PAI_NOTICING_BY_DEFAULT` on it is a yes nobody gave, with no time; a
    /// kept no and a file that can't be read stay no either way.
    #[test]
    fn a_missing_opt_in_is_the_default_only_with_the_switch() {
        let folder = folder("default");
        let latch = OptIn::default();
        let off = Voiced::in_folder(&folder).by_default(false);
        let on = Voiced::in_folder(&folder).by_default(true);
        assert_eq!(off.read(), Kept::default(), "missing, off");
        // The first builder's c7003588081: with the switch on, a missing
        // file is no until the voice's migration of earlier nos is done.
        assert!(!latch.on(&on.read()), "missing, on, no done mark");
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"{}").unwrap();
        assert_eq!(off.read(), Kept::default(), "missing, off, done mark");
        let kept = on.read();
        assert!(latch.on(&kept), "missing, on");
        assert_eq!(kept.by.as_deref(), Some(consent::BY_DEFAULT));
        assert_eq!(kept.at_unix_s, None);
        for text in [
            consent::no_bytes(KEY, 9, consent::BY_VOICE),
            b"not json".to_vec(),
        ] {
            std::fs::write(&on.path, &text).unwrap();
            assert!(!latch.on(&on.read()), "{}", String::from_utf8_lossy(&text));
            assert!(!latch.on(&off.read()), "{}", String::from_utf8_lossy(&text));
        }
        std::fs::remove_file(&on.path).unwrap();
        std::fs::create_dir(&on.path).unwrap();
        assert!(!latch.on(&on.read()), "unreadable");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn off_unless_a_kept_yes() {
        let folder = folder("off");
        let file = Voiced::in_folder(&folder).by_default(false);
        let latch = OptIn::default();
        assert!(!latch.on(&file.read()), "missing");
        assert!(file.gone());
        for text in [
            "",
            "yes",
            "[1]",
            r#"{"seen_activity":"no"}"#,
            r#"{"seen_activity":true}"#,
            r#"{"seen_activity":"YES"}"#,
            r#"{"seen_activity":"yes "}"#,
            r#"{"face_expressions":"yes"}"#,
            r#"{"room_sounds":"yes"}"#,
        ] {
            std::fs::write(&file.path, text).unwrap();
            assert!(!latch.on(&file.read()), "{text}");
            assert!(!file.gone(), "{text}");
        }
        std::fs::write(&file.path, vec![b' '; consent::MOST_BYTES as usize + 1]).unwrap();
        assert!(!latch.on(&file.read()), "too long");
        // Unreadable: a folder where the file should be.
        std::fs::remove_file(&file.path).unwrap();
        std::fs::create_dir(&file.path).unwrap();
        assert!(!latch.on(&file.read()), "unreadable");
        std::fs::remove_dir(&file.path).unwrap();
        for by in [consent::BY_VOICE, consent::BY_APP] {
            std::fs::write(&file.path, consent::bytes(KEY, 7, by)).unwrap();
            let kept = file.read();
            assert!(latch.on(&kept), "a kept yes by {by}");
            assert_eq!(kept.at_unix_s, Some(7));
            assert_eq!(kept.by.as_deref(), Some(by));
        }
        // The shape the voice writes, word for word.
        std::fs::write(
            &file.path,
            r#"{"version":1,"seen_activity":"yes","at_unix_s":9,"by":"voice"}"#,
        )
        .unwrap();
        assert!(latch.on(&file.read()));
        // Once the file is gone, the next read is no.
        std::fs::remove_file(&file.path).unwrap();
        assert!(!latch.on(&file.read()));
        assert!(file.gone());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// No good message closes the gate at once but says nothing back: before
    /// the first, nothing is owed; after a yes, the line said back holds the
    /// last opt-in known (a voice restarting is no person's off); a no that
    /// comes is owed at once; the file gone lets the forget's latch go.
    #[test]
    fn no_good_message_closes_the_gate_and_says_nothing_back() {
        let yes = |at| Kept {
            yes: true,
            by: Some(consent::BY_APP.into()),
            at_unix_s: Some(at),
            ..Kept::default()
        };
        let (mut known, mut latch) = (Known::default(), OptIn::default());
        let step = known.step(None, &mut latch);
        assert_eq!(
            step,
            Step {
                kept: Kept::default(),
                gate: false,
                said_back: None
            },
            "a start, before the first message"
        );
        let step = known.step(Some((yes(7), false)), &mut latch);
        assert!(step.gate && step.said_back == Some(true));
        let step = known.step(None, &mut latch);
        assert!(!step.gate, "run out: the gate closes");
        assert_eq!(step.said_back, Some(true), "and nothing is owed back");
        assert_eq!(step.kept, yes(7));
        let no = Kept {
            no: true,
            by: Some(consent::BY_APP.into()),
            ..Kept::default()
        };
        let step = known.step(Some((no.clone(), false)), &mut latch);
        assert!(!step.gate && step.said_back == Some(false));
        // A forget holds a yes from before it until the file is seen gone.
        latch.forgot(100);
        assert!(!known.step(Some((yes(50), false)), &mut latch).gate);
        let step = known.step(Some((Kept::default(), true)), &mut latch);
        assert!(!step.gate);
        assert!(
            known.step(Some((yes(50), false)), &mut latch).gate,
            "the latch let go"
        );
    }

    #[test]
    fn the_record_is_kept_in_its_own_folder_never_the_consent_folder() {
        assert_eq!(
            Record::product().path,
            Path::new(STATE_FOLDER).join(SAID_FILE)
        );
        assert!(!Record::product().path.starts_with(consent::FOLDER));
        assert_eq!(
            Path::new(consent::FOLDER).join(FILE),
            consent::file_in(Path::new(consent::FOLDER), KEY).unwrap()
        );
    }

    #[test]
    fn the_said_back_is_kept_in_the_state_folder() {
        let folder = folder("said");
        let record = Record::in_folder(&folder);
        assert_eq!(record.said(), None, "missing");
        for said in [
            Said::On {
                for_at_unix_s: Some(7),
                posture: false,
                more: false,
            },
            Said::On {
                for_at_unix_s: None,
                posture: false,
                more: false,
            },
            Said::On {
                for_at_unix_s: Some(7),
                posture: true,
                more: false,
            },
            Said::On {
                for_at_unix_s: Some(7),
                posture: false,
                more: true,
            },
            Said::On {
                for_at_unix_s: None,
                posture: true,
                more: true,
            },
            Said::Off,
        ] {
            record.set_said(said).unwrap();
            assert_eq!(Record::in_folder(&folder).said(), Some(said));
        }
        for text in [
            "",
            "[1]",
            r#"{"said":"on","for_at_unix_s":"7"}"#,
            r#"{"said":"on"}"#,
            r#"{"said":"maybe"}"#,
            r#"{"for_at_unix_s":7}"#,
        ] {
            std::fs::write(&record.path, text).unwrap();
            assert_eq!(record.said(), None, "{text}");
        }
        let yes = |at| Kept {
            yes: true,
            by: None,
            at_unix_s: at,
            ..Kept::default()
        };
        // A record kept before posture: the plain line.
        std::fs::write(
            &record.path,
            r#"{"version":1,"said":"on","for_at_unix_s":7}"#,
        )
        .unwrap();
        assert_eq!(
            record.said(),
            Some(Said::On {
                for_at_unix_s: Some(7),
                posture: false,
                more: false
            })
        );
        let said = Said::On {
            for_at_unix_s: Some(7),
            posture: false,
            more: false,
        };
        assert!(said.is_on_for(&yes(Some(7))));
        assert!(!said.names_posture_for(&yes(Some(7))), "the plain line");
        let posture = Said::On {
            for_at_unix_s: Some(7),
            posture: true,
            more: false,
        };
        assert!(posture.is_on_for(&yes(Some(7))));
        assert!(posture.names_posture_for(&yes(Some(7))));
        assert!(!posture.names_posture_for(&yes(Some(8))), "another yes");
        // Tiredness, desk work and celebrating: only a line that named them.
        assert!(!said.names_more_for(&yes(Some(7))), "the plain line");
        assert!(!posture.names_more_for(&yes(Some(7))), "posture's line");
        let more = Said::on_for(&yes(Some(7)), false, true);
        assert!(more.is_on_for(&yes(Some(7))));
        assert!(more.names_more_for(&yes(Some(7))));
        assert!(!more.names_posture_for(&yes(Some(7))));
        assert!(!more.names_more_for(&yes(Some(8))), "another yes");
        assert!(!Said::Off.names_more_for(&yes(Some(7))));
        assert_eq!(
            String::from_utf8(said_bytes(more)).unwrap(),
            r#"{"for_at_unix_s":7,"more":true,"said":"on","version":1}"#
        );
        assert_eq!(
            String::from_utf8(said_bytes(said)).unwrap(),
            r#"{"for_at_unix_s":7,"said":"on","version":1}"#,
            "a record kept before more reads the same"
        );
        assert!(!said.is_on_for(&yes(Some(8))), "another yes");
        assert!(!said.is_on_for(&yes(None)));
        assert!(!said.is_on_for(&Kept::default()), "no yes");
        assert!(!Said::Off.is_on_for(&yes(Some(7))));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_record_left_after_the_yes_was_removed_turns_nothing_on() {
        let folder = folder("left");
        let file = Voiced::in_folder(&folder).by_default(false);
        let record = Record::in_folder(&folder);
        record
            .set_said(Said::On {
                for_at_unix_s: Some(7),
                posture: false,
                more: false,
            })
            .unwrap();
        assert!(!OptIn::default().on(&file.read()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_forget_turns_it_off_until_a_later_yes_or_the_file_gone() {
        let yes_at = |at: Option<u64>| Kept {
            yes: true,
            by: Some("app".into()),
            at_unix_s: at,
            ..Kept::default()
        };
        let mut latch = OptIn::default();
        assert!(latch.on(&yes_at(Some(100))));
        latch.forgot(200);
        assert!(!latch.on(&yes_at(Some(100))), "given before the forget");
        assert!(!latch.on(&yes_at(Some(200))), "given in the same second");
        assert!(!latch.on(&yes_at(None)), "a yes with no time");
        assert!(latch.on(&yes_at(Some(201))), "given again after");
        // An earlier forget never moves it back.
        latch.forgot(150);
        assert!(!latch.on(&yes_at(Some(200))));
        assert!(!latch.on(&Kept::default()));
        // The file seen gone: the latch lets go, and the next yes counts.
        latch.gone();
        assert!(latch.on(&yes_at(Some(120))));
        assert!(latch.on(&yes_at(None)));
    }

    /// The first builder's c7003588081 on #7767: with the switch on, a lamp
    /// whose app mark stands beside no seen-activity yes (a stop, an app's
    /// off or a forget from before the default) never reads the default:
    /// before the voice's migration the missing file is no, and after it
    /// the no it keeps (`"by":"voice"`) is no, so no desk picture is asked.
    #[test]
    fn with_the_switch_on_a_mark_beside_no_yes_sends_no_desk_picture() {
        use crate::gate::{Closed, Inputs, may_request};
        let folder = folder("old-no");
        std::fs::write(
            consent::mark_in(&folder),
            br#"{"version":1,"after_unix_ms":5000}"#,
        )
        .unwrap();
        let on = Voiced::in_folder(&folder).by_default(true);
        let latch = OptIn::default();
        let asks = |kept: &Kept| {
            may_request(&Inputs {
                opted_in: latch.on(kept),
                said_on: true,
                privacy_open: Some(true),
                someone: Some(true),
                faces: Some(1),
                asleep: Some(false),
            })
        };
        assert!(on.gone());
        assert_eq!(
            asks(&on.read()),
            Err(Closed::NoOptIn),
            "before the migration"
        );
        // The voice's migration: the no kept, then its done mark.
        std::fs::write(&on.path, consent::no_bytes(KEY, 5, consent::BY_VOICE)).unwrap();
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"{}").unwrap();
        assert_eq!(
            asks(&on.read()),
            Err(Closed::NoOptIn),
            "after the migration"
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// #7767: the latch holds only an explicit yes. With
    /// `PAI_NOTICING_BY_DEFAULT` on, a missing file (the default's yes) is
    /// on through a forget, since a forget never turns noticing off that
    /// nobody turned on; a kept yes, the voice's or the app's, is held as
    /// before, and a kept no stays no. Off, a missing file is no either way.
    #[test]
    fn a_forget_holds_only_an_explicit_yes() {
        let folder = folder("forget-default");
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"{}").unwrap();
        let on = Voiced::in_folder(&folder).by_default(true);
        let off = Voiced::in_folder(&folder).by_default(false);
        let mut latch = OptIn::default();
        latch.forgot(200);
        assert!(latch.on(&on.read()), "the default, after a forget");
        assert!(!latch.on(&off.read()), "missing, off");
        std::fs::write(&on.path, consent::bytes(KEY, 100, consent::BY_VOICE)).unwrap();
        assert!(!latch.on(&on.read()), "a kept yes before the forget");
        std::fs::write(&on.path, consent::no_bytes(KEY, 300, consent::BY_VOICE)).unwrap();
        assert!(!latch.on(&on.read()), "a kept no");
        // A yes with no time from a file is no default's.
        std::fs::write(&on.path, br#"{"seen_activity":"yes","by":"app"}"#).unwrap();
        assert!(!latch.on(&on.read()), "a kept yes with no time");
        // Nor one whose text says the default's `by` (Twelve's P3 3 on
        // #7928): only a missing file is, either way the switch is.
        std::fs::write(&on.path, br#"{"seen_activity":"yes","by":"default"}"#).unwrap();
        assert!(!latch.on(&on.read()), "a file saying by default, on");
        assert!(!latch.on(&off.read()), "a file saying by default, off");
        let _ = std::fs::remove_dir_all(folder);
    }
}
