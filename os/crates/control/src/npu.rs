//! `pose` (docs/control.md, "Poses"; docs/npu.md): one JPEG of the
//! client's own, sent on to the lamp's NPU service (`pai-npu`) and its
//! answer given back. The grant (`camera`), the local-only rule and the
//! lamp's privacy are the door's, checked before anything is sent; the
//! service's own rules (its rate, the board's heat, its model) answer in
//! its words. It is asked on the bus's private call `npu/infer`
//! (`pai_msgs::NpuInfer`), the JPEG's bytes attached as a sealed memory file
//! (docs/bus.md, "Attachments"), and its answer is taken only from
//! pai-npu's own unit (`pai_msgs::NPU_SERVER`), as the kernel names it.
use crate::protocol::{Error, ErrorCode};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use pai_bus::{Bus, service::Calls};
use pai_msgs::{NPU_SERVER, NpuInfer};
use serde_json::{Map, Value, json};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// How long one pose may take: a run is tens of ms, a first load under a
/// second.
pub const WAIT: Duration = Duration::from_secs(5);
/// The most bytes of a pose's JPEG: the door's own bound (150 KiB).
pub const MOST_JPEG_BYTES: usize = 150 * 1024;
/// What a `pose` is told on a lamp given no NPU.
pub const OFF: &str = "this lamp has no NPU";

/// Where poses are asked: `npu/infer` on the bus.
#[derive(Clone)]
pub struct Npu {
    calls: Calls,
}

impl Npu {
    pub fn new(bus: &Bus) -> Self {
        Self {
            calls: Calls::new_private_from(
                bus,
                NpuInfer::NAME,
                NpuInfer::STEM,
                "control",
                NPU_SERVER,
            ),
        }
    }

    /// Poses asked with `calls` (a test's, its server named in the
    /// kernel's place).
    #[cfg(test)]
    pub(crate) fn with_calls(calls: Calls) -> Self {
        Self { calls }
    }

    /// `client`'s pose of `jpeg` (base64, checked by the op): what the
    /// reply adds, or the service's refusal with its code.
    pub fn pose(&self, client: &str, jpeg: &str) -> Result<Value, Error> {
        static CALLS: AtomicU64 = AtomicU64::new(0);
        let jpeg = STANDARD
            .decode(jpeg)
            .ok()
            .filter(|jpeg| !jpeg.is_empty() && jpeg.len() <= MOST_JPEG_BYTES)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::BadRequest,
                    format!("jpeg: a JPEG in base64, 1 to {MOST_JPEG_BYTES} bytes"),
                )
            })?;
        let call = format!(
            "pose.{}.{}",
            std::process::id(),
            CALLS.fetch_add(1, Ordering::Relaxed)
        );
        let body = json!({"op": "pose", "client": client});
        match self.calls.call_attached(&call, &body, Some(&jpeg), 0, WAIT) {
            Ok((answer, _)) => reply(&answer),
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => Err(Error::new(
                ErrorCode::Refused,
                "the lamp's NPU did not answer in time",
            )),
            Err(_) => Err(Error::new(
                ErrorCode::Refused,
                "the lamp's NPU service is not reachable",
            )),
        }
    }
}

