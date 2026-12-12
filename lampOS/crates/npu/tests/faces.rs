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
    looks_first::LooksFirst,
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
    half: false,
    raw: None,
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
    print: false,
    asd: false,
};
const ON_MESH: Wanted = Wanted {
    faces: true,
    mesh: true,
    print: false,
    asd: false,
};
const ON_PRINT: Wanted = Wanted {
    faces: true,
    mesh: false,
    print: true,
    asd: false,
};
const ALL: Wanted = Wanted {
    faces: true,
    mesh: true,
    print: true,
    asd: false,
};

#[test]
fn without_its_socket_or_with_the_switch_off_nothing_of_faces_runs() {
    for wanted in [Wanted::OFF, ON, ON_MESH] {
        assert_eq!(
            Settings::from_flags(None, None, None, None, wanted),
            Ok(None)
        );
        // A model without the socket, or the mesh's without the detector's,
        // is refused.
        assert!(Settings::from_flags(None, Some("/opt/m.nb"), None, None, wanted).is_err());
        assert!(Settings::from_flags(None, None, Some("/opt/mesh.nb"), None, wanted).is_err());
        assert!(
            Settings::from_flags(
                Some("/run/x.sock"),
                None,
                Some("/opt/mesh.nb"),
                None,
                wanted
            )
            .is_err()
        );
    }
    // The product's line, the socket alone: nothing with the switch off.
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, None, Wanted::OFF),
        Ok(None)
    );
    // With it, the models from the Store; the mesh's only with `,mesh`.
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, None, ON),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: Origin::Store,
            mesh_model: None,
            print_model: None,
            asd_models: None,
        }))
    );
    assert_eq!(
        Settings::from_flags(Some("/run/x.sock"), None, None, None, ON_MESH),
        Ok(Some(Settings {
            socket: "/run/x.sock".into(),
            model: Origin::Store,
            mesh_model: Some(Origin::Store),
            print_model: None,
            asd_models: None,
        }))
    );
    // Development: files by path, the flags alone deciding, as before.
    for wanted in [Wanted::OFF, ON, ON_MESH] {
        assert_eq!(
            Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), None, None, wanted),
            Ok(Some(Settings {
                socket: "/run/x.sock".into(),
                model: Origin::Path("/opt/m.nb".into()),
                mesh_model: None,
                print_model: None,
                asd_models: None,
            }))
        );
        assert_eq!(
            Settings::from_flags(
                Some("/run/x.sock"),
                Some("/opt/m.nb"),
                Some("/opt/mesh.nb"),
                None,
                wanted
            ),
            Ok(Some(Settings {
                socket: "/run/x.sock".into(),
                model: Origin::Path("/opt/m.nb".into()),
                mesh_model: Some(Origin::Path("/opt/mesh.nb".into())),
                print_model: None,
                asd_models: None,
            }))
        );
    }
}

#[test]
fn the_print_model_comes_by_path_or_from_the_store_with_print_in_the_switch() {
    let socket = Some("/run/x.sock");
    // From the Store: the print's only with `,print`.
    let store = Settings::from_flags(socket, None, None, None, ALL)
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            store.model.clone(),
            store.mesh_model.clone(),
            store.print_model.clone()
        ),
        (Origin::Store, Some(Origin::Store), Some(Origin::Store))
    );
    assert!(store.from_store());
    let without = Settings::from_flags(socket, None, None, None, ON_MESH)
        .unwrap()
        .unwrap();
    assert_eq!(without.print_model, None);
    // By path, for development: the flag alone decides, the switch not.
    let by_path = Settings::from_flags(
        socket,
        Some("/opt/m.nb"),
        None,
        Some("/opt/print.nb"),
        Wanted::OFF,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        by_path.print_model,
        Some(Origin::Path("/opt/print.nb".into()))
    );
    assert!(!by_path.from_store());
    // The print's model without the detector's, or without the socket: refused.
    assert!(Settings::from_flags(socket, None, None, Some("/opt/print.nb"), ALL).is_err());
    assert!(
        Settings::from_flags(None, Some("/opt/m.nb"), None, Some("/opt/print.nb"), ALL).is_err()
    );
    assert!(Settings::from_flags(None, None, None, Some("/opt/print.nb"), Wanted::OFF).is_err());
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
        (Some("on,print"), ON_PRINT),
        (Some("shadow,print"), ON_PRINT),
        (Some("on,mesh,print"), ALL),
        (Some("on,print=shadow,mesh"), ALL),
        (Some("on,mesh,print=shadow"), ALL),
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
        "print",
        "off,print",
        "on,print,print",
        "on,print,print=shadow",
        "on,print=on",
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
fn the_product_units_turn_the_faces_on_in_both_with_every_model_from_the_store() {
    let npu = product_unit("lamp-npu.service");
    let eyes = product_unit("lamp-eyes.service");
    let words = exec_start(&npu);
    // The socket alone, at the eyes' own path; no model by path.
    let socket = flag(&words, "--faces-socket");
    assert_eq!(socket, Some("/run/lampos-npu/faces.sock"));
    assert_eq!(flag(&words, "--faces-model"), None);
    assert_eq!(flag(&words, "--faces-mesh-model"), None);
    assert_eq!(flag(&words, "--faces-print-model"), None);
    assert_eq!(flag(&words, "--faces-asd-visual-model"), None);
    assert_eq!(flag(&words, "--faces-asd-audio-model"), None);
    // The Store it fetches from is `pose`'s.
    assert!(flag(&words, "--models-url").is_some());
    // On in the product since the switch-on (#9746, #8964), Light-ASD's two
    // encoders with it since the attention switch-on (#9157): the same value
    // in both units, so lamp-npu serves exactly what the eyes ask of it.
    assert_eq!(
        environment(&npu, SWITCH).as_deref(),
        Some("on,mesh,print,asd")
    );
    assert_eq!(environment(&npu, SWITCH), environment(&eyes, SWITCH));
    let wanted = Wanted::parse(environment(&npu, SWITCH).as_deref()).unwrap();
    // The faces, the mesh, the print and Light-ASD's encoders, each from the
    // Store.
    assert_eq!(
        Settings::from_flags(socket, None, None, None, wanted),
        Ok(Some(Settings {
            socket: "/run/lampos-npu/faces.sock".into(),
            model: Origin::Store,
            mesh_model: Some(Origin::Store),
            print_model: Some(Origin::Store),
            asd_models: Some((Origin::Store, Origin::Store)),
        }))
    );
    // Off again (a drop-in's `off`, or the line removed): nothing of faces
    // is served, nothing fetched.
    for off in [None, Some("off")] {
        assert_eq!(
            Settings::from_flags(socket, None, None, None, Wanted::parse(off).unwrap()),
            Ok(None)
        );
    }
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
            half: false,
            raw: None,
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
    half: false,
    raw: None,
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
    let settings = Settings::from_flags(Some("/run/x.sock"), None, None, None, wanted)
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
    let settings = Settings::from_flags(Some("/run/x.sock"), None, None, None, ON)
        .unwrap()
        .unwrap();
    assert!(settings.from_store());
    let refused = Faces::from_settings(Config::default(), &settings, Box::new(fake()), None);
    assert!(refused.is_err());
    // By path, none is needed.
    let by_path = Settings::from_flags(Some("/run/x.sock"), Some("/opt/m.nb"), None, None, ON)
        .unwrap()
        .unwrap();
    assert!(!by_path.from_store());
    assert!(Faces::from_settings(Config::default(), &by_path, Box::new(fake()), None).is_ok());
}

#[test]
fn the_store_manifests_heads_are_read_by_op() {
    assert_eq!(model::heads_for("faces"), ["yunet"]);
    assert_eq!(model::heads_for("mesh"), ["face-mesh-v2"]);
    // The print's (`faces::PRINT_HEAD`).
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

/// SFace's one output as the int16 model gives it: `[1, 128]`, fixed point
/// at fl 12, value `i` being `(i - 64) / 4096`.
fn print_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 128],
        format: Format::I16,
        quant: Quant::Dfp { pos: 12 },
        data: (0..128i16)
            .flat_map(|value| (value - 64).to_le_bytes())
            .collect(),
    }]
}

const PRINT_INPUT: Input = Input {
    width: 112,
    height: 112,
    planar: true,
    half: true,
    raw: None,
};

/// The detector and the print, each with its own pin; stand-ins for both.
fn with_print(dir: &Path, print_input: Input) -> (Arc<Faces>, Fake, PathBuf, Config) {
    let (path, config) = model(dir);
    let print_path = dir.join("print.nb");
    let bytes = b"a stand-in for the converted face print".to_vec();
    std::fs::write(&print_path, &bytes).unwrap();
    let config = Config {
        print_bytes: bytes.len() as u64,
        print_sha256: Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        ..config
    };
    let print = Fake::new(print_input, print_outputs());
    let faces = Faces::with_models(
        config.clone(),
        path.clone(),
        None,
        Some(print_path.clone()),
        Box::new(ByPath(vec![
            (path, fake()),
            (print_path.clone(), print.clone()),
        ])),
    );
    (faces, print, print_path, config)
}

/// An aligned face as the eyes send it: 37,632 f32 values 0..255, planes.
fn aligned() -> Vec<u8> {
    (0..faces::PRINT_VALUES)
        .flat_map(|index| ((index % 2551) as f32 / 10.0).to_le_bytes())
        .collect()
}

