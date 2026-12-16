//! Independent, explicitly selected privacy-slide acquisition. The slide's
//! active level is muted: LOW on an active-low slide (v1), HIGH on one that
//! is not (HAT v2, #9865), as the factory's pins file says.
//! Nothing here opens audio, clears software mute, or recognizes hand gestures.
use crate::{
    input::InputError,
    pins::{Lines, Pull},
};
use lamp_msgs::{ClockStamp, ControlFault, Diagnostic, PRIVACY_SWITCH_TTL_US, PrivacySwitch};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    io,
    time::{Duration, Instant},
};

pub const ENV: &str = "LAMP_PRIVACY_CONTROLS";
pub const POLL_US: u64 = 5_000;
pub const STATE_EVERY_US: u64 = 20_000;
pub const STEP_US: u64 = 1_000;
const MAX_RETIRED: usize = 32;

pub fn selected(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("on"))
}

/// `no-slide`: the privacy route on a lamp with no slide. No line is read and
/// a pins file's privacy section is refused; each `controls/state` says so
/// (`no_privacy_slide`), at the route's cadence. Builds before it read this
/// value as off.
pub fn no_slide(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("no-slide"))
}

/// Apply only to an explicitly selected privacy route, with a slide or with
/// none. The normal Bus discovery period can exceed the route's freshness
/// budget when a subscriber joins late.
pub fn selected_bus(bus: lamp_bus::Bus) -> lamp_bus::Bus {
    bus.rescan_every(std::time::Duration::from_millis(5))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub chip: String,
    pub line: u32,
    pub active_low: bool,
    pub pull: Pull,
}

impl Pins {
    /// Sound in itself: the factory's chip, line, polarity and pull, as
    /// written (#9865). v1's slide is active-low chip 1 line 9, pulled up;
    /// HAT v2's is chip 1 line 9, not active-low, pulled up, so a lost
    /// contact reads HIGH, which is muted: it fails closed.
    ///
    /// A slide's line must rest at its muted level when nothing drives it, so
    /// a slide with no pull, or one not active-low pulled down, is refused.
    pub fn check(&self) -> Result<(), String> {
        crate::touch_pins::check_chip(&self.chip)
            .map_err(|_| "the privacy chip is a device under /dev".to_string())?;
        match (self.active_low, self.pull) {
            (_, Pull::None) => Err("the privacy line needs a pull".into()),
            (false, Pull::Down) => Err("a privacy line that is not active-low is pulled up".into()),
            _ => Ok(()),
        }
    }

    /// Whether `high`, the line's level, is the slide's active level, which
    /// is muted.
    pub fn muted(&self, high: bool) -> bool {
        high != self.active_low
    }

    /// What the journal says is muted: `LOW` or `HIGH`.
    pub fn muted_level(&self) -> &'static str {
        if self.active_low { "LOW" } else { "HIGH" }
    }
}

/// At most one actual acquisition per call, without waiting for a transition.
/// None is no acquisition; it never refreshes the last level.
pub trait Reader {
    fn read(&mut self, now_us: u64) -> Option<PrivacySwitch>;
}

pub struct LineReader<L: Lines> {
    lines: L,
    /// The slide's line and polarity: v1's, chip 1 line 9 active-low, unless
    /// [`Self::for_pins`] names the factory's.
    line: u32,
    active_low: bool,
    clock: String,
    session: String,
    sequence: u64,
    next_us: u64,
}

impl<L: Lines> LineReader<L> {
    pub fn new(lines: L, clock: &str, session: &str) -> Self {
        Self {
            line: 9,
            active_low: true,
            lines,
            clock: clock.into(),
            session: session.into(),
            sequence: 0,
            next_us: 0,
        }
    }

    /// A reader of the slide `pins` names, its active level muted.
    pub fn for_pins(lines: L, pins: &Pins, clock: &str, session: &str) -> Self {
        Self {
            line: pins.line,
            active_low: pins.active_low,
            ..Self::new(lines, clock, session)
        }
    }
}

