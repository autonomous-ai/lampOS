//! Short inference calls reference the current published frame. The fixed
//! reader path is supplied by this program and never selected by a caller.
use crate::{
    faces, image, serve,
    service::{Conditions, Service},
};
use lamp_bus::{
    Bus, files,
    service::{Server, Writer},
};
use lamp_eyes::{
    bus_out,
    camera_image::{self, PublishedFrame},
    npu,
    picture::Picture,
};
use lamp_msgs::ImageRef;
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
    Pose { client: String, image: Reference },
    Faces { image: Reference },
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
        || h.kind != lamp_bus::Kind::Latest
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
    let found = lamp_eyes::faces::decode(&outputs, lamp_eyes::faces::LEAST_SCORE)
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

enum Endpoint {
    Infer(Arc<Service>),
    Faces(Arc<faces::Faces>),
}
impl Endpoint {
    fn answer(&self, bus: &Bus, body: &Value, check: &dyn Fn() -> Conditions) -> Answer {
        let ask: Ask = serde_json::from_value(body.clone()).map_err(|_| "bad_request")?;
        let picture = |image: &Reference| {
            if check().private {
                return Err("private");
            }
            read(bus, image, Path::new(camera_image::PATH)).ok_or("frame_unavailable")
        };
        match (self, ask) {
            (Self::Infer(s), Ask::Status {}) => {
                let mut status = s.status();
                if let Some(pose) = status["pose"].as_object_mut() {
                    pose.remove("why");
                }
                Ok(status)
            }
            (Self::Infer(s), Ask::Pose { client, image })
                if !client.is_empty() && client.len() <= serve::MOST_CLIENT =>
            {
                s.pose(&client, &picture(&image)?, Instant::now(), check)
                    .map_err(|e| e.code.into())
            }
            (Self::Faces(f), Ask::Faces { image }) => detect(f, &picture(&image)?, check),
            _ => Err("bad_request".into()),
        }
    }

    fn listen(self, bus: Bus, check: Check) -> io::Result<()> {
        let (name, stem, unit) = match &self {
            Self::Infer(_) => ("npu/infer", "lamp_msgs/NpuInfer", "lamp-control.service"),
            Self::Faces(_) => ("npu/faces", "lamp_msgs/NpuFaces", faces::EYES_UNIT),
        };
        let mut server = Server::bind(&bus, name, stem, "npu", &[Writer::new(unit, "lampos")])?;
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while let Ok(call) = server.recv(Duration::from_secs(1)) {
                    let Some(call) = call else { continue };
                    let result = self.answer(&bus, &call.body, &*check);
                    let _ = server.reply(call, result);
                    // A read cannot be replayed across a privacy or frame change.
                    server.clear_replies();
                }
            })?;
        Ok(())
    }
}

pub fn start(
    bus: Bus,
    service: Arc<Service>,
    faces: Option<Arc<faces::Faces>>,
    check: Check,
) -> io::Result<()> {
    Endpoint::Infer(service).listen(bus.clone(), check.clone())?;
    if let Some(f) = faces {
        Endpoint::Faces(f).listen(bus, check)?;
    }
    Ok(())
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
            heat: lamp_msgs::HeatLevel::Ok,
        };
        let status = endpoint
            .answer(&bus, &json!({"op":"status"}), &private)
            .unwrap();
        assert_eq!(status["ok"], true);
        let image = json!({"topic":"camera/image","seq":1,"boot":"0123456789abcdef"});
        let pose = json!({"op":"pose","image":image,"client":"demo"});
        assert_eq!(
            endpoint.answer(&bus, &pose, &private).unwrap_err(),
            "private"
        );
        assert_eq!(
            endpoint
                .answer(&bus, &json!({"op":"faces","image":image}), &private)
                .unwrap_err(),
            "bad_request"
        );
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
        assert!(camera.frame(&jpeg, lamp_bus::monotonic_us(), 1, &|| Some(1)));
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
}
