use lamp_bus::Bus;
use lamp_eyes::{
    bus_out::{BusOut, Camera},
    faces::Face,
};
use lamp_msgs::{Faces, HumanAttention};
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("attention-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn face() -> Face {
    Face {
        x: 200.0,
        y: 100.0,
        width: 160.0,
        height: 180.0,
        score: 0.95,
        marks: [
            (240.0, 150.0),
            (300.0, 150.0),
            (270.0, 185.0),
            (250.0, 215.0),
            (290.0, 215.0),
        ],
    }
}

#[test]
fn off_declares_nothing_and_on_leaves_the_original_faces_payload_unchanged() {
    let dir = Temp::new("off");
    let bus = Bus::new(&dir.0).unwrap();
    let mut out = BusOut::on(&bus).unwrap();
    let at = lamp_ipc::monotonic_us().max(1);
    out.saw(&[face()], &[], (640, 480), at);
    out.attention_matched(0, true, at, Some(1));
    out.attention_finish(at, at + 10, Some(1), Some(1));
    out.attention_unavailable(at + 20);
    assert!(!out.attention_enabled());
    assert!(bus.declaration(HumanAttention::TOPIC).unwrap().is_none());
    assert!(bus.latest(HumanAttention::TOPIC).unwrap().is_none());
    let before: Faces = bus.latest(Faces::TOPIC).unwrap().unwrap().parse().unwrap();
    out.say_attention(&bus).unwrap();
    out.saw(&[face()], &[], (640, 480), at + 1000);
    out.attention_matched(0, true, at + 1000, Some(1));
    out.attention_finish(at + 1000, at + 1010, Some(1), Some(1));
    let after: Faces = bus.latest(Faces::TOPIC).unwrap().unwrap().parse().unwrap();
    assert_eq!(before, after);
    let message = bus.latest(HumanAttention::TOPIC).unwrap().unwrap();
    let attention: HumanAttention = message.parse().unwrap();
    attention.check().unwrap();
    assert_eq!(message.header.source, HumanAttention::SOURCE);
    assert_eq!(message.header.at_us, at + 1000);
    assert_eq!(attention.faces[0].id, after.faces[0].id);
    assert!(attention.faces[0].known);
    assert_eq!(attention.faces[0].facing_lamp, after.faces[0].facing);
    assert_eq!(attention.faces[0].mouth_moving, None);
    assert_eq!(
        bus.declaration(HumanAttention::TOPIC).unwrap(),
        Some(HumanAttention::declaration())
    );
}

#[test]
fn camera_closure_and_obsolete_grants_clear_the_topic_without_freshening_a_frame() {
    let dir = Temp::new("close");
    let bus = Bus::new(&dir.0).unwrap();
    let mut out = BusOut::on(&bus).unwrap();
    out.say_attention(&bus).unwrap();
    let at = lamp_ipc::monotonic_us().max(1);
    out.saw(&[face()], &[], (640, 480), at);
    out.attention_matched(0, true, at, Some(1));
    out.attention_finish(at, at + 800_000, Some(1), Some(1));
    let first = bus.latest(HumanAttention::TOPIC).unwrap().unwrap();
    assert_eq!(first.header.at_us, at);
    assert_eq!(
        first.header.expires_ms,
        Some(if first.header.clock.is_some() {
            2000
        } else {
            1200
        })
    );
    out.tick(at + 900_000);
    assert_eq!(
        bus.latest(HumanAttention::TOPIC)
            .unwrap()
            .unwrap()
            .header
            .seq,
        first.header.seq
    );
    out.report(Camera::Closed, 0, 0, at + 950_000);
    assert_eq!(
        bus.latest(HumanAttention::TOPIC)
            .unwrap()
            .unwrap()
            .parse::<HumanAttention>()
            .unwrap(),
        HumanAttention::default()
    );
    out.saw(&[face()], &[], (640, 480), at + 1_000_000);
    out.attention_matched(0, true, at + 1_000_000, Some(1));
    out.attention_finish(at + 1_000_000, at + 1_010_000, Some(1), Some(2));
    assert!(
        !bus.latest(HumanAttention::TOPIC)
            .unwrap()
            .unwrap()
            .parse::<HumanAttention>()
            .unwrap()
            .observed
    );
    out.saw(&[face()], &[], (640, 480), at + 1_600_000);
    out.attention_finish(at + 1_600_000, at + 1_610_000, Some(2), Some(2));
    assert!(
        !bus.latest(HumanAttention::TOPIC)
            .unwrap()
            .unwrap()
            .parse::<HumanAttention>()
            .unwrap()
            .faces[0]
            .known
    );
}
