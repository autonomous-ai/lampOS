//! Who may ask what on the eyes' who socket (`--who-socket`,
//! `/run/pai-eyes/who.sock` on a product lamp; docs/eyes.md, "Who may
//! ask"). The socket stays a direct service, with a caller check (the PM's
//! ruling, Queue c7688637392): every legacy request ([`Ask`]) is taken only
//! from the part that asks it on a product lamp, as the kernel names the
//! connector ([`pai_ipc::caller`]: `SO_PEERCRED` and its pid's cgroup),
//! never from anything the line says.
//!
//! - **The voice**, `pai-voice.service` run as root: its remembering
//!   (plain, or one face), its forget, the names, who is
//!   here, the questions about a face from a photo and a visitor's yes or no
//!   to being named.
//!   The voice also asks who is known at the lamp now (`{"known":true}`,
//!   #10152), in full.
//! - **pai-cloud**, `pai-cloud.service` run as `pai`: the app's face
//!   from a photo (`faces.add_photo`), its remove (`face.remove`) and its
//!   list with the faces that wait for a yes (`face.list`), and whether a
//!   named text from an older sender may name those it names
//!   (`{"tellable_check":[ids]}`: a yes or no, no name; #2562, #10152).
//! - **pai-skills**, `pai-skills.service` run as `lampos`: who is known at
//!   the lamp now, for a watch and a hello (`{"known":true}`, given the name,
//!   its id and its age alone, never the face, a hold or the one held
//!   unsure; #10152). Guard mode names nobody, so it asks no yes to being
//!   named.
//! - **The developer kit's bridge**, `pai-bridge.service` run as `pai`,
//!   and only while the app's Connect SDK is on ([`pai_msgs::kit::on`],
//!   read at each of its requests, as the skills' manage helper reads it):
//!   the four requests its `eyes/who` service documents, remember, forget,
//!   list and who. The programs the kit deploys run in that unit too. The
//!   eyes check only that the bridge asks and the kit is on, never who asked
//!   the bridge: with the kit on, the bridge serves `eyes/who` on the lamp's
//!   network with no pairing, so anyone who reaches it may ask those four.
//! - **Root by hand**: uid 0 in a login session, a person's own root shell
//!   on the lamp (`sudo` over ssh), on positive evidence only: its cgroup,
//!   read when it connected, is `/user.slice/user-N.slice/session-M.scope`
//!   ([`login_session`]): any request. Root can read and write the people
//!   file anyway, as can some `pai` parts this check refuses (below). It
//!   keeps `pai-cloud face-remove` and the identity session's remembering
//!   (`pai-vision-eval`) working.
//!
//! Anything else is answered `{"error":"authority"}`, as the v2 frames'
//! check answers: another part running as `pai` (a skill, an agent's
//! program, a Store app), a transient unit, `pai` or anyone but root in a
//! login session, a unit run as another user than its own, root in any
//! other cgroup (another system unit, a `run-*.scope` or `docker-*.scope`,
//! `init.scope`) or one that could not be read (a connector gone before it
//! was read), or a caller the kernel could not name (off Linux, every
//! caller). The v2 frames (`pai_msgs::required_face`) keep their own
//! check, the voice's alone.
//!
//! What it can't stop (docs/eyes.md, "What the check can't stop"): a
//! `pai` process that controls an asker (attached to pai-cloud or the
//! bridge), a connector gone before its unit was read whose pid was reused
//! (`pai_ipc::caller`'s best effort), and anything that reaches the people
//! file another way. The eyes run as `pai`, and only pai-bridge,
//! pai-seen and pai-npu hide their folder: a skill refused `list` here
//! can still read the file and signal the eyes, and pai-tasks can also
//! rewrite the file.
use crate::who::Ask;
use pai_ipc::caller::{self, Caller};

