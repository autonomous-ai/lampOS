//! pai-npu's calls on the bus (#10152), each a private call, its bytes
//! attached as a sealed memory file (`docs/bus.md`, "Attachments"):
//! `npu/app`, pai-control's, for an app's `pose` (its JPEG attached) and
//! `status`; `npu/look`, the eyes', for a look's `faces`, `mesh` and
//! `print` (the picture, crop or aligned face attached, the raw tensors back
//! attached); `npu/asd`, the eyes', for Light-ASD's two encoders, on a
//! thread of its own; and `npu/body`, the eyes', for their body (`pose` on
//! a look's picture fitted into MoveNet's input, attached), on a thread of
//! its own. A `pose` or `faces` may instead reference the current
//! published frame: the fixed reader path is supplied by this program and
//! never selected by a caller.
use crate::{
    faces, image, serve,
    service::{Conditions, MOST_JPEG_BYTES, Service},
};
use pai_bus::{
    Bus, files,
    service::{Request, Server, Writer},
};
use pai_eyes::{
    bus_out,
    camera_image::{self, PublishedFrame},
    npu,
    picture::Picture,
};
use pai_msgs::{ImageRef, NpuApp, NpuAsd, NpuBody, NpuLook};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

type Check = Arc<dyn Fn() -> Conditions + Send + Sync>;
type Answer = Result<Value, String>;
/// A call's answer, and the bytes to attach to it.
type Attached = (Answer, Option<Vec<u8>>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    topic: String,
    boot: String,
    seq: u64,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    Status {},
    /// The JPEG attached, or the published frame `image` references.
    Pose {
        client: String,
        #[serde(default)]
        image: Option<Reference>,
    },
    Faces {
        image: Reference,
    },
}

fn read(bus: &Bus, want: &Reference, path: &Path) -> Option<Vec<u8>> {
    if want.topic != ImageRef::TOPIC {
        return None;
    }
    let msg = bus.latest(ImageRef::TOPIC).ok()??;
    let h = &msg.header;
    if msg.expired
        || h.source != bus_out::SOURCE
        || h.boot != want.boot
        || h.seq != want.seq
        || h.type_name.as_deref() != Some(ImageRef::TYPE)
        || h.kind != pai_bus::Kind::Latest
    {
        return None;
    }
    let frame: PublishedFrame = msg.parse().ok()?;
    let info = frame.image;
    info.check().ok()?;
    if info.encoding != "jpeg" || Path::new(&info.path) != path {
        return None;
    }
    let dir = files::dir(path.parent()?).ok()?;
    let jpeg =
        files::read_regular_at(&dir, path.file_name()?, camera_image::MOST_BYTES as u64).ok()??;
    if jpeg.len() > camera_image::MOST_BYTES
        || camera_image::jpeg_size(&jpeg) != Some((info.width, info.height))
        || format!("{:x}", Sha256::digest(&jpeg)) != frame.sha256
        || h.expired_by(&bus.now())
    {
        return None;
    }
    Some(jpeg)
}

/// Decode the detector result into the bounded bus reply. Only the
/// internal frame resolver supplies the JPEG in production.
pub fn detect(faces: &faces::Faces, jpeg: &[u8], check: &dyn Fn() -> Conditions) -> Answer {
    let rgb = image::decode(jpeg).map_err(|_| "bad_image")?;
    let picture = Picture::from_rgb(&rgb.rgb, rgb.width, rgb.height).map_err(|_| "bad_image")?;
    let answer = faces
        .ask(
            &faces::ask_line(),
            &npu::frame_bytes(&picture),
            Instant::now(),
            check,
        )
        .map_err(|e| e.code)?;
    let tensors = answer.line["tensors"].as_array().ok_or("bad_output")?;
    let outputs = npu::outputs_of(tensors, &answer.bytes).map_err(|_| "bad_output")?;
    let found = pai_eyes::faces::decode(&outputs, pai_eyes::faces::LEAST_SCORE)
        .map_err(|_| "bad_output")?;
    // Keep the reply well inside one datagram, even for malformed model output.
    if found.len() > 128 {
        return Err("too_many_faces".into());
    }
    let mut boxes = Vec::new();
    for f in found {
        npu::sane_face(&f).map_err(|_| "bad_output")?;
        boxes.push(json!({"x":f.x,"y":f.y,"width":f.width,"height":f.height,"score":f.score}));
    }
    Ok(json!({"faces":boxes,"width":faces::WIDTH,"height":faces::HEIGHT}))
}

