//! A stand-in pai-npu for the eyes' tests (#10152): a bus root of its own
//! and a private server for `npu/faces` or `npu/asd`, the eyes as its
//! caller and pai-npu as the answers' sender named in the kernel's place (a
//! Mac names nobody, and `pai` has no uid there).
use super::Link;
use pai_bus::{
    Bus,
    service::{Caller, Calls, Server, Writer},
};
use pai_msgs::{NpuAsd, NpuBody, NpuFaces};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

const EYES: &[Writer] = &[Writer::new("pai-eyes.service", "root")];
const NPU: &[Writer] = &[Writer::new("pai-npu.service", "root")];

/// What the stand-in does with one ask.
pub(crate) enum Reply {
    /// The answer's line, and its bytes attached (none: nothing attached).
    Answer(Value, Vec<u8>),
    /// Nothing, ever: a hung pai-npu.
    Silent,
}

/// A refusal's line, as pai-npu's.
pub(crate) fn refusal(code: &str) -> Reply {
    Reply::Answer(
        serde_json::json!({"ok": false, "code": code, "why": "stand-in"}),
        Vec::new(),
    )
}

/// A bus root of its own, and the stand-in serving on it, if any.
pub(crate) struct StandIn {
    root: PathBuf,
    name: &'static str,
    pub(crate) link: Link,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn root() -> PathBuf {
    static MADE: AtomicU64 = AtomicU64::new(0);
    PathBuf::from(format!(
        "/tmp/eyes-npu-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ))
}

fn type_of(name: &str) -> &'static str {
    match name {
        n if n == NpuAsd::NAME => NpuAsd::STEM,
        n if n == NpuBody::NAME => NpuBody::STEM,
        _ => NpuFaces::STEM,
    }
}

impl StandIn {
    /// No pai-npu at all on a bus of its own: every ask finds nobody.
    pub(crate) fn nobody(name: &'static str) -> Self {
        let root = root();
        let bus = Bus::new(&root).unwrap();
        let calls = Calls::new_private_from_naming(
            &bus,
            name,
            type_of(name),
            "eyes",
            NPU,
            Arc::new(|| {
                Box::new(|_| {
                    Some(Caller {
                        pid: 1,
                        uid: 0,
                        unit: Some("pai-npu.service".into()),
                    })
                })
            }),
        );
        Self {
            root,
            name,
            link: Link::with_calls(calls),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }

    /// A stand-in serving `name` (`npu/faces` or `npu/asd`), each ask's
    /// line and bytes to `answer`.
    pub(crate) fn serving(
        name: &'static str,
        answer: impl FnMut(&Value, &[u8]) -> Reply + Send + 'static,
    ) -> Self {
        let mut stand_in = Self::nobody(name);
        stand_in.start(answer);
        stand_in
    }

    /// Serves again (pai-npu started), with `answer`.
    pub(crate) fn start(
        &mut self,
        mut answer: impl FnMut(&Value, &[u8]) -> Reply + Send + 'static,
    ) {
        self.halt();
        let bus = Bus::new(&self.root).unwrap();
        let mut server = Server::bind_private_for_test(
            &bus,
            self.name,
            type_of(self.name),
            "npu",
            EYES,
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-eyes.service".into()),
            },
        )
        .unwrap();
        self.stop = Arc::new(AtomicBool::new(false));
        let stop = self.stop.clone();
        self.thread = Some(std::thread::spawn(move || {
            let mut held = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                let Ok(Some(mut call)) = server.recv(Duration::from_millis(20)) else {
                    continue;
                };
                let bytes = call.attachment(1 << 24).ok().flatten().unwrap_or_default();
                match answer(&call.body, &bytes) {
                    Reply::Answer(line, bytes) if bytes.is_empty() => {
                        let _ = server.reply(call, Ok(line));
                    }
                    Reply::Answer(line, bytes) => {
                        let _ = server.reply_attached(call, Ok(line), Some(&bytes));
                    }
                    Reply::Silent => held.push(call),
                }
                server.clear_replies();
            }
        }));
    }

    /// The stand-in stops (pai-npu stopped): its socket goes with it.
    pub(crate) fn halt(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.halt();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
