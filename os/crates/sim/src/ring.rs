//! The ring's stand-in: the light the lamp draws, from the claims on
//! `light/request`, and the camera's and microphone's marks it must show
//! (`light/mark`) and say it showed (`light/mark_drawn`). The 32 pixels are
//! kept for a viewer. No SPI, no timing of a real WS2812 chain.
use pai_bus::{Bus, Publisher, Subscriber};
use pai_msgs::{
    Light, LightPattern, LightRequest, MarkKind, PatternKind, Priority, RingMark, RingMarkDrawn,
};
use serde_json::{Value, json};
use std::{io, time::Duration};

/// Pixels on the ring.
pub const PIXELS: usize = 32;
/// The ring's own name on the bus.
const SOURCE: &str = "ring";

/// What the lamp shows when nothing asks: on, warm, at its lowest, as a new lamp's ring starts (pai-voice `ring_light::first`,
/// the app's "default") and as `pai sim`'s rests. Off is something a person asks for (`light/command`).
fn rest() -> Light {
    Light {
        on: true,
        colour: "warm".to_owned(),
        level: 1,
    }
}

/// At most this many askers are kept at once (pai-voice `ring_requests.rs` `MOST_SOURCES`).
const MOST_SOURCES: usize = 16;

/// One asker's claim: each asker (`claim.source`) has one, its newest, as pai-voice's ring keeps them (`ring_requests.rs`).
struct Held {
    request: LightRequest,
    /// The order the claim was taken in: the newest of equal priority is shown, and a renewal keeps its place.
    order: u64,
    /// When this claim began, on the monotonic clock: kept while it is renewed without a gap.
    began_us: u64,
    /// Sent before a person's light read in the same look: it gives way as if it had come first.
    before_person: bool,
}

/// A claim below a person's own gives way to the person's light asked after the claim began (or read in the same look, sent before it); its
/// asker's renewals do not bring it back, its next claim after it lapsed does (pai-voice `ring_requests.rs` `given_way`).
fn given_way(held: &Held, person_at_us: Option<u64>) -> bool {
    held.request.claim.priority < Priority::Person
        && (held.before_person || person_at_us.is_some_and(|at| held.began_us < at))
}

/// The pattern's light as last shown: its cycles count from `since_us`, and a renewal keeps that (`pai-voice`'s ring does the same,
/// ring_light.rs); another asker, light or pattern starts afresh.
struct Moving {
    source: String,
    light: Light,
    pattern: LightPattern,
    since_us: u64,
}

pub struct Ring {
    requests: Subscriber,
    /// The person's own light (`light/command`, the executive's: "make the light blue"): lasting, the ring rests in it when no claim holds.
    commands: Subscriber,
    person: Option<Light>,
    /// When the person last asked for their own light, on the monotonic clock.
    person_at_us: Option<u64>,
    marks: Subscriber,
    drawn: Publisher,
    state: Publisher,
    mark_drawn: Publisher,
    held: Vec<Held>,
    taken: u64,
    moving: Option<Moving>,
    shown: Option<Light>,
    last_said_us: u64,
    last_mark_said: std::collections::HashMap<String, u64>,
    /// Each held mark's asker and when its claim lapses.
    marks_held: std::collections::HashMap<String, u64>,
    pub pixels: [[u8; 3]; PIXELS],
    /// The pattern the shown light moves in, if any.
    pattern: Option<LightPattern>,
    /// When a camera mark and a microphone mark were last asked, on the monotonic clock.
    pub camera_marked_us: u64,
    pub microphone_marked_us: u64,
    pub speaker_marked_us: u64,
}

