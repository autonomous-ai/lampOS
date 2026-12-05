//! `faces` (#8964) with a stand-in NPU: the socket's contract (the ask's
//! line and frame in, the twelve raw tensors out), who may ask, the model's
//! pin, its own heat budget, one frame at a time, and nothing answered
//! while the lamp is private. Without its socket, or with the switch off
//! and no model by path, nothing of it runs; from the Store, only the
//! pinned models are fetched and kept.
use lamp_msgs::HeatLevel;
use lamp_npu::{
    engine::{Backend, Fake, Format, Input, LoadError, Net, Quant, Tensor},
    faces::{self, Config, FRAME_BYTES, Faces, Origin, SWITCH, Settings, Wanted},
    model::{self, Source, Store},
    service::Conditions,
};
use lamp_update::fetch::{Channel, Fetch};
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

const ON: Wanted = Wanted {
    faces: true,
    mesh: false,
};
const ON_MESH: Wanted = Wanted {
    faces: true,
    mesh: true,
};

#[test]
fn without_its_socket_or_with_the_switch_off_nothing_of_faces_runs() {
    for wanted in [Wanted::OFF, ON, ON_MESH] {
        assert_eq!(Settings::from_flags(None, None, None, wanted), Ok(None));
        // A model without the socket, or the mesh's without the detector's,
        // is refused.
        assert!(Settings::from_flags(None, Some("/opt/m.nb"), None, wanted).is_err());
        assert!(Settings::from_flags(None, None, Some("/opt/mesh.nb"), wanted).is_err());
        assert!(
            Settings::from_flags(Some("/run/x.sock"), None, Some("/opt/mesh.nb"), wanted).is_err()
        );
    }
    // The product's line, the socket alone: nothing with the switch off.
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, Wanted::OFF),
        Ok(None)
    );
    // With it, the models from the Store; the mesh's only with `,mesh`.
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, ON),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: Origin::Store,
            mesh_model: None,
        }))
    );
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, ON_MESH),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: Origin::Store,
            mesh_model: Some(Origin::Store),
        }))
    );
    // Development: files by path, the flags alone deciding, as before.
    for wanted in [Wanted::OFF, ON, ON_MESH] {
        assert_eq!(
            Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), None, wanted),
            Ok(Some(Settings {
                socket: "/run/x.sock".into(),
                model: Origin::Path("/opt/m.nb".into()),
                mesh_model: None,
            }))
        );
        assert_eq!(
            Settings::from_flags(
                Some("/run/x.sock"),
                Some("/opt/m.nb"),
                Some("/opt/mesh.nb"),
                wanted
            ),
            Ok(Some(Settings {
                socket: "/run/x.sock".into(),
                model: Origin::Path("/opt/m.nb".into()),
                mesh_model: Some(Origin::Path("/opt/mesh.nb".into())),
            }))
        );
    }
}

#[test]
fn the_switch_is_read_as_the_eyes_read_it() {
    // `lamp_eyes::npu::Switch::parse`'s words, value for value.
    for (value, wanted) in [
        (None, Wanted::OFF),
        (Some(""), Wanted::OFF),
        (Some("off"), Wanted::OFF),
        (Some("shadow"), ON),
        (Some("on"), ON),
        (Some("shadow,mesh"), ON_MESH),
        (Some("on,mesh"), ON_MESH),
    ] {
        assert_eq!(Wanted::parse(value), Ok(wanted), "{value:?}");
    }
    for value in [
        "mesh",
        "off,mesh",
        ",mesh",
        "On",
        "on,",
        "on,mesh,mesh",
        "true",
        "1",
    ] {
        let why = Wanted::parse(Some(value)).unwrap_err();
        assert!(why.contains("LAMP_EYES_NPU"), "{why}");
    }
}

/// The product units as this build ships them.
fn product_unit(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../deploy/product/{name}")),
    )
    .unwrap()
}

/// A unit's `ExecStart=` words.
fn exec_start(unit: &str) -> Vec<String> {
    let line = unit
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .unwrap();
    line.split_whitespace().map(str::to_owned).collect()
}

/// The value after `flag` on a unit's line, if the flag is there.
fn flag<'a>(words: &'a [String], flag: &str) -> Option<&'a str> {
    let at = words.iter().position(|word| word == flag)?;
    words.get(at + 1).map(String::as_str)
}

