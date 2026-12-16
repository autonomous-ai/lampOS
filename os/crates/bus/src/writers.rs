//! Writers checked: a topic whose writer matters (the camera's grant, #10152)
//! is taken only from the units its subscriber names, as the kernel names
//! each message's sender (`docs/bus.md`, "Writers checked").
//!
//! The subscriber's socket passes credentials from before its bind
//! ([`crate::caller::bind_passing_credentials`]), so every datagram comes
//! with its sender's pid and uid (`SCM_CREDENTIALS`), and the unit is the
//! system service that pid's cgroup names ([`crate::caller::unit_of`]). A
//! datagram from anyone not listed is passed over before a byte of it is
//! parsed, counted, and its sender said once by unit and uid. The topic's
//! `latest` file, which any member of the bus's group can write, is never
//! read. Publishers do not change: the kernel attaches the credentials
//! whenever the receiving socket asks for them.
//!
//! Linux only. Elsewhere the kernel names no sender, so a writer-checked
//! subscriber takes nothing, unless a test names its senders itself
//! ([`Namer`], `Bus::subscribe_from_naming`).
use crate::caller::{self, Caller};

/// Senders refused that are said, each once: past this many, a refusal is
/// counted only.
pub const REFUSED_SAID: usize = 16;

/// A unit allowed to write a topic: the system service the kernel names as a
/// message's sender, run as the user named, both and never one alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writer {
    /// The system service, as its cgroup names it (`pai-voice.service`).
    pub unit: &'static str,
    /// The user it runs as, by name (`root`, `lampos`): its uid is read
    /// from `/etc/passwd` when the subscriber is made (root's is 0).
    pub user: &'static str,
}

/// [`Writer::by_hand`]'s unit: no system service is named so (a unit's name
/// ends in `.service`), so no unit's sender is ever taken for it.
pub const BY_HAND: &str = "a login session";

/// [`Writer::same_user`]'s unit and user: no system service or user is named
/// so.
pub const SAME_USER: &str = "the service's own user";

impl Writer {
    pub const fn new(unit: &'static str, user: &'static str) -> Self {
        Self { unit, user }
    }

    /// Root in a login session, a person's own root shell on the lamp
    /// ([`crate::caller::in_login_session`], read as each call comes): an
    /// asker a service may take (`service::Server`), for a tool run by hand
    /// (#10557's rule for the eyes' who service). A subscriber's writer list
    /// never takes it: a topic's writer is a part.
    pub const fn by_hand() -> Self {
        Self {
            unit: BY_HAND,
            user: "root",
        }
    }

    /// Any process of the user the service itself runs as, whatever its
    /// unit, as the kernel names it: a service's asker for a developer's
    /// stand-in alone (the simulator's eyes, `docs/bus.md`, "On a
    /// developer's machine"), never a product service, which lists its parts
    /// by unit. A subscriber's writer list never takes it.
    pub const fn same_user() -> Self {
        Self {
            unit: SAME_USER,
            user: SAME_USER,
        }
    }
}

/// How a test names each message's sender in place of the kernel, before the
/// writer list is applied: given what the kernel named (nothing off Linux),
/// it returns the sender to judge. A product subscriber has none.
pub type Namer = Box<dyn Fn(Option<&Caller>) -> Option<Caller> + Send>;

/// The uid of `user`: 0 for root, else `/etc/passwd`'s; none if unknown, and
/// then nobody is that writer.
pub(crate) fn uid_of(user: &str) -> Option<u32> {
    if user == "root" {
        Some(0)
    } else {
        caller::uid_named(user)
    }
}