#[derive(Clone)]
enum Endpoint {
    Infer(Arc<Service>),
    Faces(Arc<faces::Faces>),
    Asd(Arc<faces::Faces>),
    Body(Arc<faces::Faces>, faces::Pose),
}
impl Endpoint {
    /// The answer to one call: the body, as the socket's answer line was
    /// (`ok` true, or false with its `code`); `pose`'s JPEG from the
    /// call's attachment, or the published frame its `image` references.
    fn answer(
        &self,
        bus: &Bus,
        body: &Value,
        attached: io::Result<Option<Vec<u8>>>,
        check: &dyn Fn() -> Conditions,
    ) -> Answer {
        let bad = |why: &str| json!({"ok": false, "code": "bad_request", "why": why});
        let refused = |code: &str| json!({"ok": false, "code": code});
        let Ok(jpeg) = attached else {
            return Ok(bad("the attachment: a JPEG of 1 to 153600 bytes"));
        };
        let Ok(ask) = serde_json::from_value::<Ask>(body.clone()) else {
            return Ok(bad("op: pose or status, as docs/npu.md says"));
        };
        let picture = |image: &Reference| {
            if check().private {
                return Err("private");
            }
            read(bus, image, Path::new(camera_image::PATH)).ok_or("frame_unavailable")
        };
        match (self, ask, jpeg) {
            (Self::Infer(s), Ask::Status {}, None) => {
                let mut status = s.status();
                if let Some(pose) = status["pose"].as_object_mut() {
                    pose.remove("why");
                }
                Ok(status)
            }
            (
                Self::Infer(s),
                Ask::Pose {
                    client,
                    image: None,
                },
                Some(jpeg),
            ) => Ok(serve::answer(
                s,
                &json!({"op": crate::service::POSE, "client": client}),
                Some(&jpeg),
                Instant::now(),
                check,
            )),
            (
                Self::Infer(s),
                Ask::Pose {
                    client,
                    image: Some(image),
                },
                None,
            ) if !client.is_empty() && client.len() <= serve::MOST_CLIENT => {
                Ok(match picture(&image) {
                    Ok(jpeg) => match s.pose(&client, &jpeg, Instant::now(), check) {
                        Ok(answer) => answer,
                        Err(e) => e.json(),
                    },
                    Err(code) => refused(code),
                })
            }
            (Self::Faces(f), Ask::Faces { image }, None) => Ok(match picture(&image) {
                Ok(jpeg) => match detect(f, &jpeg, check) {
                    Ok(mut boxes) => {
                        boxes["ok"] = json!(true);
                        boxes
                    }
                    Err(code) => refused(&code),
                },
                Err(code) => refused(code),
            }),
            _ => Ok(bad(
                "this op, its image and its attachment do not go together",
            )),
        }
    }

    /// One call's answer and its attachment: a look's or Light-ASD's ask
    /// (no `image`) is the NPU's raw tensors' ([`faces::Faces::answer`]);
    /// every other ask is [`Self::answer`]'s, with nothing attached.
    fn call(&self, bus: &Bus, call: &mut Request, check: &dyn Fn() -> Conditions) -> Attached {
        match self {
            Self::Faces(f) | Self::Asd(f) if call.body.get("image").is_none() => {
                let asd = matches!(self, Self::Asd(_));
                let body = call.body.clone();
                let (line, bytes) = f.answer(&body, asd, |most| call.attachment(most), check);
                (Ok(line), bytes)
            }
            Self::Body(f, pose) => {
                let body = call.body.clone();
                let line = faces::body_answer(f, pose, &body, |most| call.attachment(most), check);
                (Ok(line), None)
            }
            Self::Asd(_) => (
                Ok(
                    json!({"ok": false, "code": "bad_request", "why": "op: asd_visual or asd_audio"}),
                ),
                None,
            ),
            Self::Faces(_) => {
                let attached = call.attachment(0);
                (self.answer(bus, &call.body, attached, check), None)
            }
            Self::Infer(_) => {
                let attached = call.attachment(MOST_JPEG_BYTES);
                (self.answer(bus, &call.body, attached, check), None)
            }
        }
    }

