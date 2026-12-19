//! `faces` (#8964) with a stand-in NPU: the socket's contract (the ask's
//! line and frame in, the twelve raw tensors out), who may ask, the model's
//! pin, its own heat budget, one frame at a time, and nothing answered
//! while the lamp is private. Without its socket, or with the switch off
//! and no model by path, nothing of it runs; from the Store, only the
//! pinned models are fetched and kept.
use pai_msgs::HeatLevel;
use pai_npu::{
    engine::{Backend, Fake, Format, Input, LoadError, Net, Quant, Tensor},
    faces::{self, Config, FRAME_BYTES, Faces, Origin, SWITCH, Settings, Wanted},
    model::{self, Source, Store},
    service::Conditions,
};
use pai_update::fetch::{Channel, Fetch};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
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
    ask_on(UnixStream::connect(socket).unwrap(), line, frame)
}

/// [`ask`] on a connection already made.
fn ask_on(mut stream: UnixStream, line: &Value, frame: &[u8]) -> Option<(Value, Vec<u8>)> {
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
    gaze: false,
    expression: false,
    activity: false,
};
const ON_MESH: Wanted = Wanted {
    faces: true,
    mesh: true,
    print: false,
    asd: false,
    gaze: false,
    expression: false,
    activity: false,
};
const ON_PRINT: Wanted = Wanted {
    faces: true,
    mesh: false,
    print: true,
    asd: false,
    gaze: false,
    expression: false,
    activity: false,
};
const ALL: Wanted = Wanted {
    faces: true,
    mesh: true,
    print: true,
    asd: false,
    gaze: false,
    expression: false,
    activity: false,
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
            gaze_model: None,
            hands_models: Some((Origin::Store, Origin::Store)),
            expression_model: None,
            activity_model: None,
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
            gaze_model: None,
            hands_models: Some((Origin::Store, Origin::Store)),
            expression_model: None,
            activity_model: None,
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
                gaze_model: None,
                hands_models: None,
                expression_model: None,
                activity_model: None,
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
                gaze_model: None,
                hands_models: None,
                expression_model: None,
                activity_model: None,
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

/// `,expression` asks for the expression read's model from the Store; by
/// path, for development, only beside the detector's own (#1671).
#[test]
fn the_expression_model_comes_by_path_or_from_the_store_with_expression_in_the_switch() {
    let socket = Some("/run/x.sock");
    let wanted = Wanted::parse(Some("on,mesh,print,asd,expression")).unwrap();
    assert!(wanted.expression && wanted.mesh && wanted.print && wanted.asd);
    let store = Settings::from_flags(socket, None, None, None, wanted)
        .unwrap()
        .unwrap();
    assert_eq!(store.expression_model, Some(Origin::Store));
    assert!(store.from_store());
    let without = Settings::from_flags(socket, None, None, None, ALL)
        .unwrap()
        .unwrap();
    assert_eq!(without.expression_model, None);
    let by_path = Settings::with_expression_path(
        Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap(),
        Some("/opt/expression.nb"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        by_path.expression_model,
        Some(Origin::Path("/opt/expression.nb".into()))
    );
    assert!(!by_path.from_store());
    // Without the detector's model by path, or without the socket: refused.
    assert!(Settings::with_expression_path(Some(store), Some("/opt/expression.nb")).is_err());
    assert!(Settings::with_expression_path(None, Some("/opt/expression.nb")).is_err());
    for value in ["on,expression,expression", "expression", "off,expression"] {
        assert!(Wanted::parse(Some(value)).is_err(), "{value}");
    }
}

/// `,activity` asks for the activity read's model from the Store; by path,
/// for development, only beside the detector's own (#10529).
#[test]
fn the_activity_model_comes_by_path_or_from_the_store_with_activity_in_the_switch() {
    let socket = Some("/run/x.sock");
    let wanted = Wanted::parse(Some("on,mesh,print,asd,expression,activity")).unwrap();
    assert!(wanted.activity && wanted.expression && wanted.asd);
    let store = Settings::from_flags(socket, None, None, None, wanted)
        .unwrap()
        .unwrap();
    assert_eq!(store.activity_model, Some(Origin::Store));
    assert!(store.from_store());
    // In any order, and alone after `on`.
    let alone = Wanted::parse(Some("on,activity")).unwrap();
    assert!(alone.activity && !alone.expression && !alone.mesh);
    let without = Settings::from_flags(socket, None, None, None, ALL)
        .unwrap()
        .unwrap();
    assert_eq!(without.activity_model, None);
    let by_path = Settings::with_activity_path(
        Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap(),
        Some("/opt/activity.nb"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        by_path.activity_model,
        Some(Origin::Path("/opt/activity.nb".into()))
    );
    assert!(!by_path.from_store());
    // Without the detector's model by path, or without the socket: refused.
    assert!(Settings::with_activity_path(Some(store), Some("/opt/activity.nb")).is_err());
    assert!(Settings::with_activity_path(None, Some("/opt/activity.nb")).is_err());
    for value in [
        "on,activity,activity",
        "activity",
        "off,activity",
        "on,activity=on",
    ] {
        assert!(Wanted::parse(Some(value)).is_err(), "{value}");
    }
}

#[test]
fn the_switch_is_read_as_the_eyes_read_it() {
    // `pai_eyes::npu::Switch::parse`'s words, value for value.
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
        assert!(why.contains("PAI_EYES_NPU"), "{why}");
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
    let npu = product_unit("pai-npu.service");
    let eyes = product_unit("pai-eyes.service");
    let words = exec_start(&npu);
    // The socket alone, at the eyes' own path; no model by path.
    let socket = flag(&words, "--faces-socket");
    assert_eq!(socket, Some("/run/pai-npu/faces.sock"));
    assert_eq!(flag(&words, "--faces-model"), None);
    assert_eq!(flag(&words, "--faces-mesh-model"), None);
    assert_eq!(flag(&words, "--faces-print-model"), None);
    assert_eq!(flag(&words, "--faces-asd-visual-model"), None);
    assert_eq!(flag(&words, "--faces-asd-audio-model"), None);
    assert_eq!(flag(&words, "--faces-gaze-model"), None);
    assert_eq!(flag(&words, "--faces-expression-model"), None);
    assert_eq!(flag(&words, "--faces-activity-model"), None);
    // The Store it fetches from is `pose`'s.
    assert!(flag(&words, "--models-url").is_some());
    // On in the product since the switch-on (#9746, #8964), Light-ASD's two
    // encoders with it since the attention switch-on (#9157): the same value
    // in both units, so pai-npu serves exactly what the eyes ask of it.
    assert_eq!(
        environment(&npu, SWITCH).as_deref(),
        Some("on,mesh,print,asd,gaze,expression,activity")
    );
    assert_eq!(environment(&npu, SWITCH), environment(&eyes, SWITCH));
    let wanted = Wanted::parse(environment(&npu, SWITCH).as_deref()).unwrap();
    // The faces, the mesh, the print, Light-ASD's encoders, the expression
    // read's model (#1671) and the activity read's (#10529), each from the
    // Store.
    assert_eq!(
        Settings::from_flags(socket, None, None, None, wanted),
        Ok(Some(Settings {
            socket: "/run/pai-npu/faces.sock".into(),
            model: Origin::Store,
            mesh_model: Some(Origin::Store),
            print_model: Some(Origin::Store),
            asd_models: Some((Origin::Store, Origin::Store)),
            gaze_model: Some(Origin::Store),
            hands_models: Some((Origin::Store, Origin::Store)),
            expression_model: Some(Origin::Store),
            activity_model: Some(Origin::Store),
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
    // for, start with or stop with pai-npu. A lamp with no NPU, or with
    // pai-npu stopped or failing, runs the eyes on the CPU.
    let eyes = product_unit("pai-eyes.service");
    let words = exec_start(&eyes);
    for (flag_name, model) in [
        (
            "--model",
            "/opt/pai/eyes/models/face_detection_yunet_2023mar.onnx",
        ),
        (
            "--recogniser",
            "/opt/pai/eyes/models/face_recognition_sface_2021dec.onnx",
        ),
        ("--mouth-model", "/opt/pai/eyes/models/face_mesh_v2.onnx"),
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
            models.contains(&format!("\"/opt/pai/eyes/models/{model}\"")),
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
            assert!(!value.contains("pai-npu"), "pai-eyes.service: {line}");
        }
    }
}

#[test]
fn the_bus_face_answer_is_bounded_and_withholds_raw_tensors() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let faces = Faces::new(config, path, Box::new(fake()));
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(&[90; 16 * 16 * 3], 16, 16, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let private = || Conditions {
        private: true,
        ..OPEN
    };
    assert_eq!(
        pai_npu::services::detect(&faces, &jpeg, &private).unwrap_err(),
        "private"
    );
    let result = pai_npu::services::detect(&faces, &jpeg, &|| OPEN).unwrap();
    assert_eq!(result, json!({"width":320,"height":256,"faces":[]}));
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

/// The eyes' body (`humans/bodies/tracked`): their 192 by 192 input goes to
/// the service's `pose` (here a stand-in that keeps what it was given), and
/// its answer comes back on the line, with no bytes after it.
#[test]
fn the_eyes_body_input_goes_to_the_services_pose_and_its_answer_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let given: Arc<std::sync::Mutex<Vec<usize>>> = Arc::default();
    let kept = given.clone();
    let pose: faces::Pose = Arc::new(move |rgb, _now, conditions| {
        assert!(!conditions().private);
        kept.lock().unwrap().push(rgb.len());
        let keypoints: Vec<Value> = (0..17)
            .map(|_| json!({"x": 96.0, "y": 96.0, "score": 0.5}))
            .collect();
        Ok(
            json!({"ok": true, "pose": {"score": 0.6, "keypoints": keypoints},
            "model": "movenet-lightning-i16-1"}),
        )
    });
    let socket = dir.path().join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = faces.clone();
    std::thread::spawn(move || {
        faces::serve_posing(
            listener,
            serving,
            Arc::new(|| OPEN),
            anyone(),
            faces::WAIT,
            Some(pose),
        )
    });
    let input = vec![7u8; faces::POSE_BYTES];
    let (line, bytes) = ask(&socket, &faces::pose_ask_line(), &input).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "pose");
    assert_eq!(line["bytes"], 0);
    assert!(bytes.is_empty());
    assert_eq!(line["pose"]["keypoints"].as_array().unwrap().len(), 17);
    assert_eq!(line["model"], "movenet-lightning-i16-1");
    assert_eq!(*given.lock().unwrap(), [faces::POSE_BYTES]);
    // Another size: refused, the service never asked.
    let mut wrong = faces::pose_ask_line();
    wrong["width"] = json!(256);
    let (answer, _) = ask(&socket, &wrong, &[]).unwrap();
    assert_eq!(answer["code"], "bad_request", "{answer}");
    assert_eq!(given.lock().unwrap().len(), 1);
    // The detector's own net never ran for it.
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
}

/// A socket served with a stand-in service `pose` that takes `delay` a run,
/// the detector loaded: the faces, the detector's fake, the socket and how
/// many bodies ran.
fn posing(dir: &Path, delay: Duration) -> (Arc<Faces>, Fake, PathBuf, Arc<AtomicUsize>) {
    let (path, config) = model(dir);
    let detector = fake();
    let faces = Faces::new(config, path, Box::new(detector.clone()));
    faces.preload(Instant::now()).unwrap();
    let running = Arc::new(AtomicUsize::new(0));
    let counted = running.clone();
    let pose: faces::Pose = Arc::new(move |_rgb, _now, _conditions| {
        counted.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(delay);
        Ok(json!({"ok": true, "pose": null, "model": "movenet-lightning-i16-1"}))
    });
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let serving = faces.clone();
    std::thread::spawn(move || {
        faces::serve_posing(
            listener,
            serving,
            Arc::new(|| OPEN),
            anyone(),
            faces::WAIT,
            Some(pose),
        )
    });
    (faces, detector, socket, running)
}

/// A body's ask, connected here (so the socket takes asks in the order
/// made) and sent on a thread of its own: its answer, none if it was
/// dropped.
fn body_ask(socket: &Path) -> std::thread::JoinHandle<Option<(Value, Vec<u8>)>> {
    let stream = UnixStream::connect(socket).unwrap();
    std::thread::spawn(move || {
        ask_on(
            stream,
            &faces::pose_ask_line(),
            &vec![7u8; faces::POSE_BYTES],
        )
    })
}

/// The body runs on a thread of its own: while one takes 800 ms in the
/// service (a first load of MoveNet, an app's run, a model swap), a look is
/// read, run and answered as ever, well under the eyes' 150 ms. One more body
/// waits for that thread, and the one after it is `busy` at once; the one
/// that waited is dropped unrun when its turn comes, past the 300 ms the eyes
/// wait (`POSE_STALE`), so it spends no budget for nobody.
#[test]
fn a_look_is_answered_at_once_while_a_slow_body_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, detector, socket, running) = posing(dir.path(), Duration::from_millis(800));
    let first = body_ask(&socket);
    let started = Instant::now();
    while running.load(Ordering::SeqCst) == 0 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(running.load(Ordering::SeqCst), 1, "the first body runs");
    for look in 0..3 {
        // The detector's own budget: one frame each 100 ms at `ok`.
        if look > 0 {
            std::thread::sleep(Duration::from_millis(120));
        }
        let asked = Instant::now();
        let (look, bytes) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
        let took = asked.elapsed();
        assert_eq!(look["ok"], true, "{look}");
        assert_eq!(bytes.len(), 53_760);
        assert!(took < Duration::from_millis(150), "a look waited {took:?}");
    }
    assert_eq!(detector.runs.load(Ordering::SeqCst), 3);
    assert!(
        started.elapsed() < Duration::from_millis(800),
        "the looks were all asked while the body ran"
    );
    // A second body waits for the thread; a third is told `busy` at once.
    let second = body_ask(&socket);
    let asked = Instant::now();
    let (third, _) = ask(
        &socket,
        &faces::pose_ask_line(),
        &vec![7u8; faces::POSE_BYTES],
    )
    .unwrap();
    assert_eq!(third["code"], "busy", "{third}");
    assert_eq!(third["retry_ms"], 100, "{third}");
    assert!(asked.elapsed() < Duration::from_millis(150));
    assert_eq!(first.join().unwrap().unwrap().0["ok"], true);
    // The second waited out the first's 800 ms: dropped unrun, unanswered.
    assert!(second.join().unwrap().is_none());
    assert_eq!(running.load(Ordering::SeqCst), 1);
    assert_eq!(faces.counts.pose_stale.load(Ordering::SeqCst), 1);
}

/// A body that waited less than `POSE_STALE` for the thread is run.
#[test]
fn a_body_that_waited_briefly_is_still_run() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, socket, running) = posing(dir.path(), Duration::from_millis(50));
    let first = body_ask(&socket);
    // Asked once the first runs: it waits the rest of the first's 50 ms.
    let started = Instant::now();
    while running.load(Ordering::SeqCst) == 0 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let second = body_ask(&socket);
    assert_eq!(first.join().unwrap().unwrap().0["ok"], true);
    assert_eq!(second.join().unwrap().unwrap().0["ok"], true);
    assert_eq!(running.load(Ordering::SeqCst), 2);
    assert_eq!(faces.counts.pose_stale.load(Ordering::SeqCst), 0);
}

/// Without the service's `pose` (a socket served without it), the body's ask
/// is `unavailable`, not run.
#[test]
fn without_the_service_the_body_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let faces = Faces::new(config, path, Box::new(fake()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let input = vec![7u8; faces::POSE_BYTES];
    let (answer, _) = ask(&socket, &faces::pose_ask_line(), &input).unwrap();
    assert_eq!(answer["code"], "unavailable", "{answer}");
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

/// The expression read's one output as the int16 model gives it: `[1, 8]`,
/// fixed point at fl 10.
fn expression_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 8],
        format: Format::I16,
        quant: Quant::Dfp { pos: 10 },
        data: (0..8i16)
            .flat_map(|value| (value * 100).to_le_bytes())
            .collect(),
    }]
}

