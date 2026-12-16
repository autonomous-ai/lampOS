//! The ring's mark while a computer sees or hears through the lamp
//! (`light/mark`, `pai_msgs::RingMark`; docs/control.md, "The camera").
//!
//! pai-control asks for it while a computer streams the camera (later the
//! microphone), renewing it each second at most 3 s ahead, and once as a
//! blink for each snapshot. The ring draws one small steady dot, the top
//! pixel ([`MARK_PIXEL`]), red as a camera's recording light, over every
//! frame it draws: a turn's face, a resting frame, a skill's light. It is
//! bright on a lit ring and dim on a dark one ([`mark_for`]): on lamp-75c9 (30
//! Oct) a dim white dot was lost in the person's bright white light. One
//! pixel, steady, never breathing, so it never reads as the mute's dark-red
//! breath around the whole ring, nor as the lamp's own mood. It goes
//! when every claim has lapsed, so an asker that stops can't leave it lit.
//! Never over the shutdown's warning. After each frame shown with it, the
//! ring says so on `light/mark_drawn` ([`Marks::drew`]), and on while that
//! frame is still the one on the strip (a turn the ring doesn't show paints
//! none over it), only for each computer whose held mark was in it
//! ([`Marks::kept`]): pai-control sends no picture without that word.
use pai_bus::{Bus, Publisher, Subscriber};
use pai_msgs::{RingMark, RingMarkDrawn};
use pai_ring::{PIXEL_COUNT, Rgb};
use std::{io, path::Path, time::Duration};

/// The pixel the mark takes: the ring's first, at the top.
pub const MARK_PIXEL: usize = 0;
/// The mark on a lit ring: red, at the ring's ceiling at most (the ring
/// caps it as it caps everything).
pub const MARK_BRIGHT: Rgb = Rgb::new(120, 0, 0);
/// The mark on a dark ring: red, dim.
pub const MARK_DIM: Rgb = Rgb::new(24, 0, 0);
/// A frame with any channel over this is a lit ring.
const LIT_OVER: u8 = 32;
/// A snapshot's blink: the dot for this long.
pub const BLINK_US: u64 = 600_000;
/// Read the bus at most this often.
const LOOK_EVERY_US: u64 = 50_000;
/// Marks taken in one look at most.
const MOST_AT_ONCE: usize = 16;
const SOURCE: &str = RingMarkDrawn::SOURCE;

/// The marks asked for, on the bus.
pub struct Marks {
    asked: Subscriber,
    /// Says each mark the ring drew (`light/mark_drawn`); none, nothing said.
    drawn: Option<Publisher>,
    clock_id: String,
    /// Each asker's mark, until when (on `clock_id`).
    held: Vec<(String, u64)>,
    /// When each asker's drawn mark was last said.
    said: Vec<(String, u64)>,
    /// Each asker's held mark (a stream's claim, not a blink), renewed
    /// without a break.
    streams: Vec<Stream>,
    looked_at_us: Option<u64>,
}

/// An asker's held mark: one claim, renewed before it lapses.
struct Stream {
    source: String,
    until_us: u64,
    /// Whether this claim held when the frame last written with the mark
    /// was written: only then is it told while that frame stays
    /// ([`Marks::kept`]).
    in_frame: bool,
}

