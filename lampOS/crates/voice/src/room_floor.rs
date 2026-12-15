/// The echo tail excluded by the name detector after the lamp speaks.
pub const ECHO_TAIL_US: u64 = 1_500_000;

/// How far the room microphone rose over its quiet (`room/sound`), sampled
/// every 100 ms as the provider worker samples it for `busy-near`, kept 30 s:
/// whether an utterance was said close to the lamp. Without the bus, never.
pub struct Rise {
    bus: Option<lamp_bus::Bus>,
    sampled_us: u64,
    rises: std::collections::VecDeque<(u64, f32)>,
}

impl Rise {
    pub fn from_environment() -> Self {
        let bus = (std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() == Some("on"))
            .then(|| {
                std::env::var_os(lamp_bus::ROOT_VARIABLE)
                    .filter(|root| !root.is_empty())
                    .unwrap_or_else(|| lamp_bus::DEFAULT_ROOT.into())
            })
            .and_then(|root| lamp_bus::Bus::new(std::path::Path::new(&root)).ok());
        Self::on(bus)
    }

    fn on(bus: Option<lamp_bus::Bus>) -> Self {
        Self {
            bus,
            sampled_us: 0,
            rises: std::collections::VecDeque::new(),
        }
    }

    /// Call often; reads the bus at most every 100 ms.
    pub fn sample(&mut self, now_us: u64) {
        let Some(bus) = &self.bus else { return };
        if now_us.saturating_sub(self.sampled_us) < 100_000 {
            return;
        }
        self.sampled_us = now_us;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        if let Some(level) = bus
            .latest(lamp_msgs::RoomSound::TOPIC)
            .ok()
            .flatten()
            .filter(|message| now_ms.saturating_sub(message.header.at_unix_ms) < 1_000)
            .and_then(|message| message.parse::<lamp_msgs::RoomSound>().ok())
            .filter(|level| !level.own_voice)
            && let Some(floor) = level.floor_db
        {
            self.rises.push_back((now_us, level.level_db - floor));
        }
        while self
            .rises
            .front()
            .is_some_and(|(at, _)| now_us.saturating_sub(*at) > 30_000_000)
        {
            self.rises.pop_front();
        }
    }

    /// Whether the room microphone rose the near rule's bar
    /// ([`crate::attention::near_rise_db`]) or more since `from_us`.
    pub fn close_since(&self, from_us: u64) -> bool {
        self.most_since(from_us)
            .is_some_and(|rise| rise >= crate::attention::near_rise_db())
    }

    /// The largest rise since `from_us`; none without a reading.
    pub fn most_since(&self, from_us: u64) -> Option<f32> {
        self.rises
            .iter()
            .filter(|(at, _)| *at >= from_us)
            .map(|(_, rise)| *rise)
            .reduce(f32::max)
    }
}

/// How many blocks of other people's speech, as it fades, there must be to
/// move the floor: about three seconds' worth.
const ENOUGH_BLOCKS: f32 = 300.0;
/// Three decibels above the middle of it.
const ABOVE: u8 = 23;
/// What has been heard fades by half in about two and a half minutes.
const FADE_A_SECOND: f32 = 0.9954;
const BINS: usize = 64;

pub struct RoomFloor {
    /// Faded counts of blocks by level, four steps of the scale to a bin.
    heard: [f32; BINS],
    faded_us: u64,
    floor: u8,
    /// Where the room's talk alone would put it; none with too little.
    unbounded: Option<u8>,
}

impl RoomFloor {
    /// Record the room level while keeping the configured threshold.
    pub fn new(lowest: u8, now_us: u64) -> Self {
        Self {
            heard: [0.0; BINS],
            faded_us: now_us,
            floor: lowest,
            unbounded: None,
        }
    }

    /// One 10 ms block of speech, this loud, that was not for the lamp.
    pub fn not_for_the_lamp(&mut self, level: u8) {
        self.heard[usize::from(level) * BINS / 256] += 1.0;
    }

