//! The senses a real lamp has and the virtual one had not (the developer
//! kit's programs listen to them): how loud the room is (`ears/level`) and a
//! sudden sound (`ears/sudden`), said as lamp-ears says them, and what the
//! person is doing (`room/activity`) and that they stood up and left
//! (`room/stood_up`), as lamp-eyes says them. No model and no microphone:
//! the room is quiet until `lamp-sim clap DIR`, and the person is the
//! `people` count; `lamp-sim sat MINUTES DIR` makes this sitting that old, so
//! that a program waiting for a long one can be tried at once.
use lamp_bus::{Bus, Publisher, Subscriber};
use lamp_msgs::{Activity, RoomActivity, RoomSound, StoodUp, SuddenSound, Voice, VoiceState};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// The quiet of the stand-in's room, a clap's loudest tenth, and the level while `lamp-sim sound` is heard, in dBFS.
pub const QUIET_DB: f32 = -55.0;
pub const CLAP_DB: f32 = -20.0;
pub const SOUND_DB: f32 = -30.0;
/// How long a played sound is in the level: as long as its class is scored (stimuli.rs).
const SOUND_FOR_US: u64 = 1_500_000;
/// As the eyes: gone this long before it is said they stood up and left.
const STOOD_GONE_US: u64 = 2_000_000;
/// `ears/level` is said ten times a second.
const LEVEL_EVERY: Duration = Duration::from_millis(100);
/// The lamp's own voice is in the level until this long after it stopped.
const OWN_VOICE_TAIL_US: u64 = 500_000;

/// The sitting, from the `people` count, by this boot's monotonic clock (us).
#[derive(Debug, Default)]
pub struct Sitting {
    /// When this sitting's first face was; none before the first.
    first_us: Option<u64>,
    /// How much older than that `sat` made it: kept apart, as the clock
    /// counts from boot and may be younger than the sitting asked for.
    before_us: u64,
    /// The last look with a face.
    last_us: u64,
    /// Since when the state has been what it is.
    since_us: u64,
    here: bool,
    /// The leaving has been said.
    told: bool,
}

impl Sitting {
    /// A sitting that has seen nobody, from `now_us`.
    pub fn new(now_us: u64) -> Sitting {
        Sitting {
            since_us: now_us,
            ..Sitting::default()
        }
    }

    /// One look: what to say of the person, and once whether they left.
    pub fn look(&mut self, now_us: u64, count: usize) -> (RoomActivity, Option<StoodUp>) {
        let here = count > 0;
        if here != self.here {
            self.here = here;
            self.since_us = now_us;
        }
        let mut stood = None;
        if here {
            let gap_us = u64::from(RoomActivity::SITTING_GAP_S) * 1_000_000;
            if self.first_us.is_none() || now_us.saturating_sub(self.last_us) > gap_us {
                self.first_us = Some(now_us);
                self.before_us = 0;
            }
            self.last_us = now_us;
            self.told = false;
        } else if let Some(first_us) = self.first_us
            && !self.told
            && now_us.saturating_sub(self.last_us) >= STOOD_GONE_US
        {
            self.told = true;
            stood = Some(StoodUp {
                sitting_s: seconds(
                    self.before_us
                        .saturating_add(self.last_us.saturating_sub(first_us)),
                ),
                side: None,
            });
        }
        let sitting_s = match self.first_us {
            Some(first_us) if here => seconds(
                self.before_us
                    .saturating_add(now_us.saturating_sub(first_us)),
            ),
            _ => 0,
        };
        let activity = RoomActivity {
            state: if here {
                Activity::AtDesk
            } else {
                Activity::Away
            },
            for_s: seconds(now_us.saturating_sub(self.since_us)),
            sitting_s,
            baseline: false,
            yawns: 0,
        };
        (activity, stood)
    }

    /// This sitting began `seconds` ago, if someone is at the desk.
    pub fn sat(&mut self, now_us: u64, seconds: u64) {
        if self.here {
            self.first_us = Some(now_us);
            self.before_us = seconds.saturating_mul(1_000_000);
        }
    }
}

fn seconds(us: u64) -> u32 {
    u32::try_from(us / 1_000_000).unwrap_or(u32::MAX)
}

pub struct Senses {
    dir: PathBuf,
    level: Publisher,
    sudden: Publisher,
    activity: Publisher,
    stood: Publisher,
    voice: Subscriber,
    sitting: Sitting,
    speaking: bool,
    spoke_us: Option<u64>,
    level_said_us: Option<u64>,
    activity_said_us: Option<u64>,
    /// Claps not yet heard, and whether the last tenth was one.
    claps: usize,
    clapped: bool,
    /// Until when a played sound is in the level.
    loud_until_us: u64,
    real_voice: bool,
}