/// `writers` as said in a refusal: `pai-voice.service as root`, several
/// joined by `or`.
pub(crate) fn listed(writers: &[Writer]) -> String {
    writers
        .iter()
        .map(|writer| format!("{} as {}", writer.unit, writer.user))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The line said for the first message refused from a sender: its unit and
/// uid, and the count so far. A unit's name and numbers only; nothing of what
/// it sent.
pub fn refused_line(
    topic: &str,
    writers: &[Writer],
    unit: Option<&str>,
    uid: Option<u32>,
    refused: u64,
) -> String {
    let from = match (unit, uid) {
        (_, None) => "a sender the kernel did not name".to_owned(),
        (Some(unit), Some(uid)) => format!("{unit} as uid {uid}"),
        (None, Some(uid)) => format!("no system service as uid {uid}"),
    };
    format!(
        "pai-bus: {topic}: a message from {from} refused: only {} may write it ({refused} refused so far)",
        listed(writers)
    )
}

/// A subscriber's writer list, its uids as read when it was made, and what
/// it has refused.
pub(crate) struct Writers {
    listed: &'static [Writer],
    uids: Vec<Option<u32>>,
    namer: Option<Namer>,
    refused: u64,
    /// The senders said, by unit and uid.
    said: Vec<(Option<String>, Option<u32>)>,
    /// Where a refusal's line goes: standard error, or a test's.
    say: Box<dyn FnMut(String) + Send>,
}

impl Writers {
    pub(crate) fn new(listed: &'static [Writer], namer: Option<Namer>) -> Self {
        Self {
            listed,
            uids: listed.iter().map(|writer| uid_of(writer.user)).collect(),
            namer,
            refused: 0,
            said: Vec::new(),
            say: Box::new(|line| eprintln!("{line}")),
        }
    }

    pub(crate) fn listed(&self) -> &'static [Writer] {
        self.listed
    }

    /// The uids a caller sends to: the listed writers' (a name with no uid
    /// here gives none), or with a test's namer, the test's own, since its
    /// servers are bound by the test itself.
    pub(crate) fn owners(&self) -> Vec<u32> {
        if self.namer.is_some() {
            vec![rustix::process::geteuid().as_raw()]
        } else {
            self.uids.iter().flatten().copied().collect()
        }
    }

    pub(crate) fn refused(&self) -> u64 {
        self.refused
    }

    #[cfg(test)]
    pub(crate) fn saying(&mut self, say: impl FnMut(String) + Send + 'static) {
        self.say = Box::new(say);
    }

    /// Whether `sender`, as the kernel named it, is a listed writer; if not,
    /// it is counted and, the first time, said.
    pub(crate) fn admit(&mut self, topic: &str, sender: Option<&Caller>) -> bool {
        let named;
        let sender = match &self.namer {
            Some(namer) => {
                named = namer(sender);
                named.as_ref()
            }
            None => sender,
        };
        if self
            .listed
            .iter()
            .zip(&self.uids)
            .any(|(writer, uid)| caller::is_unit_as(sender, *uid, writer.unit))
        {
            return true;
        }
        self.refused += 1;
        let who = (
            sender.and_then(|sender| sender.unit.clone()),
            sender.map(|sender| sender.uid),
        );
        if self.said.len() < REFUSED_SAID && !self.said.contains(&who) {
            (self.say)(refused_line(
                topic,
                self.listed,
                who.0.as_deref(),
                who.1,
                self.refused,
            ));
            self.said.push(who);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOICE: &[Writer] = &[Writer::new("pai-voice.service", "root")];

    fn caller(uid: u32, unit: Option<&str>) -> Caller {
        Caller {
            pid: 812,
            uid,
            unit: unit.map(str::to_owned),
        }
    }

    /// The unit and the user, both, as the kernel names them; nobody it
    /// cannot name.
    #[test]
    fn only_a_listed_unit_as_its_user_is_admitted() {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut writers = Writers::new(VOICE, None);
        let said = std::sync::Arc::clone(&lines);
        writers.saying(move |line| said.lock().unwrap().push(line));
        for cgroup in [
            "0::/pai.slice/pai-voice.slice/pai-voice.service\n",
            "0::/system.slice/pai-voice.service/worker\n",
        ] {
            let unit = caller::unit_of(cgroup);
            assert!(
                writers.admit("t", Some(&caller(0, unit.as_deref()))),
                "{cgroup}"
            );
        }
        let users = caller::unit_of(
            "0::/user.slice/user-0.slice/user@0.service/app.slice/pai-voice.service\n",
        );
        for refused in [
            Some(caller(990, Some("pai-voice.service"))),
            Some(caller(0, Some("pai-skills.service"))),
            Some(caller(0, None)),
            Some(caller(0, users.as_deref())),
            None,
        ] {
            assert!(!writers.admit("t", refused.as_ref()), "{refused:?}");
        }
        assert_eq!(writers.refused(), 5);
        // Each sender said once, by unit and uid only.
        assert!(!writers.admit("t", Some(&caller(0, Some("pai-skills.service")))));
        assert_eq!(writers.refused(), 6);
        assert_eq!(
            *lines.lock().unwrap(),
            [
                "pai-bus: t: a message from pai-voice.service as uid 990 refused: only pai-voice.service as root may write it (1 refused so far)",
                "pai-bus: t: a message from pai-skills.service as uid 0 refused: only pai-voice.service as root may write it (2 refused so far)",
                "pai-bus: t: a message from no system service as uid 0 refused: only pai-voice.service as root may write it (3 refused so far)",
                "pai-bus: t: a message from a sender the kernel did not name refused: only pai-voice.service as root may write it (5 refused so far)",
            ]
        );
    }

    /// Past [`REFUSED_SAID`] senders, a refusal is counted and not said.
    #[test]
    fn senders_said_are_bounded() {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(0usize));
        let mut writers = Writers::new(VOICE, None);
        let said = std::sync::Arc::clone(&lines);
        writers.saying(move |_| *said.lock().unwrap() += 1);
        for uid in 1..=40 {
            assert!(!writers.admit("t", Some(&caller(uid, None))));
        }
        assert_eq!(
            (writers.refused(), *lines.lock().unwrap()),
            (40, REFUSED_SAID)
        );
    }

    /// A test's namer is what the list is applied to.
    #[test]
    fn a_namer_names_the_sender_the_list_judges() {
        let mut writers = Writers::new(
            VOICE,
            Some(Box::new(|_| Some(caller(0, Some("pai-voice.service"))))),
        );
        writers.saying(|_| {});
        assert!(writers.admit("t", None));
        let mut writers = Writers::new(VOICE, Some(Box::new(|_| None)));
        writers.saying(|_| {});
        assert!(!writers.admit("t", Some(&caller(0, Some("pai-voice.service")))));
    }

    #[test]
    fn several_writers_are_said_with_or() {
        assert_eq!(
            listed(&[
                Writer::new("pai-voice.service", "root"),
                Writer::new("pai-cloud.service", "pai")
            ]),
            "pai-voice.service as root or pai-cloud.service as pai"
        );
    }
}