/// A face in, its eight scores out, on the same socket as the detector;
/// without its model the op is refused unrun (#1671).
#[test]
fn an_expression_face_in_gives_its_eight_scores_out_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let expression_path = dir.path().join("expression.nb");
    let bytes = b"a stand-in for the converted expression model".to_vec();
    std::fs::write(&expression_path, &bytes).unwrap();
    let config = Config {
        expression_bytes: bytes.len() as u64,
        expression_sha256: Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        ..config
    };
    let input = Input {
        width: 224,
        height: 224,
        planar: false,
        half: false,
        raw: None,
    };
    let (detector, expression) = (fake(), Fake::new(input, expression_outputs()));
    let faces = Faces::with_expression(
        config,
        path.clone(),
        Some(expression_path.clone()),
        Box::new(ByPath(vec![
            (path, detector.clone()),
            (expression_path, expression.clone()),
        ])),
    );
    // A look's preload leaves the expression model to its own thread: its
    // load never holds a look.
    assert!(faces.preload(Instant::now()).is_ok());
    assert_eq!(detector.loads.load(Ordering::SeqCst), 1);
    assert_eq!(expression.loads.load(Ordering::SeqCst), 0);
    assert!(faces.serves_expression());
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::expression_ask_line(),
        json!({"op": "expression", "width": 224, "height": 224, "layout": "rgb_interleaved", "bytes": 150_528})
    );
    let face: Vec<u8> = (0..faces::EXPRESSION_BYTES)
        .map(|index| (index % 251) as u8)
        .collect();
    let (line, answer) = ask(&socket, &faces::expression_ask_line(), &face).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "expression");
    assert_eq!(
        line["tensors"],
        json!([{"dims": [1, 8], "format": "i16", "quant": {"dfp": 10}}])
    );
    assert_eq!(answer, expression_outputs()[0].data);
    assert_eq!(expression.runs.load(Ordering::SeqCst), 1);
    assert_eq!(expression.loads.load(Ordering::SeqCst), 1);
    // Where it is not served, it is refused and nothing runs.
    let other = tempfile::tempdir().unwrap();
    let (path, config) = model(other.path());
    let lone = fake();
    let faces = Faces::new(config, path, Box::new(lone.clone()));
    let socket = served(other.path(), faces, Arc::new(|| OPEN), anyone());
    let (answer, bytes) = ask(&socket, &faces::expression_ask_line(), &[]).unwrap();
    assert_eq!(answer["code"], "bad_request");
    assert!(
        answer["why"].as_str().unwrap().contains("not served here"),
        "{answer}"
    );
    assert!(bytes.is_empty());
    assert_eq!(lone.runs.load(Ordering::SeqCst), 0);
}

