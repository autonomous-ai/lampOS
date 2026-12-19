//! Bus peers of the camera permission and the eyes' who socket: `eyes/permit`,
//! answered on a thread of its own, and `eyes/who`, bound here and answered
//! by the camera loop alone, which owns who is known (`main.rs`).
use crate::{
    bus_out,
    permit::Permit,
    who::Ask,
    who_callers::{Asker, Refusals},
};
use pai_bus::{
    Bus, Header, Now,
    service::{Request, Server},
};
use serde_json::{Value, json};
use std::{
    io,
    sync::{
        Arc,
        mpsc::{Receiver, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

/// The bus's who services: `eyes/who` (or a recording session's
/// `eyes/eval_who`) and `eyes/known`, the waits, both answered by the camera
/// loop; and the photos sent on `eyes/photo`, taken on a thread of their
/// own and each whole one handed to the camera loop to remember.
#[derive(Default)]
pub struct WhoServices {
    pub who: Option<Server>,
    pub known: Option<Server>,
    pub photos: Option<Receiver<PhotoAsk>>,
}

/// A whole photo from `eyes/photo`, to remember under `name`: the camera
/// loop answers on `answer`, and the bytes go with the ask.
pub struct PhotoAsk {
    pub name: String,
    pub bytes: Vec<u8>,
    pub answer: SyncSender<Value>,
}

/// How long `eyes/photo` waits for the camera loop's answer to a remember:
/// a print takes a few hundred ms on a lamp, between two looks.
pub const PHOTO_ANSWER_WITHIN: Duration = Duration::from_secs(5);

pub fn start(permit: Arc<Permit>, who: bool) -> io::Result<WhoServices> {
    if pai_env::var(bus_out::ENVIRONMENT).as_deref() != Ok("on") {
        return Ok(WhoServices::default());
    }
    let bus = Bus::from_environment()?;
    let voice = pai_msgs::CameraPermit::WRITERS;
    // Every ask of the who socket, from the parts that ask it (#10152): the
    // camera loop takes each call and holds it to what its caller may ask.
    let name = who_service_of(std::env::var_os(pai_msgs::known::WHO_SERVICE_ENVIRONMENT))?;
    let identity = who
        .then(|| {
            Server::bind_private(
                &bus,
                name,
                pai_msgs::known::WHO_TYPE,
                bus_out::SOURCE,
                crate::who_callers::ASKERS,
            )
        })
        .transpose()?;
    // The waits for who is known, on a service of their own so an ask never
    // queues behind its own part's wait; never a recording session's.
    let known = (who && name == pai_msgs::known::WHO_SERVICE)
        .then(|| {
            Server::bind_private(
                &bus,
                pai_msgs::known::KNOWN_SERVICE,
                pai_msgs::known::KNOWN_TYPE,
                bus_out::SOURCE,
                crate::who_callers::KNOWN_ASKERS,
            )
        })
        .transpose()?;
    // A face from the app's photo: its bytes in parts, from pai-cloud
    // alone, never a recording session's.
    let photos = (who && name == pai_msgs::known::WHO_SERVICE)
        .then(|| -> io::Result<Receiver<PhotoAsk>> {
            let mut server = Server::bind_private(
                &bus,
                pai_msgs::known::PHOTO_SERVICE,
                pai_msgs::known::PHOTO_TYPE,
                bus_out::SOURCE,
                crate::who_callers::PHOTO_ASKERS,
            )?;
            let (asks, taken) = std::sync::mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("bus-photo".into())
                .spawn(move || serve_photos(&mut server, &asks))?;
            Ok(taken)
        })
        .transpose()?;
    let mut server = Server::bind(
        &bus,
        "eyes/permit",
        "pai_msgs/EyesPermit",
        bus_out::SOURCE,
        voice,
    )?;
    std::thread::Builder::new()
        .name("bus-permit".into())
        .spawn(move || {
            while let Ok(call) = server.recv(Duration::from_secs(1)) {
                let Some(call) = call else { continue };
                let result = permission(&permit, &call.body, &call.header, &bus.now());
                let _ = server.reply(call, result);
            }
        })?;
    Ok(WhoServices {
        who: identity,
        known,
        photos,
    })
}

/// [`who_service`] of the environment's value as it is: one that is not
/// UTF-8 is refused, never read as unset, so a recording session's eyes
/// never fall back to the lamp's `eyes/who`.
pub fn who_service_of(given: Option<std::ffi::OsString>) -> io::Result<&'static str> {
    let given = given
        .map(|value| {
            value.into_string().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{} is not UTF-8", pai_msgs::known::WHO_SERVICE_ENVIRONMENT),
                )
            })
        })
        .transpose()?;
    who_service(given.as_deref())
}