/// An `Environment=` line's value for `name` in a unit, if set.
fn environment(unit: &str, name: &str) -> Option<String> {
    unit.lines().find_map(|line| {
        line.strip_prefix("Environment=")?
            .strip_prefix(&format!("{name}="))
            .map(str::to_owned)
    })
}

#[test]
fn the_product_units_serve_nothing_of_faces_until_the_switch_is_on_in_both() {
    let npu = product_unit("lamp-npu.service");
    let eyes = product_unit("lamp-eyes.service");
    let words = exec_start(&npu);
    // The socket alone, at the eyes' own path; no model by path.
    let socket = flag(&words, "--faces-socket");
    assert_eq!(socket, Some("/run/lampos-npu/faces.sock"));
    assert_eq!(flag(&words, "--faces-model"), None);
    assert_eq!(flag(&words, "--faces-mesh-model"), None);
    // The Store it would fetch from is `pose`'s.
    assert!(flag(&words, "--models-url").is_some());
    // Off in both units: no faces socket, no fetch, no file, and the eyes
    // ask nothing.
    assert_eq!(environment(&npu, SWITCH), None);
    assert_eq!(environment(&eyes, SWITCH), None);
    let unset = Wanted::parse(environment(&npu, SWITCH).as_deref()).unwrap();
    assert_eq!(Settings::from_flags(socket, None, None, unset), Ok(None));
    // Turned on (the same line in both units), both models from the Store.
    let on = Settings::from_flags(socket, None, None, Wanted::parse(Some("on,mesh")).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        (on.model, on.mesh_model),
        (Origin::Store, Some(Origin::Store))
    );
}

#[test]
fn the_eyes_keep_their_cpu_models_and_never_depend_on_lamp_npu() {
    // Everything on the NPU falls back to the CPU (the person's rule,
    // 5 Dec): the eyes' unit keeps its three pinned CPU models, placed by
    // install, whatever the switch, and nothing in it makes the eyes wait
    // for, start with or stop with lamp-npu. A lamp with no NPU, or with
    // lamp-npu stopped or failing, runs the eyes on the CPU.
    let eyes = product_unit("lamp-eyes.service");
    let words = exec_start(&eyes);
    for (flag_name, model) in [
        (
            "--model",
            "/opt/lampOS/eyes/models/face_detection_yunet_2023mar.onnx",
        ),
        (
            "--recogniser",
            "/opt/lampOS/eyes/models/face_recognition_sface_2021dec.onnx",
        ),
        ("--mouth-model", "/opt/lampOS/eyes/models/face_mesh_v2.onnx"),
    ] {
        assert_eq!(flag(&words, flag_name), Some(model), "{flag_name}");
    }
    let models = product_unit("models.json");
    for model in [
        "face_detection_yunet_2023mar.onnx",
        "face_recognition_sface_2021dec.onnx",
        "face_mesh_v2.onnx",
    ] {
        assert!(
            models.contains(&format!("\"/opt/lampOS/eyes/models/{model}\"")),
            "{model} is placed by install"
        );
    }
    for line in eyes.lines().filter(|line| !line.starts_with('#')) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if [
            "Requires",
            "Requisite",
            "BindsTo",
            "PartOf",
            "Upholds",
            "After",
            "Wants",
        ]
        .contains(&key)
        {
            assert!(!value.contains("lamp-npu"), "lamp-eyes.service: {line}");
        }
    }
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

// From the Store (#8964): the eyes' two models come as `pose`'s does, with
// this build's pin on top.

const BASE: &str = "https://store.example/npu";
const HOST: &str = "store.example";

