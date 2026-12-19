use super::*;
use crate::{mesh, who};

/// A 1280 by 960 frame as the camera makes them (4:2:2, a restart marker
/// every MCU row) of shapes and gradients, so a crop reads changing pixels.
fn camera_frame() -> Vec<u8> {
    let (width, height) = (1280usize, 960usize);
    let mut rgb = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let ring = (((x as f32 - 700.0).hypot(y as f32 - 600.0) / 9.0).sin() * 60.0) as i32;
            let r = ((x * 255 / width) as i32 + ring).clamp(0, 255) as u8;
            let g = ((y * 255 / height) as i32 - ring).clamp(0, 255) as u8;
            let b = (((x ^ y) & 0xff) as i32 / 2 + 64) as u8;
            rgb.extend([r, g, b]);
        }
    }
    let mut out = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, 85);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_1);
    encoder.set_restart_interval(80);
    encoder
        .encode(
            &rgb,
            width as u16,
            height as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
    out
}

/// libjpeg-turbo's whole decode at the frame's size, as a `Frame`.
fn whole(jpeg: &[u8]) -> Frame {
    let rgb = turbo::decode(jpeg, |_, _| (1, None));
    Frame {
        scale: fit_scale(rgb.width, rgb.height),
        rgb: rgb.rgb,
        width: rgb.width,
        height: rgb.height,
    }
}

/// A face in the picture's pixels: its box and marks, eyes level or tilted.
fn face(x: f32, y: f32, size: f32, tilt: f32) -> Face {
    let (cx, cy) = (x + size / 2.0, y + size / 2.0);
    let eye = 0.2 * size;
    Face {
        score: 0.9,
        x,
        y,
        width: size,
        height: size,
        marks: [
            (cx - eye, cy - 0.1 * size - tilt),
            (cx + eye, cy - 0.1 * size + tilt),
            (cx, cy + 0.05 * size),
            (cx - 0.15 * size, cy + 0.25 * size - tilt),
            (cx + 0.15 * size, cy + 0.25 * size + tilt),
        ],
    }
}

#[test]
fn the_scale_is_the_largest_that_still_gives_twice_the_picture() {
    assert_eq!(denominator(1280, 960), 2);
    assert_eq!(denominator(1280, 720), 2);
    assert_eq!(denominator(640, 480), 1);
    assert_eq!(denominator(320, 240), 1);
    assert_eq!(denominator(1920, 1080), 2);
    assert_eq!(denominator(2560, 1920), 4);
}

#[test]
fn the_picture_is_the_frame_at_a_half_filling_the_same_pixels() {
    let jpeg = camera_frame();
    let (quarter, scaled) = picture(&jpeg).unwrap();
    assert!(scaled);
    let before = Picture::from_jpeg(&jpeg).unwrap();
    assert_eq!(quarter.filled, (320, 240));
    assert_eq!(quarter.filled, before.filled);
    // Each pixel the average of the two by two at the pixel it took before:
    // close, on this frame within a few levels on average.
    let n = quarter.planes.len() as f32;
    let mean: f32 = quarter
        .planes
        .iter()
        .zip(&before.planes)
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / n;
    assert!(mean < 6.0, "{mean}");
}

