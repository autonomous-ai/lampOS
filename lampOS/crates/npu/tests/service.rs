//! The NPU service with a fake NPU, a fake Store and its own clock: the
//! first builder's tests on #7415 (a bad signature and a wrong sha256 each
//! leave the model unloaded and answer `unavailable`; `preparing` until the
//! model is ready; no fetch on a lamp with no pose app), and the rest of
//! its rules.
use base64::{Engine, engine::general_purpose::STANDARD};
use lamp_msgs::HeatLevel;
use lamp_npu::{
    BOARD,
    engine::{Fake, Input, LoadError, Tensor},
    head,
    model::{self, MANIFEST, SIGNATURE, Source, Store},
    serve,
    service::{Conditions, Config, Service},
};
use lamp_update::fetch::{Channel, Fetch};
use ring::{rand::SystemRandom, signature::Ed25519KeyPair, signature::KeyPair};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Write,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const BASE: &str = "https://store.example/npu";
const HOST: &str = "store.example";

/// The Store: files by URL, and every URL asked.
#[derive(Clone, Default)]
struct Shelf {
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Shelf {
    fn put(&self, name: &str, bytes: &[u8]) {
        self.files
            .lock()
            .unwrap()
            .insert(format!("{BASE}/pose/{BOARD}/{name}"), bytes.to_vec());
    }
    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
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
    let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap();
    let public: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
    (STANDARD.encode(document.as_ref()), public)
}

/// MoveNet's four maps, every keypoint at `(y, x)` normalised.
fn movenet_output(y: f32, x: f32, score: f32) -> Vec<Tensor> {
    head::movenet_maps(&[(y, x, score); 17], 48)
}

const SQUARE: Input = Input {
    width: 192,
    height: 192,
    planar: false,
    half: false,
    raw: None,
};

fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let rgb = vec![90u8; usize::from(width) * usize::from(height) * 3];
    jpeg_encoder::Encoder::new(&mut out, 80)
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    out
}

/// The fetches queued, run when a test says.
type Jobs = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

struct Rig {
    service: Arc<Service>,
    shelf: Shelf,
    fake: Fake,
    jobs: Jobs,
    state: tempfile::TempDir,
    key: String,
}

impl Rig {
    fn new(fake: Fake, source: bool) -> Self {
        let (key, public) = store_key();
        Self::with_keys(fake, source, key, vec![public])
    }

    fn with_keys(fake: Fake, source: bool, key: String, keys: Vec<[u8; 32]>) -> Self {
        let shelf = Shelf::default();
        let state = tempfile::tempdir().unwrap();
        let jobs: Jobs = Arc::default();
        let queued = jobs.clone();
        let channel = shelf.clone();
        let source = source.then(|| Source::new(BASE, HOST).unwrap());
        let service = Service::new(
            Config::new(BOARD, source),
            Box::new(fake.clone()),
            Store::new(state.path().join("models")),
            Box::new(move || Ok(keys.clone())),
            Box::new(move || Ok(Box::new(channel.clone()) as Box<dyn Channel + Send>)),
            Box::new(move |job| queued.lock().unwrap().push(job)),
        );
        Self {
            service,
            shelf,
            fake,
            jobs,
            state,
            key,
        }
    }

    /// The Store serves a model signed with `key`.
    fn shelve(&self, key: &str, file: &[u8], head: &str) -> model::ModelManifest {
        let manifest = model::manifest_for(
            "pose.nb",
            file,
            "movenet-lightning-4",
            "pose",
            head,
            BOARD,
            "Apache-2.0",
        );
        let (bytes, signature) = model::pack(key, &manifest).unwrap();
        self.shelf.put(MANIFEST, &bytes);
        self.shelf.put(SIGNATURE, &signature);
        self.shelf.put("pose.nb", file);
        manifest
    }

    fn run_jobs(&self) -> usize {
        let jobs: Vec<_> = self.jobs.lock().unwrap().drain(..).collect();
        let n = jobs.len();
        for job in jobs {
            job();
        }
        n
    }

    fn pose(&self, client: &str, at: Instant, conditions: Conditions) -> Value {
        let line = json!({"op": "pose", "client": client, "jpeg": STANDARD.encode(jpeg(640, 480))});
        serve::answer(&self.service, &line.to_string(), at, &move || conditions)
    }

    fn kept_files(&self) -> Vec<String> {
        let mut found = Vec::new();
        walk(&self.state.path().join("models"), &mut found);
        found
    }
}

fn walk(dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            walk(&entry.path(), found);
        } else {
            found.push(entry.path().display().to_string());
        }
    }
}

const OPEN: Conditions = Conditions {
    private: false,
    heat: HeatLevel::Ok,
};

fn fake_movenet() -> Fake {
    Fake::new(SQUARE, movenet_output(0.5, 0.25, 0.9))
}

