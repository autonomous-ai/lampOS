//! `faces` (#8964) with a stand-in NPU: the socket's contract (the ask's
//! line and frame in, the twelve raw tensors out), who may ask, the model's
//! pin, its own heat budget, one frame at a time, and nothing answered
//! while the lamp is private. Without its two flags nothing of it runs.
use lamp_msgs::HeatLevel;
use lamp_npu::{
    engine::{Backend, Fake, Format, Input, LoadError, Net, Quant, Tensor},
    faces::{self, Config, FRAME_BYTES, Faces, Settings},
    service::Conditions,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const OPEN: Conditions = Conditions {
    private: false,
    heat: HeatLevel::Ok,
};

const INPUT: Input = Input {
    width: 320,
    height: 256,
    planar: true,
};

/// YuNet's twelve outputs as the int16 model gives them, in its order (cls,
/// obj, bbox, kps, each at strides 8, 16 and 32): `[1, C, H, W]`, int16
/// dynamic fixed point, each value its index in the tensor.
fn outputs() -> Vec<Tensor> {
    let mut tensors = Vec::new();
    for (channels, fl) in [(1, 15), (1, 15), (4, 13), (10, 12)] {
        for stride in [8usize, 16, 32] {
            let dims = vec![1, channels, 256 / stride, 320 / stride];
            let count: usize = dims.iter().product();
            tensors.push(Tensor {
                dims,
                format: Format::I16,
                quant: Quant::Dfp { pos: fl },
                data: (0..count)
                    .flat_map(|value| (value as i16).to_le_bytes())
                    .collect(),
            });
        }
    }
    tensors
}

/// A model file of its own, and a config pinned to it.
fn model(dir: &Path) -> (PathBuf, Config) {
    let path = dir.join("yunet.nb");
    let bytes = b"a stand-in for the converted model".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let config = Config {
        model_bytes: bytes.len() as u64,
        model_sha256: sha256,
        ..Config::default()
    };
    (path, config)
}

fn fake() -> Fake {
    Fake::new(INPUT, outputs())
}

fn frame() -> Vec<u8> {
    (0..FRAME_BYTES).map(|index| (index % 251) as u8).collect()
}

/// Asks over `socket`: the answer's line and the bytes after it.
fn ask(socket: &Path, line: &Value, frame: &[u8]) -> Option<(Value, Vec<u8>)> {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let _ = writeln!(stream, "{line}").and_then(|()| stream.write_all(frame));
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    if reader.read_line(&mut answer).ok()? == 0 {
        return None;
    }
    let answer: Value = serde_json::from_str(answer.trim_end()).unwrap();
    let mut bytes = Vec::new();
    if answer["ok"] == true {
        bytes.resize(answer["bytes"].as_u64().unwrap() as usize, 0);
        reader.read_exact(&mut bytes).unwrap();
    }
    Some((answer, bytes))
}

/// A served socket in `dir`, with `may` deciding who asks and
/// `conditions` the lamp's.
fn served(
    dir: &Path,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: faces::May,
) -> PathBuf {
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || faces::serve(listener, faces, conditions, may));
    socket
}

fn anyone() -> faces::May {
    Arc::new(|_| true)
}

#[test]
fn without_its_two_flags_nothing_of_faces_runs() {
    assert_eq!(Settings::from_flags(None, None, None), Ok(None));
    assert!(Settings::from_flags(Some("/run/x.sock"), None, None).is_err());
    assert!(Settings::from_flags(None, Some("/opt/m.nb"), None).is_err());
    // The mesh's model alone, or without both of the others, is refused.
    assert!(Settings::from_flags(None, None, Some("/opt/mesh.nb")).is_err());
    assert!(Settings::from_flags(Some("/run/x.sock"), None, Some("/opt/mesh.nb")).is_err());
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), None),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: "/opt/m.nb".into(),
            mesh_model: None,
        }))
    );
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), Some("/opt/mesh.nb")),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: "/opt/m.nb".into(),
            mesh_model: Some("/opt/mesh.nb".into()),
        }))
    );
}