    /// Its call's name, type and callers.
    fn names(&self) -> (&'static str, &'static str, &'static [Writer]) {
        match self {
            Self::Infer(_) => (NpuApp::NAME, NpuApp::STEM, NpuApp::CALLERS),
            Self::Faces(_) => (NpuLook::NAME, NpuLook::STEM, NpuLook::CALLERS),
            Self::Asd(_) => (NpuAsd::NAME, NpuAsd::STEM, NpuAsd::CALLERS),
            Self::Body(..) => (NpuBody::NAME, NpuBody::STEM, NpuBody::CALLERS),
        }
    }

    /// Its call bound on `bus` and served on a thread of its own: a look's
    /// models loaded first on that thread (the gaze's on one beside it), and
    /// Light-ASD's on its, as
    /// VIPLite asks (each net created and destroyed on the thread that runs
    /// it).
    fn listen(self, bus: Bus, check: Check) -> io::Result<()> {
        let (name, stem, callers) = self.names();
        let server = Server::bind_private(&bus, name, stem, "npu", callers)?;
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || self.serve(&bus, server, &*check))?;
        Ok(())
    }

    /// Serves `server` on this thread until the process ends.
    fn serve(&self, bus: &Bus, mut server: Server, check: &dyn Fn() -> Conditions) {
        match self {
            Self::Faces(f) => {
                // The gaze's models load on a thread of their own, never here.
                faces::start_aside(f);
                let _ = f.preload(Instant::now());
            }
            Self::Asd(f) => {
                let _ = f.preload_asd(Instant::now());
            }
            Self::Infer(_) | Self::Body(..) => {}
        }
        serve(&mut server, |call| self.call(bus, call, check));
    }
}

/// Serves `npu/look` (or, with `asd`, `npu/asd`) on `server`, on this
/// thread, until the process ends: its models loaded first, here. For a
/// test's server, bound with its caller named in the kernel's place.
pub fn serve_faces(bus: Bus, server: Server, faces: Arc<faces::Faces>, asd: bool, check: Check) {
    let endpoint = if asd {
        Endpoint::Asd(faces)
    } else {
        Endpoint::Faces(faces)
    };
    endpoint.serve(&bus, server, &*check);
}

/// Failed receives in a row that cost no wait. A caller's trouble (a
/// refusal's reply to a reply socket that is full, gone or not its own) is
/// one failure for each bad request, so a burst of them never holds up the
/// next look's ask. Past this many in a row, with no request read between,
/// the call's own socket is failing, whatever the error's kind: each further
/// failure waits [`FAILED_WAIT`], so the thread never spins on it.
const FREE_FAILURES: u32 = 16;
/// The wait after each failed receive past [`FREE_FAILURES`] in a row.
const FAILED_WAIT: Duration = Duration::from_millis(100);

/// Serves `server` on this thread until the process ends: each call
/// answered as `answer` says, its attachment beside it; nothing kept for a
/// retry (a read can't be replayed across a privacy or frame change). A
/// failed receive is said once and tried again, never the thread's end.
fn serve(server: &mut Server, answer: impl FnMut(&mut Request) -> Attached) {
    serve_receiving(server, Server::recv, answer);
}