#[test]
fn preparing_until_the_model_is_fetched_then_a_pose_in_the_pictures_pixels() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    let first = rig.pose("c_1", t, OPEN);
    assert_eq!(first["code"], "preparing", "{first}");
    assert_eq!(first["retry_ms"], 2000);
    // Still fetching: preparing again, and no second fetch started.
    let again = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(again["code"], "preparing");
    assert_eq!(rig.run_jobs(), 1);
    assert_eq!(rig.shelf.asked(), 3);
    let answer = rig.pose("c_1", t + Duration::from_secs(2), OPEN);
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        (answer["width"].clone(), answer["height"].clone()),
        (json!(640), json!(480))
    );
    assert_eq!(answer["model"], "movenet-lightning-4");
    let pose = &answer["pose"];
    assert_eq!(pose["keypoints"].as_array().unwrap().len(), 17);
    // (0.25, 0.5) of a 192 square that holds the whole 640x480 picture
    // from row 24: x 0.25 x 640 = 160, y (96 - 24) / 0.3 = 240.
    let nose = &pose["keypoints"][0];
    assert!((nose["x"].as_f64().unwrap() - 160.0).abs() < 0.5, "{nose}");
    assert!((nose["y"].as_f64().unwrap() - 240.0).abs() < 0.5, "{nose}");
    assert_eq!(nose["score"], 0.9);
    assert_eq!(pose["score"], 0.9);
    for part in ["decode", "npu", "post", "total"] {
        assert!(answer["ms"][part].is_number(), "{part}");
    }
    let status = serve::answer(&rig.service, r#"{"op":"status"}"#, t, &|| OPEN);
    assert_eq!(status["pose"]["state"], "ready");
    assert_eq!(status["pose"]["licence"], "Apache-2.0");
    assert_eq!(status["pose"]["loaded"], true);
}

#[test]
fn a_bad_signature_leaves_nothing_and_answers_unavailable() {
    let rig = Rig::new(fake_movenet(), true);
    // Signed with a key that is not the Store's.
    let (other, _) = store_key();
    rig.shelve(&other, b"a model's bytes", "movenet");
    let t = Instant::now();
    assert_eq!(rig.pose("c_1", t, OPEN)["code"], "preparing");
    rig.run_jobs();
    // A fetch's wait runs on the real clock from its failure: the asks
    // after it are dated from just past it, however slow this host.
    let failed = Instant::now();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(answer["retry_ms"].as_u64().unwrap() > 0);
    assert!(
        answer["why"].as_str().unwrap().contains("signed with key"),
        "{answer}"
    );
    // The model file itself was never even fetched, and nothing was kept.
    assert_eq!(rig.shelf.asked(), 2);
    assert!(rig.kept_files().is_empty(), "{:?}", rig.kept_files());
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 0);
    // After the wait it is fetched again, and fails again, waiting longer.
    let later = failed + Duration::from_secs(31);
    assert_eq!(rig.pose("c_1", later, OPEN)["code"], "preparing");
    rig.run_jobs();
    assert_eq!(
        rig.pose("c_1", later + Duration::from_secs(1), OPEN)["code"],
        "unavailable"
    );
}