#[test]
fn a_frame_in_gives_the_twelve_raw_tensors_out_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (line, bytes) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "faces");
    let tensors = line["tensors"].as_array().unwrap();
    assert_eq!(tensors.len(), 12);
    let expected = outputs();
    let mut at = 0;
    for (described, tensor) in tensors.iter().zip(&expected) {
        assert_eq!(described["dims"], json!(tensor.dims));
        assert_eq!(described["format"], "i16");
        let Quant::Dfp { pos } = tensor.quant else {
            unreachable!()
        };
        assert_eq!(described["quant"], json!({"dfp": pos}));
        assert_eq!(&bytes[at..at + tensor.data.len()], tensor.data.as_slice());
        at += tensor.data.len();
    }
    assert_eq!(at, bytes.len());
    assert_eq!(line["bytes"], bytes.len());
    // cls, obj at strides 8, 16, 32, then bbox (4 channels), then kps (10).
    let channels: Vec<u64> = tensors
        .iter()
        .map(|tensor| tensor["dims"][1].as_u64().unwrap())
        .collect();
    assert_eq!(channels, [1, 1, 1, 1, 1, 1, 4, 4, 4, 10, 10, 10]);
    assert_eq!(fake.runs.load(Ordering::SeqCst), 1);
    assert_eq!(faces.counts.answered.load(Ordering::SeqCst), 1);
}

#[test]
fn an_ask_of_another_shape_is_refused_unrun() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    for line in [
        json!({"op": "pose", "width": 320, "height": 256, "layout": "bgr_planar", "bytes": FRAME_BYTES}),
        json!({"op": "faces", "width": 640, "height": 480, "layout": "bgr_planar", "bytes": FRAME_BYTES}),
        json!({"op": "faces", "width": 320, "height": 256, "layout": "rgb_planar", "bytes": FRAME_BYTES}),
        json!({"op": "faces", "width": 320, "height": 256, "layout": "bgr_planar", "bytes": 1000}),
    ] {
        let (answer, bytes) = ask(&socket, &line, &[]).unwrap();
        assert_eq!(answer["code"], "bad_request", "{line} gave {answer}");
        assert!(bytes.is_empty());
    }
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn only_the_eyes_may_ask_another_peer_is_closed_unanswered() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = served(
        dir.path(),
        faces.clone(),
        Arc::new(|| OPEN),
        Arc::new(|_| false),
    );
    assert_eq!(ask(&socket, &faces::ask_line(), &frame()), None);
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    assert_eq!(faces.counts.peers_refused.load(Ordering::SeqCst), 1);
    // The real check names the eyes' unit and user, by the kernel: this
    // test process is neither (and off Linux nobody is named).
    let (a, _b) = UnixStream::pair().unwrap();
    let uid = Some(u32::MAX - 1);
    assert!(!faces::eyes_only(uid)(&a));
}

#[test]
fn while_private_nothing_is_run_and_a_run_that_ends_private_is_not_said() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let private = Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    let refused = faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| private)
        .unwrap_err();
    assert_eq!(refused.code, "private");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // Private by the time the run is done: refused, nothing said.
    let calls = Mutex::new(0);
    let turns = || {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        Conditions {
            private: *calls > 1,
            heat: HeatLevel::Ok,
        }
    };
    let refused = faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &turns)
        .unwrap_err();
    assert_eq!(refused.code, "private");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 1);
    // Over the socket too.
    let socket = served(dir.path(), faces, Arc::new(move || private), anyone());
    let (answer, bytes) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(answer["code"], "private");
    assert!(bytes.is_empty());
}

#[test]
fn its_own_heat_budget_ten_four_and_one_a_second() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let faces = Faces::new(config, path, Box::new(fake()));
    let at = Instant::now();
    let heat = |level| {
        move || Conditions {
            private: false,
            heat: level,
        }
    };
    let ask = |when: Instant, level| faces.ask(&faces::ask_line(), &frame(), when, &heat(level));
    assert!(ask(at, HeatLevel::Ok).is_ok());
    let soon = ask(at + Duration::from_millis(50), HeatLevel::Ok).unwrap_err();
    assert_eq!((soon.code, soon.retry_ms), ("rate", Some(50)));
    assert!(ask(at + Duration::from_millis(100), HeatLevel::Ok).is_ok());
    let warm = at + Duration::from_millis(100);
    assert_eq!(
        ask(warm + Duration::from_millis(200), HeatLevel::Warm)
            .unwrap_err()
            .code,
        "rate"
    );
    assert!(ask(warm + Duration::from_millis(250), HeatLevel::Warm).is_ok());
    let hot = warm + Duration::from_millis(250);
    assert_eq!(
        ask(hot + Duration::from_millis(900), HeatLevel::Hot)
            .unwrap_err()
            .code,
        "rate"
    );
    assert!(ask(hot + Duration::from_secs(1), HeatLevel::Hot).is_ok());
}

