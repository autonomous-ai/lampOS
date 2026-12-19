//! Light-ASD's crops with each source row's pass made once
//! (`crop_reading`) against the cut they replaced (`reference`, kept here
//! as it was, one output pixel at a time): the same bytes from a whole grey
//! frame, a region of it, an empty one, and the rows a partial decode
//! gives, on frames of odd sizes, for crops at the frame's edges, half and
//! wholly out of it, tiny and larger than the frame.
use super::*;

/// The cut as it was before, on main a6ace08c01.
fn reference(frame: (usize, usize), c: Centre, read: impl Fn(i64, i64) -> i32) -> Option<Vec<u8>> {
    let (r0, r1, c0, c1, bsi) = slice(frame.0, frame.1, c)?;
    let (rh, rw) = ((r1 - r0) as usize, (c1 - c0) as usize);
    let pixel = |row: usize, column: usize| -> i32 {
        let fy = r0 + row as i64 - bsi;
        let fx = c0 + column as i64 - bsi;
        if fy < 0 || fx < 0 || fy >= frame.1 as i64 || fx >= frame.0 as i64 {
            return 110;
        }
        read(fy, fx)
    };
    let across = taps(rw, 224);
    let down = taps(rh, 224);
    let horizontal = |row: usize, column: usize| -> i32 {
        let (s, w0, w1) = across[column];
        let next = (s + 1).min(rw - 1);
        pixel(row, s) * w0 + pixel(row, next) * w1
    };
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for &(s, b0, b1) in &down[56..168] {
        let next = (s + 1).min(rh - 1);
        for dx in 56..168 {
            let value = i64::from(horizontal(s, dx)) * i64::from(b0)
                + i64::from(horizontal(next, dx)) * i64::from(b1);
            out.push(((value + (1 << 21)) >> 22).clamp(0, 255) as u8);
        }
    }
    Some(out)
}

/// The old `crop`'s reading of a grey region at `origin`.
fn reference_crop(
    grey: &Grey,
    origin: (usize, usize),
    frame: (usize, usize),
    c: Centre,
) -> Option<Vec<u8>> {
    reference(frame, c, |fy, fx| {
        if grey.width == 0 || grey.height == 0 {
            return 110;
        }
        let y = (fy - origin.1 as i64).clamp(0, grey.height as i64 - 1) as usize;
        let x = (fx - origin.0 as i64).clamp(0, grey.width as i64 - 1) as usize;
        i32::from(grey.bytes[y * grey.width + x])
    })
}

/// The old `crop_rows`'s reading.
fn reference_rows(rows: Option<&RowsRead>, frame: (usize, usize), c: Centre) -> Option<Vec<u8>> {
    reference(frame, c, |fy, fx| {
        let Some(rows) = rows else {
            return 110;
        };
        let decoded = &rows.decoded;
        let (y0, y1) = rows.region_rows;
        let y = (fy.clamp(y0 as i64, y1 as i64 - 1) as usize) - decoded.origin.1;
        let x = (fx - decoded.origin.0 as i64).clamp(0, decoded.width as i64 - 1) as usize;
        i32::from(decoded.bytes[y * decoded.width + x])
    })
}

fn bytes(count: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..count)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

struct Made(u64);

