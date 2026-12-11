//! A camera frame cut to the faces' rows at its restart markers, before
//! libjpeg-turbo decodes it (`LAMP_EYES_ASD_ROWS`).
//!
//! libjpeg-turbo's region decode ([`super::decode_region`]) leaves out the
//! inverse DCT outside the faces' region and stops at its bottom row, but it
//! must still entropy-decode every row above the region: a JPEG's
//! Huffman-coded blocks can't be passed over without reading them, and that
//! reading is most of what a frame costs the read now. A baseline JPEG with a
//! restart interval starts each interval byte-aligned after an RST marker,
//! with its DC predictions reset, so an interval decodes with none before it.
//! The lamp's camera puts one at each MCU row (`DRI` 80 at 1280 x 960, 40 at
//! 640 x 480, 4:2:2). The rows from the interval at or above the region's top
//! to the one at or below its bottom are then a JPEG of their own: the
//! frame's own header with its height changed, those intervals' bytes, and
//! their markers numbered from RST0 again ([`cut`]). libjpeg decodes it into
//! exactly the bytes it gives for those rows of the whole frame.
//!
//! A frame this can't be done for (progressive or arithmetic coding, no
//! restart interval, intervals that don't begin at a row, markers out of
//! order, a scan cut short) says why, and is decoded whole-width as before.

/// What a frame's header says the cut needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: usize,
    pub height: usize,
    /// An MCU's height in pixels.
    pub mcu_height: usize,
    /// MCUs across the frame.
    pub mcus_across: usize,
    /// The restart interval, in MCUs.
    pub interval: usize,
    /// Where the frame's height is in the header: two bytes, big-endian.
    height_at: usize,
    /// Where the scan's coded data begins, just past its header.
    data_at: usize,
}

impl Layout {
    /// Rows of MCUs that begin and end on restart intervals: one when each
    /// row holds whole intervals, else the rows one interval holds.
    fn rows_a_unit(&self) -> usize {
        if self.interval >= self.mcus_across {
            self.interval / self.mcus_across
        } else {
            1
        }
    }

    /// Restart intervals in one such unit.
    fn intervals_a_unit(&self) -> usize {
        if self.interval >= self.mcus_across {
            1
        } else {
            self.mcus_across / self.interval
        }
    }

    /// A unit's height in pixels: the steps the cut's top moves in.
    pub fn unit_height(&self) -> usize {
        self.rows_a_unit() * self.mcu_height
    }

    /// The first pixel row a cut for rows from `y0` holds.
    pub fn top(&self, y0: usize) -> usize {
        y0 / self.unit_height() * self.unit_height()
    }

    /// Restart intervals in the whole scan.
    fn intervals(&self) -> usize {
        let mcu_rows = self.height.div_ceil(self.mcu_height);
        (self.mcus_across * mcu_rows).div_ceil(self.interval)
    }
}

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(*bytes.get(at)?) << 8 | usize::from(*bytes.get(at + 1)?))
}