/// The voice's unit, run as root.
pub const VOICE_UNIT: &str = "pai-voice.service";
/// pai-cloud's unit, run as `pai`.
pub const CLOUD_UNIT: &str = "pai-cloud.service";
/// pai-skills' unit, run as `lampos`.
pub const SKILLS_UNIT: &str = "pai-skills.service";
/// The developer kit's bridge (`deploy/product/pai-bridge.service`), run
/// as `pai`.
pub const KIT_UNIT: &str = "pai-bridge.service";
/// Units whose refusals are counted, and said, each on its own; past this
/// many the rest are counted together, so no caller can grow the count.
pub const MOST_UNITS: usize = 16;

/// A caller that may ask something on the who socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    /// [`VOICE_UNIT`] as root.
    Voice,
    /// [`CLOUD_UNIT`] as `pai`.
    Cloud,
    /// [`SKILLS_UNIT`] as `lampos`.
    Skills,
    /// [`KIT_UNIT`] as `pai`, while Connect SDK is on.
    Kit,
    /// Root in a login session: a person's own root shell.
    ByHand,
}

/// Which [`Asker`] the kernel named `caller` (`pai`: that user's uid,
/// `None` when it is not known, which no part run as `pai` then is), if
/// any. `in_session`: its cgroup was read when it connected and is a login
/// session's ([`in_login_session`]); without that evidence root is no
/// asker. `kit_on` is read only for the bridge's unit as `pai`, and the
/// bridge is no asker while it says no.
pub fn asker_of(
    caller: Option<&Caller>,
    pai: Option<u32>,
    in_session: bool,
    kit_on: impl FnOnce() -> bool,
) -> Option<Asker> {
    if caller::is_unit_as(caller, Some(0), VOICE_UNIT) {
        Some(Asker::Voice)
    } else if caller::is_unit_as(caller, pai, CLOUD_UNIT) {
        Some(Asker::Cloud)
    } else if caller::is_unit_as(caller, pai, SKILLS_UNIT) {
        Some(Asker::Skills)
    } else if caller::is_unit_as(caller, pai, KIT_UNIT) {
        kit_on().then_some(Asker::Kit)
    } else {
        caller
            .filter(|caller| in_session && caller.uid == 0 && caller.unit.is_none())
            .map(|_| Asker::ByHand)
    }
}

/// Whether `/proc/<pid>/cgroup`'s text puts the process in a login
/// session, and nothing else: its unified line (`0::…`), or systemd's on a
/// hybrid hierarchy (`…:name=systemd:…`), is exactly
/// `/user.slice/user-N.slice/session-M.scope`, as `pam_systemd` places an
/// ssh login and what it runs (`sudo` included). A system unit, a scope
/// under `system.slice` (`systemd-run --scope`, `docker-*.scope`),
/// `init.scope`, a user's own manager (`user@N.service`) and anything under
/// a session scope are not one.
pub fn login_session(cgroup: &str) -> bool {
    let numbered = |part: &str, before: &str, after: &str| {
        part.strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
            .is_some_and(|middle| !middle.is_empty() && middle.bytes().all(|b| b.is_ascii_digit()))
    };
    cgroup
        .lines()
        .find_map(|line| {
            let mut fields = line.splitn(3, ':');
            let (Some(_), Some(controllers), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return None;
            };
            (controllers.is_empty() || controllers == "name=systemd").then_some(path)
        })
        .is_some_and(|path| {
            let parts: Vec<&str> = path.split('/').collect();
            matches!(
                parts.as_slice(),
                ["", "user.slice", user, session]
                    if numbered(user, "user-", ".slice")
                        && session
                            .strip_prefix("session-")
                            .and_then(|rest| rest.strip_suffix(".scope"))
                            .is_some_and(|id| {
                                !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())
                            })
            )
        })
}

/// Whether `caller` is root in no system service whose cgroup, read now
/// (at once when it connects), is a login session's ([`login_session`]).
/// A cgroup that can't be read (the connector already gone, its pid in
/// another namespace) is no evidence: false. Off Linux, always false.
pub fn in_login_session(caller: &Caller) -> bool {
    caller.uid == 0
        && caller.unit.is_none()
        && cgroup_of(caller.pid).is_some_and(|cgroup| login_session(&cgroup))
}