impl Made {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// Crops for a frame `size` across and down: made-up ones anywhere from
/// well outside it to its middle, tiny to twice its size; and the edges'
/// own cases.
fn centres(size: (usize, usize), seed: u64, count: usize) -> Vec<Centre> {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let mut made = Made(seed);
    let mut all: Vec<Centre> = (0..count)
        .map(|_| Centre {
            s: made.next(0.01, w.max(h)),
            y: made.next(-0.8 * h, 1.8 * h),
            x: made.next(-0.8 * w, 1.8 * w),
        })
        .collect();
    all.extend([
        Centre {
            s: h / 4.0,
            y: h / 2.0,
            x: w / 2.0,
        },
        Centre {
            s: h / 4.0,
            y: 0.0,
            x: 0.0,
        },
        Centre {
            s: h / 4.0,
            y: h,
            x: w,
        },
        Centre {
            s: h / 8.0,
            y: h / 2.0,
            x: -w,
        },
        Centre {
            s: h / 8.0,
            y: 3.0 * h,
            x: w / 2.0,
        },
        Centre {
            s: 2.0 * w.max(h),
            y: h / 2.0,
            x: w / 2.0,
        },
        Centre {
            s: 0.3,
            y: h / 2.0,
            x: w / 2.0,
        },
        Centre {
            s: 0.0,
            y: h / 2.0,
            x: w / 2.0,
        },
    ]);
    all
}

const SIZES: [(usize, usize); 7] = [
    (1280, 960),
    (640, 480),
    (1279, 961),
    (333, 217),
    (17, 5),
    (2, 3),
    (1, 1),
];

/// From a whole grey frame, a region of it at its origin (the rest its
/// nearest edge pixel) and an empty one (all 110): the same bytes.
#[test]
fn a_grey_frames_crops_are_the_same_bytes() {
    for (k, &(width, height)) in SIZES.iter().enumerate() {
        let whole_bytes = bytes(width * height, k as u32 + 3);
        let whole = Grey {
            width,
            height,
            bytes: &whole_bytes,
        };
        let mut made = Made(k as u64 + 41);
        let x0 = (made.next(0.0, 0.7) * width as f64) as usize;
        let y0 = (made.next(0.0, 0.7) * height as f64) as usize;
        let rw = ((made.next(0.2, 1.0) * (width - x0) as f64) as usize).max(1);
        let rh = ((made.next(0.2, 1.0) * (height - y0) as f64) as usize).max(1);
        let part_bytes = bytes(rw * rh, k as u32 + 77);
        let part = Grey {
            width: rw,
            height: rh,
            bytes: &part_bytes,
        };
        let empty = Grey {
            width: 0,
            height: 0,
            bytes: &[],
        };
        for (n, c) in centres((width, height), k as u64 + 5, 60)
            .into_iter()
            .enumerate()
        {
            for (grey, origin, what) in [
                (&whole, (0, 0), "whole"),
                (&part, (x0, y0), "region"),
                (&empty, (0, 0), "empty"),
            ] {
                assert_eq!(
                    crop(grey, origin, (width, height), c),
                    reference_crop(grey, origin, (width, height), c),
                    "{what} of {width}x{height}, crop {n}: {c:?}"
                );
            }
        }
    }
}

/// From the rows a partial decode gives (`crop_rows`, rows clamped to the
/// region's), and with no rows (all 110): the same bytes.
#[test]
fn the_rows_crops_are_the_same_bytes() {
    for (k, &(width, height)) in SIZES.iter().enumerate() {
        let mut made = Made(k as u64 + 17);
        for r in 0..3 {
            let x0 = (made.next(0.0, 0.7) * width as f64) as usize;
            let y0 = (made.next(0.0, 0.7) * height as f64) as usize;
            let rw = ((made.next(0.2, 1.0) * (width - x0) as f64) as usize).max(1);
            let rh = ((made.next(0.2, 1.0) * (height - y0) as f64) as usize).max(1);
            // The region's rows the crops read: all of the decoded ones, or
            // a band inside them.
            let band = if r == 2 && rh > 2 {
                (y0 + 1, y0 + rh - 1)
            } else {
                (y0, y0 + rh)
            };
            let rows = RowsRead {
                decoded: Decoded {
                    origin: (x0, y0),
                    frame: (width, height),
                    width: rw,
                    height: rh,
                    bytes: bytes(rw * rh, (k * 10 + r) as u32),
                },
                region_rows: band,
            };
            for (n, c) in centres((width, height), (k * 10 + r) as u64, 40)
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    crop_rows(Some(&rows), (width, height), c),
                    reference_rows(Some(&rows), (width, height), c),
                    "rows of {width}x{height}, region {r}, crop {n}: {c:?}"
                );
                assert_eq!(
                    crop_rows(None, (width, height), c),
                    reference_rows(None, (width, height), c),
                    "no rows of {width}x{height}, crop {n}: {c:?}"
                );
            }
        }
    }
}

/// A half size of 0, below or not a number is no crop, never a panic: a
/// negative one once clamped to a negative padded size (`slice`).
#[test]
fn a_crop_of_no_size_is_none() {
    let bytes = vec![7u8; 640 * 480];
    let grey = Grey {
        width: 640,
        height: 480,
        bytes: &bytes,
    };
    for s in [0.0, -1.0, -1000.0, f64::NAN] {
        let c = Centre {
            s,
            y: 240.0,
            x: 320.0,
        };
        assert_eq!(crop(&grey, (0, 0), (640, 480), c), None, "{s}");
        assert_eq!(crop_rows(None, (640, 480), c), None, "{s}");
        assert_eq!(region(640, 480, c), None, "{s}");
        assert_eq!(rows_read((640, 480), c), None, "{s}");
    }
}