    /// Call often. Fades what was heard once a second and says where the
    /// floor is now.
    pub fn at(&mut self, now_us: u64) -> u8 {
        let seconds = now_us.saturating_sub(self.faded_us) / 1_000_000;
        if seconds > 0 {
            self.faded_us += seconds * 1_000_000;
            let fade = FADE_A_SECOND.powi(seconds.min(3_600) as i32);
            let mut total = 0.0;
            for count in &mut self.heard {
                *count *= fade;
                total += *count;
            }
            self.unbounded = if total < ENOUGH_BLOCKS {
                None
            } else {
                // The level half of it is under.
                let mut under = 0.0;
                let mut middle = 0usize;
                for (bin, count) in self.heard.iter().enumerate() {
                    under += count;
                    if under >= total / 2.0 {
                        middle = bin;
                        break;
                    }
                }
                let level = (middle * 256 / BINS + 256 / BINS / 2) as u8;
                Some(level.saturating_add(ABOVE))
            };
        }
        self.floor
    }

    /// Where the room's talk alone would put the floor, before its lowest
    /// and highest levels are applied; nothing when too little was heard.
    /// For the record: it shows what a wider range would do in a room
    /// before anyone gives it one.
    pub fn unbounded(&self) -> Option<u8> {
        self.unbounded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rise is taken from `room/sound` at most every 100 ms, never while
    /// the lamp's own voice is in it, and kept 30 s; close since a moment
    /// means a big enough rise at or after it.
    #[test]
    fn a_rise_is_taken_from_the_room_sound_without_the_lamps_own_voice_and_kept_thirty_seconds() {
        let root = std::path::PathBuf::from(format!("/tmp/lvr-rise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut sound = bus
            .publisher_declared(
                lamp_msgs::RoomSound::TOPIC,
                &lamp_msgs::RoomSound::declaration(),
                "test",
            )
            .unwrap();
        let mut say = |level_db: f32, own_voice: bool| {
            let level = lamp_msgs::RoomSound {
                level_db,
                floor_db: Some(-60.0),
                own_voice,
            };
            sound.publish_json(1, &level).unwrap();
        };
        let mut rise = Rise::on(Some(lamp_bus::Bus::new(&root).unwrap()));
        let near = crate::attention::NEAR_RISE_DB;
        say(-60.0 + near, false);
        rise.sample(1_000_000);
        assert!(rise.close_since(1_000_000));
        assert!(!rise.close_since(1_000_001));
        assert_eq!(rise.most_since(1_000_000), Some(near));
        assert_eq!(rise.most_since(1_000_001), None);
        // Within 100 ms of the last sample, the bus is not read.
        say(-60.0 + near + 10.0, false);
        rise.sample(1_050_000);
        assert!(!rise.close_since(1_050_000));
        // The lamp's own voice is no one close.
        say(-30.0, true);
        rise.sample(1_200_000);
        assert!(!rise.close_since(1_100_000));
        // A small rise is not close; the big one is gone after 30 s.
        say(-60.0 + near - 1.0, false);
        rise.sample(31_100_000);
        assert!(!rise.close_since(0));
        let _ = std::fs::remove_dir_all(root);
    }

    const S: u64 = 1_000_000;
    /// The face's scale for a level in dBFS.
    fn level(db: f32) -> u8 {
        ((db + 48.0) * 255.0 / 34.0).round() as u8
    }
    #[test]
    fn the_floor_is_fixed_while_room_levels_are_recorded() {
        let mut floor = RoomFloor::new(level(-28.0), 0);
        for second in 1..=300u64 {
            for _ in 0..80 {
                floor.not_for_the_lamp(level(-20.0));
            }
            assert_eq!(floor.at(second * S), level(-28.0));
        }
        // What the room alone would ask for is still known.
        assert!(
            floor
                .unbounded()
                .is_some_and(|wanted| wanted > level(-28.0))
        );
    }
}
