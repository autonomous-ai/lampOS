//! Explicit Orange Pi wiring for the touch path, the product's, in a schema
//! of its own: the legacy pins reader keeps refusing unknown fields at its
//! top. This one reads a newer build's file one release forward
//! ([`crate::forward`], #1680).
use crate::{
    engine::Config,
    input::{InputError, Observation, PinReader},
    mpr121,
    pins::{Pin, PinsConfig},
    touch::{GpioSample, TouchConfig},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    path::Path,
};

pub const HEAD_CANDIDATES: [u32; 4] = [37, 96, 97, 98];

/// A head pad's line at rest, as this lamp's factory step measured it with
/// hands away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rest {
    High,
    Low,
}

/// How a touch shows on a head pad's line: held away from its rest while
/// the hand is there, or pulsing while it rests (a TTP223 in its pulsing
/// mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reads {
    Level,
    Pulses,
}

/// One head pad's own baseline (#711): each unit's pads rest and read
/// differently (#1764), so each lamp's factory step writes its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadRest {
    pub name: String,
    pub rest: Rest,
    pub reads: Reads,
}

/// Serve only the head pads, button and reset. Report if a configured strip was set aside.
pub fn serving(mut wiring: TouchPinsConfig, mut config: Config) -> (TouchPinsConfig, Config, bool) {
    let set_aside = wiring.base.take().is_some();
    config.base_selected_mask = None;
    (wiring, config, set_aside)
}

/// Buttons wired to a chip other than the pins file's `chip` (#9865):
/// HAT v2's BT_2, the primary button, and BT_3, the reset, are on
/// `/dev/gpiochip1` beside its slide, while its head pads are on
/// `/dev/gpiochip0`. A build before this section reads past it, as it reads
/// past any field a newer build writes, so it runs as it did: with no
/// primary and no reset on that board. Its name says nothing of the reset,
/// so such a build doesn't refuse the file and close the microphones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonChip {
    pub chip: String,
    /// At most the primary button, as `buttons` above.
    #[serde(default)]
    pub buttons: Vec<Pin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<Pin>,
}

/// The product's pins file. A field a newer build writes is read past and
/// named once ([`crate::forward`]), except one about privacy; the `privacy`
/// section itself stays strict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TouchPinsConfig {
    pub chip: String,
    pub buttons: Vec<Pin>,
    pub head_pads: Vec<Pin>,
    pub every_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<Pin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<mpr121::Config>,
    /// The head's timing (#711); absent values keep their defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_qualify_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_tap_min_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_gap_ms: Option<u64>,
    /// The base strip's timing ([`crate::base::strip::StripTiming`]), this
    /// board's own once tuned by hand (#2858); absent values keep their
    /// defaults. Its electrical levels are `base`'s profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip_qualify_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip_release_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip_stroke_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip_sleep_ms: Option<u64>,
    /// Each head pad's baseline, in `head_pads`' order, from the factory
    /// step; without it each pad reads its level by its `active_low`, as
    /// before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_rest: Option<Vec<HeadRest>>,
    /// Also give the head pads to the old engine, whose `Pet` on
    /// `controls/gesture` wakes a lamp asleep at night: for a lamp whose
    /// voice and Expression do not read `controls/touch` yet, the product's
    /// (the reviewer on #1167). Nothing else reads it: the voice only counts
    /// pets for its trace, and nothing reads `head_active`. Only beside
    /// neither `PAI_HEAD_TOUCH=on` nor Expression's `--head-touch`, which
    /// read the head from `controls/touch`; and `--head-touch` only with the
    /// voice's sleep mute, or a hand held 3 s puts the face to sleep with
    /// the microphones open (the reviewer on #1176). Install's tests hold
    /// the product to both. With no head pads it is ignored, and the journal
    /// says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy_head: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy: Option<crate::privacy::Pins>,
    /// The buttons on another chip ([`ButtonChip`]): then `buttons` is empty
    /// and `reset` absent, so each button is named in one place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_chip: Option<ButtonChip>,
}

impl TouchPinsConfig {
    /// The primary button, if any, wherever the file names it: in
    /// `buttons`, or in `button_chip`'s.
    pub fn hand_buttons(&self) -> &[Pin] {
        match &self.button_chip {
            Some(other) if self.buttons.is_empty() => &other.buttons,
            _ => &self.buttons,
        }
    }

    /// The reset button, if any, wherever the file names it.
    pub fn reset_button(&self) -> Option<&Pin> {
        self.reset.as_ref().or_else(|| {
            self.button_chip
                .as_ref()
                .and_then(|other| other.reset.as_ref())
        })
    }