impl Marks {
    /// Reads `light/mark` on the bus under `root`, whose claims are on the
    /// monotonic clock `clock_id`.
    pub fn on(root: &Path, clock_id: &str) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        let asked = bus.subscribe_typed(RingMark::TOPIC, SOURCE, RingMark::TYPE)?;
        let drawn =
            bus.publisher_declared(RingMarkDrawn::TOPIC, &RingMarkDrawn::declaration(), SOURCE)?;
        Ok(Self {
            asked,
            drawn: Some(drawn),
            clock_id: clock_id.to_owned(),
            held: Vec::new(),
            said: Vec::new(),
            streams: Vec::new(),
            looked_at_us: None,
        })
    }

    /// The ring wrote a frame with the mark at `now_us`: each asker whose
    /// mark is held is told (`light/mark_drawn`), at most every
    /// [`RingMarkDrawn::EVERY_US`] each, and each held claim is noted as in
    /// that frame ([`Marks::kept`]). Only after a frame is shown: a mark
    /// asked but never drawn is never said, so the asker stops (pai-control
    /// sends no picture without it; Thirteen's P2 on #4521).
    pub fn drew(&mut self, now_us: u64) {
        for stream in &mut self.streams {
            if now_us < stream.until_us {
                stream.in_frame = true;
            }
        }
        self.tell(now_us, false);
    }

    /// The frame last written with the mark ([`Marks::drew`]) is still the
    /// one on the strip at `now_us`, nothing written since: a turn the ring
    /// doesn't show paints none. The asks are read as by
    /// [`Marks::shown`], and only a computer whose held mark was in that
    /// frame and has been renewed without a break is told on, as at a
    /// frame. A blink is told only at a frame drawn with it, and an asker
    /// that first asks, or asks again after its claim lapsed, once that
    /// frame is written is told nothing until a frame shows its mark
    /// (Reviewer M2b on #10560): its own mark was never drawn.
    pub fn kept(&mut self, now_us: u64) {
        self.shown(now_us);
        self.tell(now_us, true);
    }

    /// Tells each asker whose mark holds at `now_us`, at most every
    /// [`RingMarkDrawn::EVERY_US`] each; with `kept_only`, only those whose
    /// held claim was in the frame last written ([`Stream::in_frame`]).
    fn tell(&mut self, now_us: u64, kept_only: bool) {
        let Some(drawn) = self.drawn.as_mut() else {
            return;
        };
        for (source, until) in &self.held {
            if now_us >= *until {
                continue;
            }
            if kept_only
                && !self.streams.iter().any(|stream| {
                    stream.in_frame && stream.source == *source && now_us < stream.until_us
                })
            {
                continue;
            }
            let due = self
                .said
                .iter()
                .find(|(asker, _)| asker == source)
                .is_none_or(|(_, at)| now_us.saturating_sub(*at) >= RingMarkDrawn::EVERY_US);
            if !due {
                continue;
            }
            let message = RingMarkDrawn {
                source: source.clone(),
                clock_id: self.clock_id.clone(),
                at_us: now_us,
            };
            if drawn.publish_json(now_us, &message).is_ok() {
                match self.said.iter_mut().find(|(asker, _)| asker == source) {
                    Some(said) => said.1 = now_us,
                    None => self.said.push((source.clone(), now_us)),
                }
            }
        }
        let held = &self.held;
        self.said
            .retain(|(asker, _)| held.iter().any(|(source, _)| source == asker));
    }

    /// Whether the mark is drawn at `now_us`.
    pub fn shown(&mut self, now_us: u64) -> bool {
        if self
            .looked_at_us
            .is_none_or(|at| now_us.saturating_sub(at) >= LOOK_EVERY_US)
        {
            self.looked_at_us = Some(now_us);
            for _ in 0..MOST_AT_ONCE {
                let Ok(Some(message)) = self.asked.recv(Duration::ZERO) else {
                    break;
                };
                if let Ok(mark) = message.parse::<RingMark>() {
                    self.take(&mark, now_us);
                }
            }
        }
        self.held.retain(|(_, until)| now_us < *until);
        self.streams.retain(|stream| now_us < stream.until_us);
        !self.held.is_empty()
    }

    /// One mark asked for: held until its claim lapses, or for a blink's
    /// [`BLINK_US`]. A mark for another boot's clock, or too far ahead, is
    /// none.
    pub fn take(&mut self, mark: &RingMark, now_us: u64) {
        if mark.check(now_us).is_err() || !mark.claim.holds_at(&self.clock_id, now_us) {
            return;
        }
        let until = if mark.blink {
            now_us.saturating_add(BLINK_US).min(mark.claim.until_us)
        } else {
            mark.claim.until_us
        };
        let source = &mark.claim.source;
        match self.held.iter_mut().find(|(asker, _)| asker == source) {
            Some(held) => held.1 = held.1.max(until),
            None => self.held.push((source.clone(), until)),
        }
        if mark.blink {
            return;
        }
        match self
            .streams
            .iter_mut()
            .find(|stream| stream.source == *source)
        {
            // Renewed before it lapsed: the same claim, in the frame if it was.
            Some(stream) if now_us < stream.until_us => {
                stream.until_us = stream.until_us.max(until);
            }
            // Asked again once lapsed: a new claim, in no frame yet.
            Some(stream) => {
                stream.until_us = until;
                stream.in_frame = false;
            }
            None => self.streams.push(Stream {
                source: source.clone(),
                until_us: until,
                in_frame: false,
            }),
        }
    }
}

/// Whether the mark in `pixels`, as the ring writes them under `ceiling`,
/// is a dot a person can see: not black after the cap. At ceiling 0 (the
/// cap's first reading not in yet, or the policy at 0) the dot is written
/// black, and the ring says nothing of it (Thirteen on #4521).
pub fn visible(pixels: &[Rgb; PIXEL_COUNT], ceiling: pai_ring::ChannelCeiling) -> bool {
    pixels[MARK_PIXEL].capped(ceiling) != Rgb::BLACK
}

/// The mark for this frame: bright on a lit ring, dim on a dark one.
pub fn mark_for(pixels: &[Rgb; PIXEL_COUNT]) -> Rgb {
    let lit = pixels
        .iter()
        .any(|pixel| pixel.red > LIT_OVER || pixel.green > LIT_OVER || pixel.blue > LIT_OVER);
    if lit { MARK_BRIGHT } else { MARK_DIM }
}