/// The Store: files by URL, and every URL asked.
#[derive(Clone, Default)]
struct Shelf {
    files: Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Shelf {
    fn put(&self, op: &str, name: &str, bytes: &[u8]) {
        self.files.lock().unwrap().insert(
            format!("{BASE}/{op}/{}/{name}", lamp_npu::BOARD),
            bytes.to_vec(),
        );
    }

    /// The Store serves `file` for `op`, signed with `key`.
    fn shelve(&self, key: &str, op: &str, head: &str, name: &str, file: &[u8]) {
        let manifest = model::manifest_for(
            name,
            file,
            "a-test-model-1",
            op,
            head,
            lamp_npu::BOARD,
            "MIT",
        );
        let (bytes, signature) = model::pack(key, &manifest).unwrap();
        self.put(op, model::MANIFEST, &bytes);
        self.put(op, model::SIGNATURE, &signature);
        self.put(op, name, file);
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Channel for Shelf {
    fn fetch(&mut self, url: &str, most: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
        self.asked.lock().unwrap().push(url.to_owned());
        let files = self.files.lock().unwrap();
        let bytes = files.get(url).ok_or(Fetch::Missing)?;
        if bytes.len() as u64 > most {
            return Err(Fetch::Failed("too large".to_owned()));
        }
        out.write_all(bytes).unwrap();
        Ok(bytes.len() as u64)
    }
}

/// A Store key: its private half as `lamp-npu pack` takes it, its public.
fn store_key() -> (String, [u8; 32]) {
    use base64::Engine;
    use ring::signature::KeyPair;
    let document =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let pair = ring::signature::Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap();
    let public: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
    (
        base64::engine::general_purpose::STANDARD.encode(document.as_ref()),
        public,
    )
}

/// The fetches started, run when a test says.
type Jobs = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

fn run(jobs: &Jobs) -> usize {
    let queued: Vec<_> = jobs.lock().unwrap().drain(..).collect();
    let count = queued.len();
    for job in queued {
        job();
    }
    count
}

const DETECTOR_FILE: &[u8] = b"a stand-in for the converted model";
const MESH_FILE: &[u8] = b"a stand-in for the converted face mesh";

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Pinned to the two stand-ins.
fn pinned() -> Config {
    Config {
        model_bytes: DETECTOR_FILE.len() as u64,
        model_sha256: sha256(DETECTOR_FILE),
        mesh_bytes: MESH_FILE.len() as u64,
        mesh_sha256: sha256(MESH_FILE),
        ..Config::default()
    }
}

struct StoreRig {
    faces: Arc<Faces>,
    shelf: Shelf,
    jobs: Jobs,
    detector: Fake,
    mesh: Fake,
}

/// `faces` as the product runs it with `wanted`, its models from `shelf`
/// checked with `keys`, kept under `state`.
fn from_store(state: &Path, shelf: &Shelf, keys: Vec<[u8; 32]>, wanted: Wanted) -> StoreRig {
    let settings = Settings::from_flags(Some("/run/x.sock"), None, None, wanted)
        .unwrap()
        .unwrap();
    let jobs: Jobs = Arc::default();
    let queued = jobs.clone();
    let channel = shelf.clone();
    let models = state.join("models");
    let (detector, mesh) = (fake(), Fake::new(MESH_INPUT, mesh_outputs()));
    let faces = Faces::from_settings(
        pinned(),
        &settings,
        Box::new(ByPath(vec![
            (
                models.join("faces/yunet_2023mar_320x256_int16.nb"),
                detector.clone(),
            ),
            (
                models.join("mesh/face_mesh_v2_256_int16_hard.nb"),
                mesh.clone(),
            ),
        ])),
        Some(faces::FromStore {
            store: Store::new(&models),
            source: Source::new(BASE, HOST).unwrap(),
            board: lamp_npu::BOARD.to_owned(),
            keys: Box::new(move || Ok(keys.clone())),
            channels: Box::new(move || Ok(Box::new(channel.clone()) as Box<dyn Channel + Send>)),
            spawn: Box::new(move |job| queued.lock().unwrap().push(job)),
        }),
    )
    .unwrap();
    StoreRig {
        faces,
        shelf: shelf.clone(),
        jobs,
        detector,
        mesh,
    }
}

fn shelve_both(shelf: &Shelf, key: &str) {
    shelf.shelve(
        key,
        "faces",
        faces::HEAD,
        "yunet_2023mar_320x256_int16.nb",
        DETECTOR_FILE,
    );
    shelf.shelve(
        key,
        "mesh",
        faces::MESH_HEAD,
        "face_mesh_v2_256_int16_hard.nb",
        MESH_FILE,
    );
}

#[test]
fn from_the_store_the_pinned_models_are_fetched_kept_and_served() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    shelve_both(&shelf, &key);
    let rig = from_store(state.path(), &shelf, vec![public], ON_MESH);
    // At start: none kept, so both are fetched, each on its own thread, and
    // an ask meanwhile is `unavailable` with when to ask again (the eyes
    // use the CPU's for it).
    let started = Instant::now();
    assert!(rig.faces.preload(started).is_err());
    let waiting = rig
        .faces
        .ask(&faces::ask_line(), &frame(), started, &|| OPEN)
        .unwrap_err();
    assert_eq!(waiting.code, "unavailable");
    assert!(waiting.why.contains("being fetched"), "{}", waiting.why);
    assert_eq!(waiting.retry_ms, Some(2000));
    assert!(
        rig.shelf.asked().is_empty(),
        "nothing fetched on this thread"
    );
    assert_eq!(run(&rig.jobs), 2);
    // Kept as `pose`'s model is, in its op's folder under the state.
    for (op, name, bytes) in [
        ("faces", "yunet_2023mar_320x256_int16.nb", DETECTOR_FILE),
        ("mesh", "face_mesh_v2_256_int16_hard.nb", MESH_FILE),
    ] {
        let folder = state.path().join("models").join(op);
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), bytes);
        assert!(folder.join(model::MANIFEST).exists());
        assert!(folder.join(model::SIGNATURE).exists());
    }
    // Then served from the kept files, with no fetch again.
    let asked = rig.shelf.asked().len();
    let later = started + Duration::from_secs(3);
    let (line, _) = rig
        .faces
        .ask(&faces::ask_line(), &frame(), later, &|| OPEN)
        .map(|answer| (answer.line, answer.bytes))
        .unwrap();
    assert_eq!(line["ok"], true, "{line}");
    let line = rig
        .faces
        .ask(&faces::mesh_ask_line(), &crop(), later, &|| OPEN)
        .unwrap()
        .line;
    assert_eq!(line["op"], "mesh", "{line}");
    assert_eq!(
        (
            rig.detector.runs.load(Ordering::SeqCst),
            rig.mesh.runs.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
    assert_eq!(rig.shelf.asked().len(), asked);
    assert_eq!(run(&rig.jobs), 0);
    // After a restart the kept models are loaded at start, checked again,
    // with no download.
    let again = from_store(state.path(), &Shelf::default(), vec![public], ON_MESH);
    assert_eq!(again.faces.preload(later), Ok(()));
    assert!(again.shelf.asked().is_empty());
    assert_eq!(run(&again.jobs), 0);
}

#[test]
fn without_mesh_in_the_switch_only_the_detector_is_fetched() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    shelve_both(&shelf, &key);
    let rig = from_store(state.path(), &shelf, vec![public], ON);
    let _ = rig.faces.preload(Instant::now());
    assert_eq!(run(&rig.jobs), 1);
    assert!(rig.shelf.asked().iter().all(|url| url.contains("/faces/")));
    assert!(!state.path().join("models/mesh").exists());
    let refused = rig
        .faces
        .ask(&faces::mesh_ask_line(), &crop(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
}

#[test]
fn a_model_the_store_offers_that_is_not_the_pinned_one_is_never_fetched() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    // A newer conversion, signed, but not the one this build was measured
    // with.
    shelf.shelve(
        &key,
        "faces",
        faces::HEAD,
        "yunet_2023mar_320x256_int16.nb",
        b"a newer conversion",
    );
    let rig = from_store(state.path(), &shelf, vec![public], ON);
    let started = Instant::now();
    let _ = rig.faces.preload(started);
    assert_eq!(run(&rig.jobs), 1);
    // Its manifest and signature read, its file never asked, nothing kept.
    let asked = rig.shelf.asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(
        asked
            .iter()
            .all(|url| url.ends_with(".json") || url.ends_with(".sig"))
    );
    assert!(!state.path().join("models/faces").exists());
    let refused = rig
        .faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert!(refused.why.contains("not fetched"), "{}", refused.why);
    // Tried again only after the wait, which then doubles.
    let soon = rig
        .faces
        .ask(
            &faces::ask_line(),
            &frame(),
            Instant::now() + Duration::from_secs(5),
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(soon.code, "unavailable");
    assert_eq!(run(&rig.jobs), 0);
    let after = Instant::now() + Duration::from_secs(31);
    let _ = rig.faces.ask(&faces::ask_line(), &frame(), after, &|| OPEN);
    assert_eq!(run(&rig.jobs), 1);
    let refused = rig
        .faces
        .ask(
            &faces::ask_line(),
            &frame(),
            Instant::now() + Duration::from_secs(32),
            &|| OPEN,
        )
        .unwrap_err();
    // Past the first wait, the second (60 s) still holds: no fetch started.
    assert!(refused.why.contains("not fetched"), "{refused:?}");
    assert!(refused.retry_ms.unwrap() > 20_000, "{refused:?}");
    assert_eq!(run(&rig.jobs), 0);
    assert_eq!(rig.detector.loads.load(Ordering::SeqCst), 0);
}

#[test]
fn a_model_signed_with_another_key_is_never_kept() {
    let state = tempfile::tempdir().unwrap();
    let (_, public) = store_key();
    let (other, _) = store_key();
    let shelf = Shelf::default();
    shelve_both(&shelf, &other);
    let rig = from_store(state.path(), &shelf, vec![public], ON_MESH);
    let _ = rig.faces.preload(Instant::now());
    assert_eq!(run(&rig.jobs), 2);
    assert!(!state.path().join("models/faces").exists());
    assert!(!state.path().join("models/mesh").exists());
    // The signature is checked before the manifest is read: no file asked.
    assert!(rig.shelf.asked().iter().all(|url| !url.ends_with(".nb")));
    let refused = rig
        .faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
}

#[test]
fn a_kept_model_changed_on_the_disk_is_removed_never_run_and_fetched_again() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    shelve_both(&shelf, &key);
    let rig = from_store(state.path(), &shelf, vec![public], ON);
    let _ = rig.faces.preload(Instant::now());
    assert_eq!(run(&rig.jobs), 1);
    let kept = state
        .path()
        .join("models/faces/yunet_2023mar_320x256_int16.nb");
    std::fs::write(&kept, b"a stand-in for the converted modeL").unwrap();
    // A restart: the kept file fails its check, is removed, and the pinned
    // one is fetched again before anything is loaded.
    let again = from_store(state.path(), &shelf, vec![public], ON);
    assert!(again.faces.preload(Instant::now()).is_err());
    assert!(!kept.exists());
    assert_eq!(again.detector.loads.load(Ordering::SeqCst), 0);
    assert_eq!(run(&again.jobs), 1);
    assert_eq!(std::fs::read(&kept).unwrap(), DETECTOR_FILE);
    let answer = again
        .faces
        .ask(&faces::ask_line(), &frame(), Instant::now(), &|| OPEN)
        .unwrap();
    assert_eq!(answer.line["ok"], true);
}

#[test]
fn models_from_the_store_need_its_source() {
    let settings = Settings::from_flags(Some("/run/x.sock"), None, None, ON)
        .unwrap()
        .unwrap();
    assert!(settings.from_store());
    let refused = Faces::from_settings(Config::default(), &settings, Box::new(fake()), None);
    assert!(refused.is_err());
    // By path, none is needed.
    let by_path = Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), None, ON)
        .unwrap()
        .unwrap();
    assert!(!by_path.from_store());
    assert!(Faces::from_settings(Config::default(), &by_path, Box::new(fake()), None).is_ok());
}