/// The who service's name: the lamp's own (`eyes/who`) unless the
/// environment names the session's (`eyes/eval_who`,
/// `tools/vision-session.sh`); any other name is refused, so the eyes never
/// serve the lamp's callers under a name they would not look for, nor a
/// session's people under the lamp's.
pub fn who_service(given: Option<&str>) -> io::Result<&'static str> {
    use pai_msgs::known::{EVAL_WHO_SERVICE, WHO_SERVICE, WHO_SERVICE_ENVIRONMENT};
    match given {
        None => Ok(WHO_SERVICE),
        Some(name) if name == WHO_SERVICE => Ok(WHO_SERVICE),
        Some(name) if name == EVAL_WHO_SERVICE => Ok(EVAL_WHO_SERVICE),
        Some(name) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{WHO_SERVICE_ENVIRONMENT}={name:?} is neither {WHO_SERVICE} nor {EVAL_WHO_SERVICE}"
            ),
        )),
    }
}

/// `eyes/photo`'s calls, until the bus goes: each part kept or refused
/// here ([`crate::photo_parts`]), a half-sent photo dropped after its time,
/// and a whole one handed to the camera loop with its remember, whose
/// answer is the reply; the loop busy or slow past [`PHOTO_ANSWER_WITHIN`]
/// is `busy`. No reply is kept for a retry.
pub fn serve_photos(server: &mut Server, asks: &SyncSender<PhotoAsk>) {
    use crate::photo_parts::{Parts, Step};
    let mut parts = Parts::default();
    loop {
        let call = match server.recv(Duration::from_secs(1)) {
            Ok(call) => call,
            Err(error) => {
                // Said once: no photo is taken until the eyes start again.
                eprintln!(
                    "pai-eyes: eyes/photo: the bus gave an error ({error}); no app photo is taken until the eyes start again"
                );
                return;
            }
        };
        let now = Instant::now();
        let Some(call) = call else {
            parts.expire(now);
            continue;
        };
        let answer = match parts.take(&call.body, now) {
            Step::Answer(answer) => answer,
            Step::Remember(name, bytes) => {
                let (answer, answered) = std::sync::mpsc::sync_channel(1);
                match asks.try_send(PhotoAsk {
                    name,
                    bytes,
                    answer,
                }) {
                    Ok(()) => answered
                        .recv_timeout(PHOTO_ANSWER_WITHIN)
                        .unwrap_or_else(|_| json!({"error": "busy"})),
                    Err(TrySendError::Full(_)) => json!({"error": "busy"}),
                    Err(TrySendError::Disconnected(_)) => return,
                }
            }
        };
        let _ = server.reply(call, Ok(answer));
        server.forget_kept();
    }
}

fn permission(
    permit: &Permit,
    body: &Value,
    header: &Header,
    now: &Now<'_>,
) -> Result<Value, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Grant {
        #[serde(alias = "camera")]
        allowed: bool,
        close_receipt: Option<u64>,
    }
    let Grant {
        allowed,
        close_receipt,
    } = serde_json::from_value(body.clone()).map_err(|_| "bad_request")?;
    if allowed && close_receipt.is_some() {
        return Err("bad_request".into());
    }
    if !permit.apply(
        pai_msgs::CameraPermit {
            allowed,
            close_receipt,
        },
        header,
        now,
        Instant::now(),
    ) {
        return Err("stale".into());
    }
    Ok(json!({"accepted":true}))
}