impl<L: Lines> Reader for LineReader<L> {
    fn read(&mut self, now_us: u64) -> Option<PrivacySwitch> {
        if now_us < self.next_us {
            return None;
        }
        self.next_us = now_us.saturating_add(POLL_US);
        let sequence = self.sequence.checked_add(1)?;
        self.sequence = sequence;
        let (muted, fault) = match self.lines.high(self.line) {
            Ok(high) => (Some(high != self.active_low), None),
            Err(_) => (None, Some(ControlFault::Missing)),
        };
        Some(PrivacySwitch {
            stamp: ClockStamp {
                clock_id: self.clock.clone(),
                at_us: now_us,
                sequence,
            },
            reader_session_id: self.session.clone(),
            muted,
            fault,
        })
    }
}

/// The slide's reading from a test input (`serve --privacy-from FILE`, for a
/// test on a lamp, #2602): the file's first word, read at the slide's own
/// [`POLL_US`], so whoever writes it moves the switch. `open` and `closed`
/// read as the slide would; `gap` takes no reading at all, so the last one
/// ages as when Controls' loop stalls (lamp-75c9, 21 Oct); `fault`, and a
/// file that is missing or says anything else, reads as an unreadable
/// switch. No product unit passes the flag.
pub struct FileReader {
    path: std::path::PathBuf,
    clock: String,
    session: String,
    sequence: u64,
    next_us: u64,
}

impl FileReader {
    pub fn new(path: &std::path::Path, clock: &str, session: &str) -> Self {
        Self {
            path: path.to_path_buf(),
            clock: clock.into(),
            session: session.into(),
            sequence: 0,
            next_us: 0,
        }
    }
}

impl Reader for FileReader {
    fn read(&mut self, now_us: u64) -> Option<PrivacySwitch> {
        if now_us < self.next_us {
            return None;
        }
        self.next_us = now_us.saturating_add(POLL_US);
        let said = std::fs::read_to_string(&self.path).unwrap_or_default();
        let (muted, fault) = match said.split_whitespace().next() {
            Some("open") => (Some(false), None),
            Some("closed") => (Some(true), None),
            Some("gap") => return None,
            _ => (None, Some(ControlFault::Missing)),
        };
        let sequence = self.sequence.checked_add(1)?;
        self.sequence = sequence;
        Some(PrivacySwitch {
            stamp: ClockStamp {
                clock_id: self.clock.clone(),
                at_us: now_us,
                sequence,
            },
            reader_session_id: self.session.clone(),
            muted,
            fault,
        })
    }
}

/// An unavailable selected chip remains unknown, never an implicit HIGH.
pub struct MissingLine;
impl Lines for MissingLine {
    fn high(&mut self, _: u32) -> std::io::Result<bool> {
        Err(std::io::Error::other(
            "selected privacy line is unavailable",
        ))
    }
}

/// A requested line's level.
pub trait Level {
    fn high(&mut self) -> io::Result<bool>;
}

/// How often a line that cannot be had is asked for again.
pub const REOPEN_EVERY: Duration = Duration::from_secs(1);

/// The selected line, asked for again at most every [`REOPEN_EVERY`] while
/// it cannot be had: one another process still holds when Controls starts
/// (the voice's direct path, on a lamp moving to this route), or one this
/// user may not open. Until it is had the switch is unknown, never an
/// implicit HIGH. Each new reason it cannot be had is said once, and so is
/// the moment it is taken, so a lamp's log says why the voice waits.
pub struct Reopening<O, L> {
    open: O,
    line: Option<L>,
    tried: Option<Instant>,
    every: Duration,
    said: Option<String>,
    name: String,
}

impl<O: FnMut() -> io::Result<L>, L: Level> Reopening<O, L> {
    pub fn new(name: impl Into<String>, every: Duration, open: O) -> Self {
        Self {
            open,
            line: None,
            tried: None,
            every,
            said: None,
            name: name.into(),
        }
    }

    fn say(&mut self, why: String) {
        if self.said.as_deref() != Some(why.as_str()) {
            eprintln!(
                "lamp-controls: privacy {} cannot be taken, asked again each {} ms: {why}",
                self.name,
                self.every.as_millis()
            );
            self.said = Some(why);
        }
    }
}

impl<O: FnMut() -> io::Result<L>, L: Level> Lines for Reopening<O, L> {
    fn high(&mut self, _: u32) -> io::Result<bool> {
        if self.line.is_none() && self.tried.is_none_or(|at| at.elapsed() >= self.every) {
            self.tried = Some(Instant::now());
            match (self.open)() {
                Ok(line) => {
                    eprintln!("lamp-controls: privacy {} taken", self.name);
                    self.line = Some(line);
                    self.said = None;
                }
                Err(error) => self.say(error.to_string()),
            }
        }
        let Some(line) = &mut self.line else {
            return Err(io::Error::other("selected privacy line is unavailable"));
        };
        // A line that stops answering is let go and asked for again.
        line.high().inspect_err(|error| {
            self.line = None;
            self.say(error.to_string());
        })
    }
}