/// The activity read's one output as the int16 model gives it: `[1, 768]`,
/// fixed point at fl 12.
fn activity_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 768],
        format: Format::I16,
        quant: Quant::Dfp { pos: 12 },
        data: (0..768i16)
            .flat_map(|value| (value * 37 - 9_000).to_le_bytes())
            .collect(),
    }]
}

/// A picture in, its embedding out, on the same socket as the detector, on
/// a thread of its own whose model a look's preload never loads; one run
/// each 5 s at ok; without its model the op is refused unrun (#10529).
#[test]
fn an_activity_picture_in_gives_its_embedding_out_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let activity_path = dir.path().join("activity.nb");
    let bytes = b"a stand-in for the converted Perception Encoder image tower".to_vec();
    std::fs::write(&activity_path, &bytes).unwrap();
    assert_eq!(
        Config::default().activity_each,
        [
            Duration::from_secs(5),
            Duration::from_secs(10),
            Duration::from_secs(30)
        ]
    );
    // A long window, so the budget's refusal below holds however loaded
    // the machine running the test is.
    let config = Config {
        activity_each: [Duration::from_secs(600); 3],
        activity_bytes: bytes.len() as u64,
        activity_sha256: Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        ..config
    };
    let input = Input {
        width: 256,
        height: 256,
        planar: false,
        half: false,
        raw: None,
    };
    let (detector, activity) = (fake(), Fake::new(input, activity_outputs()));
    let faces = Faces::with_activity(
        config,
        path.clone(),
        Some(activity_path.clone()),
        Box::new(ByPath(vec![
            (path, detector.clone()),
            (activity_path, activity.clone()),
        ])),
    );
    // A look's preload leaves the activity model to its own thread: its
    // 161.9 MB load never holds a look.
    assert!(faces.preload(Instant::now()).is_ok());
    assert_eq!(detector.loads.load(Ordering::SeqCst), 1);
    assert_eq!(activity.loads.load(Ordering::SeqCst), 0);
    assert!(faces.serves_activity() && !faces.serves_expression());
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::activity_ask_line(),
        json!({"op": "activity", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
    );
    let picture: Vec<u8> = (0..faces::ACTIVITY_BYTES)
        .map(|index| (index % 253) as u8)
        .collect();
    let (line, answer) = ask(&socket, &faces::activity_ask_line(), &picture).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "activity");
    assert_eq!(
        line["tensors"],
        json!([{"dims": [1, 768], "format": "i16", "quant": {"dfp": 12}}])
    );
    assert_eq!(answer, activity_outputs()[0].data);
    assert_eq!(activity.runs.load(Ordering::SeqCst), 1);
    assert_eq!(activity.loads.load(Ordering::SeqCst), 1);
    // A look still runs on the socket's own thread beside it.
    let (line, _) = ask(&socket, &faces::ask_line(), &[0u8; faces::FRAME_BYTES]).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    // Its heat budget: a second picture at once is `rate`, nothing run.
    let (line, bytes) = ask(&socket, &faces::activity_ask_line(), &picture).unwrap();
    assert_eq!(line["code"], "rate", "{line}");
    assert!(bytes.is_empty());
    assert_eq!(activity.runs.load(Ordering::SeqCst), 1);
    // Where it is not served, it is refused and nothing runs.
    let other = tempfile::tempdir().unwrap();
    let (path, config) = model(other.path());
    let lone = fake();
    let faces = Faces::new(config, path, Box::new(lone.clone()));
    assert!(!faces.serves_activity());
    let socket = served(other.path(), faces, Arc::new(|| OPEN), anyone());
    let (answer, bytes) = ask(&socket, &faces::activity_ask_line(), &[]).unwrap();
    assert_eq!(answer["code"], "bad_request");
    assert!(
        answer["why"].as_str().unwrap().contains("not served here"),
        "{answer}"
    );
    assert!(bytes.is_empty());
    assert_eq!(lone.runs.load(Ordering::SeqCst), 0);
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