#[test]
fn one_frame_at_a_time_a_second_ask_meanwhile_is_busy() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let mut slow = fake();
    slow.delay = Duration::from_millis(300);
    let faces = Faces::new(
        Config {
            each: [Duration::ZERO; 3],
            ..config
        },
        path,
        Box::new(slow.clone()),
    );
    faces.preload(Instant::now()).unwrap();
    let started = Arc::new(AtomicBool::new(false));
    let running = {
        let (faces, started) = (faces.clone(), started.clone());
        std::thread::spawn(move || {
            started.store(true, Ordering::SeqCst);
            faces.ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        })
    };
    while !started.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(100));
    let refused = faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "busy");
    assert!(running.join().unwrap().is_ok());
    assert_eq!(slow.runs.load(Ordering::SeqCst), 1);
    // The watchdog's reading: a run past its deadline has hung.
    assert_eq!(faces.hung(Instant::now()), None);
}

#[test]
fn a_model_that_is_not_the_pinned_one_is_never_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    std::fs::write(&path, b"another file of another size").unwrap();
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let refused = faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert!(refused.why.contains("pinned"), "{}", refused.why);
    assert_eq!(fake.loads.load(Ordering::SeqCst), 0);
    // Not tried again before the wait.
    let again = faces
        .ask(
            &faces::ask_line(),
            &frame(),
            Instant::now() + Duration::from_secs(1),
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(again.code, "unavailable");
    // The shipped pin is the int16 model's.
    assert!(
        faces::check_model(
            &dir.path().join("missing.nb"),
            faces::MODEL_BYTES,
            faces::MODEL_SHA256
        )
        .is_err()
    );
    assert_eq!(faces::MODEL_BYTES, 208_480);
}

#[test]
fn a_model_of_another_input_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let rgb = Fake::new(
        Input {
            width: 192,
            height: 192,
            planar: false,
        },
        outputs(),
    );
    let faces = Faces::new(config, path, Box::new(rgb.clone()));
    let refused = faces.preload(Instant::now()).unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert_eq!(rgb.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn a_slow_asker_is_let_go_at_the_deadline_and_the_socket_serves_on() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = dir.path().join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    {
        let faces = faces.clone();
        std::thread::spawn(move || {
            faces::serve_within(
                listener,
                faces,
                Arc::new(|| OPEN),
                anyone(),
                Duration::from_millis(200),
            )
        });
    }
    // Half a frame, then nothing: dropped at the deadline, unrun.
    let mut slow = UnixStream::connect(&socket).unwrap();
    writeln!(slow, "{}", faces::ask_line()).unwrap();
    slow.write_all(&frame()[..1000]).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let (answer, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 1);
    drop(slow);
}

/// The mesh's one output as the int16 model gives it: `[1, 1434, 1, 1]`,
/// fixed point at fl 7, each value its index.
fn mesh_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 1434, 1, 1],
        format: Format::I16,
        quant: Quant::Dfp { pos: 7 },
        data: (0..1434i16).flat_map(|value| value.to_le_bytes()).collect(),
    }]
}

const MESH_INPUT: Input = Input {
    width: 256,
    height: 256,
    planar: false,
};

/// Each model file loads as its own stand-in net.
struct ByPath(Vec<(PathBuf, Fake)>);

impl Backend for ByPath {
    fn load(&self, model: &Path) -> Result<Box<dyn Net>, LoadError> {
        match self.0.iter().find(|(path, _)| path == model) {
            Some((_, fake)) => fake.load(model),
            None => Err(LoadError::Failed(format!(
                "{} is no model here",
                model.display()
            ))),
        }
    }
}

/// Both models with their own pins, stand-ins for both nets.
fn both(dir: &Path, mesh_input: Input) -> (Arc<Faces>, Fake, Fake) {
    let (path, config) = model(dir);
    let mesh_path = dir.join("mesh.nb");
    let bytes = b"a stand-in for the converted face mesh".to_vec();
    std::fs::write(&mesh_path, &bytes).unwrap();
    let config = Config {
        mesh_bytes: bytes.len() as u64,
        mesh_sha256: Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        ..config
    };
    let (detector, mesh) = (fake(), Fake::new(mesh_input, mesh_outputs()));
    let faces = Faces::with_mesh(
        config,
        path.clone(),
        Some(mesh_path.clone()),
        Box::new(ByPath(vec![
            (path, detector.clone()),
            (mesh_path, mesh.clone()),
        ])),
    );
    (faces, detector, mesh)
}

