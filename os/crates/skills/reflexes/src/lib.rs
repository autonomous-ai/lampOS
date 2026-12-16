//! pai-skills' in-process runner for the motor tick. The daemon validates
//! the same core programs. Only the motion owner knows the current joint
//! state, so these skills run there without a round trip or a stale command.
use serde::Deserialize;
use std::{sync::OnceLock, time::Duration};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Definition {
    BodyIdle {
        gap_s: [u64; 2],
        present_gap_s: [u64; 2],
    },
    BodyWake {
        target: Target,
    },
    BodyRestGlance {
        source: Source,
    },
    BodyLookAtName {
        listen_s: u64,
        cooldown_s: u64,
    },
    BodyPresence {
        grace_s: u32,
        quiet_stand_s: u64,
        boost_step_s: u64,
    },
    BodyDefaultGaze {
        turn: [i16; 2],
    },
    BodyEnergy {
        levels: [u8; 2],
        fallback: u8,
    },
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    MeasuredHome,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Expression,
}

#[derive(Deserialize)]
struct File {
    body_reflex: Definition,
}
macro_rules! skills {
    ($($name:literal),+) => {
        [$(($name,include_str!(concat!("../../../../../skills/",$name,"/skill.toml")))),+]
    }
}
const FILES: [(&str, &str); 7] = skills!(
    "body-idle",
    "body-wake",
    "body-rest-glance",
    "body-look-at-name",
    "body-presence",
    "body-default-gaze",
    "body-energy"
);

/// Compile the seven typed core tables once, before any joint is driven.
/// The daemon and the inline runner use the same checked definitions.
pub struct Program {
    tables: [Definition; 7],
    gaps: [u64; 2],
    present_gaps: [u64; 2],
    wake: Target,
    glance: Source,
    listen: Duration,
    cooldown: Duration,
    grace: u32,
    stand: Duration,
    boost: Duration,
    turn: [i16; 2],
    levels: [u8; 2],
    fallback: u8,
}

pub fn program() -> &'static Program {
    static RULES: OnceLock<Program> = OnceLock::new();
    RULES.get_or_init(|| {
        let tables = FILES.map(|(_, text)| {
            toml::from_str::<File>(text)
                .expect("checked body skill")
                .body_reflex
        });
        let [
            Definition::BodyIdle {
                gap_s: gaps,
                present_gap_s: present_gaps,
            },
            Definition::BodyWake { target: wake },
            Definition::BodyRestGlance { source: glance },
            Definition::BodyLookAtName {
                listen_s,
                cooldown_s,
            },
            Definition::BodyPresence {
                grace_s: grace,
                quiet_stand_s,
                boost_step_s,
            },
            Definition::BodyDefaultGaze { turn },
            Definition::BodyEnergy { levels, fallback },
        ] = tables.clone()
        else {
            panic!("mismatched bundled body skills")
        };
        Program {
            tables,
            gaps,
            present_gaps,
            wake,
            glance,
            listen: Duration::from_secs(listen_s),
            cooldown: Duration::from_secs(cooldown_s),
            grace,
            stand: Duration::from_secs(quiet_stand_s),
            boost: Duration::from_secs(boost_step_s),
            turn,
            levels,
            fallback,
        }
    })
}

pub fn validate(name: &str, definition: &Definition) -> Result<(), String> {
    if FILES
        .iter()
        .position(|(folder, _)| *folder == name)
        .is_some_and(|i| &program().tables[i] == definition)
    {
        Ok(())
    } else {
        Err("body reflex must match its shipped core skill".into())
    }
}

#[derive(Default)]
pub struct Session {
    called: Option<Duration>,
    stirred: Option<Duration>,
    present: bool,
    due: Option<Duration>,
}

#[derive(PartialEq, Debug)]
pub enum Shift {
    Stop,
    Wait,
    Start,
}

impl Program {
    pub fn default_turn(&self) -> [i16; 2] {
        self.turn
    }
    pub fn wake(&self, measured: bool) -> bool {
        match self.wake {
            Target::MeasuredHome => measured,
        }
    }
    pub fn glance(&self, resting: bool, expression: bool, occupied: bool) -> bool {
        match self.glance {
            Source::Expression => resting && expression && !occupied,
        }
    }
    pub fn energy(&self, value: u8) -> u8 {
        let [low, high] = self.levels;
        if (low..=high).contains(&value) {
            value
        } else {
            self.fallback
        }
    }
    pub fn nearby(&self, someone: bool, nobody_s: u32) -> bool {
        someone || nobody_s < self.grace
    }
    pub fn gap(&self, alive: bool, draw: f64, share: f64) -> Duration {
        let [low, high] = if alive { self.present_gaps } else { self.gaps };
        Duration::from_secs_f64((low as f64 + (high - low) as f64 * draw) * share)
    }
}

