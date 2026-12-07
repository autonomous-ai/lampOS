//! What a person does in front of the lamp, made by hand, so that the
//! examples that react can run on the virtual lamp: the air, a hand, words
//! heard. Each is a file in the lamp's folder that `lamp-sim air|hand|hear`
//! writes and the running lamp takes (and removes) within 200 ms, then says
//! on the bus as the part that senses it would. No model runs.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{
    AirFeel, AirState, BoardState, ClockStamp, ControlGesture, ControlIntent, ControlSource, Doing,
    Gesture, HandTrack, HeadPet, HumanDoing, NameHeard, OwnVoiceEvidence, Pause, SoundClasses,
    SoundScores, SoundWindow, Speech, TouchEvent, TouchGesture, TouchIntent, TouchSource,
};
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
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

/// The button's gestures `lamp-sim gesture` makes (`pet` is the head's).
pub const GESTURES: [&str; 4] = ["tap", "double", "hold", "pet"];
/// What `lamp-sim saw` says the person was seen doing.
pub const SEEN: [&str; 3] = ["drink", "eat", "break"];
/// The board is said this often while a temperature is set, as the health program does.
const BOARD_EVERY: Duration = Duration::from_secs(5);

/// The gesture `word` makes, as `lamp-controls` would say it of a button or a head.
fn gesture_of(word: &str, count: u64, now_us: u64) -> Option<ControlGesture> {
    let (source, name, gesture, intent, duration_us) = match word {
        "tap" => (
            ControlSource::Button,
            "button",
            Gesture::Tap,
            ControlIntent::Stop,
            120_000,
        ),
        "double" => (
            ControlSource::Button,
            "button",
            Gesture::DoubleTap,
            ControlIntent::Stop,
            400_000,
        ),
        "hold" => (
            ControlSource::Button,
            "button",
            Gesture::LongPress,
            ControlIntent::SoftwareMute,
            2_000_000,
        ),
        "pet" => (
            ControlSource::Headpad,
            "head",
            Gesture::Pet,
            ControlIntent::Pet,
            800_000,
        ),
        _ => return None,
    };
    Some(ControlGesture {
        stamp: ClockStamp {
            clock_id: crate::boot_id(),
            at_us: now_us,
            sequence: count,
        },
        session_id: "lamp-sim".to_owned(),
        source,
        name: name.to_owned(),
        gesture,
        intent,
        duration_us: duration_us.min(now_us),
        released_us: now_us,
        enabled: true,
    })
}

/// A drink, a meal or a stretch just seen; the others not seen for ten minutes.
fn doing_of(word: &str) -> Option<HumanDoing> {
    let last = match word {
        "drink" => Doing::Drinking,
        "eat" => Doing::Eating,
        "break" => Doing::Break,
        _ => return None,
    };
    let ago = |seen: Doing| if seen == last { 0 } else { 600 };
    Some(HumanDoing {
        drank_s_ago: ago(Doing::Drinking),
        ate_s_ago: ago(Doing::Eating),
        break_s_ago: ago(Doing::Break),
        last,
        confidence: 0.9,
    })
}