#[cfg(target_os = "linux")]
pub fn open(pins: &Pins, clock: &str, session: &str) -> Result<Box<dyn Reader>, String> {
    pins.check()?;
    struct PrivacyLine(gpiocdev::Request, u32);
    impl Level for PrivacyLine {
        fn high(&mut self) -> io::Result<bool> {
            self.0
                .value(self.1)
                .map(|v| v == gpiocdev::line::Value::Active)
                .map_err(io::Error::other)
        }
    }
    let (chip, line, pull) = (pins.chip.clone(), pins.line, pins.pull);
    let lines = Reopening::new(format!("line {chip} {line}"), REOPEN_EVERY, move || {
        gpiocdev::Request::builder()
            .on_chip(&chip)
            .with_consumer("lampOS-controls-privacy")
            .with_line(line)
            .as_input()
            .with_bias(crate::pins::bias(pull))
            .request()
            .map(|request| PrivacyLine(request, line))
            .map_err(io::Error::other)
    });
    Ok(Box::new(LineReader::for_pins(lines, pins, clock, session)))
}

#[cfg(not(target_os = "linux"))]
pub fn open(pins: &Pins, clock: &str, session: &str) -> Result<Box<dyn Reader>, String> {
    pins.check()?;
    Ok(Box::new(LineReader::for_pins(
        MissingLine,
        pins,
        clock,
        session,
    )))
}

/// The small independent acquisition fence is also used by hardware-free replay.
pub struct Monitor {
    clock: String,
    current: PrivacySwitch,
    reader: Option<String>,
    retired: BTreeSet<String>,
    last: Option<(u64, u64)>,
    now: Option<u64>,
    terminal: Option<ControlFault>,
    action_evidence: lamp_ipc::action_evidence::Reporter,
    evidence_level: Option<bool>,
}

impl Monitor {
    pub fn new(clock: &str) -> Self {
        Self {
            clock: clock.into(),
            current: PrivacySwitch {
                stamp: ClockStamp {
                    clock_id: clock.into(),
                    at_us: 0,
                    sequence: 0,
                },
                reader_session_id: "privacy-unobserved".into(),
                muted: None,
                fault: Some(ControlFault::Missing),
            },
            reader: None,
            retired: BTreeSet::new(),
            last: None,
            now: None,
            terminal: None,
            action_evidence: Default::default(),
            evidence_level: None,
        }
    }

    /// Attach at the acquisition owner, after the physical route is selected.
    pub fn attach_action_evidence(&mut self, reporter: lamp_ipc::action_evidence::Reporter) {
        self.action_evidence = reporter;
        self.evidence_level = None;
    }

    pub fn fault(&mut self, fault: ControlFault) {
        if self.action_evidence.enabled() {
            self.action_evidence.source_known(false);
            self.evidence_level = None;
        }
        self.current.muted = None;
        self.current.fault = Some(self.terminal.unwrap_or(fault));
    }

    pub fn clock(&self) -> &str {
        &self.clock
    }

    fn advance(&mut self, now: u64) {
        if self.now.is_some_and(|last| now < last) {
            self.terminal = Some(ControlFault::ClockReset);
        }
        self.now = Some(now);
        if let Some(fault) = self.terminal {
            self.fault(fault);
        } else if self.current.muted.is_some()
            && now.saturating_sub(self.current.stamp.at_us) >= PRIVACY_SWITCH_TTL_US
        {
            self.fault(ControlFault::Stale);
        }
    }

    pub fn observe(&mut self, now: u64, sample: PrivacySwitch) -> Result<(), InputError> {
        self.advance(now);
        let result = self.accept(now, sample);
        if let Err(error) = &result {
            self.fault(error.fault);
        } else if self.action_evidence.enabled() {
            let level = self.current.muted.filter(|_| self.current.fault.is_none());
            self.action_evidence.source_known(level.is_some());
            if let (Some(before), Some(after)) = (self.evidence_level, level)
                && before != after
            {
                let kind = if after {
                    lamp_msgs::ActionEffectKind::PrivacyClose
                } else {
                    lamp_msgs::ActionEffectKind::PrivacyOpen
                };
                self.action_evidence
                    .observe(lamp_msgs::ActionEffect::unknown(
                        kind,
                        lamp_msgs::ActionOrigin::Physical,
                    ));
            }
            // First startup/recovery level is a baseline, not a proved movement.
            self.evidence_level = level;
        }
        result
    }