impl Session {
    pub fn forget_call(&mut self) {
        self.called = None;
    }
    pub fn call(&mut self, now: Duration, heard: bool) -> bool {
        if heard
            && self
                .called
                .is_none_or(|at| now.saturating_sub(at) >= program().cooldown)
        {
            self.called = Some(now);
            true
        } else {
            false
        }
    }
    pub fn listening(&self, now: Duration) -> bool {
        self.called
            .is_some_and(|at| now.saturating_sub(at) < program().listen)
    }
    pub fn observe(&mut self, now: Duration, present: bool, talking: bool) {
        if talking || (present && !self.present) {
            self.stirred = Some(now);
        }
        self.present = present;
    }
    pub fn keep_standing(&self, now: Duration) -> bool {
        self.stirred
            .is_some_and(|at| now.saturating_sub(at) < program().stand)
    }
    pub fn lively(&self, now: Duration, level: u8) -> u8 {
        let since = self
            .stirred
            .map_or(Duration::MAX, |at| now.saturating_sub(at));
        let step = program().boost;
        let boost = if since < step {
            2
        } else if since < step * 2 {
            1
        } else {
            0
        };
        level.saturating_add(boost).min(program().levels[1])
    }
    pub fn cancel_shift(&mut self) {
        self.due = None;
    }
    pub fn shift(
        &mut self,
        now: Duration,
        quiet: bool,
        playing: bool,
        ready: bool,
        gap: impl FnOnce() -> Duration,
    ) -> Shift {
        if !quiet {
            self.cancel_shift();
            return Shift::Stop;
        }
        if !playing {
            match self.due {
                None => self.due = Some(now + gap()),
                Some(at) if now >= at && ready => {
                    self.cancel_shift();
                    return Shift::Start;
                }
                _ => {}
            }
        }
        Shift::Wait
    }
}

/// One shared stream for gaps and move choices. Draw only when due so
/// cancellation, settling and withheld moves preserve the exact sequence.
#[derive(Clone, Copy, Debug)]
pub struct Sequence {
    state: u64,
    last: Option<&'static str>,
}

impl Sequence {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed,
            last: None,
        }
    }
    /// splitmix64: any seed, zero too, gives a full-period stream.
    pub fn draw(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// The wait before the next shift.
    pub fn gap(&mut self, alive: bool, scale: f64) -> Duration {
        let share = (self.draw() >> 11) as f64 / (1u64 << 53) as f64;
        program().gap(alive, share, scale)
    }

    /// Choose among the safe clips supplied by the motion owner.
    /// Each alternative is three times as likely as the previous move.
    pub fn choose<T>(&mut self, open: &[T], name: impl Fn(&T) -> &'static str) -> usize {
        let last = self.last;
        let weight = |item: &T| if Some(name(item)) == last { 1 } else { 3 };
        let total: u64 = open.iter().map(&weight).sum();
        let mut left = self.draw() % total;
        for (i, item) in open.iter().enumerate() {
            if left < weight(item) {
                self.last = Some(name(item));
                return i;
            }
            left -= weight(item);
        }
        unreachable!("positive clip weights cover the draw")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as D;

    #[test]
    fn name_and_presence_boundaries() {
        let mut run = Session::default();
        assert!(run.call(D::ZERO, true));
        assert!(run.listening(D::from_millis(1999)));
        assert!(!run.listening(D::from_secs(2)));
        assert!(!run.call(D::from_millis(9999), true));
        assert!(run.call(D::from_secs(10), true));
        run.forget_call();
        assert!(!run.listening(D::from_secs(10)));
        assert!(!run.call(D::from_secs(10), false));
        assert!(run.call(D::from_secs(10), true));
        assert_eq!(run.lively(D::ZERO, 1), 1);
        run.observe(D::ZERO, true, false);
        run.observe(D::from_secs(119), true, false);
        for (sec, expected) in [(119, 3), (120, 2), (239, 2), (240, 1)] {
            assert_eq!(run.lively(D::from_secs(sec), 1), expected);
            assert_eq!(run.lively(D::from_secs(sec), 5), 5);
        }
        assert!(run.keep_standing(D::from_secs(899)));
        assert!(!run.keep_standing(D::from_secs(900)));
        run.observe(D::from_secs(901), true, true);
        assert_eq!(run.lively(D::from_secs(901), 1), 3);
    }

    #[test]
    fn one_draw_per_idle_interval_even_when_not_yet_settled() {
        let mut run = Session::default();
        assert_eq!(
            run.shift(D::ZERO, true, false, true, || D::from_secs(20)),
            Shift::Wait
        );
        for (sec, playing, ready, choice) in [
            (19, false, true, Shift::Wait),
            (20, false, false, Shift::Wait),
            (21, true, true, Shift::Wait),
            (22, false, true, Shift::Start),
        ] {
            assert_eq!(
                run.shift(D::from_secs(sec), true, playing, ready, || panic!(
                    "extra draw"
                )),
                choice
            );
        }
        assert_eq!(
            run.shift(D::from_secs(23), false, true, true, || panic!("extra draw")),
            Shift::Stop
        );
    }

    #[test]
    fn production_values_and_gates() {
        let p = program();
        assert_eq!(p.default_turn(), [760, 555]);
        assert!(!p.wake(false) && p.wake(true));
        for bits in 0..8 {
            assert_eq!(
                p.glance(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0),
                bits == 3
            );
        }
        assert!(p.nearby(true, 999) && p.nearby(false, 119) && !p.nearby(false, 120));
        for level in 0..=u8::MAX {
            assert_eq!(
                p.energy(level),
                if (1..=5).contains(&level) { level } else { 1 }
            );
        }
        for draw in 0..1000 {
            let draw = f64::from(draw) / 1000.;
            for (alive, min, range) in [(true, 20., 40.), (false, 40., 140.)] {
                assert_eq!(
                    p.gap(alive, draw, 0.75),
                    D::from_secs_f64((min + draw * range) * 0.75)
                );
            }
        }
    }
}