const GAZE_INPUT: Input = Input {
    width: 224,
    height: 224,
    planar: false,
    half: false,
    raw: None,
};

/// The gaze model's stand-in answer: pitch 0.25 and yaw -0.5 radians, as
/// int16 at fl 15.
fn gaze_outputs() -> Vec<Tensor> {
    vec![Tensor {
        dims: vec![1, 2],
        format: Format::I16,
        quant: Quant::Dfp { pos: 15 },
        data: [8_192i16, -16_384]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect(),
    }]
}

/// The detector, the mouth's mesh and the gaze model, all by path, each
/// with its own pin and stand-in: the gaze's mesh comes with them.
fn with_gaze_and_mesh(dir: &Path, gaze_load: Duration) -> (Arc<Faces>, Fake, Fake) {
    let (path, config) = model(dir);
    let (mesh_path, gaze_path) = (dir.join("mesh.nb"), dir.join("gaze.nb"));
    let (mesh_bytes, gaze_bytes) = (
        b"a stand-in for the converted face mesh".to_vec(),
        b"a stand-in for the converted gaze model".to_vec(),
    );
    std::fs::write(&mesh_path, &mesh_bytes).unwrap();
    std::fs::write(&gaze_path, &gaze_bytes).unwrap();
    let hex = |bytes: &[u8]| -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    let config = Config {
        mesh_bytes: mesh_bytes.len() as u64,
        mesh_sha256: hex(&mesh_bytes),
        gaze_bytes: gaze_bytes.len() as u64,
        gaze_sha256: hex(&gaze_bytes),
        ..config
    };
    let (mesh, gaze) = (
        Fake::new(MESH_INPUT, mesh_outputs()),
        Fake {
            load_delay: gaze_load,
            ..Fake::new(GAZE_INPUT, gaze_outputs())
        },
    );
    let settings = Settings::with_gaze_path(
        Settings::from_flags(
            Some("/run/unused.sock"),
            Some(path.to_str().unwrap()),
            Some(mesh_path.to_str().unwrap()),
            None,
            Wanted::OFF,
        )
        .unwrap(),
        Some(gaze_path.to_str().unwrap()),
    )
    .unwrap()
    .unwrap();
    let faces = Faces::from_settings(
        config,
        &settings,
        Box::new(ByPath(vec![
            (path, fake()),
            (mesh_path, mesh.clone()),
            (gaze_path, gaze.clone()),
        ])),
        None,
    )
    .unwrap();
    (faces, mesh, gaze)
}

#[test]
fn the_gazes_mesh_is_the_mesh_under_its_own_op_and_budget_apart_from_the_mouths() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, mesh, _) = with_gaze_and_mesh(dir.path(), Duration::ZERO);
    assert_eq!(
        faces::gaze_mesh_ask_line(),
        json!({"op": "gaze_mesh", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
    );
    let at = Instant::now();
    let ask = |line: &Value, when| faces.ask(line, &crop(), when, &|| OPEN);
    // A look's mouth and its gaze's crop go together, each on its own budget.
    let (line, bytes) = ask(&faces::mesh_ask_line(), at)
        .map(|a| (a.line, a.bytes))
        .unwrap();
    assert_eq!(line["op"], "mesh");
    assert_eq!(bytes, mesh_outputs()[0].data);
    let (line, bytes) = ask(&faces::gaze_mesh_ask_line(), at + Duration::from_millis(5))
        .map(|a| (a.line, a.bytes))
        .unwrap();
    assert_eq!(line["op"], "gaze_mesh");
    assert_eq!(bytes, mesh_outputs()[0].data);
    // The next look's mouth, 50 ms on, is never refused for the gaze's crop.
    assert!(ask(&faces::mesh_ask_line(), at + Duration::from_millis(50)).is_ok());
    // The gaze's mesh: one crop each 250 ms at ok.
    assert_eq!(
        ask(
            &faces::gaze_mesh_ask_line(),
            at + Duration::from_millis(100)
        )
        .unwrap_err()
        .code,
        "rate"
    );
    assert!(
        ask(
            &faces::gaze_mesh_ask_line(),
            at + Duration::from_millis(255)
        )
        .is_ok()
    );
    // Each op its own net from the same pinned file: the mouth's two runs
    // and the gaze's two.
    assert_eq!(mesh.runs.load(Ordering::SeqCst), 4);
    assert_eq!(mesh.loads.load(Ordering::SeqCst), 2);
    // Without the gaze model, no gaze's mesh is served.
    let other = tempfile::tempdir().unwrap();
    let (plain, _, _) = both(other.path(), MESH_INPUT);
    assert_eq!(
        plain
            .ask(
                &faces::gaze_mesh_ask_line(),
                &crop(),
                Instant::now(),
                &|| OPEN
            )
            .unwrap_err()
            .code,
        "bad_request"
    );
}

/// The eyes' own gaze asks (`pai_eyes::npu`), sent as the eyes send them,
/// are read and answered by this socket: the two sides' lines, sizes and
/// answers can't drift apart (#10797's review).
#[test]
fn the_eyes_gaze_asks_are_read_and_answered_by_this_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, _) = with_gaze_and_mesh(dir.path(), Duration::ZERO);
    assert_eq!(pai_eyes::npu::gaze_ask_line(), faces::gaze_ask_line());
    assert_eq!(
        pai_eyes::npu::gaze_mesh_ask_line(),
        faces::gaze_mesh_ask_line()
    );
    assert_eq!(
        faces.frame_bytes(&pai_eyes::npu::gaze_ask_line()).unwrap(),
        pai_eyes::gaze::PATCH_BYTES
    );
    assert_eq!(
        faces
            .frame_bytes(&pai_eyes::npu::gaze_mesh_ask_line())
            .unwrap(),
        faces::MESH_BYTES
    );
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let patch = vec![128u8; pai_eyes::gaze::PATCH_BYTES];
    let crop = vec![0.5f32; faces::MESH_BYTES];
    // The aside thread loads the two models as the socket starts: until
    // then the asks are `unavailable`.
    let began = Instant::now();
    let (angles, landmarks) = loop {
        let angles = pai_eyes::npu::ask_gaze(&socket, &patch, Duration::from_secs(5));
        let landmarks = pai_eyes::npu::ask_gaze_mesh(&socket, &crop, Duration::from_secs(5));
        if let (Ok(angles), Ok(landmarks)) = (angles, landmarks) {
            break (angles, landmarks);
        }
        assert!(began.elapsed() < Duration::from_secs(5), "never answered");
        std::thread::sleep(Duration::from_millis(260));
    };
    assert_eq!(angles.angles, [0.25, -0.5]);
    assert_eq!(landmarks.landmarks.len(), 1434);
    assert_eq!(
        (landmarks.landmarks[0], landmarks.landmarks[3]),
        (0.0, 3.0 / 128.0)
    );
}

