//! How the air is, told to the voice.
//!
//! The lamp has an air sensor (`lamp-air`, `air/state`). A stuffy room is
//! worth one short remark from a creature that lives on the desk, and never
//! a nag: the research in `docs/creature.md` (a CO2 bird that droops, opt-in
//! air announcements) says show it quietly first and speak only when the
//! person is already talking to it. So the model is told, beside something
//! a person is saying to the lamp, that the air has been stuffy for a while,
//! and may suggest a window once if it fits. Only after the air has been
//! stuffy for ten minutes, only in a room that is not busy, and not again
//! for three hours.
//!
//! Beside every request it is also told, in one short line, how the air is
//! now in V1's bands (#9608, `skills/environment/reference/room-comfort.md`:
//! carbon dioxide over 1,000 ppm stuffy, PM2.5 over 35 µg/m³ dusty), with no
//! numbers, so a person who asks "how's the air?" is answered from the
//! sensor and never a guess: with no fresh reading, V1's "can't feel the air
//! right now", and on a lamp with no air sensor, that it has none (the lead
//! on #9608, 15:37). Temperature and humidity are left out: the sensor sits
//! in the lamp's warm base (`docs/air.md`).
//!
//! Off unless the service's environment says `on`; the product's unit
//! says it (`deploy/product/lamp-voice.service`, `LAMP_AIR_FACTS=on`).
use lamp_msgs::Health;
use std::time::Duration;

/// Where the coordinator reads whether the air is told. `on` only.
pub const ENVIRONMENT: &str = "LAMP_AIR_FACTS";
/// The provider worker's flag for it.
pub const FLAG: &str = "--air-facts";
/// The core skill whose own unasked line is about the air
/// (`skills/stuffy-air`, "maybe open a window"): said whole, it counts as
/// the note told (`wire::Control::AirSaid`, #8773), so the model is not told
/// the window again for [`AGAIN_AFTER`].
pub const SKILL: &str = "stuffy-air";

/// Whether [`ENVIRONMENT`] is `on` in this process's environment.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// Stuffy for this long before it is worth a word.
const STUFFY_FOR: Duration = Duration::from_secs(600);
/// And not again for this long once said.
const AGAIN_AFTER: Duration = Duration::from_secs(3 * 3600);
/// A reading older than this says nothing of now.
pub const FRESH_FOR: Duration = Duration::from_secs(30);

/// A reading older than this is not the air now ([`AirTold::now_line`]):
/// `air/state` comes every 5 s, and lamp-cloud's `environment.status`
/// judges it by the same 15 s.
pub const NOW_FRESH_FOR: Duration = Duration::from_secs(15);
/// V1's conversational bands (`room-comfort.md`): over, never at, the line.
const STUFFY_OVER_PPM: u16 = 1_000;
const DUSTY_OVER: f32 = 35.0;
/// What `lamp-air` says in `lamp/health` on a lamp with no air sensor
/// (`lamp_air::watch::NOT_FITTED`, at `ok`), as lamp-cloud reads it.
const NOT_FITTED: &str = "not fitted";

/// What the provider worker knows of the air, from `air/state`.
#[derive(Debug, Default)]
pub struct AirTold {
    stuffy_since_us: Option<u64>,
    ppm: Option<u16>,
    told_at_us: Option<u64>,
    /// The newest `air/state` and when it was taken (ms since 1970), for
    /// [`Self::now_line`].
    now: Option<(lamp_msgs::AirState, u64)>,
    /// `lamp/health` says this lamp has no air sensor.
    not_fitted: bool,
}

impl AirTold {
    /// The newest reading: whether the air feels stuffy (or very stuffy),
    /// and its carbon dioxide. A reading that is not stuffy, or none,
    /// starts the wait again.
    pub fn seen(&mut self, stuffy: bool, ppm: Option<u16>, now_us: u64) {
        if stuffy {
            self.stuffy_since_us.get_or_insert(now_us);
            self.ppm = ppm;
        } else {
            self.stuffy_since_us = None;
            self.ppm = None;
        }
    }