/// `/proc/<pid>/cgroup`'s text, if it can be read (Linux only).
fn cgroup_of(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        (pid != 0)
            .then(|| std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok())
            .flatten()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// Whether `asker` may ask `ask`: each request from the parts that ask it
/// on a product lamp, and root by hand any. Every request is named here, so
/// a new one is nobody's until it is placed.
pub fn may(asker: Asker, ask: &Ask) -> bool {
    use Asker::{Cloud, Kit, Skills, Voice};
    let askers: &[Asker] = match ask {
        // The voice's remember_my_face; the kit's documented remember.
        Ask::Remember(_) | Ask::RememberOne { .. } => &[Voice, Kit],
        // The app's faces.add_photo: the photo is in the eyes' folder.
        Ask::RememberPhoto { .. } => &[Cloud],
        // Asked of the person at the lamp, by the voice alone.
        Ask::PhotoHere | Ask::PhotoAsked(_) | Ask::PhotoYes(_) | Ask::PhotoNo(_) => &[Voice],
        // A visitor's own yes or no, said at the lamp.
        Ask::VisitsYes(_) | Ask::VisitsNo(_) => &[Voice],
        // forget_my_face, the app's face.remove, the kit's forget.
        Ask::Forget(_) => &[Voice, Cloud, Kit],
        // The voice's names, the kit's list.
        Ask::List => &[Voice, Kit],
        // The owner's page alone (face.list).
        Ask::ListWaiting => &[Cloud],
        // Who is here: the voice's; the kit's who.
        Ask::Who => &[Voice, Kit],
        // The one known at the lamp (#10152): the voice's, in full; the
        // skills', the name and id alone ([`known_in_full`]).
        Ask::Known | Ask::KnownSubscribe => &[Voice, Skills],
        // A yes to being named, checked as a named text (from an older
        // sender) goes to the broker: the cloud's alone (#2562, #10152).
        Ask::TellableCheck(_) => &[Cloud],
    };
    asker == Asker::ByHand || askers.contains(&asker)
}

/// Whether the who socket takes `ask` from `asker`: never from no asker,
/// whatever it says; a line that is no request ([`crate::who::ask_of`]'s
/// `None`) from an asker, to be answered `not_understood` as before.
pub fn takes(asker: Option<Asker>, ask: Option<&Ask>) -> bool {
    asker.is_some_and(|asker| ask.is_none_or(|ask| may(asker, ask)))
}

/// Whether `{"known":true}` from `asker` is answered in full (the face,
/// the hold, the one held unsure and the v2 record with the name): the
/// voice's and root's by hand. The skills are given the name, its id and
/// its age alone ([`pai_msgs::known::KnownAnswer::for_skills`]), as they
/// read the old known file.
pub fn known_in_full(asker: Option<Asker>) -> bool {
    matches!(asker, Some(Asker::Voice | Asker::ByHand))
}

/// A request's kind, for the journal: a word of its own, never a name it
/// carries.
pub fn kind(ask: Option<&Ask>) -> &'static str {
    match ask {
        None => "a line that is no request",
        Some(Ask::Remember(_)) => "remember",
        Some(Ask::RememberOne { .. }) => "remember one face",
        Some(Ask::RememberPhoto { .. }) => "remember from a photo",
        Some(Ask::PhotoHere) => "photo here",
        Some(Ask::PhotoAsked(_)) => "photo asked",
        Some(Ask::PhotoYes(_)) => "photo yes",
        Some(Ask::PhotoNo(_)) => "photo no",
        Some(Ask::VisitsYes(_)) => "visits yes",
        Some(Ask::VisitsNo(_)) => "visits no",
        Some(Ask::Forget(_)) => "forget",
        Some(Ask::List) => "list",
        Some(Ask::ListWaiting) => "list with the waiting",
        Some(Ask::Who) => "who",
        Some(Ask::Known) => "known",
        Some(Ask::KnownSubscribe) => "known subscribe",
        Some(Ask::TellableCheck(_)) => "tellable check",
    }
}

