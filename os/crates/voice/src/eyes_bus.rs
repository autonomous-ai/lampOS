//! The eyes asked on the voice's bus (#10152: every private socket between
//! programs moves onto the bus), in place of their who socket: each ask is
//! a call on the eyes' private `eyes/who` (`pai_ipc::eyes_who::ask`), the
//! line as its body and the eyes' answer as its reply, and who is known is
//! a run of waits on their `eyes/known` ([`crate::eyes_known`]). The eyes
//! take each call from `pai-voice.service` as root alone, by the unit and
//! uid the kernel names for it.
//!
//! The path the voice carries for the eyes (`Settings::who`, the workers'
//! `--who-bus`, the key [`crate::known_faces::known_of`] gives) is the bus
//! root they are asked on.
//!
//! What the socket gave that a call does not:
//! - A fence (an authority that may go while a forget is asked) is read
//!   before the call and again after its answer, and an answer that comes
//!   after the fence fell is dropped ([`ask_fenced`]); a call is one
//!   datagram, so there is no connect or write between to check it at.
//! - The eyes' unit was checked by the socket's peer credentials before a
//!   required-face frame was sent (`SO_PEERCRED`, `pai-eyes.service` as
//!   `pai`). The bus checks that a private service's socket and folder
//!   belong to one uid and that no group or other may write the folder
//!   (`pai_bus`'s `check_service`): `pai`, but any program running as
//!   `pai` could serve `eyes/who` while the eyes are stopped. The eyes
//!   answer every such frame `disabled` today (`services::who_call`).
use serde_json::Value;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

/// The voice's name as it asks the eyes on the bus.
pub const SOURCE: &str = "voice";

/// The bus root the eyes are asked on, while the voice is given eyes: the
/// unit names them (`PAI_EYES_WHO_SOCKET`, any value: the socket it named
/// is no longer used), and the root is `PAI_BUS_ROOT` when absolute, else
/// the bus's own.
pub fn from_environment() -> Option<PathBuf> {
    root_from(|name| pai_env::var(name).ok())
}

/// [`from_environment`] as `var` gives the environment.
pub fn root_from(var: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    var(crate::known_faces::ENVIRONMENT).filter(|given| !given.is_empty())?;
    Some(
        var(pai_bus::ROOT_VARIABLE)
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .unwrap_or_else(|| PathBuf::from(pai_bus::DEFAULT_ROOT)),
    )
}

/// One ask of the eyes on the bus at `root`, answered within `within`, or
/// none: no eyes serving it, a refusal of the bus, or no answer in time.
/// Blocking: for a thread of its own.
pub fn ask(root: &Path, line: &Value, within: Duration) -> Option<Value> {
    pai_ipc::eyes_who::ask(root, SOURCE, line, within).ok()
}

/// [`ask`], told apart: `None` for eyes not there (no service, or nobody
/// answering on it), `Some(None)` for eyes there that gave no answer in
/// time, as a socket connected to and silent was.
pub fn reached(root: &Path, line: &Value, within: Duration) -> Option<Option<Value>> {
    match pai_ipc::eyes_who::ask(root, SOURCE, line, within) {
        Ok(answer) => Some(Some(answer)),
        Err(error) if error.kind() == ErrorKind::TimedOut => Some(None),
        Err(_) => None,
    }
}

/// [`ask`] only while `current` holds: read before the call, and again
/// after its answer, which is dropped if it fell meanwhile. Refused before
/// the call, nothing reaches the eyes.
pub fn ask_fenced(
    root: &Path,
    line: &Value,
    within: Duration,
    current: &dyn Fn() -> bool,
) -> Option<Value> {
    if !current() {
        return None;
    }
    let answer = ask(root, line, within);
    current().then_some(answer).flatten()
}

/// [`ask_fenced`] for an ask that may wait long on the eyes (a remembering
/// on the speaker's own evidence): `current` is read every 20 ms while the
/// call is out (`pai_ipc::eyes_who::ask_while`), so a lease or proof that
/// falls is answered none at once, as the socket's close was, and this
/// process's client for the eyes is free for its next ask at once (a forget
/// right after is never kept out). The eyes are not told (a call has no
/// connection to close): their answer, when it comes, is passed over.
pub fn ask_guarded(
    root: &Path,
    line: &Value,
    within: Duration,
    current: &dyn Fn() -> bool,
) -> Option<Value> {
    if !current() {
        return None;
    }
    let answer = pai_ipc::eyes_who::ask_while(root, SOURCE, line, within, current).ok();
    current().then_some(answer).flatten()
}

