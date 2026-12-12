//! What a person does in front of the lamp, made by hand, so that the
//! examples that react can run on the virtual lamp: the air, a hand, words
//! heard. Each is a file in the lamp's folder that `lamp-sim air|hand|hear`
//! writes and the running lamp takes (and removes) within 200 ms, then says
//! on the bus as the part that senses it would. No model runs.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{
    AirFeel, AirState, ClockStamp, ControlGesture, HandTrack, HeadPet, OwnVoiceEvidence,
    SoundClasses, SoundScores, SoundWindow, Speech, TouchEvent, TouchGesture, TouchIntent,
    TouchSource,
};
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// The sound classes lamp-control reads from `ears/classes`.
pub const SOUND_CLASSES: [&str; 4] = ["music", "laughter", "door", "footsteps"];
/// A sound set by hand is said this often, and for this long.
const SOUND_EVERY: Duration = Duration::from_millis(500);
const SOUND_FOR: Duration = Duration::from_millis(1500);

/// The ears' message with `class` scored 0.9 (`heard`) or nothing heard.
fn sound_scores(class: &str, heard: bool, now_us: u64) -> SoundClasses {
    let at = |name: &str| if heard && name == class { 0.9 } else { 0.0 };
    SoundClasses::Scored {
        model_id: "lamp-sim".to_owned(),
        window: SoundWindow {
            start_us: now_us.saturating_sub(960_000),
            end_us: now_us,
            completed_us: now_us,
            capture_epoch: 1,
        },
        scores: SoundScores {
            speech: 0.0,
            music: at("music"),
            laughter: at("laughter"),
            door: at("door"),
            footsteps: at("footsteps"),
        },
        own_voice: OwnVoiceEvidence::Clear,
    }
}

/// The air is said this often while a reading is set, as the sensor does.
const AIR_EVERY: Duration = Duration::from_secs(5);
/// A hand wave: frames a second and how long.
const HAND_FRAMES_A_SECOND: u64 = 10;
const WAVE_FRAMES: u64 = 15;

pub struct Stimuli {
    dir: PathBuf,
    heard: Publisher,
    hands: Publisher,
    sounds: Publisher,
    sound_on: Option<(String, Instant)>,
    sound_said: Option<Instant>,
    touch: Publisher,
    pet: Publisher,
    button: Publisher,
    /// This boot's clock id, in every button gesture's stamp (what the real contract, `ControlGesture`, carries).
    clock_id: String,
    gestures: u64,
    touches: u64,
    air: Publisher,
    air_set: Option<AirState>,
    air_said: Option<Instant>,
    wave: Option<(u64, Instant)>,
}

/// The base button's gesture as `lamp_msgs::ControlGesture` is (stamp, source, intent, durations): the real typed contract, so a
/// consumer that deserializes it (not only lamp-control's reading of its fields) accepts it. What it does NOT do: lamp-controls'
/// own `controls/state` (its `latest_mute`, which the real voice's software mute reads) is made by that process from its sensors,
/// and lamp-sim runs no sensor, so a long press is told to programs as a `button` event but does not mute the real voice.
pub(crate) fn button_gesture(
    clock_id: &str,
    sequence: u64,
    now_us: u64,
    gesture: &str,
    intent: &str,
    held_us: u64,
) -> serde_json::Value {
    json!({"stamp": {"clock_id": clock_id, "at_us": now_us, "sequence": sequence},
           "enabled": true, "session_id": "lamp-sim", "source": "button", "name": "base",
           "gesture": gesture, "intent": intent, "duration_us": held_us, "released_us": now_us})
}

impl Stimuli {
    pub fn on(bus: &Bus, dir: &Path, clock_id: &str) -> io::Result<Stimuli> {
        Ok(Stimuli {
            dir: dir.to_owned(),
            heard: bus.publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")?,
            hands: bus.publisher_declared(HandTrack::TOPIC, &HandTrack::declaration(), "eyes")?,
            sounds: bus.publisher_declared(
                SoundClasses::TOPIC,
                &SoundClasses::declaration(),
                "ears",
            )?,
            sound_on: None,
            sound_said: None,
            touch: bus.publisher_declared(
                TouchEvent::TOPIC,
                &TouchEvent::declaration(),
                "controls",
            )?,
            pet: bus.publisher_declared(HeadPet::TOPIC, &HeadPet::declaration(), "controls")?,
            button: bus.publisher_declared(
                ControlGesture::TOPIC,
                &ControlGesture::declaration(),
                "controls",
            )?,
            clock_id: clock_id.to_owned(),
            gestures: 0,
            touches: 0,
            air: bus.publisher_declared(AirState::TOPIC, &AirState::declaration(), "air")?,
            air_set: None,
            air_said: None,
            wave: None,
        })
    }