impl Ring {
    pub fn on(bus: &Bus) -> io::Result<Ring> {
        Ok(Ring {
            requests: bus.subscribe_typed(LightRequest::TOPIC, SOURCE, LightRequest::TYPE)?,
            commands: bus.subscribe_typed(Light::TOPICS[0], SOURCE, Light::TYPE)?,
            person: None,
            person_at_us: None,
            marks: bus.subscribe_typed(RingMark::TOPIC, SOURCE, RingMark::TYPE)?,
            drawn: bus.publisher_declared("light/drawn", &Light::declaration(), SOURCE)?,
            state: bus.publisher_declared(Light::TOPICS[1], &Light::declaration(), SOURCE)?,
            mark_drawn: bus.publisher_declared(
                RingMarkDrawn::TOPIC,
                &RingMarkDrawn::declaration(),
                RingMarkDrawn::SOURCE,
            )?,
            held: Vec::new(),
            taken: 0,
            moving: None,
            shown: None,
            last_said_us: 0,
            last_mark_said: Default::default(),
            marks_held: Default::default(),
            pixels: [[0; 3]; PIXELS],
            pattern: None,
            camera_marked_us: 0,
            microphone_marked_us: 0,
            speaker_marked_us: 0,
        })
    }

    /// Take a request read at `now` (pai-voice `ring_requests.rs` `take`): it replaces its asker's earlier one; renewed while that one
    /// still holds it is the same claim, from when it began; with a time already passed it gives the light back.
    fn take(&mut self, request: LightRequest, clock_id: &str, now: u64, before_person: bool) {
        if request.check().is_err() || request.claim.clock_id != clock_id {
            return;
        }
        let was = self
            .held
            .iter()
            .position(|held| held.request.claim.source == request.claim.source)
            .map(|at| self.held.swap_remove(at))
            .filter(|held| held.request.claim.holds_at(clock_id, now));
        if !request.claim.holds_at(clock_id, now) {
            return;
        }
        self.held
            .retain(|held| held.request.claim.holds_at(clock_id, now));
        if self.held.len() >= MOST_SOURCES {
            return;
        }
        let (began_us, before_person, order) = match was {
            Some(held) => (held.began_us, held.before_person, held.order),
            None => {
                self.taken += 1;
                (now, before_person, self.taken)
            }
        };
        self.held.push(Held {
            request,
            order,
            began_us,
            before_person,
        });
    }