/// [`serve`], each request read by `recv` (the server's own, but for a
/// test's stand-in failures).
fn serve_receiving(
    server: &mut Server,
    mut recv: impl FnMut(&mut Server, Duration) -> io::Result<Option<Request>>,
    mut answer: impl FnMut(&mut Request) -> Attached,
) {
    let mut said = false;
    let mut failed: u32 = 0;
    loop {
        match recv(server, Duration::from_secs(1)) {
            Ok(Some(mut call)) => {
                failed = 0;
                let (result, bytes) = answer(&mut call);
                let _ = server.reply_attached(call, result, bytes.as_deref());
                server.clear_replies();
            }
            Ok(None) => failed = 0,
            Err(error) => {
                if !said {
                    eprintln!("[pai-npu] a call could not be received: {error}; trying again");
                    said = true;
                }
                failed = failed.saturating_add(1);
                if failed == FREE_FAILURES + 1 {
                    eprintln!(
                        "[pai-npu] a call's receive failed {failed} times in a row ({error}): read again each {} ms until one succeeds",
                        FAILED_WAIT.as_millis()
                    );
                }
                if failed > FREE_FAILURES {
                    std::thread::sleep(FAILED_WAIT);
                }
            }
        }
    }
}

/// The bus's call each of the eyes' ops is asked on (`faces::OPS`): Light-ASD's
/// on `npu/asd`, the body's on `npu/body`, every other on `npu/look`; none for
/// an op pai-npu does not answer.
pub fn call_for(op: &str) -> Option<&'static str> {
    match op {
        faces::ASD_VISUAL_OP | faces::ASD_AUDIO_OP => Some(NpuAsd::NAME),
        faces::POSE_OP => Some(NpuBody::NAME),
        op if faces::OPS.contains(&op) => Some(NpuLook::NAME),
        _ => None,
    }
}

/// Serves `npu/body` on `server`, on this thread, until the process ends:
/// the eyes' body run by `pose`. For a test's server, bound with its caller
/// named in the kernel's place.
pub fn serve_body(
    bus: Bus,
    server: Server,
    faces: Arc<faces::Faces>,
    pose: faces::Pose,
    check: Check,
) {
    Endpoint::Body(faces, pose).serve(&bus, server, &*check);
}

/// pai-npu's calls, each bound and served on a thread of its own:
/// `npu/app` always; with `faces`, `npu/look`, `npu/asd` when Light-ASD
/// is served, and `npu/body` with `pose`. Each is declared on its own: one
/// the bus refuses (a call another build left that this one can't take,
/// a server still bound to it) is said once and kept in [`Waiting`], tried
/// again at each [`Waiting::retry`], and the others serve meanwhile. Only
/// when none can be served is it an error (lamp-9e5f, 17 Dec: one refused
/// call took a released lamp-npu's every path down until a reboot).
pub fn start(
    bus: Bus,
    service: Arc<Service>,
    faces: Option<Arc<faces::Faces>>,
    pose: Option<faces::Pose>,
    check: Check,
) -> io::Result<Waiting> {
    let mut calls = vec![Endpoint::Infer(service)];
    if let Some(f) = faces {
        if f.serves_asd() {
            calls.push(Endpoint::Asd(f.clone()));
        }
        if let Some(pose) = pose {
            calls.push(Endpoint::Body(f.clone(), pose));
        }
        calls.push(Endpoint::Faces(f));
    }
    let mut waiting = Waiting {
        bus: bus.clone(),
        check: check.clone(),
        calls: Vec::new(),
    };
    let (mut served, mut refused) = (0, None);
    for call in calls {
        match call.clone().listen(bus.clone(), check.clone()) {
            Ok(()) => served += 1,
            Err(error) => {
                eprintln!(
                    "[pai-npu] {}: the bus refused it ({error}): the other calls serve, and it is tried again every 10 s",
                    call.names().0
                );
                refused = Some(error);
                waiting.calls.push(call);
            }
        }
    }
    match refused {
        Some(error) if served == 0 => Err(error),
        _ => Ok(waiting),
    }
}

/// The calls [`start`] could not declare, each tried again at
/// [`Self::retry`] until it is declared.
pub struct Waiting {
    bus: Bus,
    check: Check,
    calls: Vec<Endpoint>,
}