/// pai-npu's answer as the door's reply: its fields but `ok`, or its
/// refusal. A code this build does not know is `refused`, in its words.
pub fn reply(answer: &Value) -> Result<Value, Error> {
    if !answer.is_object() {
        return Err(Error::new(
            ErrorCode::Refused,
            "the lamp's NPU gave an answer it can't read",
        ));
    }
    if answer["ok"] == true {
        let fields: Map<String, Value> = answer
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, _)| matches!(key.as_str(), "pose" | "width" | "height" | "model" | "ms"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        return Ok(Value::Object(fields));
    }
    let code = match answer["code"].as_str() {
        Some("private") => ErrorCode::Private,
        Some("rate") => ErrorCode::Rate,
        Some("busy") => ErrorCode::Busy,
        Some("preparing") => ErrorCode::Preparing,
        Some("unavailable") => ErrorCode::Unavailable,
        Some("bad_request") => ErrorCode::BadRequest,
        _ => ErrorCode::Refused,
    };
    let mut error = Error::new(
        code,
        answer["why"]
            .as_str()
            .unwrap_or("the lamp's NPU refused it")
            .chars()
            .take(200)
            .collect::<String>(),
    );
    error.retry_ms = answer["retry_ms"].as_u64();
    Err(error)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pai_bus::service::{Caller, Server, Writer};
    use std::sync::Arc;

    #[test]
    fn a_pose_is_its_fields_and_a_refusal_its_code() {
        let ok = reply(
            &json!({"ok":true,"pose":null,"width":640,"height":480,"model":"m","ms":{"total":1.0},"extra":1}),
        )
        .unwrap();
        assert_eq!(
            ok,
            json!({"pose": null, "width": 640, "height": 480, "model": "m", "ms": {"total": 1.0}})
        );
        let preparing =
            reply(&json!({"ok":false,"code":"preparing","why":"fetching","retry_ms":2000}))
                .unwrap_err();
        assert_eq!(
            (preparing.code, preparing.retry_ms),
            (ErrorCode::Preparing, Some(2000))
        );
        for (code, expected) in [
            ("unavailable", ErrorCode::Unavailable),
            ("rate", ErrorCode::Rate),
            ("busy", ErrorCode::Busy),
            ("private", ErrorCode::Private),
            ("bad_request", ErrorCode::BadRequest),
            ("something_new", ErrorCode::Refused),
        ] {
            let line = json!({"ok": false, "code": code, "why": "w"});
            assert_eq!(reply(&line).unwrap_err().code, expected, "{code}");
        }
        assert_eq!(
            reply(&json!("not an answer")).unwrap_err().code,
            ErrorCode::Refused
        );
    }

    /// A short bus root of its own under /tmp (a socket's path holds 103
    /// bytes), removed when dropped.
    pub(crate) struct Dir(pub(crate) std::path::PathBuf);
    impl Dir {
        pub(crate) fn new() -> Self {
            static MADE: AtomicU64 = AtomicU64::new(0);
            Self(std::path::PathBuf::from(format!(
                "/tmp/ctl-npu-{}-{}",
                std::process::id(),
                MADE.fetch_add(1, Ordering::Relaxed)
            )))
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// In tests the NPU and pai-control are both root's units, as the
    /// kernel would name them on a lamp (`pai` has no uid on a Mac).
    pub(crate) const NPU: &[Writer] = &[Writer::new("pai-npu.service", "root")];
    const CONTROL: &[Writer] = &[Writer::new("pai-control.service", "root")];

    /// The stand-in's thread: what it was asked, each body with its JPEG.
    pub(crate) type StandIn = std::thread::JoinHandle<Vec<(Value, Vec<u8>)>>;

    /// A bus with a stand-in pai-npu answering `npu/infer` with each of
    /// `answers` in turn, and the asks it took with their attachments.
    pub(crate) fn stand_in(answers: Vec<Value>) -> (Dir, Npu, StandIn) {
        let dir = Dir::new();
        let bus = Bus::new(&dir.0).unwrap();
        let mut server = Server::bind_private_for_test(
            &bus,
            NpuInfer::NAME,
            NpuInfer::STEM,
            "npu",
            CONTROL,
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-control.service".into()),
            },
        )
        .unwrap();
        let served = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let mut call = loop {
                    if let Some(call) = server.recv(Duration::from_secs(5)).unwrap() {
                        break call;
                    }
                };
                let jpeg = call
                    .attachment(MOST_JPEG_BYTES)
                    .unwrap()
                    .unwrap_or_default();
                asked.push((call.body.clone(), jpeg));
                server.reply(call, Ok(answer)).unwrap();
            }
            asked
        });
        let calls = Calls::new_private_from_naming(
            &bus,
            NpuInfer::NAME,
            NpuInfer::STEM,
            "control",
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
        (dir, Npu::with_calls(calls), served)
    }

    #[test]
    fn the_jpeg_goes_attached_with_the_client_and_nobody_there_is_refused() {
        let (dir, npu, served) = stand_in(vec![
            json!({"ok":true,"pose":null,"width":1,"height":1,"model":"m","ms":{}}),
        ]);
        let jpeg = [0xffu8, 0xd8, 0xff, 0xd9];
        assert_eq!(
            npu.pose("c_1", &STANDARD.encode(jpeg)).unwrap()["model"],
            "m"
        );
        let asked = served.join().unwrap();
        assert_eq!(
            asked,
            vec![(json!({"op": "pose", "client": "c_1"}), jpeg.to_vec())]
        );
        // Not base64, or past 150 KiB: refused here, nothing sent.
        for bad in [
            "%%%".to_owned(),
            STANDARD.encode(vec![0u8; MOST_JPEG_BYTES + 1]),
        ] {
            assert_eq!(
                npu.pose("c_1", &bad).unwrap_err().code,
                ErrorCode::BadRequest
            );
        }
        drop(dir);
        let empty = Dir::new();
        let nobody = Npu::new(&Bus::new(&empty.0).unwrap());
        assert_eq!(
            nobody.pose("c_1", &STANDARD.encode(jpeg)).unwrap_err().code,
            ErrorCode::Refused
        );
    }

    /// A busy service's answer is what the client is told.
    #[test]
    fn a_busy_service_is_told_as_busy_not_unreachable() {
        let (_dir, npu, served) = stand_in(vec![
            json!({"ok":false,"code":"busy","why":"full","retry_ms":100}),
        ]);
        let busy = npu.pose("c_1", &STANDARD.encode([1u8, 2, 3])).unwrap_err();
        assert_eq!((busy.code, busy.retry_ms), (ErrorCode::Busy, Some(100)));
        served.join().unwrap();
    }
}
