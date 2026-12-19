//! The opt-in on the bus (`seen/opt_in`, `pai_msgs::SeenOptIn`;
//! docs/seen.md, "The opt-in on the bus"): whether the owner's opt-in stands
//! as this part holds it ([`crate::opt_in::OptIn::on`]: the kept yes, taken
//! from `consent/state` and asked at every step, not undone by a forget
//! since), said once a second and at once
//! when it changes, and no once as `pai-seen` stops. Nothing of the yes
//! itself: no time, no `by`, no name.
//!
//! The eyes count visits (`humans/familiar`, #1670) only while it says yes
//! and take it from `pai-seen.service` as `pai` alone
//! (`SeenOptIn::WRITERS`). It replaced the eyes' visits file, which this
//! part's start step (`pai-seen visits`) kept for their unit and they read
//! once as they started (#10152, "everything over topics"): a no now reaches
//! them at once, not at their next start.
use pai_bus::{Bus, Publisher};
use pai_msgs::SeenOptIn;
use std::io;
use std::time::Instant;

/// Whether `on` is to be said now, given what was said last and when: at
/// once when it differs, or once [`SeenOptIn::EVERY`] has passed since.
pub fn due(said: Option<(bool, Instant)>, on: bool, now: Instant) -> bool {
    match said {
        None => true,
        Some((was, at)) => was != on || now.saturating_duration_since(at) >= SeenOptIn::EVERY,
    }
}

/// `seen/opt_in`'s publisher, and what it said last.
pub struct OptInOut {
    out: Publisher,
    said: Option<(bool, Instant)>,
}

impl OptInOut {
    /// Declares the topic on `bus`, as `source`; each value good for
    /// [`SeenOptIn::LASTS`], stamped with this boot's monotonic clock where
    /// the bus knows the boot, so a reader ages a yes from its saying, not
    /// its reading.
    pub fn on(bus: &Bus, source: &str) -> io::Result<Self> {
        let mut out =
            bus.publisher_declared(SeenOptIn::TOPIC, &SeenOptIn::declaration(), source)?;
        out.expires_after(Some(SeenOptIn::LASTS));
        out.stamp_monotonic_clock();
        Ok(Self { out, said: None })
    }

    /// Says `on` if it is due ([`due`]), `now_us` on the monotonic clock
    /// (`pai_bus::monotonic_us`'s). Whether it was said. A publish that
    /// fails is tried again at the next call: nothing is kept as said.
    pub fn say(&mut self, on: bool, now_us: u64) -> bool {
        let now = Instant::now();
        if !due(self.said, on, now) {
            return false;
        }
        match self.out.publish_json(now_us, &SeenOptIn { on }) {
            Ok(_) => {
                if self.said.is_none_or(|(was, _)| was != on) {
                    eprintln!(
                        "pai-seen: {} says {}",
                        SeenOptIn::TOPIC,
                        if on { "yes" } else { "no" }
                    );
                }
                self.said = Some((on, now));
                true
            }
            Err(_) => false,
        }
    }

    /// As `pai-seen` stops: no, once, so the eyes stop counting at once
    /// rather than when the last yes runs out.
    pub fn stopping(&mut self, now_us: u64) {
        let _ = self.out.publish_json(now_us, &SeenOptIn { on: false });
        self.said = Some((false, Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// First at once, then once a second, and a change at once.
    #[test]
    fn said_first_then_each_second_and_a_change_at_once() {
        let at = Instant::now();
        assert!(due(None, false, at));
        assert!(due(None, true, at));
        assert!(!due(Some((true, at)), true, at));
        assert!(!due(
            Some((true, at)),
            true,
            at + SeenOptIn::EVERY - Duration::from_millis(1)
        ));
        assert!(due(Some((true, at)), true, at + SeenOptIn::EVERY));
        assert!(due(Some((true, at)), false, at));
        assert!(due(Some((false, at)), true, at));
    }

    /// On a bus: what is said reads back as the type, each value expires
    /// after [`SeenOptIn::LASTS`], a no goes out at once after a yes, and
    /// stopping says no.
    #[test]
    fn the_opt_in_is_said_and_a_no_goes_at_once() {
        let root = std::env::temp_dir().join(format!("seen-opt-in-topic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = Bus::new(&root).unwrap();
        let mut hears = bus
            .subscribe_typed(SeenOptIn::TOPIC, "test", SeenOptIn::TYPE)
            .unwrap();
        let mut out = OptInOut::on(&bus, "seen").unwrap();
        let mut take = || -> Vec<bool> {
            let mut said = Vec::new();
            while let Some(message) = hears.recv(Duration::from_millis(200)).unwrap() {
                let header = &message.header;
                assert!(header.expires_ms.is_some(), "each value lasts");
                said.push(message.parse::<SeenOptIn>().unwrap().on);
            }
            said
        };
        let now_us = pai_bus::monotonic_us;
        assert!(out.say(true, now_us()));
        assert!(!out.say(true, now_us()), "not again within the second");
        assert!(out.say(false, now_us()), "a no at once");
        out.stopping(now_us());
        assert_eq!(take(), vec![true, false, false]);
        assert_eq!(
            bus.declaration(SeenOptIn::TOPIC).unwrap(),
            Some(SeenOptIn::declaration())
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