/// The gaze model's load (about a second on the lamp) is on the aside
/// thread: a look asked meanwhile is answered at once, and the gaze's asks
/// are `busy` until it is loaded (never counted against the eyes' breaker),
/// never waiting on the socket.
#[test]
fn a_gaze_model_loading_never_holds_a_look() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, gaze) = with_gaze_and_mesh(dir.path(), Duration::from_millis(1_500));
    faces.preload(Instant::now()).unwrap();
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let began = Instant::now();
    std::thread::sleep(Duration::from_millis(100));
    let asked = Instant::now();
    let (line, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert!(
        asked.elapsed() < Duration::from_millis(500),
        "{:?}",
        asked.elapsed()
    );
    let asked = Instant::now();
    let (line, _) = ask(&socket, &faces::gaze_ask_line(), &patch()).unwrap();
    assert!(
        asked.elapsed() < Duration::from_millis(500),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(line["ok"], false, "{line}");
    assert_eq!(line["code"], "busy", "{line}");
    assert_eq!(gaze.runs.load(Ordering::SeqCst), 0);
    // Loaded: the next gaze ask (past its budget's 250 ms) is answered.
    loop {
        std::thread::sleep(Duration::from_millis(260));
        let (line, _) = ask(&socket, &faces::gaze_ask_line(), &patch()).unwrap();
        if line["ok"] == true {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(5), "{line}");
    }
    assert_eq!(gaze.loads.load(Ordering::SeqCst), 1);
}

/// A gaze model that fails to load is `unavailable` until its retry, which
/// the eyes count toward their gaze breaker; while it was still loading it
/// was `busy`, which they don't.
#[test]
fn a_gaze_model_that_failed_to_load_is_unavailable_until_its_retry() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, _, gaze) = with_gaze_and_mesh(dir.path(), Duration::ZERO);
    gaze.fails_first
        .lock()
        .unwrap()
        .push_back(LoadError::Failed("no /dev/vipcore".into()));
    // The load fails on the aside thread, as the socket starts.
    faces.preload_aside(Instant::now()).unwrap_err();
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    let (line, _) = ask(&socket, &faces::gaze_ask_line(), &patch()).unwrap();
    assert_eq!(line["code"], "unavailable", "{line}");
    assert!(
        line["why"].as_str().unwrap().contains("no /dev/vipcore"),
        "{line}"
    );
    assert_eq!(gaze.runs.load(Ordering::SeqCst), 0);
}

/// The detector and the gaze model, each with its own pin and stand-in.
fn with_gaze(dir: &Path) -> (Arc<Faces>, Fake) {
    let (path, config) = model(dir);
    let gaze_path = dir.join("gaze.nb");
    let bytes = b"a stand-in for the converted gaze model".to_vec();
    std::fs::write(&gaze_path, &bytes).unwrap();
    let config = Config {
        gaze_bytes: bytes.len() as u64,
        gaze_sha256: Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        ..config
    };
    let gaze = Fake::new(GAZE_INPUT, gaze_outputs());
    let faces = Faces::with_gaze(
        config,
        path.clone(),
        Some(gaze_path.clone()),
        Box::new(ByPath(vec![(path, fake()), (gaze_path, gaze.clone())])),
    );
    (faces, gaze)
}

fn patch() -> Vec<u8> {
    (0..faces::GAZE_BYTES)
        .map(|index| (index % 251) as u8)
        .collect()
}

#[test]
fn a_gaze_patch_in_gives_its_two_numbers_out_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, gaze) = with_gaze(dir.path());
    // Loaded before the socket is served (the aside thread's work).
    faces.preload_aside(Instant::now()).unwrap();
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::gaze_ask_line(),
        json!({"op": "gaze", "width": 224, "height": 224, "layout": "rgb_interleaved", "bytes": 150_528})
    );
    let (line, bytes) = ask(&socket, &faces::gaze_ask_line(), &patch()).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "gaze");
    assert_eq!(line["shape"], json!([1, 2]));
    assert_eq!(bytes.len(), 8);
    let number = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!((number(0), number(4)), (0.25, -0.5));
    assert_eq!(gaze.runs.load(Ordering::SeqCst), 1);
}