/// The mesh's crops and the prints' alignments read from the face's region
/// are, value for value, those read from libjpeg-turbo's whole frame: the
/// picture's nearest mapping, the frame-size cuts, faces anywhere in the
/// frame (its edges and corners too), level or tilted; the region cut at
/// the restart markers when the face is below the top.
#[test]
fn a_region_reads_exactly_what_the_whole_frame_gives() {
    let jpeg = camera_frame();
    let frame = whole(&jpeg);
    let picture = Picture::from_rgb(&frame.rgb, frame.width, frame.height).unwrap();
    let faces = [
        face(140.0, 100.0, 40.0, 0.0),
        face(150.0, 120.0, 70.0, 6.0),
        face(0.0, 0.0, 30.0, -3.0),
        face(295.0, 215.0, 30.0, 2.0),
        face(10.0, 180.0, 55.0, 9.0),
        face(250.0, 5.0, 12.0, 0.5),
    ];
    let mut cut_rows = 0;
    for (k, face) in faces.iter().enumerate() {
        for full in [false, true] {
            let mut pixels = LookPixels::new(&jpeg);
            let crop = pixels.mesh_crop(picture.filled, face, full);
            let want = if full {
                mesh::crop_full(&frame, face)
            } else {
                mesh::crop(&picture, face)
            };
            assert_eq!(crop, want, "face {k} mesh, full {full}");
            assert!(crop.is_some());
            let mut pixels = LookPixels::new(&jpeg);
            let aligned = pixels.align(picture.filled, &face.marks, full);
            let want = if full {
                who::align_full(&frame, &face.marks)
            } else {
                who::align(&picture, &face.marks)
            };
            assert_eq!(aligned, want, "face {k} print, full {full}");
            assert_eq!((pixels.regions, pixels.wholes), (1, 0), "face {k}");
            if let Some(Pixels::Region(region)) = &pixels.have {
                cut_rows += usize::from(region.y0 > 0);
                // Only the face's part of the frame, not the frame.
                assert!(
                    region.width * region.height < frame.width * frame.height / 2,
                    "face {k}"
                );
            }
        }
    }
    assert!(cut_rows >= 6, "{cut_rows} regions began below the top");
}

/// With the gaze on, the look's whole frame is libjpeg-turbo's, and its
/// picture shrunk from that same frame; zune-jpeg's, which it replaces,
/// differs by rounding only.
#[test]
fn the_whole_frame_is_libjpeg_turbos_and_the_picture_is_shrunk_from_it() {
    let jpeg = camera_frame();
    let (picture, frame, turbo) = super::whole(&jpeg).unwrap();
    assert!(turbo);
    let want = whole(&jpeg);
    assert_eq!((frame.width, frame.height), (1280, 960));
    assert_eq!(frame.rgb, want.rgb);
    assert_eq!(frame.scale, fit_scale(1280, 960));
    assert_eq!(
        picture,
        Picture::from_rgb(&frame.rgb, frame.width, frame.height).unwrap()
    );
    let (zune_picture, zune) = Picture::from_jpeg_full(&jpeg).unwrap();
    assert_eq!((zune.width, zune.height), (frame.width, frame.height));
    assert_eq!(zune_picture.filled, picture.filled);
    let most = frame
        .rgb
        .iter()
        .zip(&zune.rgb)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    let mean = frame
        .rgb
        .iter()
        .zip(&zune.rgb)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / frame.rgb.len() as f64;
    assert!(most <= 12 && mean < 0.2, "at most {most}, mean {mean}");
}

/// A frame libjpeg-turbo warns on but zune-jpeg reads is zune-jpeg's whole
/// frame, as the look read every frame before, and said so (the ten-second
/// line counts it); one neither reads, cut short or not a JPEG, gives
/// nothing.
#[test]
fn a_whole_frame_libjpeg_refuses_is_zunes_and_said_so() {
    let jpeg = camera_frame();
    // One byte of the scan changed, mid-frame: libjpeg-turbo finds the
    // corrupt data and warns (refused); zune-jpeg reads on.
    let scan = jpeg.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let flipped = (scan + (jpeg.len() - scan) / 2..jpeg.len() - 2)
        .filter(|&at| jpeg[at] != 0xFF && jpeg[at - 1] != 0xFF && jpeg[at] ^ 0x5A != 0xFF)
        .take(400)
        .map(|at| {
            let mut bad = jpeg.clone();
            bad[at] ^= 0x5A;
            bad
        })
        .find(|bad| {
            catch(|| turbo::decode(bad, |_, _| (1, None))).is_err()
                && Picture::from_jpeg_full(bad).is_ok()
        })
        .expect("a byte libjpeg-turbo warns on and zune-jpeg reads");
    let (picture, frame, turbo) = super::whole(&flipped).unwrap();
    assert!(!turbo, "a frame libjpeg-turbo warned on said to be its");
    let (zune_picture, zune) = Picture::from_jpeg_full(&flipped).unwrap();
    assert_eq!(picture, zune_picture);
    assert_eq!(
        (frame.rgb, frame.width, frame.height, frame.scale),
        (zune.rgb, zune.width, zune.height, zune.scale)
    );
    // Neither reads these.
    assert!(super::whole(b"not a jpeg").is_err());
    assert!(super::whole(&jpeg[..jpeg.len() / 3]).is_err());
}