    fn accept(&mut self, now: u64, sample: PrivacySwitch) -> Result<(), InputError> {
        let fail = |fault, message| InputError::new(fault, message);
        if let Some(fault) = self.terminal {
            return Err(fail(fault, "privacy fence is terminal"));
        }
        sample
            .check()
            .map_err(|_| fail(ControlFault::Invalid, "invalid privacy acquisition"))?;
        if sample.stamp.sequence == 0 {
            return Err(fail(
                ControlFault::Invalid,
                "privacy acquisition sequence is zero",
            ));
        }
        if sample.stamp.clock_id != self.clock {
            return Err(fail(ControlFault::WrongClock, "privacy boot clock differs"));
        }
        let at = sample.stamp.at_us;
        if at > now {
            return Err(fail(
                ControlFault::Future,
                "privacy acquisition is in the future",
            ));
        }
        if now - at >= PRIVACY_SWITCH_TTL_US {
            return Err(fail(ControlFault::Stale, "privacy acquisition is stale"));
        }
        let changed = self
            .reader
            .as_ref()
            .is_some_and(|old| old != &sample.reader_session_id);
        if self.retired.contains(&sample.reader_session_id) {
            return Err(fail(
                ControlFault::ReaderChanged,
                "privacy reader is retired",
            ));
        }
        if let Some((last_at, sequence)) = self.last {
            if at <= last_at || (!changed && sample.stamp.sequence <= sequence) {
                return Err(fail(
                    ControlFault::OutOfOrder,
                    "privacy acquisition did not advance",
                ));
            }
            if !changed && sequence.checked_add(1) != Some(sample.stamp.sequence) {
                self.last = Some((at, sample.stamp.sequence));
                return Err(fail(
                    ControlFault::Overflow,
                    "privacy acquisition sequence gap",
                ));
            }
            if !changed && at - last_at >= PRIVACY_SWITCH_TTL_US {
                self.last = Some((at, sample.stamp.sequence));
                return Err(fail(
                    ControlFault::Stale,
                    "privacy acquisition continuity was lost",
                ));
            }
        }
        if changed {
            if self.retired.len() == MAX_RETIRED {
                self.terminal = Some(ControlFault::Overflow);
                return Err(fail(
                    ControlFault::Overflow,
                    "privacy reader fence exhausted",
                ));
            }
            self.retired
                .insert(self.reader.take().expect("changed reader"));
        }
        self.reader = Some(sample.reader_session_id.clone());
        self.last = Some((at, sample.stamp.sequence));
        self.current = sample;
        if changed {
            return Err(fail(ControlFault::ReaderChanged, "privacy reader changed"));
        }
        Ok(())
    }

    pub fn snapshot(&mut self, now: u64) -> PrivacySwitch {
        self.advance(now);
        self.current.clone()
    }
}

/// The item health shows for the switch itself (the first builder on #2143).
pub const SWITCH_ITEM: &str = "privacy switch";

/// Edge lines written in one second before the rest are only counted.
pub const EDGE_LINES_PER_S: u32 = 20;
const EDGE_WINDOW_US: u64 = 1_000_000;

/// One journal line per change of the slide's level (#6543), so a slide
/// test can tell a slide that never closed from one that chattered. Fed
/// every level read; the first read is no edge, and a read at the same
/// level writes nothing. Each line holds the new level, `at_us`, the
/// change's number since Controls started and how long the level before it
/// lasted, and nothing else. A bouncing slide writes a burst of lines a few
/// ms apart; past [`EDGE_LINES_PER_S`] in one second the rest are counted,
/// and one `N more edges in the last second` line is written once that
/// second is over, at the next reading. So chatter writes at most
/// [`EDGE_LINES_PER_S`] edge lines and one count line a second.
#[derive(Debug, Default)]
pub struct EdgeLog {
    /// The last level read (true is closed) and when it began.
    level: Option<(bool, u64)>,
    changes: u64,
    window_us: u64,
    written: u32,
    held_back: u64,
}