/// `pixels` with the mark on them.
pub fn marked(mut pixels: [Rgb; PIXEL_COUNT]) -> [Rgb; PIXEL_COUNT] {
    pixels[MARK_PIXEL] = mark_for(&pixels);
    pixels
}

/// The share of a computer's own colours kept while the mark is drawn
/// over them ([`marked_apart`]).
const APART_SHARE: u16 = 3;

/// The mark over a computer's own pixels or frames (docs/control.md, "The
/// ring, pixel by pixel"): the mark at its own brightness ([`mark_for`] of
/// the computer's frame), the two pixels beside it dark, and every other
/// pixel at a third of what the computer drew. No computer can then hide the
/// mark among dots of its own, however red (Thirteen's P2 on #4943): the
/// mark is the brightest red on the ring, alone at the top.
pub fn marked_apart(pixels: [Rgb; PIXEL_COUNT]) -> [Rgb; PIXEL_COUNT] {
    let mark = mark_for(&pixels);
    let third = |channel: u8| (u16::from(channel) / APART_SHARE) as u8;
    let mut pixels =
        pixels.map(|pixel| Rgb::new(third(pixel.red), third(pixel.green), third(pixel.blue)));
    pixels[MARK_PIXEL] = mark;
    pixels[(MARK_PIXEL + 1) % PIXEL_COUNT] = Rgb::BLACK;
    pixels[(MARK_PIXEL + PIXEL_COUNT - 1) % PIXEL_COUNT] = Rgb::BLACK;
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::{Claim, MarkKind, Priority};

    fn mark(source: &str, until_us: u64, blink: bool) -> RingMark {
        RingMark {
            claim: Claim {
                source: source.to_owned(),
                priority: Priority::Skill,
                clock_id: "boot".to_owned(),
                until_us,
            },
            kind: MarkKind::Camera,
            blink,
        }
    }

    fn marks() -> Marks {
        marks_at().0
    }

    /// Marks on a bus of their own, and the bus's root.
    fn marks_at() -> (Marks, std::path::PathBuf) {
        // A count too: on macOS the clock moves in microseconds, so two
        // tests started together could share a bus.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ring-mark-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        (Marks::on(&root, "boot").unwrap(), root)
    }

    /// Thirteen's re-read on #4521: at ceiling 0 the dot is written black,
    /// so it is no mark a person sees, and the ring says nothing of it; a
    /// dark ring's dim dot under a low ceiling still shows.
    #[test]
    fn a_mark_capped_to_black_is_not_visible() {
        let ceiling = |value| pai_ring::ChannelCeiling::new(value).unwrap();
        let lit = marked([Rgb::new(100, 100, 100); PIXEL_COUNT]);
        let dark = marked([Rgb::BLACK; PIXEL_COUNT]);
        assert!(visible(&lit, ceiling(120)));
        assert!(
            visible(&dark, ceiling(40)),
            "the dim dot at night's ceiling"
        );
        assert!(!visible(&lit, ceiling(0)));
        assert!(!visible(&dark, ceiling(0)));
        assert!(
            !visible(&[Rgb::BLACK; PIXEL_COUNT], ceiling(120)),
            "no dot at all"
        );
    }

    /// Thirteen's P2 on #4521: the ring says each mark it drew, for its
    /// asker, at most every 250 ms each, and nothing for a mark lapsed or
    /// never drawn, so pai-control stops the pictures.
    #[test]
    fn a_drawn_mark_is_said_for_its_asker_and_an_undrawn_one_never() {
        let (mut marks, root) = marks_at();
        let mut heard = Bus::new(&root)
            .unwrap()
            .subscribe_typed(RingMarkDrawn::TOPIC, "test", RingMarkDrawn::TYPE)
            .unwrap();
        let said = |heard: &mut Subscriber| {
            let mut sources = Vec::new();
            while let Ok(Some(message)) = heard.recv(Duration::ZERO) {
                let drawn = message.parse::<RingMarkDrawn>().unwrap();
                assert_eq!(drawn.clock_id, "boot");
                sources.push((drawn.source, drawn.at_us));
            }
            sources
        };
        // Asked, not drawn yet: nothing said.
        marks.take(&mark("control:c_1", 12 * S, false), 10 * S);
        assert!(said(&mut heard).is_empty());
        marks.drew(10 * S);
        assert_eq!(said(&mut heard), [("control:c_1".to_owned(), 10 * S)]);
        // Within 250 ms: not again.
        marks.drew(10 * S + 200_000);
        assert!(said(&mut heard).is_empty());
        marks.drew(10 * S + RingMarkDrawn::EVERY_US);
        assert_eq!(said(&mut heard).len(), 1);
        // Lapsed: drawn frames say nothing for it.
        marks.drew(12 * S);
        assert!(said(&mut heard).is_empty());
    }

    const S: u64 = 1_000_000;

    /// Reviewer M2b on #10560: while the frame last written with the mark
    /// stays on the strip, only a computer whose held mark was in it, and
    /// renewed without a break, is told on. An asker that first asks after
    /// it, a blink asked again, and a claim asked again once lapsed are told
    /// nothing until a frame is drawn with them.
    #[test]
    fn a_kept_frame_is_said_only_for_the_held_marks_drawn_in_it() {
        let (mut marks, root) = marks_at();
        let mut heard = Bus::new(&root)
            .unwrap()
            .subscribe_typed(RingMarkDrawn::TOPIC, "test", RingMarkDrawn::TYPE)
            .unwrap();
        let said = |heard: &mut Subscriber| {
            let mut sources = Vec::new();
            while let Ok(Some(message)) = heard.recv(Duration::ZERO) {
                sources.push(message.parse::<RingMarkDrawn>().unwrap().source);
            }
            sources.sort();
            sources
        };
        // A stream and a blink, drawn in one frame.
        marks.take(&mark("control:c_1", 12 * S, false), 10 * S);
        marks.take(&mark("lamp_seen", 11 * S, true), 10 * S);
        marks.drew(10 * S);
        assert_eq!(said(&mut heard), ["control:c_1", "lamp_seen"]);
        // No frame since: a new computer asks, the blink is asked again,
        // and the stream is renewed. Only the stream is told on.
        marks.take(&mark("control:c_2", 12 * S, false), 10 * S + 100_000);
        marks.take(&mark("lamp_seen", 11 * S + 200_000, true), 10 * S + 200_000);
        marks.take(&mark("control:c_1", 13 * S, false), 10 * S + 200_000);
        marks.kept(10 * S + RingMarkDrawn::EVERY_US);
        assert_eq!(said(&mut heard), ["control:c_1"]);
        marks.kept(12 * S + 500_000);
        assert_eq!(said(&mut heard), ["control:c_1"], "renewed, unbroken");
        // The stream lapses, then asks again: a new claim, not in the frame.
        marks.kept(13 * S);
        marks.take(&mark("control:c_1", 15 * S, false), 13 * S + 10_000);
        marks.kept(13 * S + 20_000);
        assert!(said(&mut heard).is_empty(), "nothing once lapsed");
        // A frame drawn with the mark: told again.
        marks.drew(13 * S + 30_000);
        assert_eq!(said(&mut heard), ["control:c_1"]);
        marks.kept(13 * S + 30_000 + RingMarkDrawn::EVERY_US);
        assert_eq!(said(&mut heard), ["control:c_1"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_stream_holds_the_mark_while_renewed_and_it_goes_when_it_lapses() {
        let mut marks = marks();
        marks.take(&mark("control:c_1", 12 * S, false), 10 * S);
        assert!(marks.shown(11 * S));
        marks.take(&mark("control:c_1", 14 * S, false), 12 * S - 1);
        assert!(marks.shown(13 * S));
        assert!(!marks.shown(14 * S), "lapsed with no renewal");
    }

    #[test]
    fn a_snapshot_blinks_once() {
        let mut marks = marks();
        marks.take(&mark("control:c_1", 13 * S, true), 10 * S);
        assert!(marks.shown(10 * S + BLINK_US - 1));
        assert!(!marks.shown(10 * S + BLINK_US));
    }

    #[test]
    fn a_mark_too_far_ahead_or_on_another_clock_is_none() {
        let mut marks = marks();
        marks.take(
            &mark("control:c_1", 10 * S + RingMark::MOST_US + 1, false),
            10 * S,
        );
        assert!(!marks.shown(10 * S));
        let mut other = mark("control:c_1", 12 * S, false);
        other.claim.clock_id = "another boot".to_owned();
        marks.take(&other, 10 * S);
        assert!(!marks.shown(10 * S));
    }

    #[test]
    fn the_mark_takes_the_top_pixel_red_bright_on_a_lit_ring_and_dim_on_a_dark_one() {
        // The person's bright white light (lamp-75c9, 30 Oct).
        let lit = [Rgb::new(110, 110, 100); PIXEL_COUNT];
        let drawn = marked(lit);
        assert_eq!(drawn[MARK_PIXEL], MARK_BRIGHT);
        assert_eq!(drawn[1..], lit[1..], "one pixel only");
        let dark = [Rgb::new(2, 1, 0); PIXEL_COUNT];
        assert_eq!(marked(dark)[MARK_PIXEL], MARK_DIM);
        // Red only: never the white of the person's light.
        assert!(
            [MARK_BRIGHT, MARK_DIM]
                .iter()
                .all(|mark| mark.green == 0 && mark.blue == 0)
        );
    }
}