#[test]
fn a_wrong_sha256_leaves_nothing_and_answers_unavailable() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    // The file swapped after it was signed, the same size.
    rig.shelf.put("pose.nb", b"another's bytes");
    let t = Instant::now();
    assert_eq!(rig.pose("c_1", t, OPEN)["code"], "preparing");
    rig.run_jobs();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(
        answer["why"].as_str().unwrap().contains("sha256"),
        "{answer}"
    );
    assert!(rig.kept_files().is_empty(), "{:?}", rig.kept_files());
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn a_kept_model_changed_on_the_disk_is_removed_and_never_run() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let kept = rig.state.path().join("models/pose/pose.nb");
    std::fs::write(&kept, b"tampered bytes!").unwrap();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert!(!kept.exists());
    assert_eq!(rig.fake.runs.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn a_kept_model_is_loaded_on_the_first_ask_and_let_go_when_idle() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    // A pose-using app installed: fetched before any ask.
    let apps = tempfile::tempdir().unwrap();
    assert!(!serve::apps_tick(&rig.service, apps.path(), t));
    assert_eq!(rig.run_jobs(), 0);
    let coach = apps.path().join("coach/current");
    std::fs::create_dir_all(&coach).unwrap();
    std::fs::write(
        coach.join("lamp-skill.json"),
        r#"{"grants":["camera"],"npu":["pose"]}"#,
    )
    .unwrap();
    assert!(serve::apps_tick(&rig.service, apps.path(), t));
    assert_eq!(rig.run_jobs(), 1);
    // Fetched, not loaded: the NPU is opened at the first ask.
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(rig.pose("c_1", t, OPEN)["ok"], true);
    assert_eq!(
        rig.pose("c_1", t + Duration::from_secs(1), OPEN)["ok"],
        true
    );
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(rig.service.tick(t + Duration::from_secs(100)));
    assert!(!rig.service.tick(t + Duration::from_secs(182)));
    assert_eq!(
        rig.pose("c_1", t + Duration::from_secs(183), OPEN)["ok"],
        true
    );
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn no_fetch_on_a_lamp_with_no_pose_app_until_one_is_asked() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let apps = tempfile::tempdir().unwrap();
    let clock = apps.path().join("clock/current");
    std::fs::create_dir_all(&clock).unwrap();
    std::fs::write(
        clock.join("lamp-skill.json"),
        r#"{"grants":["camera","light"]}"#,
    )
    .unwrap();
    let t = Instant::now();
    for minute in 0..5 {
        serve::apps_tick(
            &rig.service,
            apps.path(),
            t + Duration::from_secs(60 * minute),
        );
    }
    assert_eq!(rig.run_jobs(), 0);
    assert_eq!(rig.shelf.asked(), 0);
    let status = serve::answer(&rig.service, r#"{"op":"status"}"#, t, &|| OPEN);
    assert_eq!(status["pose"]["state"], "absent");
}

#[test]
fn private_rate_and_heat() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let private = Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    let at = t + Duration::from_secs(10);
    assert_eq!(rig.pose("c_1", at, private)["code"], "private");
    assert_eq!(rig.pose("c_1", at, OPEN)["ok"], true);
    // 15 a second for one client.
    let soon = rig.pose("c_1", at + Duration::from_millis(30), OPEN);
    assert_eq!(soon["code"], "rate", "{soon}");
    assert_eq!(soon["retry_ms"], 36);
    // Another client: the NPU's own share, 20 a second for all.
    assert_eq!(
        rig.pose("c_2", at + Duration::from_millis(30), OPEN)["code"],
        "busy"
    );
    assert_eq!(
        rig.pose("c_2", at + Duration::from_millis(60), OPEN)["ok"],
        true
    );
    // Hot: one a second each.
    let hot = Conditions {
        private: false,
        heat: HeatLevel::Hot,
    };
    let later = at + Duration::from_secs(5);
    assert_eq!(rig.pose("c_1", later, hot)["ok"], true);
    assert_eq!(
        rig.pose("c_1", later + Duration::from_millis(600), hot)["code"],
        "rate"
    );
    assert_eq!(
        rig.pose("c_1", later + Duration::from_millis(1000), hot)["ok"],
        true
    );
    // A lamp gone private during the run: no pose.
    let flips = Arc::new(Mutex::new(0));
    let counted = flips.clone();
    let turning = move || {
        let mut n = counted.lock().unwrap();
        *n += 1;
        Conditions {
            private: *n > 1,
            heat: HeatLevel::Ok,
        }
    };
    let line = json!({"op": "pose", "client": "c_3", "jpeg": STANDARD.encode(jpeg(64, 48))});
    let answer = serve::answer(
        &rig.service,
        &line.to_string(),
        later + Duration::from_secs(9),
        &turning,
    );
    assert_eq!(answer["code"], "private", "{answer}");
}

#[test]
fn no_npu_no_source_and_bad_asks() {
    let mut fake = fake_movenet();
    fake.refuse = Some(LoadError::Unsupported("this lamp has no NPU".to_owned()));
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(answer["code"], "unavailable");
    assert_eq!(answer["why"], "this lamp has no NPU");
    assert!(answer.get("retry_ms").is_none());
    // No source set: unavailable, and nothing asked of anyone.
    let none = Rig::new(fake_movenet(), false);
    let answer = none.pose("c_1", t, OPEN);
    assert_eq!(answer["code"], "unavailable", "{answer}");
    assert_eq!(none.run_jobs(), 0);
    // Not a JPEG, no client, another op.
    for line in [
        json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(b"not a jpeg")}),
        json!({"op": "pose", "jpeg": STANDARD.encode(jpeg(8, 8))}),
        json!({"op": "pose", "client": "c_1", "jpeg": "%%%"}),
        json!({"op": "faces"}),
    ] {
        let answer = serve::answer(&none.service, &line.to_string(), t, &|| OPEN);
        assert_eq!(answer["ok"], false, "{line}");
    }
}

#[test]
fn a_model_for_another_head_or_board_is_refused_before_its_file() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "rtmpose");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert!(answer["why"].as_str().unwrap().contains("head"), "{answer}");
    assert_eq!(rig.shelf.asked(), 2);
}

#[test]
fn models_come_only_over_https_from_the_stores_host() {
    assert!(Source::new("https://store.example/npu/", HOST).is_ok());
    assert_eq!(
        Source::new(BASE, HOST)
            .unwrap()
            .url("pose", BOARD, MANIFEST),
        format!("https://store.example/npu/pose/{BOARD}/lamp-model.json")
    );
    for base in [
        "http://store.example/npu",
        "file:///tmp/npu",
        "https://other.example/npu",
        "https://user@store.example/npu",
        "https://store.example:8443/npu",
    ] {
        assert!(Source::new(base, HOST).is_err(), "{base}");
    }
}