fn crop() -> Vec<u8> {
    (0..faces::MESH_BYTES)
        .map(|index| (index % 253) as u8)
        .collect()
}

#[test]
fn a_mesh_crop_in_gives_its_landmarks_out_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, mesh) = both(dir.path(), MESH_INPUT);
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::mesh_ask_line(),
        json!({"op": "mesh", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
    );
    let (line, bytes) = ask(&socket, &faces::mesh_ask_line(), &crop()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "mesh");
    assert_eq!(
        line["tensors"],
        json!([{"dims": [1, 1434, 1, 1], "format": "i16", "quant": {"dfp": 7}}])
    );
    assert_eq!(bytes, mesh_outputs()[0].data);
    // The detector answers on the same socket, as before.
    let (line, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(line["op"], "faces");
    assert_eq!(
        (
            detector.runs.load(Ordering::SeqCst),
            mesh.runs.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
}

#[test]
fn without_its_model_mesh_is_refused_unrun() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let (answer, bytes) = ask(&socket, &faces::mesh_ask_line(), &[]).unwrap();
    assert_eq!(answer["code"], "bad_request");
    assert!(
        answer["why"].as_str().unwrap().contains("not served here"),
        "{answer}"
    );
    assert!(bytes.is_empty());
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // A mesh ask of another shape, where the mesh is served, is refused too.
    let other = tempfile::tempdir().unwrap();
    let (faces, _, mesh) = both(other.path(), MESH_INPUT);
    let mut line = faces::mesh_ask_line();
    line["layout"] = json!("rgb_planar");
    let refused = faces
        .ask(&line, &crop(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    assert_eq!(mesh.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn the_mesh_has_its_own_heat_budget_twenty_eight_and_two_a_second() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, _) = both(dir.path(), MESH_INPUT);
    let at = Instant::now();
    let heat = |level| {
        move || Conditions {
            private: false,
            heat: level,
        }
    };
    let mesh = |when, level| faces.ask(&faces::mesh_ask_line(), &crop(), when, &heat(level));
    // A detection just before does not use the mesh's budget, nor the reverse.
    assert!(
        faces
            .ask(&faces::ask_line(), &frame(), at, &heat(HeatLevel::Ok))
            .is_ok()
    );
    assert!(mesh(at, HeatLevel::Ok).is_ok());
    assert_eq!(
        mesh(at + Duration::from_millis(40), HeatLevel::Ok)
            .unwrap_err()
            .code,
        "rate"
    );
    assert!(mesh(at + Duration::from_millis(50), HeatLevel::Ok).is_ok());
    let warm = at + Duration::from_millis(50);
    assert_eq!(
        mesh(warm + Duration::from_millis(100), HeatLevel::Warm)
            .unwrap_err()
            .code,
        "rate"
    );
    assert!(mesh(warm + Duration::from_millis(125), HeatLevel::Warm).is_ok());
    let hot = warm + Duration::from_millis(125);
    assert_eq!(
        mesh(hot + Duration::from_millis(400), HeatLevel::Hot)
            .unwrap_err()
            .code,
        "rate"
    );
    assert!(mesh(hot + Duration::from_millis(500), HeatLevel::Hot).is_ok());
}

#[test]
fn the_mesh_is_refused_while_private_and_a_mesh_model_of_another_input_never_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, mesh) = both(dir.path(), MESH_INPUT);
    let private = Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    let refused = faces
        .ask(&faces::mesh_ask_line(), &crop(), Instant::now(), &|| {
            private
        })
        .unwrap_err();
    assert_eq!(refused.code, "private");
    assert_eq!(mesh.runs.load(Ordering::SeqCst), 0);
    let other = tempfile::tempdir().unwrap();
    let (faces, _, mesh) = both(other.path(), INPUT);
    let refused = faces
        .ask(&faces::mesh_ask_line(), &crop(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert_eq!(mesh.runs.load(Ordering::SeqCst), 0);
    // The shipped pin is the hard-calibrated int16 mesh's.
    assert_eq!(faces::MESH_MODEL_BYTES, 2_087_360);
    assert_eq!(faces::MESH_MODEL_FILE, "face_mesh_v2_256_int16_hard.nb");
}