    /// The chip `pin`, one of this file's hand inputs, is on: `button_chip`'s
    /// for its buttons, the file's `chip` for every other.
    pub fn chip_of(&self, pin: &Pin) -> &str {
        match &self.button_chip {
            Some(other)
                if other
                    .buttons
                    .iter()
                    .chain(other.reset.iter())
                    .any(|on| on == pin) =>
            {
                &other.chip
            }
            _ => &self.chip,
        }
    }

    /// The journal's line at start for buttons on another chip, if any.
    pub fn button_chip_said(&self) -> Option<String> {
        let other = self.button_chip.as_ref()?;
        let named: Vec<String> = other
            .buttons
            .iter()
            .chain(other.reset.iter())
            .map(|pin| format!("{} line {}", pin.name, pin.line))
            .collect();
        Some(format!(
            "the buttons on {}: {}",
            other.chip,
            named.join(", ")
        ))
    }

    /// The pins file at `path`, the fields this build does not read named
    /// once in the journal.
    pub fn load(path: &Path) -> io::Result<Self> {
        let (wiring, unread) = Self::read(path)?;
        if let Some(line) = unread {
            eprintln!("pai-controls: {line}");
        }
        Ok(wiring)
    }

    /// The pins file at `path`, and the line naming the fields this build
    /// does not read, if any ([`crate::forward::read`]).
    pub fn read(path: &Path) -> io::Result<(Self, Option<String>)> {
        let mut bytes = Vec::new();
        File::open(path)?.take(16_385).read_to_end(&mut bytes)?;
        if bytes.len() > 16_384 {
            return Err(io::Error::other("touch pins file exceeds 16 KiB"));
        }
        crate::forward::read(path, &bytes)
    }

    pub fn check(&self, config: &Config) -> Result<TouchConfig, String> {
        config.check().map_err(|e| e.to_string())?;
        // The factory's file is the lamp's wiring (#9865): any chip, line
        // and polarity it writes for the hand inputs and the slide, checked
        // for soundness only, never against one board's lines.
        check_chip(&self.chip)?;
        if let Some(privacy) = &self.privacy {
            privacy.check()?;
        }
        if !(2..=50).contains(&self.every_ms) {
            return Err("GPIO acquisition interval must be 2..50 ms".into());
        }
        if let Some(other) = &self.button_chip {
            check_chip(&other.chip)?;
            if other.chip == self.chip {
                return Err("button_chip names a chip other than the file's chip".into());
            }
            if !self.buttons.is_empty() || self.reset.is_some() {
                return Err(
                    "the buttons are all on the file's chip or all in button_chip, never both"
                        .into(),
                );
            }
            if other.buttons.is_empty() && other.reset.is_none() {
                return Err("button_chip names no button".into());
            }
        }
        if self.hand_buttons().len() > 1 {
            return Err(
                "only the optional primary button may be in buttons; the reset has its own field"
                    .into(),
            );
        }
        if self.head_pads.len() > pai_msgs::CONTROL_MAX_HEAD_PADS {
            return Err("more head pads than the controls take".into());
        }
        let mut names = BTreeSet::new();
        let mut lines = BTreeSet::new();
        // A line names one input, whichever chip it is on: the reader finds
        // each input's level by its line.
        for pin in self
            .hand_buttons()
            .iter()
            .chain(&self.head_pads)
            .chain(self.reset_button())
        {
            crate::input::check_name(&pin.name).map_err(|e| e.to_string())?;
            if !names.insert(&pin.name) || !lines.insert(pin.line) {
                return Err("touch input names and GPIO lines must be unique".into());
            }
            if self.privacy.as_ref().is_some_and(|privacy| {
                privacy.chip == self.chip_of(pin) && privacy.line == pin.line
            }) {
                return Err("the privacy line cannot also be a hand input".into());
            }
        }
        // The head pads are the pins file's: a lamp's own settings file
        // naming two and the product's pins naming four (#1798), or the
        // reverse, still start, as long as each pad both name is named
        // alike and in the same place. Controls refusing to start would
        // close the microphones on the privacy route.
        // `button_chip`'s button is the pins file's, as the head pads are: a
        // lamp's own settings naming no button still start beside it, so a
        // build before it, which reads past it, reads the same settings.
        let buttons_named = self
            .hand_buttons()
            .iter()
            .map(|pin| &pin.name)
            .eq(config.buttons.iter())
            || (self.button_chip.is_some() && config.buttons.is_empty());
        if !buttons_named
            || self
                .head_pads
                .iter()
                .zip(&config.head_pads)
                .any(|(pin, name)| pin.name != *name)
        {
            return Err(
                "touch pins must name configured primary/head inputs in the same order".into(),
            );
        }
        if let Some(rests) = &self.head_rest {
            if rests
                .iter()
                .map(|rest| &rest.name)
                .ne(self.head_pads.iter().map(|pin| &pin.name))
            {
                return Err("head_rest must name the head pads in the same order".into());
            }
            if rests
                .iter()
                .zip(&self.head_pads)
                .any(|(rest, pin)| pin.active_low != (rest.rest == Rest::High))
            {
                return Err(
                    "a head pad resting high is active-low, and one resting low is not".into(),
                );
            }
        }
        if let Some(base) = &self.base {
            base.check()?;
        }
        let selected_mask = self
            .base
            .as_ref()
            .map(|base| base.pads.iter().fold(0_u16, |mask, &pad| mask | (1 << pad)));
        if config.base_selected_mask != selected_mask {
            return Err("touch base_selected_mask must exactly match the profile's working electrodes, or both must be absent".into());
        }
        let touch = TouchConfig {
            enabled: config.enabled,
            primary: self.hand_buttons().first().map(|pin| pin.name.clone()),
            reset: self.reset_button().map(|pin| pin.name.clone()),
            head_pads: self.head_pads.iter().map(|pin| pin.name.clone()).collect(),
            strip_pads: self.base.as_ref().map(|base| base.pads.clone()),
            head_qualify_ms: self.head_qualify_ms,
            head_tap_min_ms: self.head_tap_min_ms,
            head_gap_ms: self.head_gap_ms,
            strip_qualify_ms: self.strip_qualify_ms,
            strip_release_ms: self.strip_release_ms,
            strip_stroke_ms: self.strip_stroke_ms,
            strip_sleep_ms: self.strip_sleep_ms,
            head_pulse_pads: self
                .head_rest
                .iter()
                .flatten()
                .filter(|rest| rest.reads == Reads::Pulses)
                .map(|rest| rest.name.clone())
                .collect(),
        };
        touch.check().map_err(|e| e.to_string())?;
        Ok(touch)
    }