#[test]
fn a_yolov8_model_answers_the_same_shape() {
    // A 64x32 frame: the three strides' maps, all quiet but one anchor.
    let input = Input {
        width: 64,
        height: 32,
        planar: false,
        half: false,
        raw: None,
    };
    let mut outputs = Vec::new();
    for stride in [8usize, 16, 32] {
        let anchors = (64 / stride) * (32 / stride);
        let mut class = vec![-9f32; anchors];
        if stride == 8 {
            class[0] = 4.0;
        }
        outputs.push(Tensor::from_f32(
            vec![1, 64, anchors],
            &vec![0.0; 64 * anchors],
        ));
        outputs.push(Tensor::from_f32(vec![1, 1, anchors], &class));
        outputs.push(Tensor::from_f32(
            vec![1, 51, anchors],
            &vec![0.0; 51 * anchors],
        ));
    }
    let rig = Rig::new(Fake::new(input, outputs), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "yolov8-pose");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let answer = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(answer["ok"], true, "{answer}");
    let pose = &answer["pose"];
    assert_eq!(pose["keypoints"].as_array().unwrap().len(), 17);
    assert_eq!(pose["keypoints"][0].as_object().unwrap().len(), 3);
    assert!(pose["score"].as_f64().unwrap() > 0.98);
}

/// A person standing in the middle of the frame: shoulders at 0.4, hips
/// at 0.6, the rest about them, all seen.
fn standing() -> Fake {
    let mut points = [(0.5, 0.5, 0.9); 17];
    points[5] = (0.4, 0.4, 0.9);
    points[6] = (0.4, 0.6, 0.9);
    points[11] = (0.6, 0.45, 0.9);
    points[12] = (0.6, 0.55, 0.9);
    Fake::new(SQUARE, head::movenet_maps(&points, 48))
}

fn left_shoulder(answer: &Value) -> (f64, f64) {
    let k = &answer["pose"]["keypoints"][5];
    (k["x"].as_f64().unwrap(), k["y"].as_f64().unwrap())
}