/// The requests refused for their caller: counted for each unit, each
/// unit's first said once ([`Refusals::refused`]), and the count said once
/// a minute while there are any ([`Refusals::take_minute`]). Unit names and
/// numbers only.
#[derive(Debug, Default)]
pub struct Refusals {
    /// Each unit (or no unit, by its uid) refused, and how often.
    units: Vec<(String, u64)>,
    /// Refused past [`MOST_UNITS`] units.
    others: u64,
    /// Since the last minute's line.
    minute: u64,
    /// In all, since the eyes started.
    all: u64,
}

impl Refusals {
    /// Counts one request refused for `caller`: the journal's line, the
    /// first time for its unit (and once for all past [`MOST_UNITS`]).
    pub fn refused(&mut self, caller: Option<&Caller>, ask: Option<&Ask>) -> Option<String> {
        self.minute += 1;
        self.all += 1;
        // Counted by its unit, or by its uid in none; said with its uid.
        let (key, said) = match caller {
            None => {
                let key = "a caller the kernel did not name".to_owned();
                (key.clone(), key)
            }
            Some(Caller {
                uid,
                unit: Some(unit),
                ..
            }) => (unit.clone(), format!("{unit} as uid {uid}")),
            Some(Caller {
                uid, unit: None, ..
            }) => {
                let key = format!("no system service as uid {uid}");
                (key.clone(), key)
            }
        };
        let said = if let Some((_, count)) = self.units.iter_mut().find(|(seen, _)| *seen == key) {
            *count += 1;
            None
        } else if self.units.len() < MOST_UNITS {
            self.units.push((key, 1));
            Some(said)
        } else {
            self.others += 1;
            (self.others == 1).then(|| {
                format!("{said}, a caller past the first {MOST_UNITS} (said once for all of them)")
            })
        };
        said.map(|said| {
            format!(
                "pai-eyes: who socket: refused {} from {said}: only the voice, pai-cloud, pai-skills, the developer kit's bridge while Connect SDK is on and root by hand ask there, each its own requests; said once for this caller, {} refused in all",
                kind(ask),
                self.all
            )
        })
    }

    /// The last minute's count, if any were refused, and how many callers
    /// so far: the journal's line, once a minute at most.
    pub fn take_minute(&mut self) -> Option<String> {
        let refused = std::mem::take(&mut self.minute);
        (refused > 0).then(|| {
            format!(
                "pai-eyes: who socket, last minute: {refused} requests refused for their caller ({} in all, from {} callers{})",
                self.all,
                self.units.len(),
                if self.others > 0 {
                    format!(", and {} refused from callers past the first {MOST_UNITS}", self.others)
                } else {
                    String::new()
                }
            )
        })
    }

    /// How many were refused from `unit` (`no system service as uid N` for
    /// a caller in none), since the eyes started.
    pub fn of(&self, unit: &str) -> u64 {
        self.units
            .iter()
            .find(|(seen, _)| seen == unit)
            .map_or(0, |(_, count)| *count)
    }

    /// How many were refused in all.
    pub fn all(&self) -> u64 {
        self.all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::who::ask_of;

    const LAMPOS: u32 = 990;

    fn caller(uid: u32, unit: Option<&str>) -> Caller {
        Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        }
    }