#[test]
fn an_aligned_face_in_gives_its_print_out_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, print, _, _) = with_print(dir.path(), PRINT_INPUT);
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::print_ask_line(),
        json!({"op": "print", "width": 112, "height": 112, "layout": "rgb_planar_f32", "bytes": 150_528})
    );
    let (line, bytes) = ask(&socket, &faces::print_ask_line(), &aligned()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "print");
    assert_eq!(
        line["tensors"],
        json!([{"dims": [1, 128], "format": "i16", "quant": {"dfp": 12}}])
    );
    assert_eq!(bytes, print_outputs()[0].data);
    let values = lamp_npu::print_check::values_of(&line, &bytes).unwrap();
    assert_eq!(
        (values[0], values[64], values[127]),
        (-64.0 / 4096.0, 0.0, 63.0 / 4096.0)
    );
    assert_eq!(print.runs.load(Ordering::SeqCst), 1);
}

#[test]
fn an_aligned_face_becomes_the_nearest_half_floats_and_a_value_off_0_to_255_is_refused_unrun() {
    // The model's input, from the eyes' values: each the nearest half.
    let values = [0.0f32, 127.53, 200.07, 254.99, 255.0];
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    let half = faces::half_frame(&bytes).unwrap();
    let back: Vec<f32> = half
        .chunks_exact(2)
        .map(|h| lamp_npu::engine::f16_to_f32(u16::from_le_bytes([h[0], h[1]])))
        .collect();
    assert_eq!(back, [0.0, 127.5, 200.125, 255.0, 255.0]);
    assert_eq!(faces::half_frame(&aligned()).unwrap().len(), 75_264);
    // A bilinear sum's float error past 0 or 255 is clamped, not refused
    // (255.00002 on lamp-6baf); only past PRINT_SLACK is it refused.
    let overshoot: Vec<u8> = [255.00002f32, -0.0001, 255.5, -0.5]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let clamped: Vec<f32> = faces::half_frame(&overshoot)
        .unwrap()
        .chunks_exact(2)
        .map(|h| lamp_npu::engine::f16_to_f32(u16::from_le_bytes([h[0], h[1]])))
        .collect();
    assert_eq!(clamped, [255.0, 0.0, 255.0, 0.0]);
    for wrong in [f32::NAN, -0.51, 255.51, f32::INFINITY] {
        let mut crop = aligned();
        crop[400..404].copy_from_slice(&wrong.to_le_bytes());
        assert!(
            faces::half_frame(&crop).unwrap_err().contains("value 100"),
            "{wrong}"
        );
    }
    assert!(faces::half_frame(&[0; 6]).is_err());
    // Over the socket: refused, never run, and no budget spent on it.
    let dir = tempfile::tempdir().unwrap();
    let (faces, print, _, _) = with_print(dir.path(), PRINT_INPUT);
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let mut crop = aligned();
    crop[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
    let (line, _) = ask(&socket, &faces::print_ask_line(), &crop).unwrap();
    assert_eq!(
        (line["ok"].clone(), line["code"].clone()),
        (json!(false), json!("bad_request"))
    );
    let (line, _) = ask(&socket, &faces::print_ask_line(), &aligned()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(print.runs.load(Ordering::SeqCst), 1);
}

#[test]
fn without_its_model_print_is_refused_unrun_and_a_print_model_of_bytes_never_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::with_mesh(config, path, None, Box::new(fake.clone()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let (line, _) = ask(&socket, &faces::print_ask_line(), &aligned()).unwrap();
    assert_eq!(line["code"], "bad_request");
    assert!(
        line["why"]
            .as_str()
            .unwrap()
            .contains("--faces-print-model"),
        "{line}"
    );
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // A print model that takes bytes, not half floats: never loaded as it.
    let dir = tempfile::tempdir().unwrap();
    let bytes_input = Input {
        half: false,
        raw: None,
        ..PRINT_INPUT
    };
    let (faces, print, _, _) = with_print(dir.path(), bytes_input);
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let (line, _) = ask(&socket, &faces::print_ask_line(), &aligned()).unwrap();
    assert_eq!(line["code"], "unavailable", "{line}");
    assert_eq!(print.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn the_print_has_its_own_heat_budget_four_two_and_one_each_two_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, print, _, config) = with_print(dir.path(), PRINT_INPUT);
    assert_eq!(
        config.print_each,
        [
            Duration::from_millis(250),
            Duration::from_millis(500),
            Duration::from_secs(2)
        ]
    );
    let start = Instant::now();
    let warm = || Conditions {
        private: false,
        heat: HeatLevel::Warm,
    };
    let asked = faces::print_ask_line();
    assert!(faces.ask(&asked, &aligned(), start, &warm).is_ok());
    let soon = faces.ask(
        &asked,
        &aligned(),
        start + Duration::from_millis(400),
        &warm,
    );
    assert_eq!(soon.unwrap_err().code, "rate");
    // The detector's budget is its own: a frame now is answered.
    assert!(
        faces
            .ask(
                &faces::ask_line(),
                &frame(),
                start + Duration::from_millis(400),
                &warm
            )
            .is_ok()
    );
    assert!(
        faces
            .ask(
                &asked,
                &aligned(),
                start + Duration::from_millis(500),
                &warm
            )
            .is_ok()
    );
    assert_eq!(print.runs.load(Ordering::SeqCst), 2);
}

#[test]
fn the_print_is_refused_while_private() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, print, _, _) = with_print(dir.path(), PRINT_INPUT);
    let private = || Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    let refused = faces.ask(
        &faces::print_ask_line(),
        &aligned(),
        Instant::now(),
        &private,
    );
    assert_eq!(refused.unwrap_err().code, "private");
    assert_eq!(print.runs.load(Ordering::SeqCst), 0);
    // Private by the run's end: run, and the print not said.
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let turns = move || {
        let mut calls = counted.lock().unwrap();
        *calls += 1;
        Conditions {
            private: *calls > 1,
            heat: HeatLevel::Ok,
        }
    };
    let refused = faces.ask(&faces::print_ask_line(), &aligned(), Instant::now(), &turns);
    assert_eq!(refused.unwrap_err().code, "private");
    assert_eq!(print.runs.load(Ordering::SeqCst), 1);
}

#[test]
fn print_check_prints_each_kept_face_through_the_same_path_and_writes_each_print() {
    let dir = tempfile::tempdir().unwrap();
    let crops = dir.path().join("crops");
    std::fs::create_dir(&crops).unwrap();
    for name in ["b", "a", "c"] {
        std::fs::write(crops.join(format!("{name}.f32")), aligned()).unwrap();
    }
    let mut bad = aligned();
    bad[0..4].copy_from_slice(&(-1.0f32).to_le_bytes());
    // 255.00002, as `who::align` gives at times: clamped and printed.
    let mut over = aligned();
    over[8..12].copy_from_slice(&255.00002f32.to_le_bytes());
    std::fs::write(crops.join("e.f32"), over).unwrap();
    std::fs::write(crops.join("d.f32"), bad).unwrap();
    std::fs::write(crops.join("notes.txt"), "not a face").unwrap();
    let (_, _, print_path, config) = with_print(dir.path(), PRINT_INPUT);
    let print = Fake::new(PRINT_INPUT, print_outputs());
    let faces = Faces::with_models(
        lamp_npu::faces::Config {
            print_each: [Duration::ZERO; 3],
            ..config
        },
        PathBuf::new(),
        None,
        Some(print_path.clone()),
        Box::new(ByPath(vec![(print_path, print.clone())])),
    );
    assert_eq!(
        lamp_npu::print_check::config().print_each,
        [Duration::ZERO; 3]
    );
    let out = dir.path().join("out");
    let summary = lamp_npu::print_check::run(&faces, &crops, &out).unwrap();
    assert_eq!(summary.printed, 4);
    assert_eq!(summary.refused.len(), 1);
    assert_eq!(summary.refused[0].0, "d");
    assert!(
        summary.refused[0].1.contains("bad_request"),
        "{:?}",
        summary.refused
    );
    let written = std::fs::read(out.join("a.print")).unwrap();
    let values: Vec<f32> = written
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]]))
        .collect();
    assert_eq!(values.len(), 128);
    assert_eq!(values[1], -63.0 / 4096.0);
    assert!(!out.join("d.print").exists());
    let tsv = std::fs::read_to_string(out.join("prints.tsv")).unwrap();
    assert_eq!(tsv.lines().count(), 6, "{tsv}");
    assert!(
        std::fs::read_to_string(out.join("summary.txt"))
            .unwrap()
            .starts_with("4 printed, 1 refused")
    );
    assert_eq!(print.runs.load(Ordering::SeqCst), 4);
}

// Light-ASD's two encoders on the same socket (#9157).

/// A stand-in net that keeps the bytes each run was given.
struct Recording {
    input: Input,
    outputs: Vec<Tensor>,
    given: Given,
}

impl Net for Recording {
    fn input(&self) -> Input {
        self.input
    }

    fn run(&mut self, bytes: &[u8]) -> Result<(Vec<Tensor>, lamp_npu::engine::RunMs), String> {
        if bytes.len() != self.input.bytes() {
            return Err(format!("{} bytes, not {}", bytes.len(), self.input.bytes()));
        }
        self.given.lock().unwrap().push(bytes.to_vec());
        Ok((self.outputs.clone(), lamp_npu::engine::RunMs::default()))
    }
}