#[test]
fn a_clients_next_frame_is_cropped_around_its_person_until_it_goes_stale() {
    let rig = Rig::new(standing(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    // The first frame whole: (0.4, 0.4) of the square is x 256, y 176.
    let first = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    let whole = left_shoulder(&first);
    assert!(
        (whole.0 - 256.0).abs() < 0.5 && (whole.1 - 176.0).abs() < 0.5,
        "{first}"
    );
    // The next one is cropped around the person found: the fake NPU sees
    // the same, so it maps back inside the crop, nearer the hips.
    let second = rig.pose("c_1", t + Duration::from_millis(1100), OPEN);
    let cropped = left_shoulder(&second);
    assert!((cropped.0 - whole.0).abs() > 5.0, "{whole:?} {cropped:?}");
    // Another client's first frame is whole.
    let other = rig.pose("c_2", t + Duration::from_millis(1200), OPEN);
    assert_eq!(left_shoulder(&other), whole);
    // Stale after 1.5 s: whole again.
    let late = rig.pose("c_1", t + Duration::from_secs(3), OPEN);
    assert_eq!(left_shoulder(&late), whole);
    // A private lamp forgets every crop.
    rig.pose("c_1", t + Duration::from_millis(3100), OPEN);
    let private = Conditions {
        private: true,
        heat: HeatLevel::Ok,
    };
    assert_eq!(
        rig.pose("c_1", t + Duration::from_millis(3200), private)["code"],
        "private"
    );
    let after = rig.pose("c_1", t + Duration::from_millis(3300), OPEN);
    assert_eq!(left_shoulder(&after), whole);
}

/// A model the NPU refuses (`vip_create_network`) is marked by its
/// SHA-256: after the wait only the Store's manifest is read, the file is
/// never fetched or written again, and the wait grows. A model of another
/// SHA-256 is fetched (Heron's P2 4 on #7972).
#[test]
fn a_model_the_npu_refused_is_never_fetched_again_but_a_new_one_is() {
    let mut fake = fake_movenet();
    fake.refuse = Some(LoadError::Failed(
        "buffer quantisation 3 is not one this lamp reads".to_owned(),
    ));
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    assert_eq!(rig.shelf.asked(), 3);
    let refused = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(refused["code"], "unavailable", "{refused}");
    assert_eq!(refused["retry_ms"], 30_000);
    // The model is gone; only its mark is kept.
    let kept = rig.kept_files();
    assert!(
        kept.len() == 1 && kept[0].ends_with("pose.refused"),
        "{kept:?}"
    );
    // After the wait: the manifest and its signature, never the file.
    let later = t + Duration::from_secs(32);
    assert_eq!(rig.pose("c_1", later, OPEN)["code"], "preparing");
    rig.run_jobs();
    // A fetch's wait runs on the real clock from its failure: the asks
    // after it are dated from just past it, however slow this host.
    let failed = Instant::now();
    assert_eq!(rig.shelf.asked(), 5);
    let again = rig.pose("c_1", later + Duration::from_secs(1), OPEN);
    assert_eq!(again["code"], "unavailable", "{again}");
    assert!(
        again["why"].as_str().unwrap().contains("refused"),
        "{again}"
    );
    // The wait doubled: 60 s from that fetch, not 30 s.
    let soon = failed + Duration::from_secs(50);
    assert_eq!(rig.pose("c_1", soon, OPEN)["code"], "unavailable");
    assert_eq!(rig.run_jobs(), 0);
    // A re-converted model: fetched whole at the next try.
    rig.shelve(&rig.key.clone(), b"a re-converted model", "movenet");
    let next = failed + Duration::from_secs(62);
    assert_eq!(rig.pose("c_1", next, OPEN)["code"], "preparing");
    rig.run_jobs();
    assert_eq!(rig.shelf.asked(), 8);
    assert!(
        rig.kept_files()
            .iter()
            .any(|path| path.ends_with("pose.nb")),
        "{:?}",
        rig.kept_files()
    );
}

/// A load the NPU could not take now (`vip_create_network` short of
/// memory, busy) keeps the model and never marks it refused: the load is
/// tried again after 30 s, then 60 s, and works once the driver does
/// (Fourteen's P2 1 on #7972).
#[test]
fn a_passing_load_failure_keeps_the_model_and_tries_again_after_a_wait() {
    let fake = fake_movenet();
    {
        let mut fails = fake.fails_first.lock().unwrap();
        fails.push_back(LoadError::Transient(
            "vip create network failed: status -12".to_owned(),
        ));
        fails.push_back(LoadError::Transient(
            "vip create network failed: status -16".to_owned(),
        ));
    }
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let first = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(first["code"], "unavailable", "{first}");
    assert_eq!(first["retry_ms"], 30_000);
    let kept = rig.kept_files();
    assert!(
        kept.iter().any(|path| path.ends_with("pose.nb"))
            && !kept.iter().any(|path| path.ends_with("pose.refused")),
        "{kept:?}"
    );
    // Within the wait: no load tried, no fetch.
    let soon = rig.pose("c_1", t + Duration::from_secs(20), OPEN);
    assert_eq!(soon["code"], "unavailable", "{soon}");
    assert_eq!(rig.run_jobs(), 0);
    // After it: tried again, refused again, and the wait doubled.
    let second = rig.pose("c_1", t + Duration::from_secs(32), OPEN);
    assert_eq!(second["code"], "unavailable", "{second}");
    assert_eq!(second["retry_ms"], 60_000);
    let works = rig.pose("c_1", t + Duration::from_secs(93), OPEN);
    assert_eq!(works["ok"], true, "{works}");
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Only the first fetch: the Store was never asked again.
    assert_eq!(rig.shelf.asked(), 3);
}

/// A `vip_init` that fails (the driver not ready yet) is tried again with
/// the same wait, never left as no NPU until a restart (Fourteen's P3 on
/// #7972).
#[test]
fn a_failed_vip_init_is_tried_again_not_taken_as_no_npu() {
    let fake = fake_movenet();
    fake.fails_first
        .lock()
        .unwrap()
        .push_back(LoadError::Transient(
            "vip init failed: status -1".to_owned(),
        ));
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let first = rig.pose("c_1", t + Duration::from_secs(1), OPEN);
    assert_eq!(first["code"], "unavailable", "{first}");
    assert_eq!(first["retry_ms"], 30_000, "a wait, not unsupported");
    let status = serve::answer(&rig.service, r#"{"op":"status"}"#, t, &|| OPEN);
    assert_eq!(status["pose"]["state"], "ready", "{status}");
    let works = rig.pose("c_1", t + Duration::from_secs(32), OPEN);
    assert_eq!(works["ok"], true, "{works}");
}

/// A model swapped in by an update while an ask decodes its picture is
/// the one that ask loads: never taken as lost, with no `unavailable` and
/// no second download (Fourteen's P2 2 on #7972).
#[test]
fn a_model_swapped_during_an_asks_decode_is_loaded_not_lost() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"model version one", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    assert_eq!(
        rig.pose("c_1", t + Duration::from_secs(1), OPEN)["ok"],
        true
    );
    // Idle: let go, so the next ask loads.
    let idle = t + Duration::from_secs(200);
    assert!(!rig.service.tick(idle));
    rig.shelve(&rig.key.clone(), b"model version two", "movenet");
    let day = t + Duration::from_secs(7 * 60 * 60);
    assert!(rig.service.refresh(day));
    let asked = rig.shelf.asked();
    // The ask decodes a large picture while the swap runs.
    let service = rig.service.clone();
    let line = json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(jpeg(1280, 720))});
    let ask = std::thread::spawn(move || serve::answer(&service, &line.to_string(), day, &|| OPEN));
    // Past its `prepare`, into its decode.
    std::thread::sleep(Duration::from_millis(5));
    rig.run_jobs();
    let answer = ask.join().unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 2);
    // The update's manifest, signature and file; nothing fetched again.
    assert_eq!(rig.shelf.asked(), asked + 3);
    let kept = std::fs::read(rig.state.path().join("models/pose/pose.nb")).unwrap();
    assert_eq!(kept, b"model version two");
}

/// A load that hangs holds the net's lock as a run does: past its own
/// deadline it reads as hung, for the watchdog (Fourteen's P3 on #7972).
#[test]
fn a_load_past_its_deadline_reads_as_hung() {
    let mut fake = fake_movenet();
    fake.load_delay = Duration::from_millis(600);
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let service = rig.service.clone();
    let line = json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(jpeg(64, 48))});
    let asked = std::thread::spawn(move || {
        serve::answer(
            &service,
            &line.to_string(),
            t + Duration::from_secs(1),
            &|| OPEN,
        )
    });
    std::thread::sleep(Duration::from_millis(300));
    // Past the run's 5 s but not the load's 30 s: not hung yet.
    assert_eq!(
        rig.service.hung(Instant::now() + Duration::from_secs(6)),
        None
    );
    let past = rig
        .service
        .hung(Instant::now() + Duration::from_secs(30))
        .expect("hung past the load's deadline");
    assert!(past >= Duration::from_secs(30));
    assert_eq!(asked.join().unwrap()["ok"], true);
    assert_eq!(
        rig.service.hung(Instant::now() + Duration::from_secs(60)),
        None
    );
}