    /// Reuse the tested GPIO acquisition adapter, without inserting cached
    /// strip readings into its complete GPIO observations. Reset gets a
    /// separate semantic role after acquisition, never a legacy button role.
    /// Its lines are on the file's `chip`, but for `button_chip`'s
    /// ([`Self::chip_of`], which the reader opens them by).
    pub fn gpio_config(&self) -> Option<(PinsConfig, Config)> {
        if self.hand_buttons().is_empty()
            && self.head_pads.is_empty()
            && self.reset_button().is_none()
        {
            return None;
        }
        let mut buttons = self.hand_buttons().to_vec();
        buttons.extend(self.reset_button().cloned());
        let controls = Config {
            enabled: false,
            buttons: buttons.iter().map(|pin| pin.name.clone()).collect(),
            head_pads: self.head_pads.iter().map(|pin| pin.name.clone()).collect(),
            base_selected_mask: None,
        };
        Some((
            PinsConfig {
                privacy: None,
                chip: self.chip.clone(),
                buttons,
                head_pads: self.head_pads.clone(),
                every_ms: self.every_ms,
            },
            controls,
        ))
    }

    pub fn gpio_sample(&self, observation: Observation) -> Result<GpioSample, InputError> {
        observation.check()?;
        let value = |pin: &Option<&Pin>| -> Result<Option<bool>, InputError> {
            pin.map(|pin| {
                observation
                    .buttons
                    .iter()
                    .find(|level| level.name == pin.name)
                    .map(|level| level.active)
                    .ok_or_else(|| {
                        InputError::new(
                            pai_msgs::ControlFault::Missing,
                            "configured GPIO absent from acquisition",
                        )
                    })
            })
            .transpose()
        };
        let expected = self.hand_buttons().len() + usize::from(self.reset_button().is_some());
        if observation.buttons.len() != expected || observation.base_mask.is_some() {
            return Err(InputError::new(
                pai_msgs::ControlFault::Invalid,
                "GPIO observation has unexpected inputs",
            ));
        }
        Ok(GpioSample {
            primary: value(&self.hand_buttons().first())?,
            reset: value(&self.reset_button())?,
            stamp: observation.stamp,
            session_id: observation.session_id,
            head_pads: observation.head_pads,
        })
    }

    /// A privacy-only profile uses the Controls state owner, without inventing
    /// a touch source or publishing an empty TouchState.
    pub fn privacy_only(&self, config: &Config) -> Result<bool, String> {
        if !self.hand_buttons().is_empty()
            || !self.head_pads.is_empty()
            || self.reset_button().is_some()
            || self.base.is_some()
            || self.button_chip.is_some()
        {
            return Ok(false);
        }
        config.check().map_err(|error| error.to_string())?;
        if check_chip(&self.chip).is_err()
            || !(2..=50).contains(&self.every_ms)
            || !config.buttons.is_empty()
            || !config.head_pads.is_empty()
            || config.base_selected_mask.is_some()
        {
            return Err("privacy-only profile must have no configured hand inputs".into());
        }
        self.privacy
            .as_ref()
            .ok_or("privacy-only profile needs explicit privacy wiring")?
            .check()?;
        Ok(true)
    }
}