    /// One look, a few times a second.
    pub fn step(&mut self) -> io::Result<()> {
        let now_us = lamp_ipc::monotonic_us();
        if let Some(text) = take(&self.dir.join("hear")) {
            let words = Speech {
                text: text.trim().to_owned(),
                finished: true,
                locale: None,
                request: None,
            };
            self.heard.publish_json(now_us, &words)?;
        }
        if let Some(kind) = take(&self.dir.join("touch")) {
            // A hand on the head, as controls says it: a tap is a quick
            // contact let go; a pet is told once for its contact.
            self.touches += 1;
            if kind.trim() == "pet" {
                self.pet.publish_json(now_us, &pet(self.touches, now_us))?;
            } else {
                self.touch
                    .publish_json(now_us, &tap(self.touches, now_us))?;
            }
        }
        if let Some(kind) = take(&self.dir.join("button")) {
            // The base's button, as controls says it (typed, `button_gesture`): a short press is a tap
            // (intent stop, under 2 s), a long press is held 2 s or more
            // (intent software_mute); `long_press` is what a program is told.
            let (gesture, intent, held_us) = if kind.trim() == "long_press" {
                ("long_press", "software_mute", 2_100_000_u64)
            } else {
                ("tap", "stop", 120_000_u64)
            };
            self.gestures += 1;
            self.button.publish_json(
                now_us,
                &button_gesture(
                    &self.clock_id,
                    self.gestures,
                    now_us,
                    gesture,
                    intent,
                    held_us,
                ),
            )?;
        }
        if let Some(class) = take(&self.dir.join("sound")) {
            let class = class.trim().to_owned();
            if SOUND_CLASSES.contains(&class.as_str()) {
                self.sound_on = Some((class, Instant::now()));
                crate::senses::loud(&self.dir)?;
                self.sound_said = None;
            } else {
                // A file written by hand: it would score every class zero, silently.
                eprintln!(
                    "lamp-sim: sound {class:?} is not one of {SOUND_CLASSES:?}; nothing heard"
                );
            }
        }
        // The class is heard for 1.5 s (scored 0.9, said every 500 ms as the ears
        // do), then said gone, so that the next one is news again.
        if let Some((class, since)) = self.sound_on.clone()
            && self.sound_said.is_none_or(|at| at.elapsed() >= SOUND_EVERY)
        {
            let over = since.elapsed() >= SOUND_FOR;
            self.sounds
                .publish_json(now_us, &sound_scores(&class, !over, now_us))?;
            self.sound_said = Some(Instant::now());
            if over {
                self.sound_on = None;
            }
        }
        if take(&self.dir.join("hand")).is_some() {
            self.wave = Some((0, Instant::now()));
        }
        if let Some((frame, started)) = self.wave {
            let due = started + Duration::from_millis(frame * 1_000 / HAND_FRAMES_A_SECOND);
            if Instant::now() >= due {
                // The palm sweeps left and right across the picture, open.
                let x = 0.5 + 0.2 * (frame as f64 * 0.9).sin();
                let hand = HandTrack {
                    x: x as f32,
                    y: 0.5,
                    size: 0.2,
                    open: true,
                    confidence: 0.95,
                };
                self.hands.publish_json(now_us, &hand)?;
                self.wave = (frame + 1 < WAVE_FRAMES).then_some((frame + 1, started));
            }
        }
        if let Some(text) = take(&self.dir.join("air")) {
            self.air_set = air_of(&text);
            self.air_said = None;
        }
        if let Some(air) = self.air_set
            && self.air_said.is_none_or(|at| at.elapsed() >= AIR_EVERY)
        {
            self.air.publish_json(now_us, &air)?;
            self.air_said = Some(Instant::now());
        }
        Ok(())
    }
}

/// Who the stand-in controls say they are, as both reader and writer.
const CONTROLS: &str = "lamp-sim";

fn stamp(sequence: u64, at_us: u64) -> ClockStamp {
    ClockStamp {
        clock_id: crate::boot_id(),
        sequence,
        at_us,
    }
}