/// A kept model is checked against the Store's every `refresh`: one of
/// another SHA-256 is fetched and swapped in, the loaded one let go, and
/// the next ask loads the new one; the same one costs only its manifest.
#[test]
fn a_newer_model_in_the_store_reaches_a_lamp_that_keeps_one() {
    let rig = Rig::new(fake_movenet(), true);
    let first = rig.shelve(&rig.key.clone(), b"model version one", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    assert_eq!(
        rig.pose("c_1", t + Duration::from_secs(1), OPEN)["ok"],
        true
    );
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Just fetched: no check until a whole wait has passed.
    assert!(!rig.service.refresh(t + Duration::from_secs(2)));
    let day = t + Duration::from_secs(7 * 60 * 60);
    // The Store still offers the same: its manifest read, nothing else.
    assert!(rig.service.refresh(day));
    assert!(!rig.service.refresh(day), "one check at a time");
    rig.run_jobs();
    assert_eq!(rig.shelf.asked(), 5);
    // A re-converted model (another SHA-256): fetched and swapped in.
    let second = rig.shelve(&rig.key.clone(), b"model version two", "movenet");
    assert_ne!(first.sha256, second.sha256);
    let later = day + Duration::from_secs(7 * 60 * 60);
    assert!(rig.service.refresh(later));
    rig.run_jobs();
    assert_eq!(rig.shelf.asked(), 8);
    let kept = std::fs::read(rig.state.path().join("models/pose/pose.nb")).unwrap();
    assert_eq!(kept, b"model version two");
    assert_eq!(
        rig.pose("c_1", later + Duration::from_secs(1), OPEN)["ok"],
        true
    );
    assert_eq!(rig.fake.loads.load(std::sync::atomic::Ordering::SeqCst), 2);
    // No model kept, no source: nothing to check.
    let none = Rig::new(fake_movenet(), false);
    assert!(!none.service.refresh(t));
}

/// A run past its deadline reads as hung, for the watchdog; none under way
/// never does (Heron's P2 6 on #7972).
#[test]
fn a_run_past_its_deadline_reads_as_hung() {
    let mut fake = fake_movenet();
    fake.delay = Duration::from_millis(600);
    let rig = Rig::new(fake, true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    assert_eq!(
        rig.service.hung(Instant::now() + Duration::from_secs(60)),
        None
    );
    let service = rig.service.clone();
    let line = json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(jpeg(64, 48))});
    let asked = std::thread::spawn(move || {
        serve::answer(
            &service,
            &line.to_string(),
            t + Duration::from_secs(1),
            &|| OPEN,
        )
    });
    std::thread::sleep(Duration::from_millis(300));
    // The deadline is 5 s: under way, and hung only once past it.
    assert_eq!(rig.service.hung(Instant::now()), None);
    let past = rig
        .service
        .hung(Instant::now() + Duration::from_secs(5))
        .expect("hung past the deadline");
    assert!(past >= Duration::from_secs(5));
    assert_eq!(asked.join().unwrap()["ok"], true);
    assert_eq!(
        rig.service.hung(Instant::now() + Duration::from_secs(60)),
        None
    );
}