/// A frame wider or taller than any decoded is refused before libjpeg-turbo
/// decodes a pixel of it: the refusal is zune-jpeg's, as before, not the
/// picture's after a whole decode. One at the bound is libjpeg-turbo's.
#[test]
fn a_frame_larger_than_any_decoded_is_never_decoded_by_libjpeg() {
    let made = |width: u16| {
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(
                &vec![90u8; usize::from(width) * 8 * 3],
                width,
                8,
                jpeg_encoder::ColorType::Rgb,
            )
            .unwrap();
        out
    };
    let wide = made(4_097);
    let Err(refused) = super::whole(&wide) else {
        panic!("a frame 4,097 wide decoded");
    };
    assert!(refused.starts_with("jpeg: "), "refused by: {refused}");
    assert!(super::whole(&made(4_096)).unwrap().2);
}

/// A second need outside the first's region decodes the two together once,
/// and a need inside it decodes nothing more.
#[test]
fn needs_share_one_region_and_grow_it_once() {
    let jpeg = camera_frame();
    let frame = whole(&jpeg);
    let picture = Picture::from_rgb(&frame.rgb, frame.width, frame.height).unwrap();
    let (a, b) = (face(30.0, 30.0, 40.0, 0.0), face(220.0, 150.0, 50.0, 3.0));
    let mut pixels = LookPixels::new(&jpeg);
    assert!(pixels.mesh_crop(picture.filled, &a, false).is_some());
    assert!(pixels.align(picture.filled, &a.marks, true).is_some());
    assert_eq!(pixels.regions, 1);
    assert_eq!(
        pixels.align(picture.filled, &b.marks, true),
        who::align_full(&frame, &b.marks)
    );
    assert_eq!(pixels.regions, 2);
    assert_eq!(
        pixels.mesh_crop(picture.filled, &a, false),
        mesh::crop(&picture, &a)
    );
    assert_eq!(pixels.regions, 2);
}

/// A frame libjpeg-turbo refuses is read whole by zune-jpeg, as the look
/// read every frame before; one nobody can read gives nothing.
#[test]
fn a_frame_libjpeg_refuses_is_read_whole_and_none_gives_nothing() {
    assert!(picture(b"not a jpeg").is_err());
    let mut pixels = LookPixels::new(b"not a jpeg");
    assert!(
        pixels
            .mesh_crop((320, 240), &face(10.0, 10.0, 30.0, 0.0), false)
            .is_none()
    );
    // A frame whose scan is cut short: libjpeg-turbo warns and fills the
    // rest grey, so its region is refused and the frame read whole by
    // zune-jpeg, or not at all, as before.
    let jpeg = camera_frame();
    let short = &jpeg[..jpeg.len() / 3];
    let mut pixels = LookPixels::new(short);
    let _ = pixels.mesh_crop((320, 240), &face(150.0, 200.0, 30.0, 0.0), false);
    assert_eq!(pixels.regions, 0);
}

#[test]
fn a_footprint_becomes_the_frame_rows_and_columns_it_reads() {
    // Picture pixels 10.2 to 20.7 read 10 to 21; the frame's nearest are
    // 4 * p + 2 at a quarter: 42 to 86, and one past.
    assert_eq!(
        frame_rect([10.2, 10.2, 20.7, 20.7], (1280, 960), false),
        Some((42, 42, 87, 87))
    );
    // Already in the frame's pixels: 100 to 201, one past.
    assert_eq!(
        frame_rect([100.5, 50.0, 200.5, 60.0], (1280, 960), true),
        Some((100, 50, 202, 62))
    );
    // Clamped to the frame; picture pixel 0 reads the frame's pixel 2, so
    // the two before it are never read.
    assert_eq!(
        frame_rect([-5.0, -5.0, 400.0, 300.0], (1280, 960), false),
        Some((2, 2, 1280, 960))
    );
    assert_eq!(
        frame_rect([f32::NAN, 0.0, 1.0, 1.0], (1280, 960), false),
        None
    );
}