/// A quick tap on the head, just let go, with what the real controls ask for one.
fn tap(contact: u64, now_us: u64) -> TouchEvent {
    TouchEvent {
        stamp: stamp(contact, now_us),
        session_id: CONTROLS.to_owned(),
        reader_session_id: CONTROLS.to_owned(),
        enabled: true,
        source: TouchSource::Head,
        name: "head".to_owned(),
        contact_id: contact,
        gesture: TouchGesture::Tap,
        when_speaking: TouchIntent::Attend,
        when_quiet: TouchIntent::Attend,
        when_asleep: Some(TouchIntent::Wake),
        began_us: now_us.saturating_sub(100_000),
        observed_us: now_us,
        released_us: Some(now_us),
        active_mask: 0,
        active_names: Vec::new(),
        position: None,
        toward_pad: None,
        distance: 0.0,
        speed: 0.0,
    }
}

/// A pet just told apart: three swaps in its first 800 ms.
fn pet(contact: u64, now_us: u64) -> HeadPet {
    HeadPet {
        stamp: stamp(contact, now_us),
        session_id: CONTROLS.to_owned(),
        reader_session_id: CONTROLS.to_owned(),
        enabled: true,
        contact_id: contact,
        began_us: now_us.saturating_sub(800_000),
        petted_us: now_us,
        observed_us: now_us,
        swaps: 3,
        swaps_per_second: 3.75,
        resting: false,
        ended: false,
    }
}

/// The file's text, and the file removed; none if there is none.
fn take(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(text)
}

/// Whole or not there: the running lamp reads and removes the file, and one read half written is a lost word. The temporary name is
/// each write's own: two of the page's buttons may be writing at once.
fn put_whole(dir: &Path, file: &str, text: &str) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let part = dir.join(format!(".{file}.{}.{n}", std::process::id()));
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, dir.join(file)))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

/// Makes one thing happen to the lamp in `dir`, from the words of `lamp-sim`'s own commands (`people 1`, `sound door`, `clap`, …): what
/// the command line and the page's buttons both call. `None` for words that are none of them.
pub fn do_word(dir: &Path, words: &[&str]) -> Option<io::Result<()>> {
    // A line each, not a file written over: two claps are two.
    if words == ["clap"] {
        return Some(crate::senses::clap(dir));
    }
    let (file, text) = match words {
        ["people", n] if n.parse::<u8>().is_ok() => ("people", (*n).to_owned()),
        ["hear", text] => ("hear", (*text).to_owned()),
        ["sound", class] if SOUND_CLASSES.contains(class) => ("sound", (*class).to_owned()),
        ["touch", kind @ ("tap" | "pet")] => ("touch", (*kind).to_owned()),
        ["button", kind @ ("press" | "long_press")] => ("button", (*kind).to_owned()),
        ["hand"] => ("hand", "wave".to_owned()),
        ["push"] => ("push", "a hand".to_owned()),
        ["air", reading @ ..] if !reading.is_empty() => {
            let text = reading.join(" ");
            if air_of(&text).is_none() {
                return Some(Err(io::Error::other(
                    "air takes key=value words: pm1_0 pm2_5 pm4_0 pm10 humidity temperature co2_ppm",
                )));
            }
            ("air", text)
        }
        ["sat", minutes] if minutes.parse::<u16>().is_ok() => ("sat", (*minutes).to_owned()),
        _ => return None,
    };
    Some(put_whole(dir, file, &text))
}

