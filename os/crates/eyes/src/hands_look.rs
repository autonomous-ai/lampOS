//! The hands' part of a look (the gestures goal): when to look for hands,
//! the two NPU asks (pai-npu's `palm` and `hand` on the bus's private call
//! `npu/look`, each input attached as a sealed memory file, #10152), the
//! gestures judged ([`crate::gestures`]) and what is said on the bus:
//! `humans/gestures` (`pai_msgs::HumanGesture`) for everyone, and
//! `humans/hands/tracked` (`pai_msgs::HandTrack`) while a computer wants a
//! hand (`humans/hands/wanted`).
//!
//! **Near nothing when nobody is there.** Hands are looked for only while
//! the look found a near face (`who::NEAR_ENOUGH`) or a computer wants a
//! hand; otherwise a look does none of this. Landmarks are asked only for palms the detector found, two at
//! most. There is no CPU fallback: a failed or refused ask leaves the look
//! without hands, each op behind its own breaker, as the faces' are.
//!
//! What runs on the CPU: the palm detector's 192 square cut from the
//! look's own decoded frame (no second decode), its outputs decoded, each
//! hand's 224 crop turned upright and its points mapped back, the fingers'
//! rules. Every minute the journal says the looks that searched, the palms
//! and hands found, the gestures said, the NPU's failures, and the CPU
//! time this took a look (p50 and p95), the cost the gesture goal reports.
use crate::{
    faces::Face,
    gestures::{self, Gestures, HandSeen, Kind, Said},
    hands::{self, Hand, HandCrop, Palm, Rgb, Square},
    npu::{self, Breaker, Failure},
    picture::Frame,
};
use pai_bus::{Bus, Publisher, Subscriber};
use pai_msgs::{HandTrack, HandsWanted, HumanGesture, HumanGestureFrom, HumanGestureKind};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

/// How often the journal says what the hands did.
pub const REPORT_EVERY: Duration = Duration::from_secs(60);
/// Whether the palm detector's scores come back as logits (its own output)
/// or already through a sigmoid moved onto the NPU at its conversion.
pub const PALM_SCORES_ARE_LOGITS: bool = true;
/// The bus's source name.
const SOURCE: &str = "eyes";
/// The eyes' subscriber name on `humans/hands/wanted`.
const WANTED_SUBSCRIBER: &str = "eyes_hands";

/// What the bus gives and takes for the hands.
struct HandsBus {
    gestures: Publisher,
    tracked: Publisher,
    wanted: Option<Subscriber>,
}

/// The minute's counts for the journal.
#[derive(Debug, Default)]
struct Counts {
    looks: u64,
    searched: u64,
    palms: u64,
    hands: u64,
    said: BTreeMap<&'static str, u64>,
    failed: BTreeMap<String, u64>,
    /// The CPU's time a searching look took, microseconds.
    cpu_us: Vec<u64>,
    /// The asks' time a searching look took, microseconds.
    asks_us: Vec<u64>,
}

pub struct HandsLook {
    /// `npu/look`, asked on the look's own thread, as its faces are.
    link: npu::Link,
    /// A look's whole wait for all its asks ([`npu::WAIT`], 150 ms).
    wait: Duration,
    palm_breaker: Breaker,
    hand_breaker: Breaker,
    anchors: Vec<(f32, f32)>,
    gestures: Gestures,
    out: Option<HandsBus>,
    wanted: bool,
    /// The last `humans/hands/tracked` said, for tests.
    tracked: Option<HandTrack>,
    counts: Counts,
    said_at: Instant,
}

/// The tensors an answer describes, in its order, each read through its
/// own quantisation.
pub fn tensors_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<Vec<f32>>, String> {
    let mut out = Vec::with_capacity(tensors.len());
    let mut at = 0usize;
    for (index, described) in tensors.iter().enumerate() {
        let count: usize = described["dims"]
            .as_array()
            .ok_or_else(|| format!("output {index} without dims"))?
            .iter()
            .map(|dim| dim.as_u64().map(|dim| dim as usize))
            .collect::<Option<Vec<usize>>>()
            .ok_or_else(|| format!("output {index} of dims {}", described["dims"]))?
            .into_iter()
            .product();
        let size = match described["format"].as_str() {
            Some("i16") => 2,
            Some("u8" | "i8") => 1,
            Some("f32") => 4,
            other => return Err(format!("output {index} of format {other:?}")),
        };
        let raw = bytes
            .get(at..at + count * size)
            .ok_or("the answer's bytes are short")?;
        at += count * size;
        out.push(npu::dequantise(described, raw)?);
    }
    if at != bytes.len() {
        return Err("the answer has bytes past its tensors".to_owned());
    }
    Ok(out)
}