impl Waiting {
    /// Each call still refused tried again; one declared now is said, one
    /// still refused is not said again.
    pub fn retry(&mut self) {
        let (bus, check) = (&self.bus, &self.check);
        self.calls.retain(
            |call| match call.clone().listen(bus.clone(), check.clone()) {
                Ok(()) => {
                    eprintln!("[pai-npu] {}: declared on the bus now", call.names().0);
                    false
                }
                Err(_) => true,
            },
        );
    }

    /// The calls still refused, by name.
    pub fn names(&self) -> Vec<&'static str> {
        self.calls.iter().map(|call| call.names().0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_status_needs_no_frame_and_privacy_precedes_reading() {
        use crate::{
            engine::{Fake, Input},
            model::Store,
            service::Config,
        };
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let fake = Fake::new(
            Input {
                width: 192,
                height: 192,
                planar: false,
                half: false,
                raw: None,
            },
            vec![],
        );
        let service = Service::new(
            Config::new("test", None),
            Box::new(fake),
            Store::new(root.path().join("models")),
            Box::new(|| panic!("keys")),
            Box::new(|| panic!("channel")),
            Box::new(|_| panic!("job")),
        );
        let endpoint = Endpoint::Infer(service);
        let private = || Conditions {
            private: true,
            heat: pai_msgs::HeatLevel::Ok,
        };
        let status = endpoint
            .answer(&bus, &json!({"op":"status"}), Ok(None), &private)
            .unwrap();
        assert_eq!(status["ok"], true);
        let image = json!({"topic":"camera/image","seq":1,"boot":"0123456789abcdef"});
        let pose = json!({"op":"pose","image":image,"client":"demo"});
        assert_eq!(
            endpoint.answer(&bus, &pose, Ok(None), &private).unwrap()["code"],
            "private"
        );
        assert_eq!(
            endpoint
                .answer(
                    &bus,
                    &json!({"op":"faces","image":image}),
                    Ok(None),
                    &private
                )
                .unwrap()["code"],
            "bad_request"
        );
        // The JPEG attached: answered as the socket's line was, its client
        // checked first; an attachment with a reference, or none for a
        // pose, is a bad request.
        let attached = endpoint
            .answer(
                &bus,
                &json!({"op":"pose","client":"demo"}),
                Ok(Some(vec![0xff, 0xd8])),
                &private,
            )
            .unwrap();
        assert_eq!(attached["code"], "private", "{attached}");
        for (body, jpeg) in [
            (json!({"op":"pose","client":"demo"}), None),
            (pose.clone(), Some(vec![0xff, 0xd8])),
            (json!({"op":"status"}), Some(vec![1])),
        ] {
            let answer = endpoint.answer(&bus, &body, Ok(jpeg), &private).unwrap();
            assert_eq!(answer["code"], "bad_request", "{body}: {answer}");
        }
    }

    #[test]
    fn only_the_announced_jpeg_can_be_read() {
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let path = root.path().join("camera.jpg");
        let bus = Bus::new(root.path()).unwrap();
        let mut camera = camera_image::CameraImage::new(&bus, &path).unwrap();
        let mut jpeg = vec![];
        jpeg_encoder::Encoder::new(&mut jpeg, 80)
            .encode(&[90; 16 * 16 * 3], 16, 16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        assert!(camera.frame(&jpeg, pai_bus::monotonic_us(), 1, &|| Some(1)));
        let header = bus.latest(ImageRef::TOPIC).unwrap().unwrap().header;
        let mut r = Reference {
            topic: header.topic,
            boot: header.boot,
            seq: header.seq,
        };
        assert_eq!(read(&bus, &r, &path).unwrap(), jpeg);
        r.seq += 1;
        assert!(read(&bus, &r, &path).is_none());
        r.seq -= 1;
        r.boot.push('0');
        assert!(read(&bus, &r, &path).is_none());
        r.boot.pop();
        r.topic.push('x');
        assert!(read(&bus, &r, &path).is_none());
        r.topic.pop();
        assert!(read(&bus, &r, &root.path().join("other.jpg")).is_none());
        // Another JPEG with identical dimensions, before its announcement.
        let mut other = jpeg.clone();
        other.push(0);
        std::fs::write(&path, other).unwrap();
        assert!(read(&bus, &r, &path).is_none());
        let link = root.path().join("link");
        std::fs::write(&link, jpeg).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(link, &path).unwrap();
        assert!(read(&bus, &r, &path).is_none());
        camera.closed();
        assert!(read(&bus, &r, &path).is_none());
    }

    #[test]
    fn no_inline_media_or_caller_path() {
        let image = json!({"topic":"camera/image","seq":42,"boot":"0123456789abcdef"});
        assert!(serde_json::from_value::<Ask>(json!({"op":"faces","image":image})).is_ok());
        for value in [
            json!({"op":"pose","client":"a","image":image,"jpeg":"abcd"}),
            json!({"op":"status","bytes":[1]}),
            json!({"op":"faces","image":{"topic":"camera/image","seq":1,"boot":"a","path":"/tmp/file"}}),
            json!({"op":"print","image":image}),
        ] {
            assert!(serde_json::from_value::<Ask>(value).is_err());
        }
    }

    /// A service with no model, as `status` needs it.
    fn service(root: &Path) -> Arc<Service> {
        use crate::{
            engine::{Fake, Input},
            model::Store,
            service::Config,
        };
        let fake = Fake::new(
            Input {
                width: 192,
                height: 192,
                planar: false,
                half: false,
                raw: None,
            },
            vec![],
        );
        Service::new(
            Config::new("test", None),
            Box::new(fake),
            Store::new(root.join("models")),
            Box::new(|| panic!("keys")),
            Box::new(|| panic!("channel")),
            Box::new(|_| panic!("job")),
        )
    }

    fn open() -> Conditions {
        Conditions {
            private: false,
            heat: pai_msgs::HeatLevel::Ok,
        }
    }

    /// Whether `name` is served on `bus`: an ask from this test, which no
    /// call allows, reaches a server (refused, or passed over where the
    /// kernel names no caller), never "nobody there".
    fn served(bus: &Bus, name: &str, stem: &str) -> bool {
        let mut client = pai_bus::service::Client::new_private(bus, name, stem, "test").unwrap();
        match client.call(
            "served",
            &json!({"op":"status"}),
            Duration::from_millis(300),
        ) {
            Ok(_) => true,
            Err(error) => error.kind() != io::ErrorKind::NotConnected,
        }
    }

    /// A released build's public `npu/infer` (#10823), as it declares it.
    fn released(bus: &Bus) -> io::Result<Server> {
        Server::bind(
            bus,
            "npu/infer",
            "pai_msgs/NpuInfer",
            "npu",
            &[Writer::new("pai-control.service", "pai")],
        )
    }

    /// A released build's public `npu/infer`, still served or left behind
    /// by one that stopped, never stops this build: `npu/app` is a name of
    /// its own. And after a rollback the released build declares its public
    /// `npu/infer` again, which a private `npu/infer` would have refused
    /// (lamp-9e5f, 17 Dec), while this build's private call still refuses a
    /// public server.
    #[test]
    fn a_released_builds_public_npu_infer_and_this_builds_npu_app_never_meet() {
        for keep in [true, false] {
            let root = tempfile::tempdir_in("/tmp").unwrap();
            let bus = Bus::new(root.path()).unwrap();
            let before = released(&bus).unwrap();
            let before = keep.then_some(before);
            start(
                bus.clone(),
                service(root.path()),
                None,
                None,
                Arc::new(open),
            )
            .unwrap();
            assert!(served(&bus, NpuApp::NAME, NpuApp::STEM), "kept: {keep}");
            drop(before);
        }
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let bus = Bus::new(root.path()).unwrap();
        start(
            bus.clone(),
            service(root.path()),
            None,
            None,
            Arc::new(open),
        )
        .unwrap();
        let after = released(&bus).expect("the released build's npu/infer after a rollback");
        assert!(served(&bus, "npu/infer", "pai_msgs/NpuInfer"));
        assert_eq!(
            Server::bind(&bus, NpuApp::NAME, NpuApp::STEM, "npu", NpuApp::CALLERS)
                .err()
                .map(|error| error.kind()),
            Some(io::ErrorKind::PermissionDenied)
        );
        drop(after);
    }

    /// `npu/look` served on a bus of its own, its receive failing first as
    /// `failures` says, one each read, then the server's own; the time from
    /// its start to the answer of one ask the eyes make at once.
    fn answered_after(failures: &[io::ErrorKind]) -> Duration {
        use std::collections::VecDeque;
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut server = look_server(&bus);
        let eyes = pai_bus::service::Calls::new_private_from_naming(
            &bus,
            NpuLook::NAME,
            NpuLook::STEM,
            "eyes",
            NPU_IN_TESTS,
            Arc::new(move || Box::new(move |_| Some(named("pai-npu.service")))),
        );
        let mut failures: VecDeque<io::ErrorKind> = failures.iter().copied().collect();
        let started = Instant::now();
        std::thread::spawn(move || {
            serve_receiving(
                &mut server,
                move |server, wait| match failures.pop_front() {
                    Some(kind) => Err(kind.into()),
                    None => server.recv(wait),
                },
                |_| (Ok(json!({"ok": true})), None),
            )
        });
        let (answer, _) = eyes
            .call_attached(
                "look",
                &json!({"op":"faces"}),
                None,
                0,
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(answer["ok"], true, "{answer}");
        started.elapsed()
    }

    // In tests the eyes and pai-npu are root's units (`pai` has no uid on a
    // Mac).
    const EYES_IN_TESTS: &[Writer] = &[Writer::new("pai-eyes.service", "root")];
    const NPU_IN_TESTS: &[Writer] = &[Writer::new("pai-npu.service", "root")];

    fn named(unit: &str) -> pai_bus::service::Caller {
        pai_bus::service::Caller {
            pid: 1,
            uid: 0,
            unit: Some(unit.into()),
        }
    }

    /// `npu/look`'s server on `bus`, its asks named as the eyes'.
    fn look_server(bus: &Bus) -> Server {
        Server::bind_private_for_test(
            bus,
            NpuLook::NAME,
            NpuLook::STEM,
            "npu",
            EYES_IN_TESTS,
            named("pai-eyes.service"),
        )
        .unwrap()
    }

    /// A caller's own trouble, as a receive gives it (a refusal's reply to a
    /// reply socket that is full, gone or not its own, whatever the error's
    /// kind), costs the call's thread no wait: the next look is answered at
    /// once. Each failure waited 100 ms before the review of #11196 at
    /// 5076b8e8e6: these nine, 900 ms.
    #[test]
    fn a_callers_trouble_never_holds_up_the_next_look() {
        use io::ErrorKind::*;
        let callers = [
            WouldBlock,
            TimedOut,
            NotConnected,
            ConnectionRefused,
            NotFound,
            BrokenPipe,
            PermissionDenied,
            Other,
            Interrupted,
        ];
        let after = answered_after(&callers);
        assert!(
            after < Duration::from_millis(350),
            "{after:?} for {callers:?}"
        );
    }

    /// A receive that keeps failing, whatever its kind (here `NotFound`, as
    /// the call's own socket gone would give), is read again at once only
    /// [`FREE_FAILURES`] times; after that each read waits [`FAILED_WAIT`],
    /// so the thread never spins (the review of #11196 at 9e0a1fb959: with
    /// no wait for the caller's kinds it read again thousands of times a
    /// second).
    #[test]
    fn a_receive_that_keeps_failing_waits_between_reads_and_never_spins() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut server = look_server(&bus);
        let reads = Arc::new(AtomicUsize::new(0));
        let counted = reads.clone();
        std::thread::spawn(move || {
            serve_receiving(
                &mut server,
                move |_, _| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Err(io::ErrorKind::NotFound.into())
                },
                |_| (Ok(json!({"ok": true})), None),
            )
        });
        std::thread::sleep(Duration::from_millis(600));
        let read = reads.load(Ordering::SeqCst);
        // The free ones at once, then about one each 100 ms: 16 + 6.
        assert!(
            read > FREE_FAILURES as usize && read <= FREE_FAILURES as usize + 10,
            "{read} reads in 600 ms"
        );
    }
}