/// The frame's [`Layout`], from its header alone, or why it can't be cut.
pub fn layout(jpeg: &[u8]) -> Result<Layout, &'static str> {
    if jpeg.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return Err("not a JPEG");
    }
    let mut at = 2;
    // The frame's size and its height's place, and its components' sampling
    // factors, from its SOF.
    let mut frame: Option<(usize, usize, usize)> = None;
    let mut sampling: Vec<(usize, usize)> = Vec::new();
    let mut interval = 0;
    loop {
        // Fill bytes may come before a marker.
        while jpeg.get(at) == Some(&0xFF) && jpeg.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if jpeg.get(at) != Some(&0xFF) {
            return Err("a header that isn't markers");
        }
        let marker = *jpeg.get(at + 1).ok_or("a header cut short")?;
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            at += 2;
            continue;
        }
        if marker == 0xD9 {
            return Err("no scan");
        }
        let length = be16(jpeg, at + 2).ok_or("a header cut short")?;
        let end = at + 2 + length;
        if length < 2 || end > jpeg.len() {
            return Err("a header cut short");
        }
        let segment = &jpeg[at + 4..end];
        match marker {
            // Baseline and extended sequential, Huffman-coded.
            0xC0 | 0xC1 => {
                if segment.len() < 6 || segment[0] != 8 {
                    return Err("not an 8-bit frame");
                }
                let height = be16(segment, 1).ok_or("a header cut short")?;
                let width = be16(segment, 3).ok_or("a header cut short")?;
                let count = usize::from(segment[5]);
                if count == 0 || segment.len() < 6 + 3 * count {
                    return Err("a header cut short");
                }
                sampling = (0..count)
                    .map(|k| {
                        let factors = segment[7 + 3 * k];
                        (usize::from(factors >> 4), usize::from(factors & 15))
                    })
                    .collect();
                frame = Some((width, height, at + 5));
            }
            // Any other frame: progressive, lossless or arithmetic-coded.
            0xC2 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err("not a baseline frame");
            }
            0xDD => {
                interval = be16(segment, 0).ok_or("a header cut short")?;
            }
            0xDA => {
                let (width, height, height_at) = frame.ok_or("a scan before its frame")?;
                if segment.first().map(|&n| usize::from(n)) != Some(sampling.len()) {
                    return Err("a scan without every component");
                }
                if width == 0 || height == 0 {
                    return Err("a frame of no size");
                }
                if interval == 0 {
                    return Err("no restart interval");
                }
                // One component is coded block by block; more, by MCU.
                let (mcu_width, mcu_height) = if sampling.len() == 1 {
                    (8, 8)
                } else {
                    let most = |pick: fn(&(usize, usize)) -> usize| {
                        sampling.iter().map(pick).max().unwrap_or(1).max(1)
                    };
                    (8 * most(|s| s.0), 8 * most(|s| s.1))
                };
                let mcus_across = width.div_ceil(mcu_width);
                if !(interval.is_multiple_of(mcus_across) || mcus_across.is_multiple_of(interval)) {
                    return Err("restart intervals that don't begin at a row");
                }
                return Ok(Layout {
                    width,
                    height,
                    mcu_height,
                    mcus_across,
                    interval,
                    height_at,
                    data_at: end,
                });
            }
            _ => {}
        }
        at = end;
    }
}

/// Where the next 0xFF byte is from `from`, eight bytes at a time.
fn next_ff(bytes: &[u8], from: usize) -> Option<usize> {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let mut at = from;
    while at + 8 <= bytes.len() {
        let word = u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"));
        // A byte of 0xFF is a zero byte of `!word`.
        let not = !word;
        if not.wrapping_sub(ONES) & word & HIGH != 0 {
            break;
        }
        at += 8;
    }
    bytes[at.min(bytes.len())..]
        .iter()
        .position(|&byte| byte == 0xFF)
        .map(|offset| at + offset)
}