/// One call taken from the bus's `eyes/who` (#10152), as a connection on the
/// who socket is taken: answered at once, or handed to the camera loop.
#[derive(Debug)]
pub enum WhoCall {
    /// Answered at once: a v2 frame (the voice's alone, and `disabled`), a
    /// body longer than a legacy line, a request refused for its caller
    /// (`authority`), or the socket's kept subscription, which the bus
    /// answers as a wait instead (`not_understood`).
    Answer(Request, Value),
    /// A request its caller may ask, or `None` for a body that is no
    /// request, with its caller as the check named it, for the loop.
    Ask(Option<Ask>, Option<Asker>, Request),
}

/// The longest legacy line (`who::ask_of`): the socket's own bound.
const MOST_LINE_BYTES: usize = 1024;

/// One call from the bus's `eyes/who`, checked as a who socket line is
/// (`who_callers`): its caller as the kernel named it for the call (`pai`'s
/// uid, `pai`; root by hand on the evidence of a login session's cgroup,
/// read now), each request taken only from the parts that ask it, `kit_on`
/// read only for the bridge. Refusals are counted in `refusals` and the
/// first for a unit said, unit names and numbers only.
pub fn who_call(
    call: Request,
    lampos: Option<u32>,
    kit_on: impl FnOnce() -> bool,
    refusals: &mut Refusals,
) -> WhoCall {
    use crate::who_callers::{asker_of, in_login_session, takes};
    let Ok(line) = serde_json::to_vec(&call.body) else {
        return WhoCall::Answer(call, json!({"error":"not_understood"}));
    };
    let caller = call.caller.clone();
    // The v2 frames keep their own check, the voice's alone; the eyes give
    // them `disabled` since the trial was removed.
    if let Ok(request) = pai_msgs::required_face::decode_request(&line) {
        use crate::required_face::runtime::unavailable_request;
        use pai_msgs::required_face::Unavailable;
        let voice =
            pai_ipc::caller::is_unit_as(Some(&caller), Some(0), crate::who_callers::VOICE_UNIT);
        let reply = unavailable_request(
            &request,
            if voice {
                Unavailable::Disabled
            } else {
                Unavailable::Authority
            },
        );
        let answer = pai_msgs::required_face::encode_reply(&reply)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| json!({"error":"not_understood"}));
        return WhoCall::Answer(call, answer);
    }
    if line.len() > MOST_LINE_BYTES {
        return WhoCall::Answer(call, json!({"error":"not_understood"}));
    }
    let ask = crate::who::ask_of(&line);
    let in_session = in_login_session(&caller);
    if !takes(
        asker_of(Some(&caller), lampos, in_session, kit_on),
        ask.as_ref(),
    ) {
        if let Some(said) = refusals.refused(Some(&caller), ask.as_ref()) {
            eprintln!("{said}");
        }
        return WhoCall::Answer(call, json!({"error":"authority"}));
    }
    if ask == Some(Ask::KnownSubscribe) {
        return WhoCall::Answer(call, json!({"error":"not_understood"}));
    }
    // Who asks, for how much they are told and whose share a wait takes: the
    // kit's switch is not read for it (the kit is never told who is known).
    let asker = asker_of(Some(&caller), lampos, in_session, || false);
    WhoCall::Ask(ask, asker, call)
}

/// The match for `{"who":true}` on the bus: only while the camera is
/// permitted (`permit_holds`), as the bus's answer always was.
pub fn identity_permitted(
    known: Option<&(String, f32, Instant)>,
    permit_holds: bool,
    fresh: Duration,
) -> Value {
    identity(known.filter(|_| permit_holds), fresh)
}