    /// The note, if one is due now.
    pub fn due(&self, now_us: u64) -> Option<String> {
        let since = self.stuffy_since_us?;
        let stuffy_us = now_us.saturating_sub(since);
        if stuffy_us < STUFFY_FOR.as_micros() as u64 {
            return None;
        }
        if self
            .told_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < AGAIN_AFTER.as_micros() as u64)
        {
            return None;
        }
        Some(note(stuffy_us / 60_000_000, self.ppm))
    }

    /// The note was given.
    pub fn told(&mut self, now_us: u64) {
        self.told_at_us = Some(now_us);
    }

    /// The newest `air/state` with when it was taken, and the lamp's
    /// health (#9608), as [`read_now`] reads them.
    pub fn now_read(
        &mut self,
        (now, health): (Option<(lamp_msgs::AirState, u64)>, Option<Health>),
    ) {
        self.now = now;
        self.not_fitted = health.is_some_and(|health| {
            health
                .items
                .iter()
                .any(|item| item.name == "air" && item.message.starts_with(NOT_FITTED))
        });
    }

    /// What the model is told of the air now, beside every request
    /// (#9608), at `now_ms` by the wall clock.
    pub fn now_line(&self, now_ms: u64) -> String {
        let fresh = self
            .now
            .filter(|(_, at)| now_ms.saturating_sub(*at) <= NOW_FRESH_FOR.as_millis() as u64)
            .map(|(air, _)| air);
        let stuffy = fresh
            .and_then(|air| air.co2_ppm)
            .map(|ppm| ppm > STUFFY_OVER_PPM);
        let dusty = fresh.and_then(|air| air.pm2_5).map(|pm| pm > DUSTY_OVER);
        let air = match (stuffy, dusty) {
            (Some(true), Some(true)) => "a bit stuffy and dusty",
            (Some(true), _) => "a bit stuffy",
            (_, Some(true)) => "a bit dusty",
            (Some(false), Some(false)) => "fine: nothing stands out",
            // Partial and nothing over the line: no finding to give.
            _ if self.not_fitted => return NO_SENSOR_LINE.to_owned(),
            _ => return CANT_FEEL_LINE.to_owned(),
        };
        format!(
            "(For you to know, not to answer: the air at this desk is {air} now. If asked how the air is, say so in one short, casual sentence, with no numbers, units or sensor names.)"
        )
    }
}

/// [`AirTold::now_line`] with no fresh reading from a fitted sensor: V1's
/// unavailable reply (`room-comfort.md`).
const CANT_FEEL_LINE: &str = "(For you to know, not to answer: the lamp can't feel the air right now. If asked how the air is, say only that you're not sure and can't feel the air right now.)";
/// [`AirTold::now_line`] on a lamp with no air sensor (the lead on #9608,
/// 15:37): it says so rather than guess.
const NO_SENSOR_LINE: &str = "(For you to know, not to answer: this lamp has no air sensor. If asked how the air is, say you have no air sensor, and never guess.)";

/// The newest `air/state` the bus keeps, with when it was taken, and the
/// lamp's health if fresh (#9608): one read of each kept value, which never
/// waits for a publisher.
pub fn read_now(bus: &lamp_bus::Bus) -> (Option<(lamp_msgs::AirState, u64)>, Option<Health>) {
    let air = bus
        .latest(lamp_msgs::AirState::TOPIC)
        .ok()
        .flatten()
        .and_then(|message| {
            let at = message.header.at_unix_ms;
            Some((message.parse::<lamp_msgs::AirState>().ok()?, at))
        });
    (air, crate::health_told::read(bus))
}

/// What the model is told.
pub fn note(minutes: u64, ppm: Option<u16>) -> String {
    let level = ppm.map_or(String::new(), |ppm| {
        format!(
            ", carbon dioxide about {}",
            (u32::from(ppm) + 50) / 100 * 100
        )
    });
    format!(
        "(For you to know, not to answer: the air at this desk has been stuffy for about {minutes} minutes{level}. If it fits what you are saying, you may suggest opening a window, once and briefly; otherwise say nothing about it.)"
    )
}

/// The provider worker's argument for the switch in the environment.
pub fn arguments_from_environment() -> Vec<String> {
    arguments(std::env::var(ENVIRONMENT).ok().as_deref())
}

fn arguments(value: Option<&str>) -> Vec<String> {
    if value == Some("on") {
        vec![FLAG.to_owned()]
    } else {
        Vec::new()
    }
}

