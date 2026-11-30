//! Synthetic host cost only: feed/validate/reduce 16 tracks and snapshot.
//! No bus, camera, model, lamp or recordings. Header preparation is untimed.
use lamp_bus::{Header, Kind, Message};
use lamp_msgs::{FaceAttention, HumanAttention};
use lamp_world::{
    World,
    read::{Clock, Counts, Input, feed},
};
use std::{hint::black_box, time::Instant};

fn main() {
    let observation = HumanAttention {
        observed: true,
        faces: (1..=16)
            .map(|n| FaceAttention {
                id: format!("f{n}"),
                facing_lamp: Some(true),
                mouth_moving: Some(n % 2 == 0),
                known: n % 3 == 0,
            })
            .collect(),
    };
    let mut message = Message {
        header: Header {
            topic: HumanAttention::TOPIC.into(),
            kind: Kind::Latest,
            enc: lamp_bus::JSON.into(),
            type_name: Some(HumanAttention::TYPE.into()),
            source: HumanAttention::SOURCE.into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 1,
            at_unix_ms: 1_900_000_000_000,
            expires_ms: Some(2_000),
            clock: Some("synthetic-cost-clock".into()),
        },
        payload: serde_json::to_vec(&observation).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    };
    for enabled in [false, true] {
        let mut world = World::with_attention(enabled);
        let mut counts = Counts::default();
        let mut times = Vec::with_capacity(10_000);
        for n in 1..=10_000 {
            message.header.seq = n;
            message.header.at_us = 100_000_000 + n;
            let clock = Clock {
                boot: Some("synthetic-cost-clock"),
                now_us: message.header.at_us,
                now_unix_ms: message.header.at_unix_ms,
            };
            let start = Instant::now();
            feed(
                &mut world,
                Input::Attention,
                black_box(&message),
                clock,
                &mut counts,
            );
            black_box(world.snapshot(clock.now_us, false));
            times.push(start.elapsed().as_nanos());
        }
        let first = times[0];
        times.sort_unstable();
        println!(
            "attention={enabled} faces=16 n={} first_ns={first} median_ns={} p95_ns={} max_ns={} accepted={}",
            times.len(),
            times[times.len() / 2],
            times[times.len() * 95 / 100],
            times.last().unwrap(),
            counts.received
        );
        assert_eq!(counts.received, if enabled { 10_000 } else { 0 });
    }
}