/// A board at `celsius`, its other numbers a quiet lamp's.
fn board_at(celsius: f32, uptime_s: u64) -> BoardState {
    BoardState {
        temperature_c: [("lamp-sim".to_owned(), celsius)].into(),
        cpu_load: 0.1,
        memory_used: 0.3,
        disk_free: 0.7,
        uptime_s,
        wifi_dbm: Some(-50),
        clock_synced: Some(true),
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
    touches: u64,
    air: Publisher,
    air_set: Option<AirState>,
    air_said: Option<Instant>,
    wave: Option<(u64, Instant)>,
    gesture: Publisher,
    gestures: u64,
    name: Publisher,
    doing: Publisher,
    pause: Publisher,
    board: Publisher,
    board_set: Option<f32>,
    board_said: Option<Instant>,
}

impl Stimuli {
    pub fn on(bus: &Bus, dir: &Path) -> io::Result<Stimuli> {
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
            touches: 0,
            air: bus.publisher_declared(AirState::TOPIC, &AirState::declaration(), "air")?,
            air_set: None,
            air_said: None,
            wave: None,
            gesture: bus.publisher_declared(
                ControlGesture::TOPIC,
                &ControlGesture::declaration(),
                "controls",
            )?,
            gestures: 0,
            name: bus.publisher_declared(NameHeard::TOPIC, &NameHeard::declaration(), "name")?,
            doing: bus.publisher_declared(HumanDoing::TOPIC, &HumanDoing::declaration(), "seen")?,
            pause: bus.publisher_declared(Pause::TOPIC, &Pause::declaration(), "keeper")?,
            board: bus.publisher_declared(
                BoardState::TOPIC,
                &BoardState::declaration(),
                "health",
            )?,
            board_set: None,
            board_said: None,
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
        if let Some(class) = take(&self.dir.join("sound")) {
            let class = class.trim().to_owned();
            if SOUND_CLASSES.contains(&class.as_str()) {
                self.sound_on = Some((class, Instant::now()));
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
        if let Some(word) = take(&self.dir.join("gesture"))
            && let Some(gesture) = gesture_of(word.trim(), self.gestures + 1, now_us)
        {
            self.gestures += 1;
            self.gesture.publish_json(now_us, &gesture)?;
        }
        if take(&self.dir.join("name")).is_some() {
            let heard = NameHeard {
                score: 0.9,
                ago_ms: 600,
            };
            self.name.publish_json(now_us, &heard)?;
        }
        if let Some(word) = take(&self.dir.join("saw"))
            && let Some(doing) = doing_of(word.trim())
        {
            self.doing.publish_json(now_us, &doing)?;
        }
        if let Some(word) = take(&self.dir.join("pause")) {
            let paused = word.trim() == "on";
            self.pause.publish_json(now_us, &Pause { paused })?;
        }
        if let Some(text) = take(&self.dir.join("board")) {
            self.board_set = text.trim().parse().ok().filter(|c: &f32| c.is_finite());
            self.board_said = None;
        }
        if let Some(celsius) = self.board_set
            && self.board_said.is_none_or(|at| at.elapsed() >= BOARD_EVERY)
        {
            let board = board_at(celsius, now_us / 1_000_000);
            self.board.publish_json(now_us, &board)?;
            self.board_said = Some(Instant::now());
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
    use lamp_msgs::{
        BoardState, ControlGesture, ControlIntent, Doing, Gesture, HumanDoing, NameHeard, Pause,
    };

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

    /// Writes the file a `lamp-sim` word writes, takes one look, and gives what `topic` then says.
    fn by_hand<T: serde::de::DeserializeOwned>(
        tag: &str,
        topic: &str,
        type_name: &str,
        file: &str,
        text: &str,
    ) -> Option<T> {
        let dir = crate::test_root().join(format!("lsh-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut stimuli = Stimuli::on(&bus, &dir).unwrap();
        let mut heard = bus.subscribe_typed(topic, "test", type_name).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
        stimuli.step().unwrap();
        let said = heard
            .recv(Duration::from_millis(500))
            .unwrap()
            .map(|message| message.parse().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
        said
    }

    #[test]
    fn a_gesture_by_hand_is_one_controls_would_say() {
        for (word, gesture, intent) in [
            ("tap", Gesture::Tap, ControlIntent::Stop),
            ("double", Gesture::DoubleTap, ControlIntent::Stop),
            ("hold", Gesture::LongPress, ControlIntent::SoftwareMute),
            ("pet", Gesture::Pet, ControlIntent::Pet),
        ] {
            let said: ControlGesture = by_hand(
                word,
                ControlGesture::TOPIC,
                ControlGesture::TYPE,
                "gesture",
                word,
            )
            .expect(word);
            assert!(said.check().is_ok() && said.enabled, "{said:?}");
            assert_eq!((said.gesture, said.intent), (gesture, intent), "{word}");
        }
        let none: Option<ControlGesture> = by_hand(
            "no",
            ControlGesture::TOPIC,
            ControlGesture::TYPE,
            "gesture",
            "shake",
        );
        assert!(none.is_none());
    }

    #[test]
    fn the_name_a_drink_a_pause_and_the_boards_heat_can_be_set_by_hand() {
        let name: NameHeard =
            by_hand("n", NameHeard::TOPIC, NameHeard::TYPE, "name", "name").expect("name/heard");
        assert!(name.check().is_ok() && name.score > 0.5, "{name:?}");

        let doing: HumanDoing = by_hand("d", HumanDoing::TOPIC, HumanDoing::TYPE, "saw", "drink")
            .expect("humans/doing");
        assert!(doing.check().is_ok(), "{doing:?}");
        assert_eq!((doing.last, doing.drank_s_ago), (Doing::Drinking, 0));
        assert!(doing.ate_s_ago > 0 && doing.break_s_ago > 0, "{doing:?}");

        let pause: Pause =
            by_hand("p", Pause::TOPIC, Pause::TYPE, "pause", "on").expect("lamp/pause");
        assert!(pause.paused);
        let resumed: Pause =
            by_hand("r", Pause::TOPIC, Pause::TYPE, "pause", "off").expect("lamp/pause");
        assert!(!resumed.paused);

        let board: BoardState = by_hand("b", BoardState::TOPIC, BoardState::TYPE, "board", "71.5")
            .expect("board/state");
        assert!(board.check().is_ok(), "{board:?}");
        assert_eq!(board.temperature_c.get("lamp-sim"), Some(&71.5));
    }

    #[test]
    fn what_a_hand_does_is_said_as_the_documented_messages() {
        let dir = crate::test_root().join(format!("lsm-typed-hand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut stimuli = Stimuli::on(&bus, &dir).unwrap();
        for (topic, type_name) in [
            ("voice/heard", Speech::TYPE),
            ("humans/hands/tracked", HandTrack::TYPE),
            ("controls/touch", TouchEvent::TYPE),
            ("controls/pet", HeadPet::TYPE),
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
}