/// For tests: the eyes on a bus of their own, each ask kept and answered
/// by `answer` (`None`: held unanswered): their address (the bus root) and
/// what was asked, in order.
#[cfg(test)]
pub(crate) fn test_eyes(
    answer: impl Fn(&Value) -> Option<Value> + Send + 'static,
) -> (PathBuf, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
    let root = pai_ipc::eyes_who::test_root();
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = std::sync::Arc::clone(&asked);
    let _ = pai_ipc::eyes_who::fake_eyes_by(&root, "pai-voice.service", usize::MAX, move |line| {
        kept.lock().unwrap().push(line.clone());
        answer(line)
    });
    (root, asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eyes_are_on_the_bus_root_while_the_unit_names_them() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            }
        };
        assert_eq!(root_from(env(&[])), None);
        assert_eq!(root_from(env(&[("PAI_EYES_WHO_SOCKET", "")])), None);
        assert_eq!(
            root_from(env(&[("PAI_EYES_WHO_SOCKET", "/x/who.sock")])),
            Some(PathBuf::from(pai_bus::DEFAULT_ROOT))
        );
        assert_eq!(
            root_from(env(&[
                ("PAI_EYES_WHO_SOCKET", "on"),
                ("PAI_BUS_ROOT", "/tmp/bus")
            ])),
            Some(PathBuf::from("/tmp/bus"))
        );
        assert_eq!(
            root_from(env(&[
                ("PAI_EYES_WHO_SOCKET", "on"),
                ("PAI_BUS_ROOT", "bus")
            ])),
            Some(PathBuf::from(pai_bus::DEFAULT_ROOT))
        );
    }

    /// A guarded ask the eyes hold (a remembering on the speaker's
    /// evidence) is let go within its 20 ms read once its lease or proof
    /// falls, and frees this process's client at once: a forget asked right
    /// after is answered within 500 ms, never kept behind the given-up ask
    /// (the Reviewer-lead's P2 on #11255).
    #[test]
    fn a_forget_right_after_a_guarded_ask_let_go_is_answered_at_once() {
        use serde_json::json;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Instant;
        let (root, asked) = test_eyes(|line| {
            line.get("forget")
                .map(|_| json!({"forgot": true, "name_id_free": true}))
        });
        let fell = std::sync::Arc::new(AtomicBool::new(false));
        let guarded = {
            let (root, fell) = (root.clone(), std::sync::Arc::clone(&fell));
            std::thread::spawn(move || {
                ask_guarded(
                    &root,
                    &json!({"remember_speaker": {"name": "Generated Person"}}),
                    Duration::from_secs(6),
                    &|| !fell.load(Ordering::SeqCst),
                )
            })
        };
        let held = Instant::now() + Duration::from_secs(2);
        while asked.lock().unwrap().is_empty() && Instant::now() < held {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            asked.lock().unwrap().len(),
            1,
            "the eyes hold the remembering"
        );
        let let_go = Instant::now();
        fell.store(true, Ordering::SeqCst);
        assert_eq!(guarded.join().unwrap(), None);
        assert!(
            let_go.elapsed() < Duration::from_millis(200),
            "{:?}",
            let_go.elapsed()
        );
        let start = Instant::now();
        assert_eq!(
            ask(
                &root,
                &json!({"forget": "Generated Person"}),
                Duration::from_millis(500)
            ),
            Some(json!({"forgot": true, "name_id_free": true}))
        );
        assert!(
            start.elapsed() < Duration::from_millis(500),
            "{:?}",
            start.elapsed()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An ask is the line as a call; no eyes is none, and told apart from
    /// eyes that do not answer in time; a fence fallen after the call drops
    /// its answer, and one fallen before sends nothing.
    #[test]
    fn asks_go_on_the_bus_and_a_fence_is_read_before_and_after() {
        use serde_json::json;
        let root = pai_ipc::eyes_who::test_root();
        assert_eq!(
            reached(&root, &json!({"list": true}), Duration::from_millis(200)),
            None
        );
        let eyes = pai_ipc::eyes_who::fake_eyes_by(&root, "pai-voice.service", 4, |asked| {
            (asked != &json!({"who": true})).then(|| json!({"people": ["Generated Person"]}))
        });
        assert_eq!(
            ask(&root, &json!({"list": true}), Duration::from_secs(2)),
            Some(json!({"people": ["Generated Person"]}))
        );
        assert_eq!(
            reached(&root, &json!({"who": true}), Duration::from_millis(150)),
            Some(None)
        );
        let fell = std::sync::atomic::AtomicBool::new(false);
        let current = || !fell.swap(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            ask_fenced(
                &root,
                &json!({"forget": "Generated Person"}),
                Duration::from_secs(2),
                &current
            ),
            None,
            "the fence fell during the call"
        );
        assert_eq!(
            ask_fenced(
                &root,
                &json!({"list": true}),
                Duration::from_secs(2),
                &|| false
            ),
            None
        );
        assert_eq!(
            ask_fenced(
                &root,
                &json!({"list": true}),
                Duration::from_secs(2),
                &|| true
            ),
            Some(json!({"people": ["Generated Person"]}))
        );
        assert_eq!(
            eyes.join().unwrap(),
            [
                json!({"list": true}),
                json!({"who": true}),
                json!({"forget": "Generated Person"}),
                json!({"list": true}),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