    /// One look: take what came, draw, say it. Never waits long.
    pub fn step(&mut self, clock_id: &str) -> io::Result<()> {
        let now = pai_ipc::monotonic_us();
        // The newest wall-clock stamp of a person's light read in this look: a request sent at or before it is the older wish.
        let mut person_in_look: Option<u64> = None;
        while let Some(message) = self.commands.recv(Duration::from_millis(1))? {
            if let Ok(light) = message.parse::<Light>() {
                self.person = Some(light);
                self.person_at_us = Some(now);
                let at = message.header.at_unix_ms;
                person_in_look = Some(person_in_look.map_or(at, |newest| newest.max(at)));
            }
        }
        while let Some(message) = self.requests.recv(Duration::from_millis(2))? {
            let Ok(request) = message.parse::<LightRequest>() else {
                continue;
            };
            let before_person = person_in_look.is_some_and(|at| message.header.at_unix_ms <= at);
            self.take(request, clock_id, now, before_person);
        }
        self.held
            .retain(|held| held.request.claim.holds_at(clock_id, now));
        // The claim shown: the highest priority, the newest of equal ones, of those that have not given way to the person's light.
        let person_at_us = self.person_at_us;
        let shown = self
            .held
            .iter()
            .filter(|held| !given_way(held, person_at_us))
            .max_by_key(|held| (held.request.claim.priority, held.order))
            .map(|held| &held.request);
        let light = shown
            .map(|request| request.light.clone())
            .or_else(|| self.person.clone())
            .unwrap_or_else(rest);
        // The pattern moves a light the asker did not draw pixel by pixel
        // (its `pixels` are "at rest, without a pattern": arbitration.rs).
        let moving = shown
            .filter(|request| request.pixels.is_none() && request.light.on)
            .and_then(|request| {
                let pattern = request.pattern?;
                let source = request.claim.source.clone();
                let since_us = match &self.moving {
                    Some(was)
                        if was.source == source
                            && was.light == request.light
                            && was.pattern == pattern =>
                    {
                        was.since_us
                    }
                    _ => now,
                };
                Some(Moving {
                    source,
                    light: request.light.clone(),
                    pattern,
                    since_us,
                })
            });
        self.pattern = moving.as_ref().map(|moving| moving.pattern);
        self.pixels = match (&moving, shown.and_then(|request| request.pixels.as_ref())) {
            (Some(m), _) => self::moving(&light, m.pattern, now.saturating_sub(m.since_us)),
            (None, Some(pixels)) => {
                let mut all = [[0u8; 3]; PIXELS];
                for (slot, pixel) in all.iter_mut().zip(pixels) {
                    *slot = *pixel;
                }
                all
            }
            (None, None) => [colour_of(&light); PIXELS],
        };
        self.moving = moving;
        let changed = self.shown.as_ref() != Some(&light);
        if changed || now.saturating_sub(self.last_said_us) >= 1_000_000 {
            self.last_said_us = now;
            self.shown = Some(light.clone());
            let said = json!({"on": light.on, "colour": light.colour, "level": light.level});
            self.drawn.publish_json(now, &said)?;
            self.state.publish_json(now, &said)?;
        }
        // The marks: each held mark stays drawn until its claim lapses, and
        // the ring says so every 250 ms, as long as it draws it.
        while let Some(message) = self.marks.recv(Duration::ZERO)? {
            let Ok(mark) = message.parse::<RingMark>() else {
                continue;
            };
            match mark.kind {
                MarkKind::Camera => self.camera_marked_us = now,
                MarkKind::Microphone => self.microphone_marked_us = now,
                MarkKind::Speaker => self.speaker_marked_us = now,
            }
            self.marks_held
                .insert(mark.claim.source.clone(), mark.claim.until_us);
        }
        self.marks_held.retain(|_, until| *until > now);
        let due: Vec<String> = self
            .marks_held
            .keys()
            .filter(|source| {
                now.saturating_sub(self.last_mark_said.get(*source).copied().unwrap_or(0))
                    >= RingMarkDrawn::EVERY_US
            })
            .cloned()
            .collect();
        for source in due {
            self.last_mark_said.insert(source.clone(), now);
            self.mark_drawn.publish_json(
                now,
                &RingMarkDrawn {
                    source,
                    clock_id: clock_id.to_owned(),
                    at_us: now,
                },
            )?;
        }
        Ok(())
    }

    /// The ring as a viewer reads it: the pixels as drawn at this moment,
    /// and the pattern's name while a light moves in one (absent otherwise,
    /// so a steady light's view is what it always was).
    pub fn view(&self) -> Value {
        let shown = self.shown.clone().unwrap_or_else(rest);
        let mut view = json!({
            "on": shown.on, "colour": shown.colour, "level": shown.level,
            "pixels": self.pixels.iter().map(|p| format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2])).collect::<Vec<_>>(),
        });
        if let (Some(pattern), Some(object)) = (self.pattern, view.as_object_mut()) {
            object.insert("pattern".to_owned(), json!(kind_name(pattern.kind)));
        }
        view
    }
}

/// The colour a light shows on every pixel, at its level (1 to 5).
fn colour_of(light: &Light) -> [u8; 3] {
    if !light.on {
        return [0; 3];
    }
    drawn(light, f32::from(light.level.clamp(1, 5)) / 5.0)
}

/// A pattern's name as the pattern's own wire spelling.
fn kind_name(kind: PatternKind) -> &'static str {
    match kind {
        PatternKind::Breathe => "breathe",
        PatternKind::Candle => "candle",
        PatternKind::Pulse => "pulse",
    }
}