impl Senses {
    pub fn on(bus: &Bus, dir: &Path, now_us: u64) -> io::Result<Senses> {
        let mut activity =
            bus.publisher_declared(RoomActivity::TOPIC, &RoomActivity::declaration(), "eyes")?;
        activity.expires_after(Some(RoomActivity::LASTS));
        let mut stood = bus.publisher_declared(StoodUp::TOPIC, &StoodUp::declaration(), "eyes")?;
        stood.expires_after(Some(StoodUp::LASTS));
        Ok(Senses {
            dir: dir.to_owned(),
            level: bus.publisher_declared(RoomSound::TOPIC, &RoomSound::declaration(), "ears")?,
            sudden: bus.publisher_declared(
                SuddenSound::TOPIC,
                &SuddenSound::declaration(),
                "ears",
            )?,
            activity,
            stood,
            voice: bus.subscribe_typed(VoiceState::TOPIC, "sim_senses", VoiceState::TYPE)?,
            sitting: Sitting::new(now_us),
            speaking: false,
            spoke_us: None,
            level_said_us: None,
            activity_said_us: None,
            claps: 0,
            clapped: false,
            loud_until_us: 0,
            real_voice: false,
        })
    }

    /// Beside the real voice, whose microphone is real: no `ears/level` is made up. A clap by hand
    /// is still told on `ears/sudden`.
    pub fn beside_real_voice(mut self) -> Senses {
        self.real_voice = true;
        self
    }

    /// One tick, several a tenth of a second: `count` is how many are in view.
    pub fn step(&mut self, now_us: u64, count: usize) -> io::Result<()> {
        while let Some(message) = self.voice.recv(Duration::ZERO)? {
            if let Ok(voice) = serde_json::from_slice::<VoiceState>(&message.payload) {
                let speaking = voice.state == Voice::Speaking;
                if self.speaking && !speaking {
                    self.spoke_us = Some(now_us);
                }
                self.speaking = speaking;
            }
        }
        self.claps += claps_taken(&self.dir);
        if taken(&self.dir.join("loud")).is_some() {
            self.loud_until_us = now_us.saturating_add(SOUND_FOR_US);
        }
        let due = |said: Option<u64>, every: Duration| {
            said.is_none_or(|at| now_us.saturating_sub(at) >= every.as_micros() as u64)
        };
        if due(self.level_said_us, LEVEL_EVERY) {
            let own_voice = self.speaking
                || self
                    .spoke_us
                    .is_some_and(|at| now_us.saturating_sub(at) < OWN_VOICE_TAIL_US);
            // A quiet tenth between two claps, or they are one longer sound.
            let clap = self.claps > 0 && !self.clapped;
            self.clapped = clap;
            if !self.real_voice {
                let level = RoomSound {
                    level_db: match (clap, now_us < self.loud_until_us) {
                        (true, _) => CLAP_DB,
                        (false, true) => SOUND_DB,
                        (false, false) => QUIET_DB,
                    },
                    floor_db: Some(QUIET_DB),
                    own_voice,
                };
                self.level.publish_json(now_us, &level)?;
            }
            if clap {
                self.claps -= 1;
                let sudden = SuddenSound {
                    peak_db: CLAP_DB,
                    floor_db: QUIET_DB,
                    loud_ms: 60,
                    short: true,
                    ago_ms: 100,
                };
                self.sudden.publish_json(now_us, &sudden)?;
            }
            // On the tenth, not on the tick that found it due: ten a second
            // however the ticks fall.
            let every_us = LEVEL_EVERY.as_micros() as u64;
            self.level_said_us = Some(match self.level_said_us {
                Some(at) if now_us.saturating_sub(at) < 2 * every_us => at + every_us,
                _ => now_us,
            });
        }
        if let Some(minutes) = taken(&self.dir.join("sat"))
            && let Ok(minutes) = minutes.trim().parse::<u64>()
        {
            self.sitting.sat(now_us, minutes.saturating_mul(60));
            self.activity_said_us = None;
        }
        // A change is told at once, the rest once a second.
        let changed = (count > 0) != self.sitting.here;
        let leaving = count == 0 && self.sitting.first_us.is_some() && !self.sitting.told;
        if changed || leaving || due(self.activity_said_us, RoomActivity::EVERY) {
            let (activity, stood) = self.sitting.look(now_us, count);
            if changed || due(self.activity_said_us, RoomActivity::EVERY) {
                self.activity.publish_json(now_us, &activity)?;
                self.activity_said_us = Some(now_us);
            }
            if let Some(stood) = stood {
                self.stood.publish_json(now_us, &stood)?;
            }
        }
        Ok(())
    }
}