/// A GPIO chip as a pins file names it: a character device under `/dev`,
/// whichever one the factory wrote (#9865).
pub(crate) fn check_chip(chip: &str) -> Result<(), String> {
    if !chip.starts_with("/dev/") || chip.len() > 64 || chip.contains("..") {
        return Err("a chip is a device under /dev".into());
    }
    Ok(())
}

/// The item health shows for the head pads' lines (#1798).
pub const HEAD_ITEM: &str = "head pads";

/// What one probe at Controls' start found on each head pad's line
/// (#1798): a pad drives its line, so it reads the same with a pull-down and
/// a pull-up; a line with nothing on it follows the pull
/// ([`crate::pins::GpioLines::probe`], as `discover-head` and `probe` read
/// them). Pins naming lines with no pad, as lamp-52e6's 37 and 96 were,
/// read no touch and said nothing; this says so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeadLines {
    /// The lines a pad drives, in the pins' order.
    pub wired: Vec<u32>,
    /// The lines that follow the pull: nothing on them.
    pub bare: Vec<u32>,
    /// The lines that couldn't be probed (held by another program).
    pub unprobed: Vec<u32>,
}

impl HeadLines {
    /// Each pad as `probe` reads its line: high with a pull-down, high with
    /// a pull-up ([`crate::pins::GpioLines::probe_ending`], ending on the
    /// pad's own pull).
    pub fn probed(pads: &[Pin], mut probe: impl FnMut(&Pin) -> io::Result<(bool, bool)>) -> Self {
        let mut lines = Self::default();
        for pad in pads {
            match probe(pad) {
                Ok((down, up)) if down == up => lines.wired.push(pad.line),
                Ok(_) => lines.bare.push(pad.line),
                Err(_) => lines.unprobed.push(pad.line),
            }
        }
        lines
    }

    /// The journal's line at start, and health's message while no pad is
    /// left out.
    pub fn said(&self) -> String {
        let mut parts = Vec::new();
        if self.wired.is_empty() {
            if !self.bare.is_empty() {
                parts.push(format!(
                    "nothing wired on {}: the head reads no touch",
                    named(&self.bare)
                ));
            }
        } else {
            parts.push(format!("wired on {}", named(&self.wired)));
            if !self.bare.is_empty() {
                parts.push(format!("nothing on {}", list(&self.bare, ", ")));
            }
        }
        if !self.unprobed.is_empty() {
            parts.push(format!("{} not probed", named(&self.unprobed)));
        }
        parts.join("; ")
    }

    /// What health says ([`HEAD_ITEM`]): well while a pad drives one of
    /// the lines; a warning when none does, or none could be told, or a pad
    /// has read touched since the head was first read and is left out
    /// (`left_out`, its lines; [`crate::touch::TouchEngine::head_left_out`]).
    pub fn health(&self, left_out: &[u32]) -> pai_msgs::Diagnostic {
        let mut message = self.said();
        if !left_out.is_empty() {
            // Since the head's lines were first read: Controls' start, or the
            // reader's return after a fault.
            message = format!(
                "{message}; {} touched since the head was first read: left out until let go",
                named(left_out)
            );
        }
        let level = if self.wired.is_empty() || !left_out.is_empty() {
            pai_msgs::Level::Warn
        } else {
            pai_msgs::Level::Ok
        };
        pai_msgs::Diagnostic::new(level, HEAD_ITEM, &message)
            .with("wired", list(&self.wired, ","))
            .with("bare", list(&self.bare, ","))
            .with("unprobed", list(&self.unprobed, ","))
            .with("left_out", list(left_out, ","))
    }
}

/// `lines`, joined by `between`.
fn list(lines: &[u32], between: &str) -> String {
    lines
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(between)
}

/// "line 97" or "lines 97, 98".
fn named(lines: &[u32]) -> String {
    let word = if lines.len() == 1 { "line" } else { "lines" };
    format!("{word} {}", list(lines, ", "))
}

/// No configured GPIO is absence, not a failed optional strip or a made-up
/// released input. The touch state contains only explicitly configured sources.
pub struct NoGpio;
impl PinReader for NoGpio {
    fn read(&mut self, _: u64) -> Result<Option<Observation>, InputError> {
        Ok(None)
    }
}

/// An optional GPIO acquisition that could not start. Report its fault once;
/// later polls cannot turn it into a fresh release or stop the strip owner.
pub struct FailedGpio(Option<InputError>);
impl FailedGpio {
    pub fn new(message: impl Into<String>) -> Self {
        Self(Some(InputError::new(
            pai_msgs::ControlFault::Missing,
            message,
        )))
    }
}
impl PinReader for FailedGpio {
    fn read(&mut self, _: u64) -> Result<Option<Observation>, InputError> {
        match self.0.take() {
            Some(error) => Err(error),
            None => Ok(None),
        }
    }
}