#[test]
fn without_its_model_gaze_is_refused_unrun_and_it_has_its_own_budget() {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let refused = faces
        .ask(&faces::gaze_ask_line(), &patch(), Instant::now(), &|| OPEN)
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    assert!(refused.why.contains("not served here"), "{}", refused.why);
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // Served: one patch each 250 ms at ok.
    let other = tempfile::tempdir().unwrap();
    let (faces, gaze) = with_gaze(other.path());
    let at = Instant::now();
    let ask = |when| faces.ask(&faces::gaze_ask_line(), &patch(), when, &|| OPEN);
    assert!(ask(at).is_ok());
    assert_eq!(
        ask(at + Duration::from_millis(100)).unwrap_err().code,
        "rate"
    );
    assert!(ask(at + Duration::from_millis(250)).is_ok());
    assert_eq!(gaze.runs.load(Ordering::SeqCst), 2);
    // A gaze model of another input never runs.
    let wrong = tempfile::tempdir().unwrap();
    let (faces, gaze) = with_gaze(wrong.path());
    let mut line = faces::gaze_ask_line();
    line["width"] = json!(112);
    assert_eq!(
        faces
            .ask(&line, &patch(), Instant::now(), &|| OPEN)
            .unwrap_err()
            .code,
        "bad_request"
    );
    assert_eq!(gaze.runs.load(Ordering::SeqCst), 0);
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
            format!("{BASE}/{op}/{}/{name}", pai_npu::BOARD),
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
            pai_npu::BOARD,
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

/// A Store key: its private half as `pai-npu pack` takes it, its public.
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

/// The hands' two stand-in files on the Store's shelf.
const PALM_FILE: &[u8] = b"a stand-in for the converted palm detector";
const HAND_FILE: &[u8] = b"a stand-in for the converted hand landmarks";

/// Pinned to the stand-ins.
fn pinned() -> Config {
    Config {
        model_bytes: DETECTOR_FILE.len() as u64,
        model_sha256: sha256(DETECTOR_FILE),
        mesh_bytes: MESH_FILE.len() as u64,
        mesh_sha256: sha256(MESH_FILE),
        palm_bytes: PALM_FILE.len() as u64,
        palm_sha256: sha256(PALM_FILE),
        hand_bytes: HAND_FILE.len() as u64,
        hand_sha256: sha256(HAND_FILE),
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
/// checked with `keys`, kept under `state`; the hands' two left out (their
/// own Store test is `the_hands_models_come_from_the_store_with_the_faces`).
fn from_store(state: &Path, shelf: &Shelf, keys: Vec<[u8; 32]>, wanted: Wanted) -> StoreRig {
    from_store_with(state, shelf, keys, wanted, false)
}

/// [`from_store`], with the hands' two models from the Store too when
/// `hands`, as the product has them.
fn from_store_with(
    state: &Path,
    shelf: &Shelf,
    keys: Vec<[u8; 32]>,
    wanted: Wanted,
    hands: bool,
) -> StoreRig {
    let mut settings = Settings::from_flags(Some("/run/x.sock"), None, None, None, wanted)
        .unwrap()
        .unwrap();
    if !hands {
        settings.hands_models = None;
    }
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
            (
                models.join(format!("palm/{}", faces::PALM_MODEL_FILE)),
                Fake::new(PALM_INPUT, palm_outputs()),
            ),
            (
                models.join(format!("hand/{}", faces::HAND_MODEL_FILE)),
                Fake::new(HAND_INPUT, hand_outputs()),
            ),
        ])),
        Some(faces::FromStore {
            store: Store::new(&models),
            source: Source::new(BASE, HOST).unwrap(),
            board: pai_npu::BOARD.to_owned(),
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
    assert_eq!(model::heads_for("pose"), pai_npu::head::HEADS);
    assert!(model::heads_for("sface").is_empty());
    assert_eq!(model::heads_for("activity"), ["pe-core-b16-image"]);
    let manifest = |op: &str, head: &str| {
        model::manifest_for("m.nb", b"bytes", "id-1", op, head, pai_npu::BOARD, "MIT")
    };
    assert_eq!(
        manifest("faces", "yunet").check("faces", pai_npu::BOARD),
        Ok(())
    );
    assert_eq!(
        manifest("mesh", "face-mesh-v2").check("mesh", pai_npu::BOARD),
        Ok(())
    );
    // Another op's head is refused.
    assert!(
        manifest("faces", "movenet")
            .check("faces", pai_npu::BOARD)
            .is_err()
    );
    assert!(
        manifest("pose", "yunet")
            .check("pose", pai_npu::BOARD)
            .is_err()
    );
    assert!(
        manifest("mesh", "yunet")
            .check("mesh", pai_npu::BOARD)
            .is_err()
    );
    assert_eq!(
        manifest("print", "sface").check("print", pai_npu::BOARD),
        Ok(())
    );
    assert!(
        manifest("print", "yunet")
            .check("print", pai_npu::BOARD)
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
    let values = pai_npu::print_check::values_of(&line, &bytes).unwrap();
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
        .map(|h| pai_npu::engine::f16_to_f32(u16::from_le_bytes([h[0], h[1]])))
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
        .map(|h| pai_npu::engine::f16_to_f32(u16::from_le_bytes([h[0], h[1]])))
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
        pai_npu::faces::Config {
            print_each: [Duration::ZERO; 3],
            ..config
        },
        PathBuf::new(),
        None,
        Some(print_path.clone()),
        Box::new(ByPath(vec![(print_path, print.clone())])),
    );
    assert_eq!(
        pai_npu::print_check::config().print_each,
        [Duration::ZERO; 3]
    );
    let out = dir.path().join("out");
    let summary = pai_npu::print_check::run(&faces, &crops, &out).unwrap();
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

    fn run(&mut self, bytes: &[u8]) -> Result<(Vec<Tensor>, pai_npu::engine::RunMs), String> {
        if bytes.len() != self.input.bytes() {
            return Err(format!("{} bytes, not {}", bytes.len(), self.input.bytes()));
        }
        self.given.lock().unwrap().push(bytes.to_vec());
        Ok((self.outputs.clone(), pai_npu::engine::RunMs::default()))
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
            .flat_map(|value| pai_npu::engine::f16_bits(value as f32 / 64.0).to_le_bytes())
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
    let half = |value: f32| pai_npu::engine::f16_to_f32(pai_npu::engine::f16_bits(value));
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
fn the_pinned_gaze_model_is_the_converted_file() {
    // The conversion's own record (models/training/npu-yunet/gaze/, what
    // convert_gaze.sh wrote): the pin is its file's size and SHA-256, and
    // its output is two numbers, uint8 affine.
    let record =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models/training/npu-yunet/gaze");
    let read = |name: &str| std::fs::read_to_string(record.join(name)).unwrap();
    let first = |text: String| {
        text.lines()
            .find(|line| line.trim_end().ends_with(faces::GAZE_MODEL_FILE))
            .and_then(|line| line.split_whitespace().next().map(str::to_owned))
            .unwrap()
    };
    assert_eq!(first(read("SHA256SUMS")), faces::GAZE_MODEL_SHA256);
    assert_eq!(first(read("SIZES")), faces::GAZE_MODEL_BYTES.to_string());
    let meta: serde_json::Value =
        serde_json::from_str(&read("xgaze_resnet18_224_uint8.nbg_meta.json")).unwrap();
    let input = meta["Inputs"].as_object().unwrap().values().next().unwrap();
    assert_eq!(input["shape"], json!([1, 224, 224, 3]));
    assert_eq!(input["dtype"], "uint8");
    let output = meta["Outputs"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(output["shape"], json!(faces::GAZE_ANSWER_SHAPE));
    assert_eq!(output["quantizer"], "asymmetric_affine");
    assert_eq!(output["quantize"]["qtype"], "u8");
}

#[test]
fn the_pinned_asd_models_are_the_converted_files() {
    // The conversion's own record (models/training/npu-yunet/asd/, what
    // convert_asd.sh wrote): each pin is its file's size and SHA-256, and
    // each fixed point is the one its network was converted with.
    let record =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models/training/npu-yunet/asd");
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
    let (path, base) = model(dir);
    let visual = dir.join("asd_visual.nb");
    let audio = dir.join("asd_audio.nb");
    let (visual_bytes, audio_bytes) = (
        b"a slow visual encoder".to_vec(),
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
    let mut slow = Fake::new(ASD_VISUAL_INPUT, asd_visual_outputs());
    slow.delay = visual_delay;
    let detector = fake();
    let faces = Faces::with_asd(
        config,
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
            board: pai_npu::BOARD.to_owned(),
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
        pai_npu::BOARD,
        "MIT",
    );
    assert_eq!(manifest.size, faces::ASD_VISUAL_MODEL_BYTES);
    assert_eq!(manifest.check("asd_visual", pai_npu::BOARD), Ok(()));
    let (bytes, signature) = model::pack(&key, &manifest).unwrap();
    let verified =
        model::verified(&bytes, &signature, &[public], "asd_visual", pai_npu::BOARD).unwrap();
    assert_eq!(verified.size, faces::ASD_VISUAL_MODEL_BYTES);
    // The same size for another op is refused, and past the visual
    // encoder's own bound too.
    let pose = model::manifest_for(
        "big.nb",
        &file,
        "big-1",
        "pose",
        "movenet",
        pai_npu::BOARD,
        "MIT",
    );
    assert!(pose.check("pose", pai_npu::BOARD).is_err());
    assert_eq!(model::most_model_bytes("asd_visual"), 32 * 1024 * 1024);
    // The activity read's, alone, may keep its larger model (#10529).
    assert_eq!(model::most_model_bytes("activity"), 155 * 1024 * 1024);
    assert!(model::most_model_bytes("activity") >= faces::ACTIVITY_MODEL_BYTES);
    assert_eq!(model::most_model_bytes("expression"), 20 * 1024 * 1024);
    assert_eq!(
        model::most_model_bytes("asd_audio"),
        model::MOST_MODEL_BYTES
    );
    let mut huge = manifest.clone();
    huge.size = model::MOST_ASD_VISUAL_MODEL_BYTES + 1;
    assert!(huge.check("asd_visual", pai_npu::BOARD).is_err());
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

    fn run(&mut self, _: &[u8]) -> Result<(Vec<Tensor>, pai_npu::engine::RunMs), String> {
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

/// The palm detector's two outputs and the hand landmarks' three, as the
/// int16 models give them.
fn palm_outputs() -> Vec<Tensor> {
    vec![
        Tensor {
            dims: vec![1, 2016, 18],
            format: Format::I16,
            quant: Quant::Dfp { pos: 4 },
            data: (0..2016 * 18)
                .flat_map(|value| (value as i16).to_le_bytes())
                .collect(),
        },
        Tensor {
            dims: vec![1, 2016, 1],
            format: Format::I16,
            quant: Quant::Dfp { pos: 8 },
            data: (0..2016)
                .flat_map(|value| (value as i16).to_le_bytes())
                .collect(),
        },
    ]
}

fn hand_outputs() -> Vec<Tensor> {
    vec![
        Tensor {
            dims: vec![1, 63],
            format: Format::I16,
            quant: Quant::Dfp { pos: 6 },
            data: (0..63i16).flat_map(|value| value.to_le_bytes()).collect(),
        },
        Tensor {
            dims: vec![1, 1],
            format: Format::I16,
            quant: Quant::Dfp { pos: 14 },
            data: 15_000i16.to_le_bytes().to_vec(),
        },
        Tensor {
            dims: vec![1, 1],
            format: Format::I16,
            quant: Quant::Dfp { pos: 14 },
            data: 100i16.to_le_bytes().to_vec(),
        },
    ]
}

const PALM_INPUT: Input = Input {
    width: 192,
    height: 192,
    planar: false,
    half: false,
    raw: None,
};

const HAND_INPUT: Input = Input {
    width: 224,
    height: 224,
    planar: false,
    half: false,
    raw: None,
};

/// A model file of its own in `dir`: its path, size and SHA-256.
fn pinned_file(dir: &Path, name: &str) -> (PathBuf, u64, String) {
    let path = dir.join(name);
    let bytes = format!("a stand-in for {name}").into_bytes();
    std::fs::write(&path, &bytes).unwrap();
    (path, bytes.len() as u64, sha256(&bytes))
}

/// `faces` with the palm detector and the hand landmarks, each by path with
/// its own pin, stand-ins for all three nets.
fn with_hands(dir: &Path, palm_input: Input) -> (Arc<Faces>, Fake, Fake) {
    let (path, config) = model(dir);
    let (palm_path, palm_bytes, palm_sha256) = pinned_file(dir, "palm.nb");
    let (hand_path, hand_bytes, hand_sha256) = pinned_file(dir, "hand.nb");
    let config = Config {
        palm_bytes,
        palm_sha256,
        hand_bytes,
        hand_sha256,
        ..config
    };
    let (palm, hand) = (
        Fake::new(palm_input, palm_outputs()),
        Fake::new(HAND_INPUT, hand_outputs()),
    );
    let faces = Faces::with_hands(
        config,
        path.clone(),
        Some((palm_path.clone(), hand_path.clone())),
        Box::new(ByPath(vec![
            (path, fake()),
            (palm_path, palm.clone()),
            (hand_path, hand.clone()),
        ])),
    );
    (faces, palm, hand)
}

#[test]
fn a_palm_square_and_a_hand_crop_in_give_their_raw_outputs_on_the_same_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, palm, hand) = with_hands(dir.path(), PALM_INPUT);
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    assert_eq!(
        faces::palm_ask_line(),
        json!({"op": "palm", "width": 192, "height": 192, "layout": "rgb_interleaved", "bytes": 110_592})
    );
    assert_eq!(
        faces::hand_ask_line(),
        json!({"op": "hand", "width": 224, "height": 224, "layout": "rgb_interleaved", "bytes": 150_528})
    );
    let square = vec![7u8; faces::PALM_BYTES];
    let (line, bytes) = ask(&socket, &faces::palm_ask_line(), &square).unwrap();
    assert_eq!(line["ok"], true, "{line}");
    assert_eq!(line["op"], "palm");
    assert_eq!(
        line["tensors"],
        json!([
            {"dims": [1, 2016, 18], "format": "i16", "quant": {"dfp": 4}},
            {"dims": [1, 2016, 1], "format": "i16", "quant": {"dfp": 8}},
        ])
    );
    let palm_outputs = palm_outputs();
    assert_eq!(
        bytes,
        [palm_outputs[0].data.clone(), palm_outputs[1].data.clone()].concat()
    );
    let crop = vec![9u8; faces::HAND_BYTES];
    let (line, bytes) = ask(&socket, &faces::hand_ask_line(), &crop).unwrap();
    assert_eq!(line["op"], "hand", "{line}");
    assert_eq!(bytes.len(), 2 * (63 + 1 + 1));
    // The detector answers on the same socket, as before.
    let (line, _) = ask(&socket, &faces::ask_line(), &frame()).unwrap();
    assert_eq!(line["op"], "faces");
    assert_eq!(
        (
            palm.runs.load(Ordering::SeqCst),
            hand.runs.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
}

#[test]
fn without_their_models_palm_and_hand_are_refused_unrun_and_a_palm_model_of_another_input_never_runs()
 {
    let dir = tempfile::tempdir().unwrap();
    let (path, config) = model(dir.path());
    let fake = fake();
    let faces = Faces::new(config, path, Box::new(fake.clone()));
    let socket = served(dir.path(), faces, Arc::new(|| OPEN), anyone());
    for line in [faces::palm_ask_line(), faces::hand_ask_line()] {
        let (answer, bytes) = ask(&socket, &line, &[]).unwrap();
        assert_eq!(answer["code"], "bad_request");
        assert!(
            answer["why"].as_str().unwrap().contains("not served here"),
            "{answer}"
        );
        assert!(bytes.is_empty());
    }
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    // A palm model taking planes, not the interleaved bytes asked: refused
    // at its load, never run.
    let other = tempfile::tempdir().unwrap();
    let (faces, palm, _) = with_hands(
        other.path(),
        Input {
            planar: true,
            ..PALM_INPUT
        },
    );
    let refused = faces
        .ask(
            &faces::palm_ask_line(),
            &vec![0u8; faces::PALM_BYTES],
            Instant::now(),
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert_eq!(palm.runs.load(Ordering::SeqCst), 0);
    // An ask of another size is refused unrun.
    let mut line = faces::hand_ask_line();
    line["width"] = json!(256);
    let refused = faces
        .ask(
            &line,
            &vec![0u8; faces::HAND_BYTES],
            Instant::now(),
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
}

#[test]
fn the_hands_have_their_own_heat_budget_two_a_window_and_are_refused_while_private() {
    let dir = tempfile::tempdir().unwrap();
    let (faces, palm, _) = with_hands(dir.path(), PALM_INPUT);
    let at = Instant::now();
    let square = vec![0u8; faces::PALM_BYTES];
    let ask_at = |when: Instant| faces.ask(&faces::palm_ask_line(), &square, when, &|| OPEN);
    // Two in a window of 250 ms at ok, a third told rate.
    assert!(ask_at(at).is_ok());
    assert!(ask_at(at + Duration::from_millis(10)).is_ok());
    let third = ask_at(at + Duration::from_millis(20)).unwrap_err();
    assert_eq!(third.code, "rate");
    assert!(ask_at(at + Duration::from_millis(260)).is_ok());
    // Private: refused, unrun.
    let runs = palm.runs.load(Ordering::SeqCst);
    let private = Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    let refused = faces
        .ask(
            &faces::palm_ask_line(),
            &square,
            at + Duration::from_secs(5),
            &|| private,
        )
        .unwrap_err();
    assert_eq!(refused.code, "private");
    assert_eq!(palm.runs.load(Ordering::SeqCst), runs);
}

#[test]
fn the_hands_come_from_the_store_wherever_faces_does_or_both_by_path() {
    let socket = Some("/run/x.sock");
    // From the Store with the faces, no token of their own.
    let store = Settings::from_flags(socket, None, None, None, ON)
        .unwrap()
        .unwrap();
    assert_eq!(store.hands_models, Some((Origin::Store, Origin::Store)));
    // Off: nothing.
    assert_eq!(
        Settings::from_flags(socket, None, None, None, Wanted::OFF),
        Ok(None)
    );
    // By path, both, beside the Store's faces (a lamp check) or the faces by path.
    for settings in [
        Settings::from_flags(socket, None, None, None, ON).unwrap(),
        Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap(),
    ] {
        let by_path = Settings::with_hands_paths(settings, Some("/opt/p.nb"), Some("/opt/h.nb"))
            .unwrap()
            .unwrap();
        assert_eq!(
            by_path.hands_models,
            Some((
                Origin::Path("/opt/p.nb".into()),
                Origin::Path("/opt/h.nb".into())
            ))
        );
    }
    // The faces by path and no hands given: none.
    let dev = || Settings::from_flags(socket, Some("/opt/m.nb"), None, None, Wanted::OFF).unwrap();
    assert_eq!(dev().unwrap().hands_models, None);
    assert_eq!(
        Settings::with_hands_paths(dev(), None, None).unwrap(),
        dev()
    );
    // One without the other, or without faces served: refused.
    assert!(Settings::with_hands_paths(dev(), Some("/opt/p.nb"), None).is_err());
    assert!(Settings::with_hands_paths(dev(), None, Some("/opt/h.nb")).is_err());
    assert!(Settings::with_hands_paths(None, Some("/opt/p.nb"), Some("/opt/h.nb")).is_err());
    // The Store's heads for the two ops.
    assert_eq!(model::heads_for("palm"), ["palm-mediapipe"]);
    assert_eq!(model::heads_for("hand"), ["hand-mediapipe"]);
    let manifest = |op: &str, head: &str| {
        model::manifest_for(
            "m.nb",
            b"bytes",
            "id-1",
            op,
            head,
            pai_npu::BOARD,
            "Apache-2.0",
        )
    };
    assert_eq!(
        manifest("palm", "palm-mediapipe").check("palm", pai_npu::BOARD),
        Ok(())
    );
    assert!(
        manifest("hand", "palm-mediapipe")
            .check("hand", pai_npu::BOARD)
            .is_err()
    );
}

#[test]
fn the_hands_models_come_from_the_store_with_the_faces() {
    let state = tempfile::tempdir().unwrap();
    let (key, public) = store_key();
    let shelf = Shelf::default();
    shelve_both(&shelf, &key);
    shelf.shelve(
        &key,
        "palm",
        faces::PALM_HEAD,
        faces::PALM_MODEL_FILE,
        PALM_FILE,
    );
    shelf.shelve(
        &key,
        "hand",
        faces::HAND_HEAD,
        faces::HAND_MODEL_FILE,
        HAND_FILE,
    );
    // The product's `on`, no token for the hands: theirs are fetched too.
    let rig = from_store_with(state.path(), &shelf, vec![public], ON, true);
    let started = Instant::now();
    assert!(rig.faces.preload(started).is_err());
    let waiting = rig
        .faces
        .ask(
            &faces::palm_ask_line(),
            &vec![0u8; faces::PALM_BYTES],
            started,
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(waiting.code, "unavailable");
    // The detector's and the hands' two, each on its own thread.
    assert_eq!(run(&rig.jobs), 3);
    for (op, name, bytes) in [
        ("palm", faces::PALM_MODEL_FILE, PALM_FILE),
        ("hand", faces::HAND_MODEL_FILE, HAND_FILE),
    ] {
        let folder = state.path().join("models").join(op);
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), bytes);
    }
    let later = started + Duration::from_secs(3);
    let palm = rig
        .faces
        .ask(
            &faces::palm_ask_line(),
            &vec![0u8; faces::PALM_BYTES],
            later,
            &|| OPEN,
        )
        .unwrap();
    assert_eq!(palm.line["op"], "palm", "{}", palm.line);
    let hand = rig
        .faces
        .ask(
            &faces::hand_ask_line(),
            &vec![0u8; faces::HAND_BYTES],
            later,
            &|| OPEN,
        )
        .unwrap();
    assert_eq!(hand.line["op"], "hand", "{}", hand.line);
    // A Store without them: the faces as before, the hands unavailable
    // (the eyes then have no hands), fetched again later.
    let bare = tempfile::tempdir().unwrap();
    let shelf = Shelf::default();
    shelve_both(&shelf, &key);
    let rig = from_store_with(bare.path(), &shelf, vec![public], ON, true);
    let _ = rig.faces.preload(Instant::now());
    run(&rig.jobs);
    let later = Instant::now() + Duration::from_secs(3);
    assert_eq!(
        rig.faces
            .ask(&faces::ask_line(), &frame(), later, &|| OPEN)
            .unwrap()
            .line["ok"],
        true
    );
    let refused = rig
        .faces
        .ask(
            &faces::hand_ask_line(),
            &vec![0u8; faces::HAND_BYTES],
            later,
            &|| OPEN,
        )
        .unwrap_err();
    assert_eq!(refused.code, "unavailable");
}