/// The bytes each run of a recording stand-in was given.
type Given = Arc<Mutex<Vec<Vec<u8>>>>;

/// Loads each named file as its recording stand-in; any other file fails.
struct Recorders(Vec<(PathBuf, Input, Vec<Tensor>, Given)>);

impl Backend for Recorders {
    fn load(&self, model: &Path) -> Result<Box<dyn Net>, LoadError> {
        match self.0.iter().find(|(path, ..)| path == model) {
            Some((_, input, outputs, given)) => Ok(Box::new(Recording {
                input: *input,
                outputs: outputs.clone(),
                given: given.clone(),
            })),
            None => Fake::new(INPUT, outputs()).load(model),
        }
    }
}

const ASD_VISUAL_INPUT: Input = Input::raw(faces::ASD_VISUAL_VALUES, faces::ASD_VISUAL_POS);
const ASD_AUDIO_INPUT: Input = Input::raw(faces::ASD_AUDIO_VALUES, faces::ASD_AUDIO_POS);

/// The visual encoder's output as the int16 model gives it: `[1, 25, 128]`
/// at fl 11, each value its index less 1600.
fn asd_visual_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 25, 128],
        format: Format::I16,
        quant: Quant::Dfp { pos: 11 },
        data: (0..3200i16)
            .flat_map(|value| (value - 1600).to_le_bytes())
            .collect(),
    }]
}

/// The audio encoder's output as the model gives it: `[1, 25, 128]` half
/// floats, each value its index over 64.
fn asd_audio_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 25, 128],
        format: Format::F16,
        quant: Quant::None,
        data: (0..3200)
            .flat_map(|value| lamp_npu::engine::f16_bits(value as f32 / 64.0).to_le_bytes())
            .collect(),
    }]
}

struct AsdRig {
    faces: Arc<Faces>,
    visual_given: Given,
    audio_given: Given,
}

/// The detector and Light-ASD's two encoders by path, each with its pin.
fn with_asd(dir: &Path, visual_input: Input, config: impl FnOnce(Config) -> Config) -> AsdRig {
    let (path, base) = model(dir);
    let visual = dir.join("asd_visual.nb");
    let audio = dir.join("asd_audio.nb");
    let (visual_bytes, audio_bytes) = (
        b"a stand-in for Light-ASD's visual encoder".to_vec(),
        b"a stand-in for Light-ASD's audio encoder".to_vec(),
    );
    std::fs::write(&visual, &visual_bytes).unwrap();
    std::fs::write(&audio, &audio_bytes).unwrap();
    let pinned = Config {
        asd_visual_bytes: visual_bytes.len() as u64,
        asd_visual_sha256: sha256(&visual_bytes),
        asd_audio_bytes: audio_bytes.len() as u64,
        asd_audio_sha256: sha256(&audio_bytes),
        ..base
    };
    let (visual_given, audio_given) = (Arc::default(), Arc::default());
    let faces = Faces::with_asd(
        config(pinned),
        path,
        Some((visual.clone(), audio.clone())),
        Box::new(Recorders(vec![
            (
                visual,
                visual_input,
                asd_visual_outputs(),
                Arc::clone(&visual_given),
            ),
            (
                audio,
                ASD_AUDIO_INPUT,
                asd_audio_outputs(),
                Arc::clone(&audio_given),
            ),
        ])),
    );
    AsdRig {
        faces,
        visual_given,
        audio_given,
    }
}

/// One second of a face's crops as the eyes send them: 25 x 112 x 112
/// normalised f32 values, within Light-ASD's range.
fn asd_crops() -> Vec<u8> {
    (0..faces::ASD_VISUAL_VALUES)
        .flat_map(|index| ((index % 501) as f32 / 100.0 - 2.4).to_le_bytes())
        .collect()
}

/// One second's MFCCs: 13 x 100 f32.
fn asd_mfcc() -> Vec<u8> {
    (0..faces::ASD_AUDIO_VALUES)
        .flat_map(|index| ((index % 173) as f32 - 90.0).to_le_bytes())
        .collect()
}

fn f32s(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn i16s(bytes: &[u8]) -> Vec<i16> {
    bytes
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect()
}

#[test]
fn a_seconds_crops_in_give_its_visual_features_out_as_f32_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| config);
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::asd_visual_ask_line(),
        json!({"op": "asd_visual", "frames": 25, "width": 112, "height": 112, "layout": "gray_f32", "bytes": 1_254_400})
    );
    let crops = asd_crops();
    let (line, bytes) = ask(&socket, &faces::asd_visual_ask_line(), &crops).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "asd_visual");
    assert_eq!(line["shape"], json!([25, 128]));
    assert_eq!(line["bytes"], 12_800);
    // The features: the model's int16 at fl 11, read back as f32.
    let features = f32s(&bytes);
    assert_eq!(features.len(), 3200);
    assert_eq!(
        (features[0], features[1600], features[3199]),
        (-1600.0 / 2048.0, 0.0, 1599.0 / 2048.0)
    );
    // The model got the crops as int16 at fl 13, rounded.
    let given = rig.visual_given.lock().unwrap();
    assert_eq!(given.len(), 1);
    let quantised = i16s(&given[0]);
    assert_eq!(quantised.len(), faces::ASD_VISUAL_VALUES);
    for (index, value) in f32s(&crops).iter().enumerate().step_by(997) {
        assert_eq!(quantised[index], (value * 8192.0).round() as i16, "{index}");
    }
}

#[test]
fn a_seconds_mfccs_in_give_its_audio_features_out_as_f32_from_the_models_halves() {
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| config);
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::asd_audio_ask_line(),
        json!({"op": "asd_audio", "mfcc": 13, "frames": 100, "layout": "f32", "bytes": 5200})
    );
    let mfcc = asd_mfcc();
    let (line, bytes) = ask(&socket, &faces::asd_audio_ask_line(), &mfcc).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(
        (line["op"].clone(), line["shape"].clone()),
        (json!("asd_audio"), json!([25, 128]))
    );
    let features = f32s(&bytes);
    assert_eq!((features[0], features[64]), (0.0, 1.0));
    // A value a half can't hold comes back as the model's half, read exactly.
    let half = |value: f32| lamp_npu::engine::f16_to_f32(lamp_npu::engine::f16_bits(value));
    assert_eq!(features[3199], half(3199.0 / 64.0));
    // MFCCs as int16 at fl 8.
    let quantised = i16s(&rig.audio_given.lock().unwrap()[0]);
    assert_eq!(quantised.len(), 1300);
    for (index, value) in f32s(&mfcc).iter().enumerate() {
        assert_eq!(quantised[index], (value * 256.0).round() as i16, "{index}");
    }
}

#[test]
fn values_become_int16_fixed_point_rounded_and_clamped_and_a_value_not_a_number_is_refused() {
    let bytes =
        |values: &[f32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
    // Round trips within half a step: fl 13, 1/8192.
    let values = [0.0f32, 1.0, -2.4418, 3.4591, 0.000_06, -0.000_06];
    let back: Vec<f32> = i16s(&faces::dfp16_frame(&bytes(&values), 13).unwrap())
        .iter()
        .map(|&q| f32::from(q) / 8192.0)
        .collect();
    for (value, back) in values.iter().zip(&back) {
        assert!((value - back).abs() <= 0.5 / 8192.0, "{value} {back}");
    }
    // Past int16 at that point: clamped, as the converter's simulation does.
    assert_eq!(
        i16s(&faces::dfp16_frame(&bytes(&[5.0, -5.0, 1e9]), 13).unwrap()),
        [i16::MAX, i16::MIN, i16::MAX]
    );
    // fl 8: MFCCs from -100 to 73.
    assert_eq!(
        i16s(&faces::dfp16_frame(&bytes(&[-100.43, 73.05, 0.5]), 8).unwrap()),
        [-25_710, 18_701, 128]
    );
    for refused in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(faces::dfp16_frame(&bytes(&[1.0, refused]), 13).is_err());
    }
    assert!(faces::dfp16_frame(&[0, 0, 0], 13).is_err());
}

#[test]
fn an_asd_ask_of_other_bytes_or_frames_is_refused_unrun_and_a_value_not_a_number_too() {
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| config);
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    let mut wrong_bytes = faces::asd_visual_ask_line();
    wrong_bytes["bytes"] = json!(1000);
    let mut wrong_frames = faces::asd_visual_ask_line();
    wrong_frames["frames"] = json!(24);
    let mut wrong_mfcc = faces::asd_audio_ask_line();
    wrong_mfcc["mfcc"] = json!(40);
    for line in [wrong_bytes, wrong_frames, wrong_mfcc] {
        let (answer, _) = ask(&socket, &line, &[]).unwrap();
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(answer["code"], "bad_request", "{answer}");
    }
    let mut mfcc = asd_mfcc();
    mfcc[40..44].copy_from_slice(&f32::NAN.to_le_bytes());
    let (answer, _) = ask(&socket, &faces::asd_audio_ask_line(), &mfcc).unwrap();
    assert_eq!(answer["code"], "bad_request", "{answer}");
    assert!(rig.visual_given.lock().unwrap().is_empty());
    assert!(rig.audio_given.lock().unwrap().is_empty());
}

