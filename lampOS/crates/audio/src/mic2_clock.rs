//! Provenance for the existing ALSA capture converter. This module never
//! receives or changes PCM. ALSA's linear shrink converts one whole slave
//! period at a time and retains no input between periods. An output block's
//! conservative source interval is therefore the full corresponding period.
use crate::capture::qualified_link_at;
use crate::{CAPTURE_RATE, CAPTURE_SAMPLES};

const RATIO: u64 = 3;
const PERIOD: u64 = (CAPTURE_SAMPLES as u64) * RATIO;

/// ALSA exposes the configured plugin chain via snd_pcm_dump only. Unknown
/// converters (e.g. an FIR with history), sizes or extra stages must decline.
/// Validate both legs once after negotiation, never while handling a block.
#[cfg(any(target_os = "linux", test))]
pub(super) fn supported_chain(dump: &str) -> bool {
    fn unplug(mut name: &str) -> &str {
        while let Some(rest) = name.strip_prefix("Plug PCM: ") {
            name = rest;
        }
        name
    }
    fn parameter(section: &str, key: &str, value: &str) -> bool {
        let mut values = section
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(|(name, _)| name.trim() == key)
            .map(|(_, v)| v.trim());
        values.next() == Some(value) && values.next().is_none()
    }
    let Some((output, source)) = dump.split_once("\nSlave: ") else {
        return false;
    };
    unplug(output).starts_with("Rate conversion PCM (48000")
        && output
            .lines()
            .any(|s| s == "Converter: linear-interpolation")
        && unplug(source).starts_with("Hardware PCM card ")
        && !source.contains("\nSlave: ")
        && [(output, "16000", "160"), (source, "48000", "480")]
            .iter()
            .all(|(s, rate, period)| {
                parameter(s, "stream", "CAPTURE")
                    && parameter(s, "rate", rate)
                    && parameter(s, "period_size", period)
                    && parameter(s, "channels", "1")
                    && parameter(s, "format", "S16_LE")
                    && parameter(s, "tstamp_mode", "ENABLE")
                    && parameter(s, "tstamp_type", "MONOTONIC")
            })
}

/// Translate a raw source-position observation to the output read cursor. The
/// output ring can contain several converted periods. Its unread frames are
/// subtracted from the *actual* committed source count, even on a queued read.
/// The caller also checks this cursor against the delivered block sequence.
#[derive(Default)]
pub(super) struct Mic2Clock {
    trigger: Option<u64>,
    committed: u64,
    restarted: bool,
}
impl Mic2Clock {
    pub(super) fn observe(&mut self, raw: [u64; 6], trigger: u64, unread: i64) -> Option<[u64; 4]> {
        if trigger == 0 || self.restarted {
            return None;
        }
        if self
            .trigger
            .replace(trigger)
            .is_some_and(|previous| previous != trigger)
            || raw[0] < self.committed
        {
            // A new trigger invalidates the phase of the converter relative to
            // the hardware. Only a coordinated prepare starts a new mapping.
            self.restarted = true;
            return None;
        }
        self.committed = raw[0];
        let [source, link, host, accuracy] = qualified_link_at(raw, CAPTURE_RATE * RATIO as u32)?;
        if !source.is_multiple_of(PERIOD) {
            return None;
        }
        let read = (source / RATIO).checked_sub(u64::try_from(unread).ok()?)?;
        Some([read, link, host, accuracy])
    }
}