impl EdgeLog {
    /// How often the level read has changed since Controls started.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The lines to write for a level read at `at_us`; most reads write none.
    pub fn read(&mut self, at_us: u64, closed: bool) -> Vec<String> {
        let mut lines = Vec::new();
        let window_over = at_us.saturating_sub(self.window_us) >= EDGE_WINDOW_US;
        if window_over && self.held_back > 0 {
            lines.push(format!(
                "privacy slide: {} more edges in the last second, at_us {at_us}",
                self.held_back
            ));
            self.held_back = 0;
        }
        let Some((was, since)) = self.level else {
            self.level = Some((closed, at_us));
            return lines;
        };
        if was == closed {
            return lines;
        }
        self.changes += 1;
        self.level = Some((closed, at_us));
        if window_over {
            self.window_us = at_us;
            self.written = 0;
        }
        if self.written < EDGE_LINES_PER_S {
            self.written += 1;
            lines.push(format!(
                "privacy slide {}, at_us {at_us}, change {}, {} for {} ms",
                said(closed),
                self.changes,
                said(was),
                at_us.saturating_sub(since) / 1_000
            ));
        } else {
            self.held_back += 1;
        }
        lines
    }
}

fn said(closed: bool) -> &'static str {
    if closed { "closed" } else { "open" }
}

pub struct Source {
    reader: Box<dyn Reader>,
    pub monitor: Monitor,
    /// The switch's levels read: how often they changed since Controls
    /// started, for [`Self::health`], and a journal line per change.
    moved: EdgeLog,
}

impl Source {
    pub fn new(reader: Box<dyn Reader>, clock: &str) -> Self {
        Self {
            reader,
            monitor: Monitor::new(clock),
            moved: EdgeLog::default(),
        }
    }

    /// Preserve the original acquisition in records, including rejected input.
    pub fn poll(&mut self, now: impl Fn() -> u64) -> Option<(u64, PrivacySwitch)> {
        let sample = self.reader.read(now())?;
        let received = now();
        if let Some(muted) = sample.muted {
            for line in self.moved.read(sample.stamp.at_us, muted) {
                eprintln!("lamp-controls: {line}");
            }
        }
        let _ = self.monitor.observe(received, sample.clone());
        Some((received, sample))
    }

    /// What health says of the switch itself ([`SWITCH_ITEM`]): open or
    /// closed, from its own fresh reading at `now`, and whether it has moved
    /// since Controls started, so a lamp whose switch never changes is
    /// noticed (the first builder on #2143). Either is well; a reading that
    /// can't be had is a warning, with its fault, as Controls' own report
    /// already says the route is closed then.
    pub fn health(&mut self, now: u64) -> Diagnostic {
        let sample = self.monitor.snapshot(now);
        let changes = self.moved.changes();
        let report = match sample.muted {
            Some(muted) => {
                let level = if muted { "closed" } else { "open" };
                let message = if changes == 0 {
                    format!("{level}, not moved since Controls started")
                } else {
                    level.to_owned()
                };
                Diagnostic::new(lamp_msgs::Level::Ok, SWITCH_ITEM, &message)
            }
            None => Diagnostic::new(
                lamp_msgs::Level::Warn,
                SWITCH_ITEM,
                &format!("unknown: {:?}", sample.fault),
            ),
        };
        report.with("changes", changes)
    }
}