#[test]
fn without_its_models_asd_is_refused_unrun_and_one_of_another_input_never_runs() {
    // Not served: no ,asd and no paths.
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let faces = Faces::with_asd(config, path, None, Box::new(fake()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let (answer, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(answer["code"], "bad_request", "{answer}");
    assert!(answer["why"].as_str().unwrap().contains(",asd"), "{answer}");
    // A visual model whose input is not the pinned shape's fixed point:
    // never run, `unavailable` while its load is refused.
    let other = tempfile::tempdir().unwrap();
    let rig = with_asd(
        other.path(),
        Input::raw(faces::ASD_VISUAL_VALUES, 12),
        |config| config,
    );
    let socket = served(other.path(), rig.faces, Arc::new(|| OPEN), anyone());
    let (answer, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(answer["retry_ms"].as_u64().is_some(), "{answer}");
    assert!(rig.visual_given.lock().unwrap().is_empty());
}

#[test]
fn asd_is_unavailable_before_its_model_loads_and_refused_while_private() {
    // A pinned model that is not on the disk: unavailable, with when to ask
    // again, and nothing run.
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| config);
    std::fs::remove_file(dir.path().join("asd_audio.nb")).unwrap();
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    let (answer, _) = ask(&socket, &faces::asd_audio_ask_line(), &asd_mfcc()).unwrap();
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(answer["retry_ms"].as_u64().is_some(), "{answer}");
    // While the lamp is private: refused, nothing run.
    let private = tempfile::tempdir().unwrap();
    let rig = with_asd(private.path(), ASD_VISUAL_INPUT, |config| config);
    let socket = served(
        private.path(),
        rig.faces,
        Arc::new(|| Conditions {
            private: true,
            heat: HeatLevel::Ok,
        }),
        anyone(),
    );
    let (answer, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(answer["code"], "private", "{answer}");
    assert!(rig.visual_given.lock().unwrap().is_empty());
}

#[test]
fn asd_has_its_own_heat_budget_and_each_encoder_its_own_clock() {
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| Config {
        asd_each: [Duration::from_secs(60); 3],
        ..config
    });
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    let (first, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(first["ok"], true, "{first}");
    // Two faces' visual asks fit one window; a third is `rate`.
    let (second, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(second["ok"], true, "{second}");
    let (third, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(third["code"], "rate", "{third}");
    // The audio encoder's clock is its own.
    let (audio, _) = ask(&socket, &faces::asd_audio_ask_line(), &asd_mfcc()).unwrap();
    assert_eq!(audio["ok"], true, "{audio}");
    assert_eq!(rig.visual_given.lock().unwrap().len(), 2);
}

#[test]
fn asd_comes_by_both_paths_or_from_the_store_with_asd_in_the_switch() {
    let socket = Some("/run/x.sock");
    let with_asd = Wanted { asd: true, ..ALL };
    assert_eq!(Wanted::parse(Some("on,mesh,print,asd")), Ok(with_asd));
    assert_eq!(
        Wanted::parse(Some("on,asd")),
        Ok(Wanted { asd: true, ..ON })
    );
    for refused in ["asd", "off,asd", "on,asd,asd", "on,asd=on"] {
        assert!(Wanted::parse(Some(refused)).is_err(), "{refused}");
    }
    let store = Settings::from_flags(socket, None, None, None, with_asd)
        .unwrap()
        .unwrap();
    assert_eq!(store.asd_models, Some((Origin::Store, Origin::Store)));
    assert!(store.from_store());
    let without = Settings::from_flags(socket, None, None, None, ALL)
        .unwrap()
        .unwrap();
    assert_eq!(without.asd_models, None);
    // By path: both, beside the detector's own path.
    let by_path = Settings::with_asd_paths(
        Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap(),
        Some("/opt/v.nb"),
        Some("/opt/a.nb"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        by_path.asd_models,
        Some((
            Origin::Path("/opt/v.nb".into()),
            Origin::Path("/opt/a.nb".into())
        ))
    );
    assert!(!by_path.from_store());
    // One without the other, or without the detector's path: refused.
    let dev = || Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap();
    assert!(Settings::with_asd_paths(dev(), Some("/opt/v.nb"), None).is_err());
    assert!(Settings::with_asd_paths(dev(), None, Some("/opt/a.nb")).is_err());
    let product = Settings::from_flags(socket, None, None, None, with_asd).unwrap();
    assert!(Settings::with_asd_paths(product, Some("/opt/v.nb"), Some("/opt/a.nb")).is_err());
    assert!(Settings::with_asd_paths(None, Some("/opt/v.nb"), Some("/opt/a.nb")).is_err());
    // Neither: as they were.
    assert_eq!(Settings::with_asd_paths(dev(), None, None).unwrap(), dev());
    // The Store's heads for the two ops.
    assert_eq!(model::heads_for("asd_visual"), ["light-asd-visual"]);
    assert_eq!(model::heads_for("asd_audio"), ["light-asd-audio"]);
}

#[test]
fn the_pinned_asd_models_are_the_converted_files() {
    // The conversion's own record (training/npu-yunet/asd/, what
    // convert_asd.sh wrote): each pin is its file's size and SHA-256, and
    // each fixed point is the one its network was converted with.
    let record = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../training/npu-yunet/asd");
    let read = |name: &str| std::fs::read_to_string(record.join(name)).unwrap();
    let column = |text: &str, file: &str| -> String {
        text.lines()
            .find(|line| line.trim_end().ends_with(file))
            .and_then(|line| line.split_whitespace().next())
            .unwrap_or_else(|| panic!("{file} not in the record"))
            .to_owned()
    };
    let (sums, sizes) = (read("SHA256SUMS"), read("SIZES"));
    for (file, bytes, sha256) in [
        (
            faces::ASD_VISUAL_MODEL_FILE,
            faces::ASD_VISUAL_MODEL_BYTES,
            faces::ASD_VISUAL_MODEL_SHA256,
        ),
        (
            faces::ASD_AUDIO_MODEL_FILE,
            faces::ASD_AUDIO_MODEL_BYTES,
            faces::ASD_AUDIO_MODEL_SHA256,
        ),
    ] {
        assert_eq!(column(&sums, file), sha256, "{file}");
        assert_eq!(column(&sizes, file), bytes.to_string(), "{file}");
    }
    let fixed_point = |meta: &str, side: &str| -> (Vec<u64>, Option<i64>, String) {
        let meta: Value = serde_json::from_str(&read(meta)).unwrap();
        let tensor = meta[side]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .clone();
        (
            tensor["shape"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d.as_u64().unwrap())
                .collect(),
            tensor["quantize"]["fl"].as_i64(),
            tensor["dtype"].as_str().unwrap_or("").to_owned(),
        )
    };
    let visual = "asd_visual_conv3d_int16.nbg_meta.json";
    let audio = "asd_audio_int16.nbg_meta.json";
    assert_eq!(
        fixed_point(visual, "Inputs"),
        (vec![1, 1, 25, 112, 112], Some(13), String::new())
    );
    // The output's fixed point is read from the model at each run (`Tensor::at`),
    // so only the record pins it: fl 10 for the AMI fine-tune (fl 11 before).
    assert_eq!(fixed_point(visual, "Outputs").1, Some(10));
    assert_eq!(
        fixed_point(audio, "Inputs"),
        (vec![1, 1, 13, 100], Some(8), String::new())
    );
    assert_eq!(fixed_point(audio, "Outputs").2, "float16");
    assert_eq!(
        (faces::ASD_VISUAL_POS, faces::ASD_AUDIO_POS),
        (13, 8),
        "the ops' fixed points are the conversion's"
    );
    assert_eq!(
        (
            faces::ASD_VISUAL.input.bytes(),
            faces::ASD_AUDIO.input.bytes()
        ),
        (2 * 25 * 112 * 112, 2 * 13 * 100)
    );
}

/// The detector and Light-ASD's encoders, by path, as stand-ins: the visual
/// one taking `visual_delay` a run.
fn with_slow_asd(dir: &Path, visual_delay: Duration) -> (Arc<Faces>, Fake, Fake) {
    with_slow_asd_and(dir, visual_delay, |config| config)
}

/// [`with_slow_asd`], its config as `config` makes it.
fn with_slow_asd_and(
    dir: &Path,
    visual_delay: Duration,
    config: impl FnOnce(Config) -> Config,
) -> (Arc<Faces>, Fake, Fake) {
    let (path, base) = model(dir);
    let visual = dir.join("asd_visual.nb");
    let audio = dir.join("asd_audio.nb");
    let (visual_bytes, audio_bytes) = (
        b"a slow visual encoder".to_vec(),
        b"an audio encoder".to_vec(),
    );
    std::fs::write(&visual, &visual_bytes).unwrap();
    std::fs::write(&audio, &audio_bytes).unwrap();
    let config_of = config;
    let config = Config {
        asd_visual_bytes: visual_bytes.len() as u64,
        asd_visual_sha256: sha256(&visual_bytes),
        asd_audio_bytes: audio_bytes.len() as u64,
        asd_audio_sha256: sha256(&audio_bytes),
        ..base
    };
    let mut slow = Fake::new(ASD_VISUAL_INPUT, asd_visual_outputs());
    slow.delay = visual_delay;
    let detector = fake();
    let faces = Faces::with_asd(
        config_of(config),
        path.clone(),
        Some((visual.clone(), audio.clone())),
        Box::new(ByPath(vec![
            (path, detector.clone()),
            (visual, slow.clone()),
            (audio, Fake::new(ASD_AUDIO_INPUT, asd_audio_outputs())),
        ])),
    );
    (faces, detector, slow)
}

#[test]
fn a_look_is_never_queued_behind_the_visual_encoder_it_is_answered_busy_at_once() {
    // The NPU runs one network at a time: while a 0.3 s visual run holds
    // it, a look is told `busy` at once (the eyes take the CPU for that
    // look, never against their breaker), and runs again once it is free.
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, slow) = with_slow_asd(dir.path(), Duration::from_millis(300));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let asd_socket = socket.clone();
    let visual = std::thread::spawn(move || {
        ask(&asd_socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap()
    });
    // Wait until the visual run holds the NPU.
    let started = Instant::now();
    while slow.runs.load(Ordering::SeqCst) == 0 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let asked = Instant::now();
    let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    let took = asked.elapsed();
    assert_eq!(look["code"], "busy", "{look}");
    assert!(
        look["why"].as_str().unwrap().contains("Light-ASD"),
        "{look}"
    );
    assert_eq!(look["retry_ms"], 50, "{look}");
    assert!(took < Duration::from_millis(150), "a look waited {took:?}");
    assert_eq!(detector.runs.load(Ordering::SeqCst), 0);
    let (visual, bytes) = visual.join().unwrap();
    assert_eq!(visual["ok"], true, "{visual}");
    assert_eq!(bytes.len(), 12_800);
    // Free again: the look runs on the NPU.
    let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(look["ok"], true, "{look}");
    assert_eq!(detector.runs.load(Ordering::SeqCst), 1);
}

// Looks first (`LAMP_NPU_LOOKS_FIRST`, #9157): the looks go first, an
// encoder runs between them.

/// Looks first with `looks`, and no heat budget in the way.
fn looks_first(looks: LooksFirst) -> impl FnOnce(Config) -> Config {
    move |config| Config {
        each: [Duration::ZERO; 3],
        asd_each: [Duration::ZERO; 3],
        looks_first: Some(looks),
        ..config
    }
}

/// Asks for one visual read on its own thread: its answer, and how long
/// it took.
fn visual_on_its_own(socket: &Path) -> std::thread::JoinHandle<(Value, Duration)> {
    let socket = socket.to_owned();
    std::thread::spawn(move || {
        let asked = Instant::now();
        let (answer, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
        (answer, asked.elapsed())
    })
}

/// Waits until `net` has started `runs` runs.
fn until_runs(net: &Fake, runs: usize) {
    let started = Instant::now();
    while net.runs.load(Ordering::SeqCst) < runs && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(net.runs.load(Ordering::SeqCst) >= runs, "no run {runs}");
}

#[test]
fn with_looks_first_off_a_look_is_busy_at_once_and_an_encoder_never_waits_for_a_look() {
    // The switch off: nothing changes. An encoder asked right after a look
    // runs at once, and a look during its run is `busy` at once.
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, slow) =
        with_slow_asd_and(dir.path(), Duration::from_millis(150), |config| Config {
            each: [Duration::ZERO; 3],
            asd_each: [Duration::ZERO; 3],
            ..config
        });
    assert_eq!(faces.looks_first_line(), None);
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    // A look that says when the next is due is read past: answered as any,
    // and the answer says no looks first.
    let (look, _) = ask(&socket, &faces::ask_line_next(240), &frame()).unwrap();
    assert_eq!(look["ok"], true, "{look}");
    assert!(look.get(faces::LOOKS_FIRST).is_none(), "{look}");
    // The models loaded first, so no load is timed.
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    for _ in 0..3 {
        let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        assert_eq!(look["ok"], true, "{look}");
        let visual = visual_on_its_own(&socket);
        until_runs(&slow, slow.runs.load(Ordering::SeqCst) + 1);
        let asked = Instant::now();
        let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        assert_eq!(look["code"], "busy", "{look}");
        assert!(
            look["why"].as_str().unwrap().contains("never queued"),
            "{look}"
        );
        assert!(asked.elapsed() < Duration::from_millis(100));
        let (visual, took) = visual.join().unwrap();
        assert_eq!(visual["ok"], true, "{visual}");
        // The run alone, never a look's wait or burst before it.
        assert!(took < Duration::from_millis(400), "{took:?}");
    }
    assert_eq!(detector.runs.load(Ordering::SeqCst), 4);
    assert_eq!(faces.looks_first_line(), None);
}

#[test]
fn with_looks_first_eyes_that_say_no_due_get_what_off_gives() {
    // An eyes build that says no `next_ms` with its looks: an encoder runs
    // as it comes, right after a look, and a look during its run is `busy`
    // at once, as with the switch off.
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, slow) = with_slow_asd_and(
        dir.path(),
        Duration::from_millis(150),
        looks_first(LooksFirst::default()),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    for _ in 0..3 {
        let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        assert_eq!(look["ok"], true, "{look}");
        let visual = visual_on_its_own(&socket);
        until_runs(&slow, slow.runs.load(Ordering::SeqCst) + 1);
        let asked = Instant::now();
        let (look, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        assert_eq!(look["code"], "busy", "{look}");
        assert!(
            look["why"].as_str().unwrap().contains("never queued"),
            "{look}"
        );
        assert!(asked.elapsed() < Duration::from_millis(100));
        let (visual, took) = visual.join().unwrap();
        assert_eq!(visual["ok"], true, "{visual}");
        // No burst or look waited for before it.
        assert!(took < Duration::from_millis(400), "{took:?}");
    }
    assert_eq!(detector.runs.load(Ordering::SeqCst), 3);
}

#[test]
fn with_looks_first_a_look_waits_for_a_run_that_ends_within_its_hold_and_runs_on_the_npu() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, slow) = with_slow_asd_and(
        dir.path(),
        Duration::from_millis(60),
        looks_first(LooksFirst::default()),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    // No look yet: a run goes as it comes, and times the encoder (60 ms).
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    // A look whose next is due in a second: the run fits after its burst.
    // The answer says looks first, so the eyes keep the due they said.
    let (look, _) = ask(&socket, &faces::ask_line_next(1000), &frame()).unwrap();
    assert_eq!(look["ok"], true, "{look}");
    assert_eq!(look[faces::LOOKS_FIRST], true, "{look}");
    let visual = visual_on_its_own(&socket);
    until_runs(&slow, 2);
    // A look sooner than it said (as the eyes never ask): held for the
    // rest of the run, within the eyes' 150 ms.
    let asked = Instant::now();
    let (look, bytes) = ask(&socket, &faces::ask_line_next(1000), &frame()).unwrap();
    let took = asked.elapsed();
    assert_eq!(look["ok"], true, "{look}");
    assert!(!bytes.is_empty());
    assert_eq!(detector.runs.load(Ordering::SeqCst), 2);
    assert!(took < Duration::from_millis(150), "a look took {took:?}");
    let (visual, took) = visual.join().unwrap();
    assert_eq!(visual["ok"], true, "{visual}");
    // It waited for the look's burst (120 ms) first.
    assert!(took >= Duration::from_millis(100), "{took:?}");
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 1 held behind"), "{line}");
    assert!(line.contains(" 0 told busy behind it"), "{line}");
    assert!(line.contains(" 1 waited for the looks"), "{line}");
    // Counted again from nothing after each line.
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 0 looks' asks, 0 held"), "{line}");
}

#[test]
fn with_looks_first_a_look_behind_a_run_past_its_hold_is_busy_at_once() {
    // A visual run's first is expected to take 400 ms: a look that finds
    // it running would wait past its 100 ms hold, so it is `busy` at once.
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, slow) = with_slow_asd_and(
        dir.path(),
        Duration::from_millis(300),
        looks_first(LooksFirst::default()),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (look, _) = ask(&socket, &faces::ask_line_next(1000), &frame()).unwrap();
    assert_eq!(look["ok"], true, "{look}");
    let visual = visual_on_its_own(&socket);
    until_runs(&slow, 1);
    let asked = Instant::now();
    let (look, _) = ask(&socket, &faces::ask_line_next(1000), &frame()).unwrap();
    assert_eq!(look["code"], "busy", "{look}");
    assert!(look["why"].as_str().unwrap().contains("hold"), "{look}");
    assert_eq!(look["retry_ms"], 50, "{look}");
    assert!(asked.elapsed() < Duration::from_millis(100));
    assert_eq!(detector.runs.load(Ordering::SeqCst), 1);
    assert_eq!(visual.join().unwrap().0["ok"], true);
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 1 told busy behind it"), "{line}");
}

/// Looks every `every` on their own thread until `stop`, each saying the
/// next is due `every` on: each answer.
fn looking(
    socket: &Path,
    every: Duration,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<Value>> {
    let socket = socket.to_owned();
    std::thread::spawn(move || {
        let mut answers = Vec::new();
        let mut at = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            at += every;
            let next_ms = at.saturating_duration_since(Instant::now()).as_millis() as u64;
            answers.push(
                ask(&socket, &faces::ask_line_next(next_ms), &frame())
                    .unwrap()
                    .0,
            );
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
        }
        answers
    })
}

#[test]
fn with_looks_first_an_encoder_runs_between_the_looks_and_every_look_stays_on_the_npu() {
    // Looks each 120 ms, a 40 ms visual run: it starts after a look and its
    // burst, between two looks, and no look is ever told `busy`.
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, _) = with_slow_asd_and(
        dir.path(),
        Duration::from_millis(40),
        looks_first(LooksFirst {
            hold: Duration::from_millis(60),
            burst: Duration::from_millis(20),
            ..LooksFirst::default()
        }),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    let stop = Arc::new(AtomicBool::new(false));
    let looks = looking(&socket, Duration::from_millis(120), stop.clone());
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..6 {
        let (visual, took) = visual_on_its_own(&socket).join().unwrap();
        assert_eq!(visual["ok"], true, "{visual}");
        assert!(took < Duration::from_millis(900), "{took:?}");
    }
    stop.store(true, Ordering::SeqCst);
    let looks = looks.join().unwrap();
    assert!(looks.len() >= 5, "{}", looks.len());
    for look in &looks {
        assert_eq!(look["ok"], true, "{look}");
    }
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 0 told busy behind it"), "{line}");
    assert!(line.contains(" 0 told busy for them"), "{line}");
}

#[test]
fn with_looks_first_an_encoder_that_never_fits_between_the_looks_is_busy_in_time() {
    // Looks each 100 ms and a 150 ms visual run with a 30 ms hold: it never
    // fits, waits for the looks while it can and is `busy` before the
    // eyes' wait for it ends; every look stays on the NPU. Once the looks
    // stop, it runs.
    let dir = tempfile::tempdir().unwrap();
    let lines = LooksFirst {
        hold: Duration::from_millis(30),
        burst: Duration::from_millis(20),
        stopped: Duration::from_millis(300),
        asd_wait: Duration::from_millis(700),
        asd_margin: Duration::from_millis(50),
        ..LooksFirst::default()
    };
    let (faces, _, _) =
        with_slow_asd_and(dir.path(), Duration::from_millis(150), looks_first(lines));
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    let stop = Arc::new(AtomicBool::new(false));
    let looks = looking(&socket, Duration::from_millis(100), stop.clone());
    std::thread::sleep(Duration::from_millis(250));
    let (visual, took) = visual_on_its_own(&socket).join().unwrap();
    assert_eq!(visual["code"], "busy", "{visual}");
    assert!(
        visual["why"].as_str().unwrap().contains("looks"),
        "{visual}"
    );
    // Once the next look would come past 700 - 150 - 50 = 500 ms from its
    // arrival: after waiting for the looks before, inside the eyes' 700 ms.
    assert!(took >= Duration::from_millis(250), "{took:?}");
    assert!(took < Duration::from_millis(700), "{took:?}");
    stop.store(true, Ordering::SeqCst);
    for look in looks.join().unwrap() {
        assert_eq!(look["ok"], true, "{look}");
    }
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 1 told busy for them"), "{line}");
    std::thread::sleep(Duration::from_millis(450));
    let (visual, _) = visual_on_its_own(&socket).join().unwrap();
    assert_eq!(visual["ok"], true, "{visual}");
}

/// Looks every `every` until `stop`, each saying the next is due `every`
/// on and taking a share: a share's `next_after_ms` puts the next look
/// off. Each answer, and the longest a share put a look off.
fn looking_shares(
    socket: &Path,
    every: Duration,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<(Vec<Value>, Duration)> {
    let socket = socket.to_owned();
    std::thread::spawn(move || {
        let mut answers = Vec::new();
        let mut put_off = Duration::ZERO;
        let mut at = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            let natural = at + every;
            let next_ms = natural
                .saturating_duration_since(Instant::now())
                .as_millis() as u64;
            let (answer, _) = ask(&socket, &faces::ask_line_shares(next_ms), &frame()).unwrap();
            let mut next = natural;
            if let Some(after) = answer[faces::NEXT_AFTER_MS].as_u64() {
                next = next.max(Instant::now() + Duration::from_millis(after));
                put_off = put_off.max(next - natural);
            }
            answers.push(answer);
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            at = next;
        }
        (answers, put_off)
    })
}

#[test]
fn with_looks_first_a_heard_line_shares_one_visual_window_with_the_looks() {
    // Looks each 100 ms and a 150 ms visual run (scaled from 250 and 380):
    // it never fits between two looks, so a look's answer gives it a share
    // once per ask, the next look comes after the run, and every look
    // stays on the NPU, none held past its hold.
    let dir = tempfile::tempdir().unwrap();
    let lines = LooksFirst {
        hold: Duration::from_millis(30),
        burst: Duration::from_millis(20),
        share_lead: Duration::from_millis(10),
        share_every: Duration::from_millis(400),
        share_apart: Duration::from_millis(300),
        share_run_most: Duration::from_millis(200),
        share_margin: Duration::from_millis(10),
        ..LooksFirst::default()
    };
    let (faces, _, _) =
        with_slow_asd_and(dir.path(), Duration::from_millis(150), looks_first(lines));
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    let stop = Arc::new(AtomicBool::new(false));
    let looks = looking_shares(&socket, Duration::from_millis(100), stop.clone());
    std::thread::sleep(Duration::from_millis(250));
    let mut read = 0;
    for _ in 0..5 {
        let asked = Instant::now();
        let (visual, _) = visual_on_its_own(&socket).join().unwrap();
        if visual["ok"] == true {
            read += 1;
        }
        std::thread::sleep(Duration::from_millis(500).saturating_sub(asked.elapsed()));
    }
    stop.store(true, Ordering::SeqCst);
    let (looks, put_off) = looks.join().unwrap();
    assert!(read >= 4, "{read} of 5 read");
    for look in &looks {
        assert_eq!(look["ok"], true, "{look}");
    }
    // Its own tail (10 + 20), the run and the margin past the answer, less
    // the cadence: about 90 ms here.
    assert!(put_off <= Duration::from_millis(150), "{put_off:?}");
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 0 told busy behind it"), "{line}");
    assert!(!line.contains("; 0 shares"), "{line}");
    // Every read made went in a share's window, said as used.
    let used: u32 = line
        .split(" shares (")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|used| used.parse().ok())
        .unwrap();
    assert!(used >= read, "{used} used, {read} read: {line}");
    assert!(
        line.contains("; 0 looks told busy behind a short run"),
        "{line}"
    );
    // The visual runs' p95 and most: about the stand-in's 150 ms.
    let visual = line.split(" visual ").last().unwrap();
    let most: f64 = visual.split('/').nth(1).unwrap().parse().unwrap();
    assert!((150.0..400.0).contains(&most), "{line}");
}

#[test]
fn the_eyes_take_every_share_lamp_npu_can_give_and_no_more() {
    // lamp-eyes keeps its own copy of the longest share it takes
    // (`npu::MOST_PUT_OFF_MS`; the eyes never depend on lamp-npu): it must
    // cover lamp-npu's longest share, and not by much.
    let eyes =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../eyes/src/npu.rs"))
            .unwrap();
    let most: u64 = eyes
        .lines()
        .find_map(|line| line.strip_prefix("pub const MOST_PUT_OFF_MS: u64 = "))
        .and_then(|rest| rest.trim_end_matches(';').parse().ok())
        .expect("MOST_PUT_OFF_MS in lamp-eyes' npu.rs");
    let longest = LooksFirst::default().longest_share().as_millis() as u64;
    assert!(
        most >= longest,
        "the eyes take {most} ms, a share is up to {longest}"
    );
    assert!(
        most <= longest + 50,
        "the eyes take {most} ms, a share is up to {longest}"
    );
}

#[test]
fn with_looks_first_an_encoder_its_heat_budget_refuses_is_told_rate_at_once_and_given_no_share() {
    // Hot: the visual encoder runs twice in 5 s. A third ask is told
    // `rate` before it waits for a look, and no look's answer gives it a
    // share.
    let dir = tempfile::tempdir().unwrap();
    let lines = LooksFirst {
        hold: Duration::from_millis(30),
        burst: Duration::from_millis(20),
        share_lead: Duration::from_millis(10),
        share_apart: Duration::from_millis(0),
        ..LooksFirst::default()
    };
    let (faces, _, _) =
        with_slow_asd_and(dir.path(), Duration::from_millis(150), |config| Config {
            each: [Duration::ZERO; 3],
            asd_each: [Duration::ZERO, Duration::ZERO, Duration::from_secs(5)],
            looks_first: Some(lines),
            ..config
        });
    let hot = Conditions {
        private: false,
        heat: HeatLevel::Hot,
    };
    let socket = served(dir.path(), faces.clone(), Arc::new(move || hot), anyone());
    for _ in 0..2 {
        let (visual, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
        assert_eq!(visual["ok"], true, "{visual}");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let looks = looking_shares(&socket, Duration::from_millis(100), stop.clone());
    std::thread::sleep(Duration::from_millis(250));
    let (visual, took) = visual_on_its_own(&socket).join().unwrap();
    assert_eq!(visual["code"], "rate", "{visual}");
    assert!(took < Duration::from_millis(100), "{took:?}");
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::SeqCst);
    let (looks, put_off) = looks.join().unwrap();
    for look in &looks {
        assert_eq!(look["ok"], true, "{look}");
        assert!(look.get(faces::NEXT_AFTER_MS).is_none(), "{look}");
    }
    assert_eq!(put_off, Duration::ZERO);
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains("; 0 shares"), "{line}");
}

#[test]
fn faces_still_answers_while_asd_is_unavailable() {
    // Light-ASD's models missing (a failed fetch or load): its asks are
    // `unavailable`, and looks go on as before on their own thread.
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| config);
    std::fs::remove_file(dir.path().join("asd_visual.nb")).unwrap();
    std::fs::remove_file(dir.path().join("asd_audio.nb")).unwrap();
    let socket = served(dir.path(), rig.faces, Arc::new(|| OPEN), anyone());
    let (asd, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(asd["code"], "unavailable", "{asd}");
    for _ in 0..3 {
        let asked = Instant::now();
        let (look, bytes) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        assert_eq!(look["ok"], true, "{look}");
        assert!(!bytes.is_empty());
        assert!(asked.elapsed() < Duration::from_millis(500));
        std::thread::sleep(Duration::from_millis(110));
    }
}

#[test]
fn two_faces_visual_asks_fit_one_window_and_a_third_is_told_rate() {
    let dir = tempfile::tempdir().unwrap();
    let rig = with_asd(dir.path(), ASD_VISUAL_INPUT, |config| Config {
        asd_each: [Duration::from_secs(1); 3],
        ..config
    });
    let t0 = Instant::now();
    let ask_at = |at: Instant| {
        rig.faces
            .ask(&faces::asd_visual_ask_line(), &asd_crops(), at, &|| OPEN)
    };
    // One face, then the other, in the same second: both run.
    assert!(ask_at(t0).is_ok());
    assert!(ask_at(t0 + Duration::from_millis(300)).is_ok());
    // A third in that second: `rate`, with when the first's window ends.
    let third = ask_at(t0 + Duration::from_millis(600)).unwrap_err();
    assert_eq!(third.code, "rate");
    assert_eq!(third.retry_ms, Some(400));
    // The next second: two more.
    assert!(ask_at(t0 + Duration::from_millis(1000)).is_ok());
    assert!(ask_at(t0 + Duration::from_millis(1300)).is_ok());
    assert_eq!(rig.visual_given.lock().unwrap().len(), 4);
    // The audio encoder's window holds one.
    assert!(
        rig.faces
            .ask(&faces::asd_audio_ask_line(), &asd_mfcc(), t0, &|| OPEN)
            .is_ok()
    );
    let again = rig
        .faces
        .ask(
            &faces::asd_audio_ask_line(),
            &asd_mfcc(),
            t0 + Duration::from_millis(300),
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(again.code, "rate");
}

const ASD_VISUAL_FILE: &[u8] = b"a stand-in for Light-ASD's visual encoder from the Store";
const ASD_AUDIO_FILE: &[u8] = b"a stand-in for Light-ASD's audio encoder from the Store";

#[test]
fn with_asd_in_the_switch_its_two_models_come_from_the_store_and_are_served() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    shelf.shelve(&key, "faces", faces::HEAD, faces::MODEL_FILE, DETECTOR_FILE);
    shelf.shelve(
        &key,
        "asd_visual",
        faces::ASD_VISUAL_HEAD,
        faces::ASD_VISUAL_MODEL_FILE,
        ASD_VISUAL_FILE,
    );
    shelf.shelve(
        &key,
        "asd_audio",
        faces::ASD_AUDIO_HEAD,
        faces::ASD_AUDIO_MODEL_FILE,
        ASD_AUDIO_FILE,
    );
    let wanted = Wanted::parse(Some("on,asd")).unwrap();
    let settings = Settings::from_flags(Some("/run/x.sock"), None, None, None, wanted)
        .unwrap()
        .unwrap();
    let models = state.path().join("models");
    let jobs: Jobs = Arc::default();
    let (queued, channel) = (jobs.clone(), shelf.clone());
    let (visual, audio) = (
        Fake::new(ASD_VISUAL_INPUT, asd_visual_outputs()),
        Fake::new(ASD_AUDIO_INPUT, asd_audio_outputs()),
    );
    let config = Config {
        asd_visual_bytes: ASD_VISUAL_FILE.len() as u64,
        asd_visual_sha256: sha256(ASD_VISUAL_FILE),
        asd_audio_bytes: ASD_AUDIO_FILE.len() as u64,
        asd_audio_sha256: sha256(ASD_AUDIO_FILE),
        ..pinned()
    };
    let faces = Faces::from_settings(
        config,
        &settings,
        Box::new(ByPath(vec![
            (models.join("faces").join(faces::MODEL_FILE), fake()),
            (
                models.join("asd_visual").join(faces::ASD_VISUAL_MODEL_FILE),
                visual.clone(),
            ),
            (
                models.join("asd_audio").join(faces::ASD_AUDIO_MODEL_FILE),
                audio.clone(),
            ),
        ])),
        Some(faces::FromStore {
            store: Store::new(&models),
            source: Source::new(BASE, HOST).unwrap(),
            board: lamp_npu::BOARD.to_owned(),
            keys: Box::new(move || Ok(vec![public])),
            channels: Box::new(move || Ok(Box::new(channel.clone()) as Box<dyn Channel + Send>)),
            spawn: Box::new(move |job| queued.lock().unwrap().push(job)),
        }),
    )
    .unwrap();
    // At start: none kept, each fetched on its own thread, an ask
    // meanwhile `unavailable`.
    let started = Instant::now();
    assert!(faces.preload_asd(started).is_err());
    let waiting = faces
        .ask(
            &faces::asd_visual_ask_line(),
            &asd_crops(),
            started,
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(waiting.code, "unavailable");
    assert!(waiting.why.contains("being fetched"), "{}", waiting.why);
    assert_eq!(run(&jobs), 2);
    for (op, name, bytes) in [
        ("asd_visual", faces::ASD_VISUAL_MODEL_FILE, ASD_VISUAL_FILE),
        ("asd_audio", faces::ASD_AUDIO_MODEL_FILE, ASD_AUDIO_FILE),
    ] {
        assert_eq!(std::fs::read(models.join(op).join(name)).unwrap(), bytes);
    }
    // Then served from the kept files.
    let later = started + Duration::from_secs(3);
    let line = faces
        .ask(&faces::asd_visual_ask_line(), &asd_crops(), later, &|| OPEN)
        .unwrap()
        .line;
    assert_eq!(
        (line["op"].clone(), line["shape"].clone()),
        (json!("asd_visual"), json!([25, 128]))
    );
    let line = faces
        .ask(&faces::asd_audio_ask_line(), &asd_mfcc(), later, &|| OPEN)
        .unwrap()
        .line;
    assert_eq!(line["op"], "asd_audio", "{line}");
    assert_eq!(
        (
            visual.runs.load(Ordering::SeqCst),
            audio.runs.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
}

#[test]
fn a_manifest_the_visual_encoders_size_is_taken_for_asd_visual_alone_packed_and_verified() {
    // The visual .nb is 24.7 MB, past the 20 MiB bound any other op keeps.
    let file = vec![7u8; faces::ASD_VISUAL_MODEL_BYTES as usize];
    let (key, public) = store_key();
    let manifest = model::manifest_for(
        faces::ASD_VISUAL_MODEL_FILE,
        &file,
        "light-asd-visual-int16-2",
        "asd_visual",
        faces::ASD_VISUAL_HEAD,
        lamp_npu::BOARD,
        "MIT",
    );
    assert_eq!(manifest.size, faces::ASD_VISUAL_MODEL_BYTES);
    assert_eq!(manifest.check("asd_visual", lamp_npu::BOARD), Ok(()));
    let (bytes, signature) = model::pack(&key, &manifest).unwrap();
    let verified =
        model::verified(&bytes, &signature, &[public], "asd_visual", lamp_npu::BOARD).unwrap();
    assert_eq!(verified.size, faces::ASD_VISUAL_MODEL_BYTES);
    // The same size for another op is refused, and past the visual
    // encoder's own bound too.
    let pose = model::manifest_for(
        "big.nb",
        &file,
        "big-1",
        "pose",
        "movenet",
        lamp_npu::BOARD,
        "MIT",
    );
    assert!(pose.check("pose", lamp_npu::BOARD).is_err());
    assert_eq!(model::most_model_bytes("asd_visual"), 32 * 1024 * 1024);
    assert_eq!(
        model::most_model_bytes("asd_audio"),
        model::MOST_MODEL_BYTES
    );
    let mut huge = manifest.clone();
    huge.size = model::MOST_ASD_VISUAL_MODEL_BYTES + 1;
    assert!(huge.check("asd_visual", lamp_npu::BOARD).is_err());
}

// The HOLD on #9821: the socket's thread and Light-ASD's.

/// [`ask`], its write and read each given at most 2 s: `None` for no
/// answer, from a socket nobody serves too, never a test that hangs.
fn ask_within(socket: &Path, line: &Value, frame: &[u8]) -> Option<(Value, Vec<u8>)> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let _ = writeln!(stream, "{line}").and_then(|()| stream.write_all(frame));
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    if reader.read_line(&mut answer).ok()? == 0 {
        return None;
    }
    let answer: Value = serde_json::from_str(answer.trim_end()).ok()?;
    let mut bytes = Vec::new();
    if answer["ok"] == true {
        bytes.resize(answer["bytes"].as_u64()? as usize, 0);
        reader.read_exact(&mut bytes).ok()?;
    }
    Some((answer, bytes))
}

/// A stand-in visual encoder whose run panics: Light-ASD's thread dies
/// holding the NPU's gate.
struct Panics;

impl Net for Panics {
    fn input(&self) -> Input {
        ASD_VISUAL_INPUT
    }

    fn run(&mut self, _: &[u8]) -> Result<(Vec<Tensor>, lamp_npu::engine::RunMs), String> {
        panic!("a stand-in visual encoder that panics");
    }
}

/// Loads its file as [`Panics`], any other as `others` does.
struct PanicsOn(PathBuf, ByPath);

impl Backend for PanicsOn {
    fn load(&self, model: &Path) -> Result<Box<dyn Net>, LoadError> {
        if model == self.0 {
            Ok(Box::new(Panics))
        } else {
            self.1.load(model)
        }
    }
}

#[test]
fn after_light_asds_thread_panics_holding_the_npu_looks_run_and_its_asks_are_unavailable() {
    // Nothing on the path can panic today. Were Light-ASD's thread to panic
    // with the NPU's gate held, a look still takes the gate (it guards no
    // data) and the socket's thread serves on; and Light-ASD's later asks are
    // told `unavailable`, never a `busy` that says three already wait.
    let dir = tempfile::tempdir().unwrap();
    let (path, base) = model(dir.path());
    let visual = dir.path().join("asd_visual.nb");
    let audio = dir.path().join("asd_audio.nb");
    let (visual_bytes, audio_bytes) = (
        b"a visual encoder that panics".to_vec(),
        b"an audio encoder".to_vec(),
    );
    std::fs::write(&visual, &visual_bytes).unwrap();
    std::fs::write(&audio, &audio_bytes).unwrap();
    let config = Config {
        asd_visual_bytes: visual_bytes.len() as u64,
        asd_visual_sha256: sha256(&visual_bytes),
        asd_audio_bytes: audio_bytes.len() as u64,
        asd_audio_sha256: sha256(&audio_bytes),
        ..base
    };
    let detector = fake();
    let faces = Faces::with_asd(
        config,
        path.clone(),
        Some((visual.clone(), audio.clone())),
        Box::new(PanicsOn(
            visual,
            ByPath(vec![
                (path, detector.clone()),
                (audio, Fake::new(ASD_AUDIO_INPUT, asd_audio_outputs())),
            ]),
        )),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    // The visual run panics: no answer, and Light-ASD's thread is gone.
    assert_eq!(
        ask_within(&socket, &faces::asd_visual_ask_line(), &asd_crops()),
        None
    );
    // A look is answered on the NPU, and the next one too.
    for runs in 1..=2 {
        let (look, _) =
            ask_within(&socket, &faces::ask_line(), &frame()).expect("the socket serves on");
        assert_eq!(look["ok"], true, "{look}");
        assert_eq!(detector.runs.load(Ordering::SeqCst), runs);
        std::thread::sleep(Duration::from_millis(110));
    }
    // Light-ASD's next ask, once its thread has wound down (one handed to
    // it meanwhile goes with it, unanswered): `unavailable`.
    let started = Instant::now();
    let answered = loop {
        let answered = ask_within(&socket, &faces::asd_audio_ask_line(), &asd_mfcc());
        if let Some((answer, _)) = &answered
            && answer["code"] != "busy"
        {
            break answered;
        }
        if started.elapsed() > Duration::from_secs(2) {
            break answered;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let (answer, _) = answered.expect("an answer");
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(
        answer["why"].as_str().unwrap().contains("stopped"),
        "{answer}"
    );
    assert!(faces.counts.asd_stopped.load(Ordering::SeqCst) >= 1);
}

/// A stand-in visual encoder whose first run takes `delay` and answers,
/// and whose next run takes `delay` and then panics, the NPU's gate held.
struct PanicsSecond {
    runs: Arc<std::sync::atomic::AtomicUsize>,
    delay: Duration,
}

impl Net for PanicsSecond {
    fn input(&self) -> Input {
        ASD_VISUAL_INPUT
    }

    fn run(&mut self, _: &[u8]) -> Result<(Vec<Tensor>, lamp_npu::engine::RunMs), String> {
        let runs = self.runs.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::sleep(self.delay);
        assert!(
            runs < 2,
            "a stand-in visual encoder that panics on its second run"
        );
        Ok((asd_visual_outputs(), lamp_npu::engine::RunMs::default()))
    }
}

/// Loads its file as [`PanicsSecond`], any other as `others` does.
struct PanicsSecondOn(PathBuf, Arc<std::sync::atomic::AtomicUsize>, ByPath);

impl Backend for PanicsSecondOn {
    fn load(&self, model: &Path) -> Result<Box<dyn Net>, LoadError> {
        if model == self.0 {
            Ok(Box::new(PanicsSecond {
                runs: self.1.clone(),
                delay: Duration::from_millis(60),
            }))
        } else {
            self.2.load(model)
        }
    }
}

#[test]
fn with_looks_first_a_look_held_behind_a_run_that_panics_takes_the_npu() {
    // Looks first: a look held for an encoder's run that then panics with
    // the NPU's gate held takes the gate as is, as a look's first try does,
    // and is answered on the NPU; the socket's thread serves on.
    let dir = tempfile::tempdir().unwrap();
    let (path, base) = model(dir.path());
    let visual = dir.path().join("asd_visual.nb");
    let audio = dir.path().join("asd_audio.nb");
    let (visual_bytes, audio_bytes) = (
        b"a visual encoder that panics on its second run".to_vec(),
        b"an audio encoder".to_vec(),
    );
    std::fs::write(&visual, &visual_bytes).unwrap();
    std::fs::write(&audio, &audio_bytes).unwrap();
    let config = looks_first(LooksFirst::default())(Config {
        asd_visual_bytes: visual_bytes.len() as u64,
        asd_visual_sha256: sha256(&visual_bytes),
        asd_audio_bytes: audio_bytes.len() as u64,
        asd_audio_sha256: sha256(&audio_bytes),
        ..base
    });
    let detector = fake();
    let visual_runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let faces = Faces::with_asd(
        config,
        path.clone(),
        Some((visual.clone(), audio.clone())),
        Box::new(PanicsSecondOn(
            visual,
            visual_runs.clone(),
            ByPath(vec![
                (path, detector.clone()),
                (audio, Fake::new(ASD_AUDIO_INPUT, asd_audio_outputs())),
            ]),
        )),
    );
    let socket = served(dir.path(), faces.clone(), Arc::new(|| OPEN), anyone());
    // The first run answers and times the encoder (60 ms).
    let (warm, _) = ask(&socket, &faces::asd_visual_ask_line(), &asd_crops()).unwrap();
    assert_eq!(warm["ok"], true, "{warm}");
    let (look, _) = ask(&socket, &faces::ask_line_next(1000), &frame()).unwrap();
    assert_eq!(look["ok"], true, "{look}");
    assert_eq!(look[faces::LOOKS_FIRST], true, "{look}");
    // The second run, after the look's burst, panics 60 ms in: no answer.
    let visual_socket = socket.clone();
    let visual_ask = std::thread::spawn(move || {
        ask_within(&visual_socket, &faces::asd_visual_ask_line(), &asd_crops())
    });
    let started = Instant::now();
    while visual_runs.load(Ordering::SeqCst) < 2 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(visual_runs.load(Ordering::SeqCst), 2, "no second run");
    // A look during that run is held, then takes the gate the run left.
    let (look, bytes) =
        ask_within(&socket, &faces::ask_line_next(1000), &frame()).expect("the socket serves on");
    assert_eq!(look["ok"], true, "{look}");
    assert!(!bytes.is_empty());
    assert_eq!(detector.runs.load(Ordering::SeqCst), 2);
    assert_eq!(visual_ask.join().unwrap(), None);
    let line = faces.looks_first_line().unwrap();
    assert!(line.contains(" 1 held behind"), "{line}");
    // And the next look too.
    std::thread::sleep(Duration::from_millis(110));
    let (look, _) =
        ask_within(&socket, &faces::ask_line_next(1000), &frame()).expect("the socket serves on");
    assert_eq!(look["ok"], true, "{look}");
    assert_eq!(detector.runs.load(Ordering::SeqCst), 3);
}

#[test]
fn a_looks_line_and_frame_share_one_wait_from_its_connection() {
    // A look's whole ask, its line and its frame, has one `wait` from when
    // it connects, as before Light-ASD came: a frame past it is never read
    // or run, however late in the wait its line came.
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
                Duration::from_millis(300),
            )
        });
    }
    // The line 200 ms in and the frame 200 ms after it: each well within
    // 300 ms of the one before, the frame past 300 ms of the connection.
    let mut slow = UnixStream::connect(&socket).unwrap();
    slow.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    slow.set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    writeln!(slow, "{}", faces::ask_line()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let _ = slow.write_all(&frame());
    let mut answer = String::new();
    let _ = BufReader::new(&slow).read_line(&mut answer);
    assert_eq!(answer, "", "let go at the deadline, unanswered");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // The socket serves on.
    let (answer, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 1);
}