/// A picture past the camera's 1280 on a side is refused from its header,
/// in words that say the bound.
#[test]
fn a_picture_past_the_cameras_size_is_a_bad_request() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    let t = Instant::now();
    rig.pose("c_1", t, OPEN);
    rig.run_jobs();
    let line = json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(jpeg(1600, 16))});
    let answer = serve::answer(
        &rig.service,
        &line.to_string(),
        t + Duration::from_secs(1),
        &|| OPEN,
    );
    assert_eq!(answer["code"], "bad_request", "{answer}");
    assert!(
        answer["why"].as_str().unwrap().contains("at most 1280"),
        "{answer}"
    );
    assert_eq!(rig.fake.runs.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// The socket: past the askers it serves at once, one is answered `busy`
/// with `retry_ms`, not closed unanswered; and an asker gets one deadline
/// for its whole line, however slowly its bytes come (Heron's P3s on
/// #7972).
#[test]
fn the_socket_says_busy_past_its_limit_and_holds_one_deadline_per_ask() {
    use std::io::{BufRead, BufReader, Write as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    let rig = Rig::new(fake_movenet(), false);
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("npu.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let service = rig.service.clone();
    let wait = Duration::from_millis(400);
    std::thread::spawn(move || {
        serve::serve_within(listener, service, Arc::new(|| OPEN), as_control(), wait);
    });
    // Eight that say nothing hold every place.
    let held: Vec<UnixStream> = (0..serve::MOST_AT_ONCE)
        .map(|_| UnixStream::connect(&socket).unwrap())
        .collect();
    std::thread::sleep(Duration::from_millis(50));
    let mut ninth = UnixStream::connect(&socket).unwrap();
    writeln!(ninth, r#"{{"op":"status"}}"#).unwrap();
    let mut answer = String::new();
    BufReader::new(&ninth).read_line(&mut answer).unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["code"], "busy", "{answer}");
    assert_eq!(answer["retry_ms"], 100);
    drop(held);
    // A slow asker, a byte each 100 ms: closed at its one deadline, never
    // kept by each byte's own time.
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    let mut slow = UnixStream::connect(&socket).unwrap();
    let mut closed = false;
    for byte in br#"{"op":"status"}"#.iter().chain(b"\n") {
        if slow.write_all(&[*byte]).is_err() {
            closed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut answer = String::new();
    let read = BufReader::new(&slow).read_line(&mut answer);
    assert!(
        closed || read.is_err() || answer.is_empty(),
        "answered after {:?}: {answer}",
        started.elapsed()
    );
}

/// lamp-control's product cgroup line (`deploy/product/lamp-control.service`).
const CONTROL_CGROUP: &str = "0::/lampos.slice/lampos-parts.slice/lamp-control.service\n";
/// The user the product's lamp-npu and lamp-control run as, in these tests.
const LAMPOS: u32 = 990;

/// A test's resolver: every peer named as the unit `cgroup` names, as `uid`.
fn named(cgroup: &'static str, uid: u32) -> serve::Resolve {
    Arc::new(move |_| {
        Some(lamp_ipc::caller::Caller {
            pid: 7,
            uid,
            unit: lamp_ipc::caller::unit_of(cgroup),
        })
    })
}

/// The socket's own check, with every peer named lamp-control as lampos.
fn as_control() -> serve::Callers {
    serve::Callers::new(named(CONTROL_CGROUP, LAMPOS), Some(LAMPOS))
}

/// `rig`'s service on a socket in `dir`, to the callers `callers` takes.
fn served(rig: &Rig, dir: &Path, callers: serve::Callers) -> std::path::PathBuf {
    let socket = dir.join("npu.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let service = rig.service.clone();
    std::thread::spawn(move || {
        serve::serve_within(
            listener,
            service,
            Arc::new(|| OPEN),
            callers,
            Duration::from_secs(2),
        );
    });
    socket
}

/// One line asked on `socket`: its answer, or `None` when it was closed
/// unanswered.
fn ask(socket: &Path, line: &str) -> Option<Value> {
    use std::io::{BufRead, BufReader};
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    // macOS refuses the option on a socket its peer has shut already (a
    // refused caller): its read then ends at once anyway.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    // A refused caller may find its write cut short: its answer is read all
    // the same.
    let _ = writeln!(stream, "{line}");
    let mut answer = String::new();
    let _ = BufReader::new(&stream).read_line(&mut answer);
    (!answer.trim().is_empty()).then(|| serde_json::from_str(answer.trim_end()).unwrap())
}

/// Who may ask npu.sock (#10152): lamp-control.service as lamp-npu's own
/// user, both, as the kernel names it; nobody else.
#[test]
fn only_lamp_control_as_lamp_npus_own_user_may_ask() {
    let caller = |uid, cgroup: &str| lamp_ipc::caller::Caller {
        pid: 812,
        uid,
        unit: lamp_ipc::caller::unit_of(cgroup),
    };
    let lampos = Some(LAMPOS);
    for cgroup in [
        CONTROL_CGROUP,
        "0::/lampos.slice/lampos-parts.slice/lamp-control.service/worker\n",
        "0::/system.slice/lamp-control.service\n",
        "1:name=systemd:/lampos.slice/lampos-parts.slice/lamp-control.service\n",
    ] {
        assert!(
            serve::control_may(Some(&caller(LAMPOS, cgroup)), lampos),
            "{cgroup}"
        );
    }
    for (uid, cgroup, why) in [
        (
            LAMPOS,
            "0::/lampos.slice/lampos-parts.slice/lamp-skills.service\n",
            "another part as lampos",
        ),
        (
            LAMPOS,
            "0::/lampos.slice/lampos-parts.slice/lamp-eyes.service\n",
            "the eyes, which ask faces.sock",
        ),
        (
            LAMPOS,
            "0::/system.slice/next-npucheck-probe-1.service\n",
            "a transient systemd-run --uid=lampos",
        ),
        (
            LAMPOS,
            "0::/user.slice/user-990.slice/user@990.service/app.slice/lamp-control.service\n",
            "a user's own unit of that name",
        ),
        (
            LAMPOS,
            "0::/user.slice/user-990.slice/session-3.scope\n",
            "a login shell as lampos",
        ),
        (LAMPOS, "", "a caller gone before its unit was read"),
        (0, CONTROL_CGROUP, "lamp-control's unit as root"),
        (1000, CONTROL_CGROUP, "lamp-control's unit as another user"),
        (
            0,
            "0::/user.slice/user-0.slice/session-1.scope\n",
            "root's shell",
        ),
    ] {
        assert!(
            !serve::control_may(Some(&caller(uid, cgroup)), lampos),
            "{why}"
        );
    }
    assert!(
        !serve::control_may(None, lampos),
        "a caller the kernel did not name"
    );
    assert!(
        !serve::control_may(Some(&caller(LAMPOS, CONTROL_CGROUP)), None),
        "lamp-npu's own user unknown"
    );
}

#[test]
fn a_refused_caller_is_said_by_unit_and_uid_only() {
    assert_eq!(
        serve::refused_line(Some("next-npucheck-probe-1.service"), Some(990), 1),
        "npu.sock: a connection from next-npucheck-probe-1.service as uid 990 refused: only lamp-control.service as lamp-npu's own user may ask (1 refused so far)"
    );
    assert_eq!(
        serve::refused_line(None, Some(0), 3),
        "npu.sock: a connection from no system service as uid 0 refused: only lamp-control.service as lamp-npu's own user may ask (3 refused so far)"
    );
    assert_eq!(
        serve::refused_line(None, None, 4),
        "npu.sock: a connection from a caller the kernel did not name refused: only lamp-control.service as lamp-npu's own user may ask (4 refused so far)"
    );
}

/// Through the socket's accept: anyone but lamp-control is closed before
/// its line is read, unanswered and counted, and its `pose` never runs;
/// lamp-control as lampos is answered both ops, as before.
#[test]
fn the_socket_answers_lamp_control_alone_and_closes_anyone_else_unanswered() {
    let rig = Rig::new(fake_movenet(), true);
    rig.shelve(&rig.key.clone(), b"a model's bytes", "movenet");
    // The model fetched and kept, so a pose let through would run. The
    // setup ask is a second back, past every heat's rate limit: the
    // socket's asks below, on the real clock, are never `busy` behind it
    // however fast this host runs them.
    let setup = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("a clock a second old");
    assert_eq!(rig.pose("c_0", setup, OPEN)["code"], "preparing");
    assert_eq!(rig.run_jobs(), 1);
    let runs = || rig.fake.runs.load(std::sync::atomic::Ordering::SeqCst);
    let pose =
        json!({"op": "pose", "client": "c_1", "jpeg": STANDARD.encode(jpeg(64, 48))}).to_string();
    let status = r#"{"op":"status"}"#;
    let refused: [(serve::Resolve, &str); 6] = [
        (
            named(
                "0::/lampos.slice/lampos-parts.slice/lamp-skills.service\n",
                LAMPOS,
            ),
            "another part as lampos",
        ),
        (
            named("0::/system.slice/next-npucheck-probe-1.service\n", LAMPOS),
            "a transient unit as lampos",
        ),
        (named(CONTROL_CGROUP, 0), "lamp-control's unit as root"),
        (
            named(
                "0::/user.slice/user-990.slice/user@990.service/app.slice/lamp-control.service\n",
                LAMPOS,
            ),
            "a user's own unit of that name",
        ),
        (named("", LAMPOS), "a caller whose unit could not be read"),
        (Arc::new(|_| None), "a caller the kernel did not name"),
    ];
    for (k, (resolve, why)) in refused.into_iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let callers = serve::Callers::new(resolve, Some(LAMPOS));
        let socket = served(&rig, dir.path(), callers.clone());
        assert_eq!(ask(&socket, status), None, "{why}: status answered");
        assert_eq!(ask(&socket, &pose), None, "{why}: pose answered");
        assert_eq!(callers.refused(), 2, "{why} ({k})");
    }
    assert_eq!(runs(), 0, "a refused pose ran");
    // lamp-control.service as lampos: both answered, nothing refused.
    let dir = tempfile::tempdir().unwrap();
    let callers = as_control();
    let socket = served(&rig, dir.path(), callers.clone());
    let answer = ask(&socket, status).expect("lamp-control's status answered");
    assert_eq!(answer["pose"]["state"], "ready", "{answer}");
    let answer = ask(&socket, &pose).expect("lamp-control's pose answered");
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        answer["pose"]["keypoints"].as_array().map(Vec::len),
        Some(17)
    );
    assert_eq!(runs(), 1);
    assert_eq!(callers.refused(), 0);
}

/// The product's check on the socket's accept, the peer named by the
/// kernel: this test process is not lamp-control.service (off Linux no unit
/// is named at all), so it is closed unanswered even as lamp-npu's own
/// user. Without the check at accept, it would be answered.
#[test]
fn the_products_check_closes_a_caller_that_is_not_lamp_control() {
    let rig = Rig::new(fake_movenet(), false);
    let dir = tempfile::tempdir().unwrap();
    let me = rustix::process::geteuid().as_raw();
    let callers = serve::control_only(Some(me));
    let socket = served(&rig, dir.path(), callers.clone());
    assert_eq!(ask(&socket, r#"{"op":"status"}"#), None);
    assert_eq!(callers.refused(), 1);
    // The same service, its peers named lamp-control: answered.
    let dir = tempfile::tempdir().unwrap();
    let socket = served(&rig, dir.path(), as_control());
    assert!(ask(&socket, r#"{"op":"status"}"#).is_some());
}