pub fn identity(known: Option<&(String, f32, Instant)>, fresh: Duration) -> Value {
    match known.filter(|known| known.2.elapsed() < fresh) {
        Some((name, likeness, _)) => json!({"who": name,"likeness":likeness}),
        None => json!({"who":null}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::service::{Caller, Client};
    use pai_msgs::CameraPermit;
    const WAIT: Duration = Duration::from_secs(2);
    fn voice() -> Caller {
        Caller {
            uid: 0,
            pid: 1,
            unit: Some("pai-voice.service".into()),
        }
    }

    /// A photo in parts on `eyes/photo`: each part answered with what is
    /// held, the whole photo handed to the camera loop with its remember and
    /// the loop's answer replied; a remember of no photo is `incomplete`,
    /// and nothing reaches the loop for it.
    #[test]
    fn a_photo_in_parts_goes_whole_to_the_loop_and_its_answer_is_replied() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use pai_msgs::known::{PHOTO_PART_BYTES, PHOTO_SERVICE, PHOTO_TYPE};
        let path = format!("/tmp/eye-photo-{}", std::process::id());
        let bus = Bus::new(&path).unwrap().boot_id(Some("this-boot"));
        let cloud = Caller {
            uid: 0,
            pid: 1,
            unit: Some("pai-cloud.service".into()),
        };
        // A Mac has no `pai`: the unit as root.
        let mut server = Server::bind_private_for_test(
            &bus,
            PHOTO_SERVICE,
            PHOTO_TYPE,
            "eyes",
            &[pai_bus::Writer::new("pai-cloud.service", "root")],
            cloud,
        )
        .unwrap();
        let mut client = Client::new_private(&bus, PHOTO_SERVICE, PHOTO_TYPE, "cloud").unwrap();
        let (asks, taken) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || serve_photos(&mut server, &asks));
        let photo: Vec<u8> = (0..PHOTO_PART_BYTES + 7).map(|n| n as u8).collect();
        let sent = photo.clone();
        let camera_loop = std::thread::spawn(move || {
            let ask: PhotoAsk = taken.recv_timeout(WAIT).unwrap();
            assert_eq!(ask.bytes, sent);
            ask.answer
                .send(json!({"added": ask.name, "unconfirmed": true}))
                .unwrap();
            // Nothing more comes to the loop.
            assert!(taken.recv_timeout(Duration::from_millis(300)).is_err());
        });
        let mut at = 0;
        for (n, chunk) in photo.chunks(PHOTO_PART_BYTES).enumerate() {
            let part =
                json!({"part": {"at": at, "of": photo.len(), "data": STANDARD.encode(chunk)}});
            at += chunk.len();
            assert_eq!(
                client.call(&format!("p{n}"), &part, WAIT).unwrap(),
                json!({"have": at})
            );
        }
        assert_eq!(
            client
                .call("r1", &json!({"remember": "Lan"}), WAIT)
                .unwrap(),
            json!({"added": "Lan", "unconfirmed": true})
        );
        assert_eq!(
            client
                .call("r2", &json!({"remember": "Lan"}), WAIT)
                .unwrap(),
            json!({"error": "incomplete"})
        );
        camera_loop.join().unwrap();
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn a_queued_grant_cannot_undo_a_newer_topic_close() {
        let permit = Permit::default();
        let now = Now {
            unix_ms: 5000,
            monotonic_us: 5_000_000,
            boot_id: Some("boot"),
        };
        let mut header = Header {
            topic: CameraPermit::TOPIC.into(),
            kind: pai_bus::Kind::Latest,
            enc: pai_bus::JSON.into(),
            type_name: Some(CameraPermit::TYPE.into()),
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 4_999_999,
            at_unix_ms: 4999,
            expires_ms: Some(2000),
            clock: Some("boot".into()),
        };
        permit.apply(
            CameraPermit {
                allowed: false,
                close_receipt: None,
            },
            &header,
            &now,
            Instant::now(),
        );
        header.at_us -= 100;
        assert!(permission(&permit, &json!({"camera":true}), &header, &now).is_err());
        assert!(!permit.holds());
        header.at_us = now.monotonic_us;
        assert!(permission(&permit, &json!({"camera":true,"uid":0}), &header, &now).is_err());
        assert!(
            permission(
                &permit,
                &json!({"allowed":true,"close_receipt":7}),
                &header,
                &now
            )
            .is_err()
        );
        assert!(permission(&permit, &json!({"allowed":true}), &header, &now).is_ok());
        assert!(permit.holds());
    }

    /// A no on the `eyes/permit` service ends the loop's sleep at once
    /// (`pace`), as one on the topic does: the camera closes within a turn,
    /// not at the sleep's end. A grant refused as stale wakes nothing.
    #[test]
    fn a_no_on_the_service_ends_the_loops_sleep_at_once() {
        let permit = Permit::default();
        let now = Now {
            unix_ms: 5000,
            monotonic_us: 5_000_000,
            boot_id: Some("boot"),
        };
        let mut header = Header {
            topic: CameraPermit::TOPIC.into(),
            kind: pai_bus::Kind::Latest,
            enc: pai_bus::JSON.into(),
            type_name: Some(CameraPermit::TYPE.into()),
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 4_999_999,
            at_unix_ms: 4999,
            expires_ms: Some(2000),
            clock: Some("boot".into()),
        };
        assert!(permission(&permit, &json!({"allowed":true}), &header, &now).is_ok());
        assert!(permit.wait(Duration::ZERO));
        header.at_us += 1;
        let sent = std::thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                let began = Instant::now();
                (permit.wait(Duration::from_secs(10)), began.elapsed())
            });
            std::thread::sleep(Duration::from_millis(20));
            assert!(
                permission(
                    &permit,
                    &json!({"camera":false,"close_receipt":3}),
                    &header,
                    &now
                )
                .is_ok()
            );
            waiting.join().unwrap()
        });
        assert!(sent.0);
        assert!(sent.1 < Duration::from_secs(1), "{:?}", sent.1);
        assert!(!permit.holds());
        assert_eq!(permit.receipts_asked(), vec![3]);
        // A yes older than the no: refused, and the sleep goes its length.
        header.at_us -= 100;
        assert!(permission(&permit, &json!({"allowed":true}), &header, &now).is_err());
        assert!(!permit.wait(Duration::from_millis(30)));
    }

    #[test]
    fn the_who_service_is_the_lamps_unless_a_session_names_its_own() {
        assert_eq!(who_service(None).unwrap(), "eyes/who");
        assert_eq!(who_service(Some("eyes/who")).unwrap(), "eyes/who");
        assert_eq!(who_service(Some("eyes/eval_who")).unwrap(), "eyes/eval_who");
        for wrong in ["", "eyes/permit", "eyes/eval-who", "eyes/who "] {
            assert!(who_service(Some(wrong)).is_err(), "{wrong:?}");
        }
        // The environment's value as it is: unset is the lamp's, a value
        // that is not UTF-8 is refused, never read as unset.
        use std::os::unix::ffi::OsStringExt;
        assert_eq!(who_service_of(None).unwrap(), "eyes/who");
        assert_eq!(
            who_service_of(Some("eyes/eval_who".into())).unwrap(),
            "eyes/eval_who"
        );
        let not_utf8 = std::ffi::OsString::from_vec(b"eyes/eval_who\xff".to_vec());
        assert!(who_service_of(Some(not_utf8)).is_err());
    }

    /// The bus's `eyes/who`: the camera loop's handling of `{"who":true}`,
    /// only while permitted; each call taken and checked as a socket line.
    fn answer_who(who: &mut Server, permit: &Permit, known: &(String, f32, Instant)) {
        let call = who.recv(WAIT).unwrap().unwrap();
        match who_call(call, None, || false, &mut Refusals::default()) {
            WhoCall::Ask(Some(Ask::Who), Some(Asker::Voice), call) => {
                let answer =
                    identity_permitted(Some(known), permit.holds(), Duration::from_secs(3));
                who.reply(call, Ok(answer)).unwrap();
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn only_a_live_permission_returns_the_private_match() {
        let path = format!("/tmp/eye-svc-{}", std::process::id());
        let bus = Bus::new(&path).unwrap().boot_id(Some("this-boot"));
        let mut who = Server::bind_private_for_test(
            &bus,
            pai_msgs::known::WHO_SERVICE,
            pai_msgs::known::WHO_TYPE,
            "eyes",
            crate::who_callers::ASKERS,
            voice(),
        )
        .unwrap();
        let mut client = Client::new_private(
            &bus,
            pai_msgs::known::WHO_SERVICE,
            pai_msgs::known::WHO_TYPE,
            "voice",
        )
        .unwrap();
        let mut server = Server::bind_for_test(
            &bus,
            "eyes/permit",
            "pai_msgs/EyesPermit",
            "eyes",
            CameraPermit::WRITERS,
            voice(),
        )
        .unwrap();
        let mut grants = Client::new(&bus, "eyes/permit", "pai_msgs/EyesPermit", "voice").unwrap();
        let p = Permit::default();
        let known = ("Ada".to_string(), 0.75, Instant::now());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for open in [true, false] {
                    let call = server.recv(WAIT).unwrap().unwrap();
                    let result = permission(&p, &call.body, &call.header, &bus.now());
                    server.reply(call, result).unwrap();
                    assert_eq!(p.holds(), open);
                    answer_who(&mut who, &p, &known);
                }
            });
            grants.call("open", &json!({"camera":true}), WAIT).unwrap();
            assert_eq!(
                client.call("match", &json!({"who":true}), WAIT).unwrap(),
                json!({"who":"Ada","likeness":0.75})
            );
            grants
                .call("close", &json!({"allowed":false,"close_receipt":7}), WAIT)
                .unwrap();
            assert_eq!(
                client.call("match-2", &json!({"who":true}), WAIT).unwrap(),
                json!({"who":null})
            );
        });
        assert_eq!(p.receipts_asked(), vec![7]);
        drop((who, client, server, grants));
        std::fs::remove_dir_all(path).unwrap();
    }

    /// #10152: each call is held to what its caller may ask, as a line on
    /// the socket is; the kept subscription is the socket's alone; a v2 frame
    /// is the voice's, and `disabled`.
    #[test]
    fn each_call_is_taken_only_from_the_part_that_asks_it() {
        let path = format!("/tmp/eye-who-{}", std::process::id());
        let caller = |unit: &str, uid| Caller {
            uid,
            pid: 1,
            unit: Some(unit.into()),
        };
        // A Mac has no `lampos`: the parts' uid stands at root's here.
        let lampos = Some(0);
        let cases: Vec<(Caller, Value, &str)> = vec![
            (voice(), json!({"forget":"Ada"}), "ask"),
            (
                caller("pai-skills.service", 0),
                json!({"forget":"Ada"}),
                "authority",
            ),
            (
                caller("pai-skills.service", 0),
                json!({"known_wait":null}),
                "ask",
            ),
            (
                caller("pai-cloud.service", 0),
                json!({"known_wait":null}),
                "authority",
            ),
            (
                caller("pai-cloud.service", 0),
                json!({"tellable_check":["p-0123456789abcdef"]}),
                "ask",
            ),
            (voice(), json!({"known_subscribe":true}), "not_understood"),
            (
                voice(),
                json!({"remember":"x".repeat(1100)}),
                "not_understood",
            ),
        ];
        for (case, (who_asks, body, outcome)) in cases.into_iter().enumerate() {
            // A bus of its own for each case's server.
            let bus = Bus::new(format!("{path}/{case}")).unwrap();
            let mut who = Server::bind_private_for_test(
                &bus,
                pai_msgs::known::WHO_SERVICE,
                pai_msgs::known::WHO_TYPE,
                "eyes",
                &[pai_bus::Writer::new(
                    who_asks.unit.clone().unwrap().leak(),
                    "root",
                )],
                who_asks.clone(),
            )
            .unwrap();
            let mut client = Client::new_private(
                &bus,
                pai_msgs::known::WHO_SERVICE,
                pai_msgs::known::WHO_TYPE,
                "voice",
            )
            .unwrap();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let call = who.recv(WAIT).unwrap().unwrap();
                    match (
                        who_call(call, lampos, || false, &mut Refusals::default()),
                        outcome,
                    ) {
                        (WhoCall::Ask(Some(_), Some(_), call), "ask") => {
                            who.reply(call, Ok(json!({"taken":true}))).unwrap()
                        }
                        (WhoCall::Answer(call, answer), _) => {
                            assert_eq!(answer["error"], outcome, "{body}");
                            who.reply(call, Ok(answer)).unwrap()
                        }
                        (other, _) => panic!("{other:?} for {body}"),
                    }
                });
                let _ = client.call("one", &body, WAIT).unwrap();
            });
        }
        std::fs::remove_dir_all(path).unwrap();
    }
}
