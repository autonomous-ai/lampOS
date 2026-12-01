//! Host-only cost probe: synthetic judgments, no camera or model loaded.
//! The reported boundary is the added projection/JSON path, then that path
//! plus a local Bus publication. CPU time can be read with `/usr/bin/time`.
use lamp_bus::Bus;
use lamp_eyes::attention::Attention;
use lamp_msgs::{Face, Faces, HumanAttention, Speaking, SpeakingState};
use std::{
    hint::black_box,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const LOOKS: usize = 2_000;

fn distribution(mut us: Vec<f64>) -> serde_json::Value {
    let first = us[0];
    us.sort_by(f64::total_cmp);
    serde_json::json!({"first_us":first,"median_us":us[us.len()/2],
        "p95_us":us[us.len()*95/100],"max_us":us[us.len()-1]})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("attention-cost-{}", std::process::id()));
    std::fs::create_dir(&root)?;
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let bus = Bus::new(&root)?;
        let mut listener = bus.subscribe(HumanAttention::TOPIC, "cost")?;
        let cadence = Arc::new(AtomicU64::new(0));
        let read_cadence = Arc::clone(&cadence);
        let clock_base = Instant::now();
        let began = Instant::now();
        let mut publisher = bus.publisher_declared_with_cadence_clock(
            HumanAttention::TOPIC,
            &HumanAttention::declaration(),
            HumanAttention::SOURCE,
            move || clock_base + Duration::from_micros(read_cadence.load(Ordering::Relaxed)),
        )?;
        publisher.stamp_monotonic_clock();
        let enable_us = began.elapsed().as_secs_f64() * 1e6;
        for count in [1, 2, HumanAttention::MOST_FACES] {
            let seen = Faces {
                faces: (1..=count)
                    .map(|id| Face {
                        id: format!("f{id}"),
                        xmin: 0.1,
                        ymin: 0.2,
                        xmax: 0.3,
                        ymax: 0.4,
                        confidence: 0.9,
                        yaw: Some(0.1),
                        facing: Some(id % 2 == 1),
                        pitch: None,
                        looking: None,
                        follows: None,
                        speaking: Some(Speaking {
                            state: SpeakingState::Yes,
                            score: 0.02,
                            from: None,
                        }),
                    })
                    .collect(),
            };
            for bus_write in [false, true] {
                let mut judge = Attention::default();
                let mut samples = Vec::with_capacity(LOOKS);
                let mut bytes = 0;
                for index in 0..LOOKS {
                    // Every sample is an eligible publication; this does not
                    // disguise the 2 Hz path with mostly throttled looks.
                    // Advance the real publisher's rescan/presence cadence
                    // too, rather than benchmarking mostly skipped upkeep.
                    let at = cadence.fetch_add(500_000, Ordering::Relaxed) + 500_000;
                    let began = Instant::now();
                    judge.observe(black_box(&seen));
                    if index % 4 == 0 {
                        judge.matched("f1", true, at, Some(1));
                    }
                    let (_, value) = judge.finish(at, at + 100, Some(1), Some(1)).unwrap();
                    let payload = serde_json::to_vec(&value)?;
                    bytes = black_box(payload.len());
                    if bus_write {
                        publisher.expires_after(Some(HumanAttention::LASTS));
                        // Real wire clocks still apply to the local receiver;
                        // only the workload/housekeeping cadence is simulated.
                        publisher.publish_bytes(lamp_ipc::monotonic_us(), "json", &payload)?;
                    }
                    black_box(payload);
                    samples.push(began.elapsed().as_secs_f64() * 1e6);
                    // Consumption is outside the per-publication boundary;
                    // the process CPU total includes it. No payload is kept.
                    if bus_write && listener.recv(Duration::ZERO)?.is_none() {
                        return Err("attention cost subscriber received nothing".into());
                    }
                }
                println!(
                    "{}",
                    serde_json::json!({"faces":count,"looks":LOOKS,
                    "boundary":if bus_write {"projection_json_and_local_bus"} else {"projection_and_json"},
                    "enable_us":enable_us,"bytes":bytes,"timing":distribution(samples)})
                );
            }
        }
        Ok(())
    })();
    std::fs::remove_dir_all(&root)?;
    result
}