/// CPU cost of the mapping and capture brackets with repeatable valid
/// synthetic source observations. The separate device arm also includes ALSA.
pub fn bench_mic2_mapping(blocks: usize) -> Result<serde_json::Value, std::io::Error> {
    use rustix::time::{ClockId, clock_gettime};
    use std::hint::black_box;
    if !(1_000..=5_000_000).contains(&blocks) {
        return Err(std::io::Error::other("expected 1000..5000000 blocks"));
    }
    let mut arms = Vec::new();
    for enabled in [false, true, true, false] {
        let mut brackets = crate::capture::CaptureClock::default();
        let mut map = Mic2Clock::default();
        let mut stamped = 0;
        let cpu = || {
            let t = clock_gettime(ClockId::ProcessCPUTime);
            (t.tv_sec as u64) * 1_000_000_000 + t.tv_nsec as u64
        };
        let start = cpu();
        for seq in 1..=blocks as u64 {
            let source = seq + 2;
            let host = 1_000_000_000 + source * 10_000_500;
            let raw = black_box([
                source * PERIOD,
                source * 10_000_000 + 2_000_000,
                host,
                1_000,
                96,
                37,
            ]);
            let obs = if enabled {
                map.observe(raw, 42, 320)
            } else {
                None
            };
            stamped += usize::from(black_box(brackets.block(seq, obs, host / 1000 + 1)).is_some());
        }
        arms.push(
            serde_json::json!({"enabled":u8::from(enabled),"blocks":blocks,
            "stamped":stamped,"cpu_ns":cpu()-start}),
        );
    }
    Ok(serde_json::Value::Array(arms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureClock;

    fn raw(period: u64, host: u64) -> [u64; 6] {
        let app = period * PERIOD;
        let delay = 96;
        [app, (app + delay) * 1_000_000 / 48, host, 1_000, delay, 37]
    }

    #[test]
    fn only_the_known_linear_capture_chain_qualifies() {
        let setup = |rate, period| {
            format!(
                "Its setup is:\n  stream : CAPTURE\n  format : S16_LE\n  channels : 1\n  rate : {rate}\n  period_size : {period}\n  tstamp_mode : ENABLE\n  tstamp_type : MONOTONIC"
            )
        };
        let chain = format!(
            "Plug PCM: Plug PCM: Rate conversion PCM (48000)\nConverter: linear-interpolation\n{}\nSlave: Hardware PCM card 2 'USB' device 0 subdevice 0\n{}",
            setup(16_000, 160),
            setup(48_000, 480)
        );
        assert!(supported_chain(&chain));
        for (was, now) in [
            ("480\n", "481\n"),
            ("linear-interpolation", "speex"),
            ("MONOTONIC", "GETTIMEOFDAY"),
            ("ENABLE", "NONE"),
            ("Hardware PCM", "Soft volume PCM"),
        ] {
            assert!(!supported_chain(&chain.replace(was, now)));
        }
    }

    #[test]
    fn drift_and_queued_periods_preserve_actual_host_capture_bounds() {
        for host_period in [9_995_000, 10_005_000] {
            let mut map = Mic2Clock::default();
            let mut brackets = CaptureClock::default();
            // Source is two converted periods ahead of the client. Three
            // source anchors are needed to bracket an older output block.
            let mut proved = 0;
            for seq in 1..=200 {
                let source = seq + 2;
                let host = 1_000_000_000 + source * host_period;
                let obs = map.observe(raw(source, host), 42, 320);
                assert_eq!(obs.unwrap()[0], seq * 160);
                if let Some((from, to)) = brackets.block(seq, obs, host / 1000 + 1) {
                    let expected_end = 1_000_000_000 + seq * host_period - 2_000_000;
                    assert!(from * 1000 <= expected_end - host_period && to * 1000 >= expected_end);
                    proved += 1;
                }
            }
            assert!(proved > 190);
        }
    }

    #[test]
    fn a_dropped_period_or_an_unmeasured_source_cannot_stamp_the_output() {
        let mut map = Mic2Clock::default();
        let mut brackets = CaptureClock::default();
        for seq in 1..=4 {
            let host = 1_000_000_000 + seq * 10_000_000;
            let obs = map.observe(raw(seq, host), 42, 0);
            brackets.block(seq, obs, host / 1000);
        }
        // Source advanced two periods while the application got only one.
        let host = 1_060_000_000;
        let obs = map.observe(raw(6, host), 42, 0);
        assert!(brackets.block(5, obs, host / 1000).is_none());
        let mut fallback = raw(7, host + 10_000_000);
        fallback[5] = 35; // kernel substituted DMA
        assert!(map.observe(fallback, 42, 0).is_none());
    }

    #[test]
    fn a_resampler_restart_requires_a_fresh_epoch_even_if_positions_repeat() {
        let mut map = Mic2Clock::default();
        let report = raw(1, 1_010_000_000);
        assert!(map.observe(report, 41, 0).is_some());
        assert!(map.observe(report, 42, 0).is_none());
        assert!(map.observe(raw(2, 1_020_000_000), 42, 0).is_none());
        assert!(Mic2Clock::default().observe(report, 42, 0).is_some());
        let mut same_trigger = Mic2Clock::default();
        assert!(same_trigger.observe(raw(2, 1_020_000_000), 42, 0).is_some());
        assert!(same_trigger.observe(report, 42, 0).is_none());
        assert!(same_trigger.observe(raw(3, 1_030_000_000), 42, 0).is_none());
    }
}