#[test]
fn the_store_manifests_heads_are_read_by_op() {
    assert_eq!(model::heads_for("faces"), ["yunet"]);
    assert_eq!(model::heads_for("mesh"), ["face-mesh-v2"]);
    // The print's, ahead of its op, so its Store files can be made now.
    assert_eq!(model::heads_for("print"), ["sface"]);
    assert_eq!(model::heads_for("pose"), lamp_npu::head::HEADS);
    assert!(model::heads_for("sface").is_empty());
    let manifest = |op: &str, head: &str| {
        model::manifest_for("m.nb", b"bytes", "id-1", op, head, lamp_npu::BOARD, "MIT")
    };
    assert_eq!(
        manifest("faces", "yunet").check("faces", lamp_npu::BOARD),
        Ok(())
    );
    assert_eq!(
        manifest("mesh", "face-mesh-v2").check("mesh", lamp_npu::BOARD),
        Ok(())
    );
    // Another op's head is refused.
    assert!(
        manifest("faces", "movenet")
            .check("faces", lamp_npu::BOARD)
            .is_err()
    );
    assert!(
        manifest("pose", "yunet")
            .check("pose", lamp_npu::BOARD)
            .is_err()
    );
    assert!(
        manifest("mesh", "yunet")
            .check("mesh", lamp_npu::BOARD)
            .is_err()
    );
    assert_eq!(
        manifest("print", "sface").check("print", lamp_npu::BOARD),
        Ok(())
    );
    assert!(
        manifest("print", "yunet")
            .check("print", lamp_npu::BOARD)
            .is_err()
    );
}