#[cfg(test)]
mod reopening_tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct Fixed(io::Result<bool>);
    impl Level for Fixed {
        fn high(&mut self) -> io::Result<bool> {
            match &self.0 {
                Ok(high) => Ok(*high),
                Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
            }
        }
    }

    /// The voice's old direct path still holds the line when Controls
    /// starts (lamp-4ace, 2026-10-16 10:01): it is unknown, asked again
    /// at most each interval, and read as soon as it is free.
    #[test]
    fn a_line_held_at_start_is_asked_again_and_read_once_free() {
        let tries = Rc::new(Cell::new(0));
        let free = Rc::new(Cell::new(false));
        let (counting, freed) = (Rc::clone(&tries), Rc::clone(&free));
        let mut lines = Reopening::new("line test 9", Duration::from_millis(20), move || {
            counting.set(counting.get() + 1);
            if freed.get() {
                Ok(Fixed(Ok(true)))
            } else {
                Err(io::Error::from_raw_os_error(16))
            }
        });
        for _ in 0..5 {
            assert!(lines.high(9).is_err());
        }
        assert_eq!(tries.get(), 1, "not asked again within the interval");
        free.set(true);
        std::thread::sleep(Duration::from_millis(25));
        assert!(lines.high(9).unwrap());
        assert_eq!(tries.get(), 2);
        assert!(lines.high(9).unwrap());
        assert_eq!(tries.get(), 2, "kept once taken");
    }

    #[test]
    fn a_line_that_stops_answering_is_let_go_and_asked_for_again() {
        let tries = Rc::new(Cell::new(0));
        let counting = Rc::clone(&tries);
        let mut lines = Reopening::new("line test 9", Duration::from_millis(1), move || {
            counting.set(counting.get() + 1);
            Ok(Fixed(if counting.get() == 1 {
                Err(io::Error::other("gone"))
            } else {
                Ok(false)
            }))
        });
        assert!(lines.high(9).is_err());
        std::thread::sleep(Duration::from_millis(2));
        assert!(!lines.high(9).unwrap());
        assert_eq!(tries.get(), 2);
    }

    #[test]
    fn until_the_line_is_had_each_acquisition_is_unknown_with_a_fault() {
        let lines = Reopening::new("line test 9", Duration::from_secs(60), || {
            Err::<Fixed, _>(io::Error::from_raw_os_error(13))
        });
        let mut reader = LineReader::new(lines, "boot", "session");
        let sample = reader.read(1).unwrap();
        assert_eq!(
            (sample.muted, sample.fault),
            (None, Some(ControlFault::Missing))
        );
    }
}

#[cfg(test)]
mod edge_log_tests {
    use super::*;

    #[test]
    fn open_closed_open_writes_two_lines_with_levels_and_durations() {
        let mut log = EdgeLog::default();
        assert!(
            log.read(1_000_000, false).is_empty(),
            "the first read is no edge"
        );
        assert_eq!(
            log.read(3_500_000, true),
            ["privacy slide closed, at_us 3500000, change 1, open for 2500 ms"]
        );
        assert_eq!(
            log.read(4_250_000, false),
            ["privacy slide open, at_us 4250000, change 2, closed for 750 ms"]
        );
        assert_eq!(log.changes(), 2);
    }

    #[test]
    fn no_line_while_the_level_stays() {
        let mut log = EdgeLog::default();
        for at in 0..1_000u64 {
            assert!(log.read(at * POLL_US, true).is_empty());
        }
        assert_eq!(log.changes(), 0);
    }

    #[test]
    fn chatter_writes_twenty_lines_then_one_count_a_second() {
        let mut log = EdgeLog::default();
        log.read(10_000_000, false);
        let mut lines = Vec::new();
        // 100 flips 5 ms apart: half a second of chatter.
        for n in 1..=100u64 {
            let at = 10_000_000 + n * POLL_US;
            lines.extend(log.read(at, n % 2 == 1));
        }
        assert_eq!(lines.len(), EDGE_LINES_PER_S as usize);
        assert!(lines[0].starts_with("privacy slide closed, at_us 10005000, change 1, open for"));
        assert!(lines[19].contains("change 20,"));
        // Still within the second: nothing more.
        assert!(log.read(10_900_000, false).is_empty());
        // The second is over: one count line, and the slide has settled.
        assert_eq!(
            log.read(11_005_000, false),
            ["privacy slide: 80 more edges in the last second, at_us 11005000"]
        );
        assert!(
            log.read(12_500_000, false).is_empty(),
            "the count is said once"
        );
        assert_eq!(log.changes(), 100);
        // A later edge is written again, with how long the level lasted.
        assert_eq!(
            log.read(13_000_000, true),
            ["privacy slide closed, at_us 13000000, change 101, open for 2500 ms"]
        );
    }

    #[test]
    fn chatter_for_seconds_stays_within_the_bound() {
        let mut log = EdgeLog::default();
        log.read(0, false);
        let mut lines = 0;
        // A flip every 5 ms up to 3 s: 600 edges. Each of the seconds from
        // 0, 1 and 2 s writes 20 edge lines and its count line; the last
        // edge, at 3 s, opens a fourth second and writes its own line.
        for n in 1..=600u64 {
            lines += log.read(n * POLL_US, n % 2 == 1).len();
        }
        assert_eq!(lines, 3 * (EDGE_LINES_PER_S as usize + 1) + 1);
        assert_eq!(log.changes(), 600);
    }
}