/// A reading from `key=value` words (`pm2_5=41 co2_ppm=1350`); the rest of
/// the sensor is unknown. None for nothing readable.
pub fn air_of(text: &str) -> Option<AirState> {
    let mut values = serde_json::Map::new();
    for word in text.split_whitespace() {
        let (key, value) = word.split_once('=')?;
        values.insert(key.to_owned(), json!(value.parse::<f64>().ok()?));
    }
    let number = |key: &str| values.get(key).and_then(Value::as_f64);
    let co2_ppm = number("co2_ppm").map(|v| v.clamp(0.0, 40_000.0) as u16);
    let air = AirState {
        pm1_0: number("pm1_0").map(|v| v as f32),
        pm2_5: number("pm2_5").map(|v| v as f32),
        pm4_0: number("pm4_0").map(|v| v as f32),
        pm10: number("pm10").map(|v| v as f32),
        humidity: number("humidity").map(|v| v as f32),
        temperature: number("temperature").map(|v| v as f32),
        co2_ppm,
        feel: AirFeel::of_co2(co2_ppm),
    };
    air.check().ok()?;
    (!values.is_empty()).then_some(air)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_set_by_hand_is_a_valid_message_that_scores_only_its_class() {
        for class in SOUND_CLASSES {
            let heard = sound_scores(class, true, 5_000_000);
            assert!(heard.check().is_ok(), "{class}");
            let json = serde_json::to_value(&heard).unwrap();
            for other in SOUND_CLASSES {
                let score = json["scores"][other].as_f64().unwrap();
                assert_eq!(score > 0.5, other == class, "{class} / {other}");
            }
            let gone = serde_json::to_value(sound_scores(class, false, 6_000_000)).unwrap();
            assert_eq!(gone["scores"][class].as_f64(), Some(0.0));
        }
    }

    #[test]
    fn a_played_sound_also_raises_the_level() {
        let root = crate::test_root().join(format!("lsm-loud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("lamp")).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut stimuli = Stimuli::on(&bus, &root.join("lamp"), "test").unwrap();
        std::fs::write(root.join("lamp").join("sound"), "laughter").unwrap();
        stimuli.step().unwrap();
        assert!(root.join("lamp").join("loud").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_reading_is_words_and_its_feel_follows_the_carbon_dioxide() {
        let air = air_of("pm2_5=41 co2_ppm=1350").unwrap();
        assert_eq!(air.pm2_5, Some(41.0));
        assert_eq!(air.co2_ppm, Some(1350));
        assert_eq!(air.feel, AirFeel::Stuffy);
        assert!(air.humidity.is_none());
    }

    #[test]
    fn nonsense_or_nothing_is_no_reading() {
        assert!(air_of("").is_none());
        assert!(air_of("co2_ppm=lots").is_none());
        assert!(air_of("humidity=900").is_none());
    }

    #[test]
    fn what_a_hand_does_is_said_as_the_documented_messages() {
        let dir = crate::test_root().join(format!("lsm-typed-hand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut stimuli = Stimuli::on(&bus, &dir, "boot-1").unwrap();
        for (topic, type_name) in [
            ("voice/heard", Speech::TYPE),
            ("humans/hands/tracked", HandTrack::TYPE),
            ("controls/touch", TouchEvent::TYPE),
            ("controls/pet", HeadPet::TYPE),
            ("controls/gesture", lamp_msgs::ControlGesture::TYPE),
        ] {
            let declared = bus.declaration(topic).unwrap();
            assert_eq!(declared.map(|d| d.type_name).as_deref(), Some(type_name));
        }
        let heard = |topic: &str| bus.subscribe(topic, "test").unwrap();
        let mut touch = heard("controls/touch");
        let mut pet = heard("controls/pet");
        let mut hand = heard("humans/hands/tracked");
        let wait = Duration::from_secs(2);
        std::fs::write(dir.join("touch"), "tap").unwrap();
        std::fs::write(dir.join("hand"), "wave").unwrap();
        stimuli.step().unwrap();
        let said: TouchEvent = touch.recv(wait).unwrap().unwrap().parse().unwrap();
        said.check().unwrap();
        assert_eq!(said.gesture, TouchGesture::Tap);
        let said: HandTrack = hand.recv(wait).unwrap().unwrap().parse().unwrap();
        said.check().unwrap();
        std::fs::write(dir.join("touch"), "pet").unwrap();
        stimuli.step().unwrap();
        let said: HeadPet = pet.recv(wait).unwrap().unwrap().parse().unwrap();
        said.check().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_button_gesture_is_the_real_typed_contract_for_both_presses() {
        use lamp_msgs::{ControlGesture, ControlIntent, Gesture};
        for (gesture, intent, held, want_gesture, want_intent) in [
            ("tap", "stop", 120_000, Gesture::Tap, ControlIntent::Stop),
            (
                "long_press",
                "software_mute",
                2_100_000,
                Gesture::LongPress,
                ControlIntent::SoftwareMute,
            ),
        ] {
            let value = button_gesture("boot-1", 7, 5_000_000, gesture, intent, held);
            let typed: ControlGesture =
                serde_json::from_value(value).expect("deserializes with its stamp");
            typed.check().expect("passes the contract's own check");
            assert_eq!((typed.gesture, typed.intent), (want_gesture, want_intent));
            assert_eq!(
                (typed.stamp.clock_id.as_str(), typed.stamp.sequence),
                ("boot-1", 7)
            );
            assert!(typed.enabled && typed.duration_us == held);
        }
    }
}