/// The light's colour at `share` of the full level (level 5 is 1.0), under
/// the real ring's cap (level/5 of 120 a channel).
fn drawn(light: &Light, share: f32) -> [u8; 3] {
    let tint = Light::TINTS
        .iter()
        .find(|(name, _)| *name == light.colour)
        .map(|(_, t)| *t)
        .unwrap_or([1.0, 1.0, 1.0]);
    // The cap first, then the tint: the order the steady light has always had.
    let scale = share * 120.0;
    [0, 1, 2].map(|k| (tint[k] * scale).round() as u8)
}

/// How far under its level a candle dips at most (ring_face.rs `CANDLE_DIP`).
const CANDLE_DIP: f32 = 0.2;
/// How much brighter than the level a pulse's arc is at its middle
/// (ring_face.rs `PULSE_RISE`).
const PULSE_RISE: f32 = 1.35;

/// The 32 pixels of a light moving in `pattern`, `age_us` after it was first
/// drawn. The shapes, periods and bounds are pai-voice's own:
/// `crates/voice/src/ring_face.rs` `moving` (the sine of a breath from `low`
/// to the level, a candle's two waves of two and three lobes up to a fifth
/// under the level, a pulse's arc a sixth of the ring wide, up to 1.35 times
/// the level, once around over the period and then the steady light); the
/// period is the pattern's own, `LightPattern::check`'s bounds hold it
/// (breathe 4 to 12 s, candle 1 to 4 s, pulse 3 to 6 s). Level shares are
/// the sim's linear level/5 (the real ring's glow table is its own).
fn moving(light: &Light, pattern: LightPattern, age_us: u64) -> [[u8; 3]; PIXELS] {
    use std::f32::consts::{PI, TAU};
    let top = f32::from(light.level.clamp(1, 5)) / 5.0;
    let period_us = (u64::from(pattern.period_ms) * 1_000).max(1);
    let cycles = (age_us as f64 / period_us as f64) as f32;
    let mut all = [[0u8; 3]; PIXELS];
    for (pixel, slot) in all.iter_mut().enumerate() {
        let angle = TAU * pixel as f32 / PIXELS as f32;
        let share = match pattern.kind {
            PatternKind::Breathe => {
                let bottom = f32::from(pattern.low.clamp(1, 5)) / 5.0;
                bottom + (top - bottom) * (0.5 - 0.5 * (TAU * cycles).cos())
            }
            PatternKind::Candle => {
                let wander = 0.5
                    + 0.3 * (TAU * cycles + 2.0 * angle).sin()
                    + 0.2 * (TAU * cycles / 1.618 - 3.0 * angle + 1.1).sin();
                top * (1.0 - CANDLE_DIP * wander.clamp(0.0, 1.0))
            }
            PatternKind::Pulse if cycles < 1.0 => {
                let apart = (angle - TAU * cycles).rem_euclid(TAU);
                let apart = apart.min(TAU - apart);
                let width = TAU / 6.0;
                let near = if apart < width {
                    0.5 + 0.5 * (PI * apart / width).cos()
                } else {
                    0.0
                };
                top + ((top * PULSE_RISE).min(1.0) - top) * near
            }
            PatternKind::Pulse => top,
        };
        *slot = drawn(light, share);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::{Claim, Priority};

    fn light(colour: &str, level: u8) -> Light {
        Light {
            on: true,
            colour: colour.to_owned(),
            level,
        }
    }

    fn pattern(kind: PatternKind, period_ms: u32, low: u8) -> LightPattern {
        LightPattern {
            kind,
            period_ms,
            low,
        }
    }

    /// The brightest channel of a pixel, as a share of the cap (level 5 is 120).
    fn bright(pixel: [u8; 3]) -> u8 {
        pixel.into_iter().max().unwrap_or(0)
    }

    /// Each pattern's pixels, over its period, in `steps` looks.
    fn over(light: &Light, p: LightPattern, steps: u64) -> Vec<[[u8; 3]; PIXELS]> {
        let period_us = u64::from(p.period_ms) * 1_000;
        (0..steps)
            .map(|k| moving(light, p, period_us * k / steps))
            .collect()
    }

    #[test]
    fn every_tint_at_every_level_is_what_the_old_expression_gave() {
        for (name, tint) in Light::TINTS {
            for level in 1..=5u8 {
                let scale = f32::from(level.clamp(1, 5)) / 5.0 * 120.0;
                let old = [0, 1, 2].map(|k| (tint[k] * scale).round() as u8);
                assert_eq!(colour_of(&light(name, level)), old, "{name} at {level}");
            }
        }
    }

    #[test]
    fn a_breath_goes_between_its_low_and_the_level_and_back_in_one_period() {
        let l = light("white", 4);
        let p = pattern(PatternKind::Breathe, 6_000, 1);
        let looks = over(&l, p, 60);
        let lows = bright(drawn(&l, 1.0 / 5.0));
        let tops = bright(colour_of(&l));
        let seen: Vec<u8> = looks.iter().map(|all| bright(all[0])).collect();
        assert_eq!(seen[0], lows, "a breath starts at its low");
        assert!(seen.iter().all(|b| (lows..=tops).contains(b)), "{seen:?}");
        assert!(seen[30] >= tops - 1, "half a period on it is at the level");
        // The whole ring breathes together.
        assert!(looks.iter().all(|all| all.iter().all(|px| *px == all[0])));
    }

    #[test]
    fn a_candle_wanders_under_the_level_and_not_alike_on_every_pixel() {
        let l = light("orange", 4);
        let p = pattern(PatternKind::Candle, 1_500, 1);
        let top = colour_of(&l);
        let looks = over(&l, p, 30);
        for all in &looks {
            for px in all {
                // A fifth under the level at most, and never over it.
                assert!(
                    (0..3)
                        .all(|k| px[k] <= top[k]
                            && f32::from(px[k]) >= f32::from(top[k]) * 0.8 - 1.0),
                    "{px:?} vs {top:?}"
                );
            }
        }
        assert_ne!(looks[0], looks[10], "it moves over its period");
        assert!(
            looks.iter().any(|all| all.iter().any(|px| *px != all[0])),
            "the pixels are not all the same at a moment"
        );
        // The colour never shifts: a pixel's channels keep the tint's ratio.
        let first = looks[3][5];
        assert!(first[0] >= first[1] && first[1] >= first[2], "{first:?}");
    }

    #[test]
    fn a_pulse_sends_one_arc_around_then_rests_at_the_level() {
        let l = light("blue", 3);
        let p = pattern(PatternKind::Pulse, 4_000, 1);
        let rest = colour_of(&l);
        let looks = over(&l, p, 40);
        let top_of = |all: &[[u8; 3]; PIXELS]| all.iter().map(|px| bright(*px)).max().unwrap_or(0);
        assert!(
            top_of(&looks[10]) > bright(rest),
            "the arc is brighter than the level"
        );
        assert!(top_of(&looks[10]) <= 120, "and under the real ring's cap");
        // The arc is somewhere else a quarter period later.
        let place = |all: &[[u8; 3]; PIXELS]| (0..PIXELS).max_by_key(|k| bright(all[*k])).unwrap();
        assert_ne!(place(&looks[5]), place(&looks[20]));
        // After a period: the steady light.
        assert_eq!(moving(&l, p, 4_000_000), [rest; PIXELS]);
        assert_eq!(moving(&l, p, 9_000_000), [rest; PIXELS]);
    }

    /// A ring on a bus of its own, asked by a test.
    fn asked(name: &str) -> (Ring, pai_bus::Publisher, String, std::path::PathBuf) {
        let root = crate::test_root().join(format!("lsm-ring-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = Bus::new(&root).unwrap();
        let ring = Ring::on(&bus).unwrap();
        let asker = bus
            .publisher_declared(LightRequest::TOPIC, &LightRequest::declaration(), "skills")
            .unwrap();
        (ring, asker, "test-boot".to_owned(), root)
    }

    fn request(
        light: Light,
        pattern: Option<LightPattern>,
        until_ms: u64,
        clock: &str,
    ) -> LightRequest {
        LightRequest {
            claim: Claim {
                source: "skill:test".to_owned(),
                priority: Priority::Skill,
                clock_id: clock.to_owned(),
                until_us: pai_ipc::monotonic_us() + until_ms * 1_000,
            },
            light,
            pattern,
            fade_ms: None,
            pixels: None,
        }
    }

    /// Every asker's camera mark is drawn and said drawn on `light/mark_drawn` under its own source, as the voice's ring does: the
    /// developer kit's `camera/jpeg` (`bridge:camera`) as much as a computer's camera stream (`control:<client>`), so the kit's
    /// bridge, which sends a frame only within a second of that word, shows the camera here too.
    #[test]
    fn every_asker_s_mark_the_kit_bridge_s_included_is_said_drawn() {
        let (mut ring, _asker, clock, root) = asked("marks");
        let bus = Bus::new(&root).unwrap();
        let mut marks = bus
            .publisher_declared(RingMark::TOPIC, &RingMark::declaration(), "bridge")
            .unwrap();
        let mut said = bus
            .subscribe_typed(RingMarkDrawn::TOPIC, "test", RingMarkDrawn::TYPE)
            .unwrap();
        let now_us = pai_ipc::monotonic_us();
        for source in ["bridge:camera", "control:c_1"] {
            let mark = RingMark {
                claim: Claim {
                    source: source.to_owned(),
                    priority: Priority::Skill,
                    clock_id: clock.clone(),
                    until_us: now_us + 2_000_000,
                },
                kind: MarkKind::Camera,
                blink: false,
            };
            marks.publish_json(now_us, &mark).unwrap();
        }
        ring.step(&clock).unwrap();
        let mut heard = Vec::new();
        while let Ok(Some(message)) = said.recv(Duration::from_millis(200)) {
            assert_eq!(message.header.source, RingMarkDrawn::SOURCE);
            let drawn = message.parse::<RingMarkDrawn>().unwrap();
            assert_eq!(drawn.clock_id, clock);
            heard.push(drawn.source);
            if heard.len() == 2 {
                break;
            }
        }
        heard.sort();
        assert_eq!(heard, ["bridge:camera", "control:c_1"]);
        assert!(ring.camera_marked_us > 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_ring_says_what_it_shows_as_a_light() {
        let (_ring, _asker, _clock, root) = asked("typed");
        let bus = Bus::new(&root).unwrap();
        for topic in ["light/drawn", Light::TOPICS[1]] {
            let declared = bus.declaration(topic).unwrap();
            assert_eq!(declared.map(|d| d.type_name).as_deref(), Some(Light::TYPE));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_lamp_nobody_has_asked_anything_rests_lit_warm() {
        let (mut ring, _asker, clock, root) = asked("rest");
        ring.step(&clock).unwrap();
        let view = ring.view();
        assert_eq!(view["on"], true);
        assert_eq!(view["colour"], "warm");
        assert_eq!(view["level"], 1);
        assert!(bright(ring.pixels[0]) > 0);
        let _ = std::fs::remove_dir_all(root);
    }

    /// `light_off` is the person's own light, off: it holds against the lit rest, and after a program's light has come and gone.
    #[test]
    fn a_light_turned_off_stays_off() {
        let (mut ring, mut asker, mut person, clock, root) = with_person("stays-off");
        let off = Light {
            on: false,
            colour: "warm".to_owned(),
            level: 1,
        };
        person.publish_json(1, &off).unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(ring.view()["on"], false);
        assert_eq!(ring.pixels, [[0; 3]; PIXELS]);
        // A request made after it shows while it holds, and leaves the light off when it lapses.
        std::thread::sleep(Duration::from_millis(30));
        asker
            .publish_json(1, &request(light("blue", 3), None, 300, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(ring.view()["colour"], "blue");
        std::thread::sleep(Duration::from_millis(400));
        ring.step(&clock).unwrap();
        assert_eq!(ring.view()["on"], false);
        assert_eq!(ring.pixels, [[0; 3]; PIXELS]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_light_without_a_pattern_is_the_steady_view_it_always_was() {
        let (mut ring, mut asker, clock, root) = asked("steady");
        let l = light("warm", 3);
        asker
            .publish_json(1, &request(l.clone(), None, 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        let expected = json!({
            "on": true, "colour": "warm", "level": 3,
            "pixels": vec![format!("#{:02x}{:02x}{:02x}", colour_of(&l)[0], colour_of(&l)[1], colour_of(&l)[2]); PIXELS],
        });
        // The old formula, written out: the tint at level/5 of 120 a channel.
        let tint = Light::TINTS.iter().find(|(n, _)| *n == "warm").unwrap().1;
        let old = [0, 1, 2].map(|k| (tint[k] * (3.0f32 / 5.0 * 120.0)).round() as u8);
        assert_eq!(colour_of(&l), old);
        // The same text, key for key and byte for byte (no `pattern` key).
        assert_eq!(ring.view().to_string(), expected.to_string());
        std::thread::sleep(Duration::from_millis(60));
        ring.step(&clock).unwrap();
        assert_eq!(ring.view().to_string(), expected.to_string());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_pattern_is_named_in_the_view_and_ends_with_a_new_plain_light() {
        let (mut ring, mut asker, clock, root) = asked("ends");
        let l = light("white", 4);
        let p = pattern(PatternKind::Breathe, 4_000, 1);
        asker
            .publish_json(1, &request(l.clone(), Some(p), 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        let first = ring.view();
        assert_eq!(first["pattern"], "breathe");
        assert_eq!(first["pixels"].as_array().unwrap().len(), PIXELS);
        std::thread::sleep(Duration::from_millis(300));
        ring.step(&clock).unwrap();
        assert_ne!(ring.view()["pixels"], first["pixels"], "it moves with time");
        // A new request without one ends it.
        asker
            .publish_json(2, &request(l.clone(), None, 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert!(ring.view().get("pattern").is_none());
        assert_eq!(ring.pixels, [colour_of(&l); PIXELS]);
        // And a pattern's light that lapses ends it with the light.
        asker
            .publish_json(3, &request(l, Some(p), 100, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(ring.view()["pattern"], "breathe");
        std::thread::sleep(Duration::from_millis(200));
        ring.step(&clock).unwrap();
        assert!(ring.view().get("pattern").is_none());
        assert_eq!(
            ring.pixels,
            [colour_of(&rest()); PIXELS],
            "the light is back at rest"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A ring with the person's own light on its bus too (`light/command`, the executive's).
    fn with_person(
        name: &str,
    ) -> (
        Ring,
        pai_bus::Publisher,
        pai_bus::Publisher,
        String,
        std::path::PathBuf,
    ) {
        let (ring, asker, clock, root) = asked(name);
        let bus = Bus::new(&root).unwrap();
        let person = bus
            .publisher_declared(Light::TOPICS[0], &Light::declaration(), "actions")
            .unwrap();
        (ring, asker, person, clock, root)
    }

    fn claim_of(source: &str, colour: &str, until_ms: u64, clock: &str) -> LightRequest {
        let mut asked = request(light(colour, 3), None, until_ms, clock);
        asked.claim.source = source.to_owned();
        asked
    }

    fn colour_shown(ring: &Ring) -> String {
        ring.view()["colour"].as_str().unwrap().to_owned()
    }

    fn pause() {
        std::thread::sleep(Duration::from_millis(5));
    }

    /// A claim a test waits out. Long beside the steps it takes before that, so a test thread kept waiting on a busy machine does not
    /// see it end early (150 ms did, #10122).
    const SHORT_MS: u64 = 2_000;

    fn until_the_short_claim_ends() {
        std::thread::sleep(Duration::from_millis(SHORT_MS + 100));
    }

    #[test]
    fn a_person_s_newer_light_is_shown_over_an_older_skill_claim_and_its_renewals() {
        let (mut ring, mut asker, mut person, clock, root) = with_person("person-newer");
        asker
            .publish_json(1, &claim_of("skill:glow", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "red", "the claim holds the ring");
        pause();
        person.publish_json(2, &light("blue", 3)).unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(
            colour_shown(&ring),
            "blue",
            "the person's newer request wins over the older claim"
        );
        // The old claim renewed after the command stays given way, however often.
        for k in 0..3 {
            pause();
            asker
                .publish_json(3 + k, &claim_of("skill:glow", "red", 5_000, &clock))
                .unwrap();
            ring.step(&clock).unwrap();
            assert_eq!(colour_shown(&ring), "blue", "renewal {k}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_claim_queued_before_the_person_s_light_and_read_in_the_same_step_gives_way() {
        let (mut ring, mut asker, mut person, clock, root) = with_person("person-same-step");
        asker
            .publish_json(1, &claim_of("skill:glow", "red", 5_000, &clock))
            .unwrap();
        person.publish_json(2, &light("blue", 3)).unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "blue");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_claim_after_the_person_s_light_is_shown_and_the_person_s_light_returns_when_it_ends() {
        let (mut ring, mut asker, mut person, clock, root) = with_person("person-later");
        asker
            .publish_json(1, &claim_of("skill:glow", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        pause();
        person.publish_json(2, &light("blue", 3)).unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "blue");
        // Another asker's claim, genuinely later: shown over the person's light.
        std::thread::sleep(Duration::from_millis(20));
        asker
            .publish_json(3, &claim_of("skill:other", "green", SHORT_MS, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "green");
        // It ends: the person's light is back, not the old red.
        until_the_short_claim_ends();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "blue");
        // The first asker's claim still holds, so sending it again is a renewal: it stays given way, whoever held the ring between.
        asker
            .publish_json(4, &claim_of("skill:glow", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "blue");
        // Given back (a time already passed), its next claim is new and is heard.
        asker
            .publish_json(5, &claim_of("skill:glow", "red", 0, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "blue");
        asker
            .publish_json(6, &claim_of("skill:glow", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "red");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_claim_another_asker_took_over_comes_back_when_that_one_ends() {
        let (mut ring, mut asker, clock, root) = asked("two-askers");
        asker
            .publish_json(1, &claim_of("skill:a", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        asker
            .publish_json(2, &claim_of("skill:b", "green", SHORT_MS, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "green", "the newer claim takes over");
        // The first one's renewal keeps its place under the newer one.
        asker
            .publish_json(3, &claim_of("skill:a", "red", 5_000, &clock))
            .unwrap();
        ring.step(&clock).unwrap();
        assert_eq!(colour_shown(&ring), "green");
        until_the_short_claim_ends();
        ring.step(&clock).unwrap();
        assert_eq!(
            colour_shown(&ring),
            "red",
            "and it is back when the other ends"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_claim_given_way_stays_so_after_another_asker_held_the_ring() {
        for same_step in [false, true] {
            let (mut ring, mut asker, mut person, clock, root) =
                with_person(if same_step { "given-q" } else { "given" });
            asker
                .publish_json(1, &claim_of("skill:a", "red", 5_000, &clock))
                .unwrap();
            if !same_step {
                ring.step(&clock).unwrap();
                pause();
            }
            person.publish_json(2, &light("blue", 3)).unwrap();
            ring.step(&clock).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            asker
                .publish_json(3, &claim_of("skill:b", "green", SHORT_MS, &clock))
                .unwrap();
            ring.step(&clock).unwrap();
            assert_eq!(colour_shown(&ring), "green");
            until_the_short_claim_ends();
            asker
                .publish_json(4, &claim_of("skill:a", "red", 5_000, &clock))
                .unwrap();
            ring.step(&clock).unwrap();
            assert_eq!(colour_shown(&ring), "blue", "same step: {same_step}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}