/// Take a leading `--air-facts` off a worker's flags.
pub fn take(flags: &[String]) -> (bool, &[String]) {
    match flags {
        [flag, rest @ ..] if flag == FLAG => (true, rest),
        _ => (false, flags),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000_000;

    #[test]
    fn stuffy_for_ten_minutes_is_told_once_then_not_for_three_hours() {
        let mut air = AirTold::default();
        air.seen(true, Some(1_871), 0);
        assert_eq!(air.due(9 * MIN), None);
        let note = air.due(12 * MIN).unwrap();
        assert!(
            note.contains("about 12 minutes") && note.contains("carbon dioxide about 1900"),
            "{note}"
        );
        assert!(note.starts_with("(For you to know, not to answer"));
        air.told(12 * MIN);
        air.seen(true, Some(1_900), 60 * MIN);
        assert_eq!(air.due(60 * MIN), None);
        assert!(air.due(12 * MIN + 180 * MIN).is_some());
    }

    /// #8773: the Stuffy air skill's own line, said whole, marks the note
    /// told (`wire::Control::AirSaid`): a question within the hour after it
    /// gets no note, nor one up to three hours on, and the voice's own note
    /// waits the full three hours from the skill's line. The skill's folder
    /// is the one named.
    #[test]
    fn the_skills_own_line_counts_as_the_note_told_for_three_hours() {
        let mut air = AirTold::default();
        air.seen(true, Some(1_400), 0);
        assert!(air.due(15 * MIN).is_some(), "due before the skill's line");
        air.told(15 * MIN);
        for later in [MIN, 10 * MIN, 59 * MIN, 179 * MIN] {
            assert_eq!(air.due(15 * MIN + later), None, "{later}");
        }
        assert!(air.due(15 * MIN + 180 * MIN).is_some());
        let skill = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../skills")
            .join(SKILL)
            .join("skill.toml");
        let toml = std::fs::read_to_string(&skill).unwrap();
        assert!(
            toml.contains(r#"topic = "air/state""#),
            "{}",
            skill.display()
        );
    }

    #[test]
    fn fresh_air_starts_the_wait_again() {
        let mut air = AirTold::default();
        air.seen(true, Some(1_500), 0);
        air.seen(false, Some(700), 8 * MIN);
        air.seen(true, Some(1_300), 9 * MIN);
        assert_eq!(air.due(15 * MIN), None);
        assert!(air.due(20 * MIN).is_some());
        assert_eq!(AirTold::default().due(100 * MIN), None);
    }

    const AT_MS: u64 = 1_800_000_000_000;

    /// A reading at the desk: `co2` ppm and `pm2_5` µg/m³.
    fn reading(co2: Option<u16>, pm2_5: Option<f32>) -> lamp_msgs::AirState {
        lamp_msgs::AirState {
            pm1_0: pm2_5,
            pm2_5,
            pm4_0: pm2_5,
            pm10: pm2_5,
            humidity: Some(40.0),
            temperature: Some(36.0),
            co2_ppm: co2,
            feel: lamp_msgs::AirFeel::of_co2(co2),
        }
    }

    /// The air now, `age_ms` old, as the worker read it.
    fn now(co2: Option<u16>, pm2_5: Option<f32>, age_ms: u64) -> String {
        let mut air = AirTold::default();
        air.now_read((Some((reading(co2, pm2_5), AT_MS - age_ms)), None));
        air.now_line(AT_MS)
    }

    /// The health `lamp-air` gives on a lamp without the sensor.
    fn not_fitted() -> Health {
        Health {
            level: lamp_msgs::Level::Ok,
            message: String::new(),
            items: vec![lamp_msgs::HealthItem {
                name: "air".into(),
                level: lamp_msgs::Level::Ok,
                message: "not fitted: no air sensor has answered since start".into(),
                age_ms: 400,
            }],
            missing: Vec::new(),
            quiet_ms: 0,
        }
    }

    /// #9608: the air now in V1's bands (over 1,000 ppm stuffy, over 35
    /// µg/m³ dusty, at the line fine), with no number; nothing fresh within
    /// 15 s is V1's "can't feel the air"; a lamp with no sensor says so.
    #[test]
    fn the_air_now_is_told_in_v1s_bands_without_numbers() {
        let stuffy = now(Some(1_001), Some(12.0), 5_000);
        assert!(
            stuffy.contains("the air at this desk is a bit stuffy now"),
            "{stuffy}"
        );
        let dusty = now(Some(700), Some(35.1), 5_000);
        assert!(dusty.contains("is a bit dusty now"), "{dusty}");
        assert!(now(Some(1_500), Some(80.0), 0).contains("a bit stuffy and dusty now"));
        let fine = now(Some(1_000), Some(35.0), 15_000);
        assert!(fine.contains("fine: nothing stands out"), "{fine}");
        for line in [&stuffy, &dusty, &fine] {
            assert!(!line.chars().any(|c| c.is_ascii_digit()), "{line}");
            assert!(line.contains("no numbers, units or sensor names"), "{line}");
        }
        // Stale, never read, or nothing over the line with a value unknown.
        for stale in [
            now(Some(1_500), Some(80.0), 15_001),
            AirTold::default().now_line(AT_MS),
            now(None, Some(12.0), 0),
        ] {
            assert_eq!(stale, CANT_FEEL_LINE);
        }
        assert!(CANT_FEEL_LINE.contains("not sure and can't feel the air right now"));
        // No sensor fitted: it says so, whatever an old reading says.
        let mut air = AirTold::default();
        air.now_read((None, Some(not_fitted())));
        assert_eq!(air.now_line(AT_MS), NO_SENSOR_LINE);
        assert!(NO_SENSOR_LINE.contains("no air sensor") && NO_SENSOR_LINE.contains("never guess"));
        // A fitted sensor that gives no reading is not "no sensor".
        let mut unwell = not_fitted();
        unwell.items[0].message = "the air sensor answered but gives no reading".into();
        air.now_read((None, Some(unwell)));
        assert_eq!(air.now_line(AT_MS), CANT_FEEL_LINE);
    }

    #[test]
    fn the_switch_is_on_only_when_set_and_its_flag_is_taken_off() {
        assert_eq!(arguments(Some("on")), [FLAG]);
        assert!(arguments(None).is_empty() && arguments(Some("yes")).is_empty());
        let flags = vec![FLAG.to_owned(), "--other".to_owned()];
        assert_eq!(take(&flags), (true, &flags[1..]));
        assert_eq!(take(&flags[1..]), (false, &flags[1..]));
        assert!(note(10, None).contains("about 10 minutes."));
    }
}