/// The frame's rows `y0..y1` (pixels, `y1` past the last) cut out as a JPEG
/// of their own into `out`, from the restart interval holding `y0` to the
/// one holding row `y1 - 1`: the first frame row it holds
/// ([`Layout::top`]), or why it can't be cut.
pub fn cut(
    jpeg: &[u8],
    layout: &Layout,
    y0: usize,
    y1: usize,
    out: &mut Vec<u8>,
) -> Result<usize, &'static str> {
    if y0 >= y1 || y1 > layout.height {
        return Err("no rows");
    }
    let unit = layout.unit_height();
    let units = layout.height.div_ceil(unit);
    let (first, last) = (y0 / unit, y1.div_ceil(unit).min(units));
    let top = first * unit;
    let rows = (last * unit).min(layout.height) - top;
    let each = layout.intervals_a_unit();
    let (i0, i1) = (first * each, (last * each).min(layout.intervals()));
    // The scan's intervals, each ended by its RST marker (numbered 0 to 7
    // over and over) or the last by the marker after the scan. Kept: from
    // interval `i0` to `i1 - 1`, and the markers between them.
    let mut start = (i0 == 0).then_some(layout.data_at);
    let mut between = Vec::new();
    let mut k = 0;
    let mut at = layout.data_at;
    let end = loop {
        let ff = next_ff(jpeg, at).ok_or("a scan without its end")?;
        let code = *jpeg.get(ff + 1).ok_or("a scan without its end")?;
        match code {
            // A stuffed 0xFF in the coded data.
            0x00 => at = ff + 2,
            // A fill byte before a marker.
            0xFF => at = ff + 1,
            0xD0..=0xD7 => {
                if usize::from(code - 0xD0) != k % 8 {
                    return Err("restart markers out of order");
                }
                if k + 1 == i1 {
                    break ff;
                }
                if k + 1 == i0 {
                    start = Some(ff + 2);
                } else if k >= i0 {
                    between.push(ff);
                }
                k += 1;
                at = ff + 2;
            }
            // The scan's end: right only after its last interval.
            _ if k + 1 == i1 => break ff,
            _ => return Err("fewer restart intervals than the frame's rows"),
        }
    };
    let start = start.ok_or("fewer restart intervals than the frame's rows")?;
    out.clear();
    out.extend_from_slice(&jpeg[..layout.data_at]);
    let height = u16::try_from(rows).map_err(|_| "a frame too tall")?;
    out[layout.height_at..layout.height_at + 2].copy_from_slice(&height.to_be_bytes());
    let base = out.len();
    out.extend_from_slice(&jpeg[start..end]);
    for (n, marker) in between.iter().enumerate() {
        out[base + (marker - start) + 1] = 0xD0 + (n % 8) as u8;
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(top)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asd::decode_region;

    /// A noisy colour frame as a camera-like JPEG: 4:2:2 with a restart
    /// interval of `interval` MCUs (0: none).
    fn camera_jpeg(width: u16, height: u16, interval: u16) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
        let mut seed = 2024u32;
        for y in 0..usize::from(height) {
            for x in 0..usize::from(width) {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let noise = (seed >> 24) as usize % 60;
                rgb.extend([
                    ((x / 3 + noise) % 256) as u8,
                    ((y / 2 + noise) % 256) as u8,
                    ((x + y + noise) % 256) as u8,
                ]);
            }
        }
        let mut jpeg = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut jpeg, 90);
        encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_1);
        if interval > 0 {
            encoder.set_restart_interval(interval);
        }
        encoder
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .expect("encodes");
        jpeg
    }

    /// Every pixel of `part` (at its origin) is the whole frame's.
    fn same_pixels(part: &super::super::Decoded, whole: &super::super::Decoded) {
        for y in 0..part.height {
            let row = &part.bytes[y * part.width..(y + 1) * part.width];
            let from = (part.origin.1 + y) * whole.width + part.origin.0;
            assert_eq!(row, &whole.bytes[from..from + part.width], "row {y}");
        }
    }

    #[test]
    fn a_camera_frame_reads_its_rows_and_intervals() {
        let jpeg = camera_jpeg(1280, 960, 80);
        let layout = layout(&jpeg).expect("a layout");
        assert_eq!(
            (
                layout.width,
                layout.height,
                layout.mcu_height,
                layout.mcus_across,
                layout.interval
            ),
            (1280, 960, 8, 80, 80)
        );
        assert_eq!(layout.unit_height(), 8);
        assert_eq!(layout.intervals(), 120);
        assert_eq!(layout.top(301), 296);
    }

    #[test]
    fn the_rows_cut_out_decode_as_the_whole_frames_rows() {
        for (width, height, interval) in [(640u16, 480u16, 40u16), (1280, 960, 80), (640, 480, 20)]
        {
            let jpeg = camera_jpeg(width, height, interval);
            let whole = decode_region(&jpeg, |_, _| None).expect("whole");
            let layout = layout(&jpeg).expect("a layout");
            let mut out = Vec::new();
            for (y0, y1) in [
                (0, 37),
                (101, 333),
                (8, 16),
                (250, 480),
                (479, 480),
                (3, 480),
            ] {
                let top = cut(&jpeg, &layout, y0, y1, &mut out).expect("cut");
                assert!(top <= y0 && top + layout.unit_height() > y0);
                assert!(out.len() < jpeg.len() || y0 < 8, "{y0}..{y1}");
                let part = decode_region(&out, |w, h| {
                    assert_eq!(w, usize::from(width));
                    Some((0, y0 - top, w, (y1 - top).min(h)))
                })
                .expect("the cut decodes");
                let moved = super::super::Decoded {
                    origin: (part.origin.0, part.origin.1 + top),
                    ..part
                };
                assert_eq!(moved.height, y1 - y0, "{width}x{height} {y0}..{y1}");
                same_pixels(&moved, &whole);
            }
        }
    }

    #[test]
    fn an_interval_of_two_rows_cuts_at_every_second_row() {
        let jpeg = camera_jpeg(320, 240, 40);
        let layout = layout(&jpeg).expect("a layout");
        assert_eq!(layout.unit_height(), 16);
        let whole = decode_region(&jpeg, |_, _| None).expect("whole");
        let mut out = Vec::new();
        let top = cut(&jpeg, &layout, 70, 150, &mut out).expect("cut");
        assert_eq!(top, 64);
        let part = decode_region(&out, |w, _| Some((0, 70 - top, w, 150 - top))).expect("decodes");
        let moved = super::super::Decoded {
            origin: (part.origin.0, part.origin.1 + top),
            ..part
        };
        same_pixels(&moved, &whole);
    }

    #[test]
    fn a_frame_without_row_intervals_is_not_cut() {
        assert_eq!(
            layout(&camera_jpeg(320, 240, 0)),
            Err("no restart interval")
        );
        // 20 MCUs a row, 7 an interval: intervals begin mid-row.
        assert_eq!(
            layout(&camera_jpeg(320, 240, 7)),
            Err("restart intervals that don't begin at a row")
        );
        assert_eq!(layout(b"not a jpeg"), Err("not a JPEG"));
        let jpeg = camera_jpeg(320, 240, 20);
        assert!(layout(&jpeg[..40]).is_err());
    }

    #[test]
    fn a_broken_scan_is_refused_never_cut_wrong() {
        let jpeg = camera_jpeg(320, 240, 20);
        let layout = layout(&jpeg).expect("a layout");
        let mut out = Vec::new();
        // The scan cut short: too few intervals.
        let short = &jpeg[..layout.data_at + (jpeg.len() - layout.data_at) / 3];
        assert!(cut(short, &layout, 200, 240, &mut out).is_err());
        // A marker renumbered: out of order.
        let mut swapped = jpeg.clone();
        let first = (layout.data_at..swapped.len() - 1)
            .find(|&at| swapped[at] == 0xFF && swapped[at + 1] == 0xD0)
            .expect("an RST0");
        swapped[first + 1] = 0xD3;
        assert_eq!(
            cut(&swapped, &layout, 100, 200, &mut out),
            Err("restart markers out of order")
        );
        // No rows asked for.
        assert_eq!(cut(&jpeg, &layout, 50, 50, &mut out), Err("no rows"));
        assert_eq!(cut(&jpeg, &layout, 0, 241, &mut out), Err("no rows"));
    }

    #[test]
    fn the_ff_search_finds_each_ff_wherever_it_is() {
        let mut bytes = vec![0u8; 40];
        for at in [0, 7, 8, 15, 23, 39] {
            bytes[at] = 0xFF;
        }
        let mut found = Vec::new();
        let mut from = 0;
        while let Some(at) = next_ff(&bytes, from) {
            found.push(at);
            from = at + 1;
        }
        assert_eq!(found, [0, 7, 8, 15, 23, 39]);
        assert_eq!(next_ff(&[0xFE; 17], 0), None);
        assert_eq!(next_ff(&[], 0), None);
    }
}
