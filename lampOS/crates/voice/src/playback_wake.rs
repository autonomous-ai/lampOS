//! Wake-only provenance follows actual TTS packets through the speaker queue.
use std::{collections::VecDeque, ops::Range};

pub fn enabled() -> bool {
    std::env::var(lamp_msgs::PlaybackWake::SWITCH).as_deref() == Ok("on")
}

pub fn safe_piece(text: &str) -> bool {
    let mut seen = false;
    let mut greeting = false;
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if (!seen || greeting) && word.eq_ignore_ascii_case("lamp") {
            return false;
        }
        seen = true;
        greeting = ["hey", "hi", "hello"]
            .iter()
            .any(|w| word.eq_ignore_ascii_case(w));
    }
    seen && !greeting
}

/// Offsets in the reply's unpadded, provider-sample clock. Only a whole
/// speaker write contained within one safe TTS run gets the mark.
#[derive(Default)]
pub struct SafeAudio(VecDeque<Range<u64>>);

impl SafeAudio {
    pub fn append(&mut self, start: u64, count: usize) {
        let end = start + count as u64;
        if let Some(last) = self.0.back_mut().filter(|r| r.end == start) {
            last.end = end;
        } else {
            self.0.push_back(start..end);
        }
    }

    pub fn take(&mut self, start: u64, count: usize) -> bool {
        while self.0.front().is_some_and(|r| r.end <= start) {
            self.0.pop_front();
        }
        self.0
            .front()
            .is_some_and(|r| r.start <= start && start + count as u64 <= r.end)
    }
}

#[derive(Default)]
pub struct RenderWindow {
    latest: u64,
    active_until: u64,
    blocked_until: u64,
}
impl RenderWindow {
    /// Includes at most 40 ms of accepted queue and 120 ms of room tail.
    /// An unsafe write blocks even when more safe audio immediately follows.
    pub fn written(&mut self, at: u64, queued: usize, safe: bool) {
        self.latest = at;
        let tail =
            at.saturating_add(120_000 + (queued.min(960) as u64 * 1_000_000).div_ceil(24_000));
        if safe {
            self.active_until = tail;
        } else {
            self.blocked_until = self.blocked_until.max(tail);
        }
    }
    pub fn allows(&self, at: u64) -> bool {
        at >= self.latest && at >= self.blocked_until && at < self.active_until
    }
}

/// The linear signal leads the final AEC by 64 samples. Never borrow a prefix
/// from a different capture, or from before a missing reference.
#[derive(Default)]
pub struct Align {
    previous: Option<([u64; 4], u64, [i16; 64])>,
}
impl Align {
    pub fn block(
        &mut self,
        lineage: [u64; 4],
        sequence: u64,
        linear: Option<&[i16; 160]>,
        allowed: bool,
    ) -> Option<Vec<i16>> {
        let previous = self.previous.take();
        let linear = linear?;
        self.previous = Some((lineage, sequence, linear[96..].try_into().ok()?));
        let (old, seq, prefix) = previous?;
        (allowed && old == lineage && seq.checked_add(1) == Some(sequence)).then(|| {
            let mut block = Vec::with_capacity(160);
            block.extend(prefix);
            block.extend_from_slice(&linear[..96]);
            block
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quotes_split_greetings_and_unknown_audio_use_the_ordinary_mic() {
        for text in [
            "",
            "say Hey, LAMP.",
            "HI—lamp",
            "Hello lamp",
            "well hey!",
            "Lamp is here",
        ] {
            assert!(!safe_piece(text));
        }
        assert!(safe_piece("The lamp is ready."));
        let mut audio = SafeAudio::default();
        audio.append(0, 300);
        audio.append(320, 240);
        assert!(audio.take(0, 240));
        assert!(!audio.take(240, 240));
        assert!(audio.take(320, 240));
    }
    #[test]
    fn unsafe_queued_audio_holds_through_its_echo() {
        let mut w = RenderWindow::default();
        w.written(10_000, 960, false);
        w.written(150_000, 240, true);
        assert!(!w.allows(149_999));
        assert!(!w.allows(169_999));
        assert!(w.allows(170_000));
        assert!(!w.allows(280_000));
    }
    #[test]
    fn aligning_requires_two_consecutive_trusted_blocks() {
        let mut a = Align::default();
        let mut f = [1; 160];
        f[96..].fill(2);
        assert!(a.block([1; 4], 1, Some(&f), true).is_none());
        let got = a.block([1; 4], 2, Some(&f), true).unwrap();
        assert_eq!(&got[..64], &[2; 64]);
        assert_eq!(&got[64..], &[1; 96]);
        assert!(a.block([1; 4], 4, Some(&f), true).is_none());
        assert!(a.block([2; 4], 5, Some(&f), true).is_none());
        assert!(a.block([2; 4], 6, None, true).is_none());
        assert!(a.block([2; 4], 7, Some(&f), true).is_none());
    }
}