/// The palm detector's two outputs from what came back, by their sizes:
/// the regressors and the scores.
pub fn palm_outputs(outputs: Vec<Vec<f32>>) -> Result<(Vec<f32>, Vec<f32>), String> {
    let mut numbers = None;
    let mut scores = None;
    for output in outputs {
        match output.len() {
            n if n == hands::ANCHORS * hands::PALM_NUMBERS && numbers.is_none() => {
                numbers = Some(output);
            }
            n if n == hands::ANCHORS && scores.is_none() => scores = Some(output),
            n => return Err(format!("a palm output of {n} numbers")),
        }
    }
    match (numbers, scores) {
        (Some(numbers), Some(scores)) => Ok((numbers, scores)),
        _ => Err("the palm outputs are not the regressors and the scores".to_owned()),
    }
}

/// The hand landmarks' outputs: the 63 numbers, then how sure it is of a
/// hand (the first single number); others (which hand, the world points)
/// are passed over.
pub fn hand_outputs(outputs: &[Vec<f32>]) -> Result<(&[f32], f32), String> {
    let landmarks = outputs
        .iter()
        .find(|output| output.len() == 63)
        .ok_or("no 63 landmark numbers")?;
    let presence = outputs
        .iter()
        .find(|output| output.len() == 1)
        .ok_or("no hand presence")?[0];
    Ok((landmarks, presence))
}