/// `lamp-sim clap DIR`: one more clap for the running lamp, a line each, so that two given before it
/// looks are two.
pub fn clap(dir: &Path) -> io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("clap"))?;
    file.write_all(b"clap\n")
}

/// `lamp-sim sound CLASS DIR`: the room is loud for as long as the class is heard, so `ears/level` rises as with a real sound.
pub fn loud(dir: &Path) -> io::Result<()> {
    std::fs::write(dir.join("loud"), "")
}

/// The claps given since the last look, ten at most. Moved aside before it is read: a clap given
/// meanwhile starts a new file.
fn claps_taken(dir: &Path) -> usize {
    let aside = dir.join("clap.taking");
    if std::fs::rename(dir.join("clap"), &aside).is_err() {
        return 0;
    }
    taken(&aside).map_or(0, |text| text.lines().count().min(10))
}

/// The file's text, and the file removed; none if there is none.
fn taken(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_bus::Message;

    const S: u64 = 1_000_000;

    fn look(sitting: &mut Sitting, at_s: u64, count: usize) -> (RoomActivity, Option<StoodUp>) {
        let said = sitting.look(1_000 * S + at_s * S, count);
        assert!(said.0.check().is_ok(), "{:?}", said.0);
        said
    }

    #[test]
    fn a_person_in_view_is_at_the_desk_and_the_sitting_counts() {
        let mut sitting = Sitting::new(1_000 * S);
        let (away, stood) = look(&mut sitting, 4, 0);
        assert_eq!(
            (away.state, away.for_s, away.sitting_s),
            (Activity::Away, 4, 0)
        );
        assert!(stood.is_none(), "nobody was there to leave");
        look(&mut sitting, 10, 1);
        let (here, _) = look(&mut sitting, 25, 1);
        assert_eq!(
            (here.state, here.for_s, here.sitting_s),
            (Activity::AtDesk, 15, 15)
        );
        assert!(
            !here.baseline,
            "the stand-in never says leaning in or head down"
        );
    }

    #[test]
    fn leaving_is_away_at_once_and_stood_up_once_two_seconds_later() {
        let mut sitting = Sitting::new(1_000 * S);
        look(&mut sitting, 0, 1);
        look(&mut sitting, 60, 1);
        let (gone, stood) = look(&mut sitting, 61, 0);
        assert_eq!((gone.state, gone.sitting_s), (Activity::Away, 0));
        assert!(stood.is_none(), "not yet: they may be looking aside");
        let (_, stood) = look(&mut sitting, 62, 0);
        assert_eq!(
            stood,
            Some(StoodUp {
                sitting_s: 60,
                side: None
            })
        );
        assert!(look(&mut sitting, 63, 0).1.is_none(), "said once");
    }

    #[test]
    fn back_at_once_is_no_leaving_and_a_short_gap_keeps_the_sitting() {
        let mut sitting = Sitting::new(1_000 * S);
        look(&mut sitting, 0, 1);
        look(&mut sitting, 29, 1);
        assert!(look(&mut sitting, 30, 0).1.is_none());
        assert!(look(&mut sitting, 31, 1).1.is_none());
        assert!(look(&mut sitting, 40, 1).1.is_none());
        look(&mut sitting, 50, 0);
        let (back, _) = look(&mut sitting, 150, 1);
        assert_eq!(back.sitting_s, 150, "a gap of 100 s is forgiven");
        look(&mut sitting, 160, 0);
        let (anew, _) = look(&mut sitting, 281, 1);
        assert_eq!(anew.sitting_s, 0, "a gap over 120 s starts a new sitting");
    }

    #[test]
    fn a_sitting_can_be_made_old_and_leaving_says_so() {
        let mut sitting = Sitting::new(1_000 * S);
        look(&mut sitting, 0, 1);
        sitting.sat(1_001 * S, 3_000);
        let (here, _) = look(&mut sitting, 1, 1);
        assert_eq!(here.sitting_s, 3_000);
        look(&mut sitting, 2, 0);
        let (_, stood) = look(&mut sitting, 4, 0);
        assert!(stood.unwrap().sitting_s >= 3_000);
    }

    fn next<T: serde::de::DeserializeOwned>(from: &mut Subscriber) -> Option<T> {
        let message: Option<Message> = from.recv(Duration::from_millis(500)).unwrap();
        message.map(|m| serde_json::from_slice(&m.payload).unwrap())
    }

    #[test]
    fn the_room_is_quiet_a_clap_is_one_loud_tenth_and_the_lamps_voice_is_marked() {
        let root = crate::test_root().join(format!("lsm-senses-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("lamp");
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let now = lamp_ipc::monotonic_us();
        let mut senses = Senses::on(&bus, &dir, now).unwrap();
        let mut levels = bus
            .subscribe_typed(RoomSound::TOPIC, "test", RoomSound::TYPE)
            .unwrap();
        let mut claps = bus
            .subscribe_typed(SuddenSound::TOPIC, "test", SuddenSound::TYPE)
            .unwrap();
        let mut level = |senses: &mut Senses, at_ms: u64| {
            senses.step(now + at_ms * 1_000, 1).unwrap();
            let said: RoomSound = next(&mut levels).expect("a level each tenth");
            assert!(said.check().is_ok(), "{said:?}");
            said
        };
        let quiet = level(&mut senses, 0);
        assert_eq!(
            (quiet.level_db, quiet.floor_db, quiet.own_voice),
            (QUIET_DB, Some(QUIET_DB), false)
        );
        std::fs::write(dir.join("clap"), "clap").unwrap();
        assert_eq!(level(&mut senses, 100).level_db, CLAP_DB);
        let sudden: SuddenSound = next(&mut claps).expect("the clap is told");
        assert!(sudden.check().is_ok() && sudden.short, "{sudden:?}");
        assert!(!dir.join("clap").exists(), "taken once");
        assert_eq!(level(&mut senses, 200).level_db, QUIET_DB);
        let mut voice = bus
            .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
            .unwrap();
        voice
            .publish_json(
                now + 250_000,
                &VoiceState {
                    state: Voice::Speaking,
                },
            )
            .unwrap();
        assert!(level(&mut senses, 300).own_voice);
        voice
            .publish_json(
                now + 350_000,
                &VoiceState {
                    state: Voice::Resting,
                },
            )
            .unwrap();
        assert!(
            level(&mut senses, 400).own_voice,
            "its tail, under half a second"
        );
        assert!(!level(&mut senses, 1_000).own_voice);
        loud(&dir).unwrap();
        assert_eq!(level(&mut senses, 1_100).level_db, SOUND_DB);
        assert_eq!(level(&mut senses, 2_500).level_db, SOUND_DB);
        assert_eq!(level(&mut senses, 2_700).level_db, QUIET_DB);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A bus, a lamp folder and the senses on them, with the ears' two topics heard.
    fn ears(tag: &str) -> (PathBuf, PathBuf, Senses, Subscriber, Subscriber, u64) {
        let root = crate::test_root().join(format!("lsm-ears-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("lamp");
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let now = lamp_ipc::monotonic_us();
        let senses = Senses::on(&bus, &dir, now).unwrap();
        let levels = bus
            .subscribe_typed(RoomSound::TOPIC, "test", RoomSound::TYPE)
            .unwrap();
        let sudden = bus
            .subscribe_typed(SuddenSound::TOPIC, "test", SuddenSound::TYPE)
            .unwrap();
        (root, dir, senses, levels, sudden, now)
    }

    #[test]
    fn two_claps_before_one_look_are_two_sounds_with_quiet_between() {
        let (root, dir, mut senses, mut levels, mut sudden, now) = ears("pair");
        clap(&dir).unwrap();
        clap(&dir).unwrap();
        let mut heard = Vec::new();
        for tenth in 0..5 {
            senses.step(now + tenth * 100_000, 0).unwrap();
            heard.push(next::<RoomSound>(&mut levels).unwrap().level_db);
        }
        assert_eq!(heard, [CLAP_DB, QUIET_DB, CLAP_DB, QUIET_DB, QUIET_DB]);
        for _ in 0..2 {
            assert!(next::<SuddenSound>(&mut sudden).is_some());
        }
        assert!(next::<SuddenSound>(&mut sudden).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn beside_the_real_voice_no_level_is_made_up_and_a_clap_is_still_told() {
        let (root, dir, senses, mut levels, mut sudden, now) = ears("real");
        let mut senses = senses.beside_real_voice();
        senses.step(now, 0).unwrap();
        clap(&dir).unwrap();
        senses.step(now + 100_000, 0).unwrap();
        assert!(next::<SuddenSound>(&mut sudden).is_some(), "by hand");
        assert!(
            next::<RoomSound>(&mut levels).is_none(),
            "the microphone's to say"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