    /// Every legacy request on the wire, as its caller sends it, with the
    /// askers that may send it.
    fn requests() -> Vec<(&'static str, &'static [Asker])> {
        use Asker::{Cloud, Kit, Skills, Voice};
        vec![
            (r#"{"remember":"Generated Person"}"#, &[Voice, Kit]),
            (
                r#"{"remember":"Generated Person","one_face":true,"replace":false}"#,
                &[Voice, Kit],
            ),
            (
                r#"{"remember":"Generated Person","photo":"app-7.jpg"}"#,
                &[Cloud],
            ),
            (r#"{"photo_here":true}"#, &[Voice]),
            (r#"{"photo_asked":"Generated Person"}"#, &[Voice]),
            (r#"{"photo_yes":"Generated Person"}"#, &[Voice]),
            (r#"{"photo_no":"Generated Person"}"#, &[Voice]),
            (r#"{"visits_yes":"Generated Person"}"#, &[Voice]),
            (r#"{"visits_no":"Generated Person"}"#, &[Voice]),
            (r#"{"forget":"Generated Person"}"#, &[Voice, Cloud, Kit]),
            (r#"{"list":true}"#, &[Voice, Kit]),
            (r#"{"list":true,"waiting":true}"#, &[Cloud]),
            (r#"{"who":true}"#, &[Voice, Kit]),
            (r#"{"known":true}"#, &[Voice, Skills]),
            (r#"{"known_subscribe":true}"#, &[Voice, Skills]),
            (r#"{"tellable_check":["p-be9688998f085098"]}"#, &[Cloud]),
        ]
    }

    /// The askers, each as the kernel names it, with the kit's switch on;
    /// root by hand with its login session's evidence.
    fn askers() -> Vec<(Asker, Caller, bool)> {
        vec![
            (Asker::Voice, caller(0, Some(VOICE_UNIT)), false),
            (Asker::Cloud, caller(LAMPOS, Some(CLOUD_UNIT)), false),
            (Asker::Skills, caller(LAMPOS, Some(SKILLS_UNIT)), false),
            (Asker::Kit, caller(LAMPOS, Some(KIT_UNIT)), false),
            (Asker::ByHand, caller(0, None), true),
        ]
    }

    /// Callers that may ask nothing: the product's other parts and users.
    fn strangers() -> Vec<Option<Caller>> {
        vec![
            None,
            Some(caller(LAMPOS, Some("pai-tasks.service"))),
            Some(caller(LAMPOS, Some("pai-app@weather.service"))),
            Some(caller(LAMPOS, Some("run-u42.service"))),
            Some(caller(LAMPOS, None)),
            Some(caller(1000, None)),
            Some(caller(0, Some("lamp-update.service"))),
            Some(caller(0, Some("run-u43.service"))),
            // A unit's name as another user than its own.
            Some(caller(LAMPOS, Some(VOICE_UNIT))),
            Some(caller(0, Some(CLOUD_UNIT))),
            Some(caller(0, Some(SKILLS_UNIT))),
            Some(caller(0, Some(KIT_UNIT))),
            Some(caller(1000, Some(CLOUD_UNIT))),
            Some(caller(1000, Some(SKILLS_UNIT))),
        ]
    }

    /// The kernel's naming decides, both unit and uid; the kit's switch is
    /// read for the bridge alone; root needs its login session's evidence.
    #[test]
    fn the_asker_is_the_unit_as_its_user() {
        for (asker, named, in_session) in askers() {
            let read = std::cell::Cell::new(false);
            let found = asker_of(Some(&named), Some(LAMPOS), in_session, || {
                read.set(true);
                true
            });
            assert_eq!(found, Some(asker), "{named:?}");
            assert_eq!(read.get(), asker == Asker::Kit, "{named:?}");
        }
        for named in strangers() {
            for in_session in [false, true] {
                assert_eq!(
                    asker_of(named.as_ref(), Some(LAMPOS), in_session, || panic!(
                        "the kit read for {named:?}"
                    )),
                    None,
                    "{named:?} in a session: {in_session}"
                );
            }
        }
        // Root in no unit without a login session's evidence (its cgroup
        // unread, or a scope or slice that is none) is no asker: fails closed.
        assert_eq!(
            asker_of(Some(&caller(0, None)), Some(LAMPOS), false, || true),
            None
        );
        // The bridge with Connect SDK off is no asker.
        assert_eq!(
            asker_of(
                Some(&caller(LAMPOS, Some(KIT_UNIT))),
                Some(LAMPOS),
                false,
                || false
            ),
            None
        );
        // No pai user known: no part run as pai is an asker.
        for unit in [CLOUD_UNIT, SKILLS_UNIT, KIT_UNIT] {
            assert_eq!(
                asker_of(Some(&caller(LAMPOS, Some(unit))), None, false, || true),
                None
            );
        }
        assert_eq!(
            asker_of(Some(&caller(0, Some(VOICE_UNIT))), None, false, || true),
            Some(Asker::Voice)
        );
    }

    /// Only a login session's own scope is one: never a unit, another
    /// scope, a user's own manager or anything under a session.
    #[test]
    fn a_login_session_is_its_scope_and_nothing_else() {
        for cgroup in [
            "0::/user.slice/user-1000.slice/session-3.scope\n",
            "0::/user.slice/user-0.slice/session-c12.scope\n",
            "12:cpu:/x\n1:name=systemd:/user.slice/user-1000.slice/session-7.scope\n",
        ] {
            assert!(login_session(cgroup), "{cgroup}");
        }
        for cgroup in [
            "",
            "0::/\n",
            "0::/init.scope\n",
            "0::/system.slice/run-u42.scope\n",
            "0::/system.slice/docker-0123abcd.scope\n",
            "0::/system.slice/ssh.service\n",
            "0::/system.slice/lamp-update.service\n",
            "0::/pai.slice/pai-parts.slice/pai-skills.service\n",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/run-1.scope\n",
            "0::/user.slice/user-1000.slice/session-3.scope/child\n",
            "0::/user.slice/session-3.scope\n",
            "0::/user.slice/user-x.slice/session-3.scope\n",
            "0::/user.slice/user-1000.slice/session-.scope\n",
            "0::/machine.slice/user.slice/user-1000.slice/session-3.scope\n",
            "12:cpu:/user.slice/user-1000.slice/session-3.scope\n",
        ] {
            assert!(!login_session(cgroup), "{cgroup}");
        }
        // A cgroup that can't be read is no evidence: a connector gone, or
        // a pid there is none of (pid 0: one in a namespace not seen).
        let unseen = Caller {
            pid: 0,
            uid: 0,
            unit: None,
        };
        assert!(!in_login_session(&unseen));
        let gone = Caller {
            pid: u32::MAX - 1,
            uid: 0,
            unit: None,
        };
        assert!(!in_login_session(&gone));
        // Never anyone but root in no unit, whatever its cgroup.
        assert!(!in_login_session(&caller(LAMPOS, None)));
        assert!(!in_login_session(&caller(0, Some("lamp-update.service"))));
    }

    /// Each legacy request kind is taken from its askers and root by hand,
    /// and refused from every other asker and every stranger.
    #[test]
    fn each_request_kind_is_taken_only_from_its_askers() {
        let lines = requests();
        assert_eq!(lines.len(), 16, "every request kind");
        let mut kinds: Vec<&str> = lines
            .iter()
            .map(|(line, _)| kind(Some(&ask_of(line.as_bytes()).expect(line))))
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds.len(), 16, "one line of each kind: {kinds:?}");
        for (line, allowed) in lines {
            let ask = ask_of(line.as_bytes()).expect(line);
            for (asker, named, in_session) in askers() {
                let taken = takes(
                    asker_of(Some(&named), Some(LAMPOS), in_session, || true),
                    Some(&ask),
                );
                let expected = asker == Asker::ByHand || allowed.contains(&asker);
                assert_eq!(taken, expected, "{line} from {named:?}");
                assert_eq!(may(asker, &ask), expected, "{line} from {asker:?}");
            }
            // The bridge with Connect SDK off asks nothing.
            assert!(!takes(
                asker_of(
                    Some(&caller(LAMPOS, Some(KIT_UNIT))),
                    Some(LAMPOS),
                    false,
                    || false
                ),
                Some(&ask)
            ));
            // Root in no unit without a login session's evidence.
            assert!(!takes(
                asker_of(Some(&caller(0, None)), Some(LAMPOS), false, || true),
                Some(&ask)
            ));
            for named in strangers() {
                assert!(
                    !takes(
                        asker_of(named.as_ref(), Some(LAMPOS), true, || true),
                        Some(&ask)
                    ),
                    "{line} from {named:?}"
                );
            }
        }
    }

    /// The one known is told in full to the voice and root by hand alone;
    /// the skills' answer has the name, its id and its age, and nobody else
    /// may ask it at all.
    #[test]
    fn the_known_answer_is_in_full_only_for_the_voice_and_root_by_hand() {
        assert!(known_in_full(Some(Asker::Voice)));
        assert!(known_in_full(Some(Asker::ByHand)));
        for asker in [Asker::Skills, Asker::Cloud, Asker::Kit] {
            assert!(!known_in_full(Some(asker)), "{asker:?}");
        }
        assert!(!known_in_full(None));
        let known = ask_of(br#"{"known":true}"#).unwrap();
        assert!(may(Asker::Skills, &known));
        assert!(!may(Asker::Cloud, &known) && !may(Asker::Kit, &known));
    }

    /// A line that is no request is refused from a stranger before it is
    /// looked at, and left to be answered `not_understood` for an asker.
    #[test]
    fn a_line_that_is_no_request_is_a_strangers_refusal_and_an_askers_not_understood() {
        assert!(!takes(None, None));
        for (asker, ..) in askers() {
            assert!(takes(Some(asker), None));
        }
    }

    /// Each caller's first refusal is said once; every one is counted, the
    /// units bounded; the minute's count is said once and then is nothing.
    #[test]
    fn each_callers_first_refusal_is_said_once_and_every_one_counted() {
        let mut refusals = Refusals::default();
        let tasks = caller(LAMPOS, Some("pai-tasks.service"));
        let list = ask_of(br#"{"list":true}"#);
        let forget = ask_of(br#"{"forget":"Generated Person"}"#);
        let line = refusals
            .refused(Some(&tasks), list.as_ref())
            .expect("the first said");
        assert!(
            line.contains("refused list from pai-tasks.service as uid 990"),
            "{line}"
        );
        assert!(!line.contains("Generated"), "no name: {line}");
        assert_eq!(refusals.refused(Some(&tasks), forget.as_ref()), None);
        assert_eq!(refusals.of("pai-tasks.service"), 2);
        let line = refusals
            .refused(Some(&caller(LAMPOS, None)), forget.as_ref())
            .expect("another caller's first");
        assert!(
            line.contains("refused forget from no system service as uid 990"),
            "{line}"
        );
        assert!(!line.contains("Generated"), "no name: {line}");
        assert!(refusals.refused(None, None).is_some());
        assert_eq!(refusals.refused(None, None), None);
        assert_eq!(refusals.all(), 5);
        let minute = refusals.take_minute().expect("five refused");
        assert!(
            minute.contains("last minute: 5 requests refused"),
            "{minute}"
        );
        assert!(minute.contains("from 3 callers"), "{minute}");
        assert_eq!(refusals.take_minute(), None, "none since");
        // Bounded: past MOST_UNITS units, the rest together, said once.
        let mut said = 0;
        for unit in 0..MOST_UNITS + 5 {
            let named = caller(LAMPOS, Some(&format!("run-u{unit}.service")));
            said += usize::from(refusals.refused(Some(&named), list.as_ref()).is_some());
        }
        assert_eq!(refusals.units.len(), MOST_UNITS);
        assert_eq!(
            said,
            MOST_UNITS - 3 + 1,
            "each kept unit once, the rest once"
        );
        assert_eq!(refusals.others, 8);
        let minute = refusals.take_minute().unwrap();
        assert!(
            minute.contains("and 8 refused from callers past the first 16"),
            "{minute}"
        );
    }
}