/// Asks `link` (`npu/look`) for one palm detector input's palms in
/// `square`, the input attached.
pub fn ask_palms(
    link: &npu::Link,
    input: &[u8],
    square: Square,
    anchors: &[(f32, f32)],
    wait: Duration,
) -> Result<Vec<Palm>, Failure> {
    let (answer, bytes) = npu::exchange(link, &palm_ask_line(), input, wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    let (numbers, scores) = tensors_of(tensors, &bytes)
        .and_then(palm_outputs)
        .map_err(Failure::Failed)?;
    hands::decode_palms(&numbers, &scores, PALM_SCORES_ARE_LOGITS, square, anchors)
        .map_err(Failure::Failed)
}

/// Asks `link` (`npu/look`) for one hand crop's landmarks, the crop
/// attached.
pub fn ask_hand(
    link: &npu::Link,
    input: &[u8],
    crop: HandCrop,
    wait: Duration,
) -> Result<Option<Hand>, Failure> {
    let (answer, bytes) = npu::exchange(link, &hand_ask_line(), input, wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    let outputs = tensors_of(tensors, &bytes).map_err(Failure::Failed)?;
    let (landmarks, presence) = hand_outputs(&outputs).map_err(Failure::Failed)?;
    hands::decode_hand(landmarks, presence, crop).map_err(Failure::Failed)
}

pub fn palm_ask_line() -> Value {
    serde_json::json!({"op": "palm", "width": hands::PALM_SIDE, "height": hands::PALM_SIDE, "layout": "rgb_interleaved", "bytes": hands::PALM_BYTES})
}

pub fn hand_ask_line() -> Value {
    serde_json::json!({"op": "hand", "width": hands::HAND_SIDE, "height": hands::HAND_SIDE, "layout": "rgb_interleaved", "bytes": hands::HAND_BYTES})
}

/// The message said for a gesture.
pub fn message(said: &Said) -> HumanGesture {
    let share = |value: f32| {
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    HumanGesture {
        kind: match said.kind {
            Kind::RaisedHand => HumanGestureKind::RaisedHand,
        },
        x: share(said.x),
        y: share(said.y),
        size: share(said.size),
        confidence: share(said.confidence),
        from: HumanGestureFrom::Hand,
    }
}

fn percentile(values: &mut [u64], share: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    values[((values.len() - 1) as f64 * share).round() as usize]
}

impl HandsLook {
    /// The hand path, when the NPU is asked (`PAI_EYES_NPU` on or shadow):
    /// without it there are no hands (no CPU fallback). Said on the bus
    /// with `PAI_BUS=on` (or the old `LAMP_BUS`, as the rest of the eyes).
    pub fn from_environment(npu_on: bool) -> Option<Self> {
        if !npu_on {
            eprintln!("pai-eyes: no hands or gestures: they run only on the NPU (PAI_EYES_NPU)");
            return None;
        }
        // The asks go on the bus's `npu/look` whatever PAI_BUS says, as the
        // look's faces do; the gestures are said on it only with PAI_BUS=on.
        let bus = match Bus::from_environment() {
            Ok(bus) => bus,
            Err(error) => {
                eprintln!("pai-eyes: no hands or gestures: the bus: {error}");
                return None;
            }
        };
        let out = (pai_env::var("PAI_BUS").ok().as_deref() == Some("on"))
            .then(|| match Self::bus(&bus) {
                Ok(out) => Some(out),
                Err(error) => {
                    eprintln!("pai-eyes: gestures are not said on the bus: {error}");
                    None
                }
            })
            .flatten();
        let link = npu::Link::faces(&bus);
        eprintln!(
            "pai-eyes: hands looked for on the NPU (pai-npu's palm and hand on the bus's {}) while a near face is seen or a hand is wanted; gestures {}; a raised hand after {} looks held within {} of its palm",
            link.name(),
            if out.is_some() {
                "said on humans/gestures"
            } else {
                "not said (no bus)"
            },
            gestures::HOLD_LOOKS,
            gestures::RAISED_STILL_PALMS,
        );
        Some(Self::new(link, out))
    }

    fn bus(bus: &Bus) -> std::io::Result<HandsBus> {
        Self::bus_with(bus, |bus| {
            bus.subscribe_from(
                HandsWanted::TOPIC,
                WANTED_SUBSCRIBER,
                HandsWanted::TYPE,
                HandsWanted::WRITERS,
            )
        })
    }

    /// [`Self::bus`] with `humans/hands/wanted` subscribed by `wanted`: from
    /// pai-control's service alone ([`HandsWanted::WRITERS`], "Writers
    /// checked" in bus.md), so no other process in the bus's group can make
    /// the eyes look for hands with nobody near; a test names the senders.
    fn bus_with(
        bus: &Bus,
        wanted: impl FnOnce(&Bus) -> std::io::Result<Subscriber>,
    ) -> std::io::Result<HandsBus> {
        let gestures =
            bus.publisher_declared(HumanGesture::TOPIC, &HumanGesture::declaration(), SOURCE)?;
        let tracked =
            bus.publisher_declared(HandTrack::TOPIC, &HandTrack::declaration(), SOURCE)?;
        let wanted = wanted(bus)
            .map_err(|error| eprintln!("pai-eyes: whether a hand is wanted is not read: {error}"))
            .ok();
        Ok(HandsBus {
            gestures,
            tracked,
            wanted,
        })
    }

    fn new(link: npu::Link, out: Option<HandsBus>) -> Self {
        Self {
            link,
            wait: npu::WAIT,
            palm_breaker: Breaker::new("palm"),
            hand_breaker: Breaker::new("hand"),
            anchors: hands::anchors(),
            gestures: Gestures::default(),
            out,
            wanted: false,
            tracked: None,
            counts: Counts::default(),
            said_at: Instant::now(),
        }
    }

    /// For tests: the asks on `link` (a stand-in pai-npu's), nothing said
    /// on the bus, a look's asks waited for `wait` in all.
    pub fn on_link(link: npu::Link, wait: Duration) -> Self {
        Self {
            wait,
            ..Self::new(link, None)
        }
    }

    /// Whether a computer wants a hand followed now: the eyes then look
    /// four times a second, face or none.
    pub fn wants_hand(&self) -> bool {
        self.wanted
    }

    /// For tests: a computer wanting a hand, as `humans/hands/wanted` says.
    #[cfg(test)]
    fn set_wanted(&mut self, wanted: bool) {
        self.wanted = wanted;
    }

    /// Reads whether a hand is wanted, from what came on the bus since the
    /// last look.
    fn read_bus(&mut self) {
        let Some(wanted) = self.out.as_mut().and_then(|out| out.wanted.as_mut()) else {
            return;
        };
        while let Ok(Some(message)) = wanted.recv(Duration::ZERO) {
            if let Ok(word) = message.parse::<HandsWanted>() {
                self.wanted = word.wanted;
            }
        }
        if wanted.source_gone() {
            self.wanted = false;
        }
    }

    /// One look: `frame` the look's decoded frame at its own size (none:
    /// no hands this look), `faces` what the detector found in the
    /// picture's pixels and `near` the near face's index, `scale` the
    /// picture's pixels per frame pixel, at `now_us`.
    /// The gestures said, as their messages.
    pub fn look(
        &mut self,
        frame: Option<&Frame>,
        faces: &[Face],
        near: Option<usize>,
        scale: f32,
        now_us: u64,
    ) -> Vec<HumanGesture> {
        let aspect = frame.map_or(4.0 / 3.0, |frame| {
            frame.width as f32 / frame.height.max(1) as f32
        });
        self.read_bus();
        let mut said = Vec::new();
        self.counts.looks += 1;
        let face = near
            .and_then(|index| faces.get(index))
            .filter(|_| scale > 0.0);
        let searched = match frame {
            Some(frame) if face.is_some() || self.wanted => {
                Some(self.search(frame, face, scale, now_us, aspect, &mut said))
            }
            _ => None,
        };
        // A look with no hands still ends a still gesture's run.
        if searched.is_none() {
            said = self.gestures.look(now_us, &[], None, aspect);
        }
        self.say(&said, searched.as_ref());
        said.iter().map(message).collect()
    }

    /// Looks for hands in `frame`, judges the gestures, and gives the best
    /// hand for `humans/hands/tracked`.
    fn search(
        &mut self,
        frame: &Frame,
        face: Option<&Face>,
        scale: f32,
        now_us: u64,
        aspect: f32,
        said: &mut Vec<Said>,
    ) -> Option<HandTrack> {
        self.counts.searched += 1;
        let began = Instant::now();
        // One deadline for every ask of this look (up to two palm squares and
        // two hands): the look waits for the NPU at most `self.wait` in all,
        // never an ask's whole wait for each. An ask with no time left is not
        // sent, counted "out of time", and leaves its breaker as it was.
        let deadline = began + self.wait;
        let mut asks = Duration::ZERO;
        let rgb = Rgb {
            rgb: &frame.rgb,
            width: frame.width,
            height: frame.height,
        };
        // The face's box in the frame's pixels, and in its shares.
        let face_px = face.map(|face| {
            (
                face.x / scale,
                face.y / scale,
                face.width / scale,
                face.height / scale,
            )
        });
        let mut squares = Vec::new();
        match face_px.and_then(|face| Square::around_face(face, frame.width, frame.height)) {
            Some(square) => {
                squares.push(square);
                if self.wanted {
                    squares.push(Square::whole(frame.width, frame.height));
                }
            }
            None => squares.push(Square::whole(frame.width, frame.height)),
        }
        let mut palms: Vec<Palm> = Vec::new();
        for square in squares {
            // The breaker first: with it open, not even the input is cut.
            if !self.palm_breaker.allows(Instant::now()) {
                self.count_failure("palm", &Failure::Open);
                break;
            }
            let Some(input) = hands::palm_input(&rgb, square) else {
                continue;
            };
            let asked = Instant::now();
            let left = deadline.saturating_duration_since(asked);
            if left.is_zero() {
                self.count_out_of_time("palm");
                break;
            }
            let answer = ask_palms(&self.link, &input, square, &self.anchors, left);
            asks += asked.elapsed();
            if let Some(line) = self
                .palm_breaker
                .answered(answer.as_ref().err(), Instant::now())
            {
                eprintln!("pai-eyes: {line}");
            }
            match answer {
                Ok(found) => {
                    for palm in found {
                        let (cx, cy) = palm.centre();
                        let width = palm.edges[2] - palm.edges[0];
                        if palms.iter().all(|other| {
                            let (ox, oy) = other.centre();
                            (cx - ox).hypot(cy - oy) > 0.5 * width
                        }) {
                            palms.push(palm);
                        }
                    }
                }
                Err(failure) => self.count_failure("palm", &failure),
            }
        }
        palms.sort_by(|a, b| b.score.total_cmp(&a.score));
        palms.truncate(hands::MOST_HANDS);
        self.counts.palms += palms.len() as u64;
        let mut seen = Vec::new();
        let mut best: Option<(f32, HandTrack)> = None;
        for palm in &palms {
            if !self.hand_breaker.allows(Instant::now()) {
                self.count_failure("hand", &Failure::Open);
                break;
            }
            let Some(crop) = HandCrop::of(palm) else {
                continue;
            };
            let Some(input) = crop.input(&rgb) else {
                continue;
            };
            let asked = Instant::now();
            let left = deadline.saturating_duration_since(asked);
            if left.is_zero() {
                self.count_out_of_time("hand");
                break;
            }
            let answer = ask_hand(&self.link, &input, crop, left);
            asks += asked.elapsed();
            if let Some(line) = self
                .hand_breaker
                .answered(answer.as_ref().err(), Instant::now())
            {
                eprintln!("pai-eyes: {line}");
            }
            let hand = match answer {
                Ok(Some(hand)) => hand,
                Ok(None) => continue,
                Err(failure) => {
                    self.count_failure("hand", &failure);
                    continue;
                }
            };
            self.counts.hands += 1;
            let (cx, cy) = hand.centre();
            let (w, h) = (frame.width as f32, frame.height as f32);
            let pose = hands::pose(&hand);
            let hand_seen = HandSeen {
                x: cx / w,
                y: cy / h,
                palm: hand.palm() / w,
                pose,
                presence: hand.presence,
            };
            let palm_width = (palm.edges[2] - palm.edges[0]) / w;
            if best.as_ref().is_none_or(|(width, _)| palm_width > *width) {
                // The palm's centre: the wrist and the four fingers' roots.
                let (px, py) = hand.palm_centre();
                best = Some((
                    palm_width,
                    HandTrack {
                        x: (px / w).clamp(0.0, 1.0),
                        y: (py / h).clamp(0.0, 1.0),
                        size: palm_width.clamp(0.0, 1.0),
                        open: hands::open(&hand),
                        confidence: hand.presence.clamp(0.0, 1.0),
                    },
                ));
            }
            seen.push(hand_seen);
        }
        let face_share = face_px.map(|(x, y, fw, fh)| gestures::Face {
            x: x / frame.width as f32,
            y: y / frame.height as f32,
            width: fw / frame.width as f32,
            height: fh / frame.height as f32,
        });
        said.extend(self.gestures.look(now_us, &seen, face_share, aspect));
        let cpu = began.elapsed().saturating_sub(asks);
        self.counts.cpu_us.push(cpu.as_micros() as u64);
        self.counts.asks_us.push(asks.as_micros() as u64);
        best.map(|(_, track)| track)
    }

    /// An ask not sent: the look's deadline had passed.
    fn count_out_of_time(&mut self, op: &str) {
        *self
            .counts
            .failed
            .entry(format!("{op} out of time"))
            .or_default() += 1;
    }

    fn count_failure(&mut self, op: &str, failure: &Failure) {
        *self
            .counts
            .failed
            .entry(format!("{op} {}", failure.word()))
            .or_default() += 1;
    }

    fn say(&mut self, said: &[Said], hand: Option<&Option<HandTrack>>) {
        for gesture in said {
            *self.counts.said.entry(gesture.kind.word()).or_default() += 1;
        }
        let track = hand.copied().flatten().filter(|_| self.wanted);
        if track.is_some() {
            self.tracked = track;
        }
        let Some(out) = self.out.as_mut() else {
            return;
        };
        let now = pai_ipc::monotonic_us();
        for gesture in said {
            let _ = out.gestures.publish_json(now, &message(gesture));
        }
        if let Some(track) = track {
            let _ = out.tracked.publish_json(now, &track);
        }
    }

    /// The minute's line for the journal, once a minute after a look that
    /// searched, and the counts started again.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        self.said_at = now;
        let counts = std::mem::take(&mut self.counts);
        if counts.searched == 0 && counts.said.is_empty() {
            return None;
        }
        let mut cpu = counts.cpu_us;
        let mut asks = counts.asks_us;
        let said = if counts.said.is_empty() {
            "none".to_owned()
        } else {
            counts
                .said
                .iter()
                .map(|(kind, n)| format!("{kind} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let failed = if counts.failed.is_empty() {
            "none".to_owned()
        } else {
            counts
                .failed
                .iter()
                .map(|(why, n)| format!("{why} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        Some(format!(
            "hands: {} of {} looks searched, {} palms, {} hands; gestures said: {said}; NPU failures: {failed}; CPU a searching look p50 {:.2} ms, p95 {:.2} ms; NPU asks p50 {:.2} ms",
            counts.searched,
            counts.looks,
            counts.palms,
            counts.hands,
            percentile(&mut cpu, 0.5) as f64 / 1000.0,
            percentile(&mut cpu, 0.95) as f64 / 1000.0,
            percentile(&mut asks, 0.5) as f64 / 1000.0,
        ))
    }
}

#[cfg(test)]
mod tests;
