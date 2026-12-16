use super::*;
use std::path::PathBuf;

/// A scratch folder of a test's own, under `/tmp` (on macOS a link to
/// `/private/tmp`, so every path a test names has a link in it).
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = PathBuf::from(format!(
            "/tmp/lbr-ct-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// A folder in it, made.
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn now_us() -> u64 {
    lamp_bus::monotonic_us()
}

/// A message of the eyes' for `file`, said now and captured `ago_ms` before.
fn said(file: &Path, size: (u32, u32), ago_ms: u64) -> Said {
    let at_unix_ms = unix_ms();
    Said {
        image: ImageRef {
            path: file.to_str().unwrap().to_owned(),
            width: size.0,
            height: size.1,
            encoding: "jpeg".to_owned(),
            stamp: (at_unix_ms - ago_ms) as f64 / 1_000.0,
        },
        source: EYES_SOURCE.to_owned(),
        at_us: now_us(),
        at_unix_ms,
    }
}

#[test]
fn a_camera_frame_is_read_as_the_camera_made_it() {
    let scratch = Scratch::new();
    let dir = scratch.folder("eyes-image");
    let file = dir.join(FILE);
    let frame = test_frame(1_280, 960);
    assert_eq!(jpeg_size(&frame), Some((1_280, 960)));
    assert!(sequential(&frame));
    std::fs::write(&file, &frame).unwrap();
    // The file's own bytes, at the size its message says: nothing decoded
    // or encoded again.
    let read_full = read(&dir, &said(&file, (1_280, 960), 5), now_us(), FRESH).unwrap();
    assert_eq!(read_full, frame);
    assert_eq!(jpeg_size(&read_full), Some((1_280, 960)));
    // At any other size the camera may run at, the same.
    let small = test_frame(320, 240);
    std::fs::write(&file, &small).unwrap();
    assert_eq!(
        read(&dir, &said(&file, (320, 240), 5), now_us(), FRESH).unwrap(),
        small
    );
}

#[test]
fn a_frame_is_read_only_as_the_eyes_said_it() {
    let scratch = Scratch::new();
    let dir = scratch.folder("eyes-image");
    let file = dir.join(FILE);
    let frame = test_frame(1_280, 960);
    std::fs::write(&file, &frame).unwrap();
    let good = said(&file, (1_280, 960), 5);
    assert_eq!(read(&dir, &good, now_us(), FRESH).unwrap(), frame);
    // Not the eyes'.
    let other = Said {
        source: "fixture".to_owned(),
        ..good.clone()
    };
    assert_eq!(
        read(&dir, &other, now_us(), FRESH),
        Err("not the eyes' frame")
    );
    let raw = Said {
        image: ImageRef {
            encoding: "rgb8".to_owned(),
            ..good.image.clone()
        },
        ..good.clone()
    };
    assert_eq!(
        read(&dir, &raw, now_us(), FRESH),
        Err("not the eyes' frame")
    );
    // Another file in the folder, and the file's name in another folder.
    let elsewhere = dir.join("other.jpg");
    std::fs::write(&elsewhere, &frame).unwrap();
    let named = said(&elsewhere, (1_280, 960), 5);
    assert_eq!(
        read(&dir, &named, now_us(), FRESH),
        Err("not the eyes' file")
    );
    let another = scratch.folder("another");
    std::fs::write(another.join(FILE), &frame).unwrap();
    let named = said(&another.join(FILE), (1_280, 960), 5);
    assert_eq!(
        read(&dir, &named, now_us(), FRESH),
        Err("not the eyes' file")
    );
    // Captured over a second before it is handled.
    let stale = said(&file, (1_280, 960), 1_500);
    assert_eq!(read(&dir, &stale, now_us(), FRESH), Err("stale"));
    // A capture stamp that is no time: never fresh.
    let timeless = Said {
        image: ImageRef {
            stamp: f64::NAN,
            ..good.image.clone()
        },
        ..good.clone()
    };
    assert_eq!(read(&dir, &timeless, now_us(), FRESH), Err("stale"));
    // Its header says another size.
    let wrong = said(&file, (640, 480), 5);
    assert_eq!(
        read(&dir, &wrong, now_us(), FRESH),
        Err("not the size its message says")
    );
    // Cut short: not whole.
    std::fs::write(&file, &frame[..frame.len() / 2]).unwrap();
    let cut = said(&file, (1_280, 960), 5);
    assert_eq!(read(&dir, &cut, now_us(), FRESH), Err("not whole"));
    // Larger than any frame read.
    std::fs::write(&file, vec![0u8; MOST_FRAME_BYTES + 1]).unwrap();
    let large = said(&file, (1_280, 960), 5);
    assert_eq!(read(&dir, &large, now_us(), FRESH), Err("too large"));
    // Gone: the camera closed.
    std::fs::remove_file(&file).unwrap();
    let gone = said(&file, (1_280, 960), 5);
    assert_eq!(read(&dir, &gone, now_us(), FRESH), Err("no file"));
    // The folder hidden or not there.
    assert_eq!(
        read(&scratch.0.join("hidden"), &gone, now_us(), FRESH),
        Err("no folder")
    );
}

#[test]
fn a_link_or_a_folder_in_the_files_place_is_never_read() {
    let scratch = Scratch::new();
    let dir = scratch.folder("eyes-image");
    let file = dir.join(FILE);
    let target = scratch.0.join("elsewhere.jpg");
    std::fs::write(&target, test_frame(640, 480)).unwrap();
    std::os::unix::fs::symlink(&target, &file).unwrap();
    let message = said(&file, (640, 480), 5);
    assert_eq!(read(&dir, &message, now_us(), FRESH), Err("no file"));
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(read(&dir, &message, now_us(), FRESH).is_err());
}

#[test]
fn a_folder_reached_through_a_link_is_the_eyes_folder_and_no_other() {
    let scratch = Scratch::new();
    let real = scratch.folder("eyes-image");
    let frame = test_frame(640, 480);
    std::fs::write(real.join(FILE), &frame).unwrap();
    // A virtual lamp's `kit-run/lampos-eyes-image`, a link to its folder.
    let linked = scratch.0.join("kit-run-image");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    let named_real = said(&real.join(FILE), (640, 480), 5);
    let named_linked = said(&linked.join(FILE), (640, 480), 5);
    assert_eq!(read(&linked, &named_real, now_us(), FRESH).unwrap(), frame);
    assert_eq!(read(&real, &named_linked, now_us(), FRESH).unwrap(), frame);
    // A link to another folder is that folder.
    let other = scratch.folder("other");
    std::fs::write(other.join(FILE), &frame).unwrap();
    let to_other = scratch.0.join("to-other");
    std::os::unix::fs::symlink(&other, &to_other).unwrap();
    let named = said(&to_other.join(FILE), (640, 480), 5);
    assert_eq!(
        read(&real, &named, now_us(), FRESH),
        Err("not the eyes' file")
    );
}

#[test]
fn a_file_written_after_its_message_is_the_next_frame_not_this_one() {
    let scratch = Scratch::new();
    let dir = scratch.folder("eyes-image");
    let file = dir.join(FILE);
    let message = said(&file, (640, 480), 5);
    // Past the file system's coarsest clock tick (Linux's 4 to 10 ms).
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&file, test_frame(640, 480)).unwrap();
    assert_eq!(read(&dir, &message, now_us(), FRESH), Err("replaced"));
}

#[test]
fn a_progressive_frame_is_not_a_camera_frame() {
    let scratch = Scratch::new();
    let dir = scratch.folder("eyes-image");
    let file = dir.join(FILE);
    // SOI, a SOF2 of 320 by 240 and three components, EOI.
    let mut progressive = vec![
        0xff, 0xd8, 0xff, 0xc2, 0x00, 0x11, 0x08, 0x00, 0xf0, 0x01, 0x40,
    ];
    progressive.extend([3, 1, 0x21, 0, 2, 0x11, 1, 3, 0x11, 1]);
    progressive.extend([0xff, 0xd9]);
    assert_eq!(jpeg_size(&progressive), Some((320, 240)));
    assert!(!sequential(&progressive));
    std::fs::write(&file, &progressive).unwrap();
    let message = said(&file, (320, 240), 5);
    assert_eq!(
        read(&dir, &message, now_us(), FRESH),
        Err("not a camera frame")
    );
}

#[test]
fn the_capture_time_is_the_stamp_never_after_its_message() {
    let file = Path::new("/run/lampos-eyes-image/camera.jpg");
    let message = said(file, (1_280, 960), 5);
    assert_eq!(
        message.captured_unix_us(),
        (message.image.stamp * 1e6) as u64
    );
    // 5 ms before it was said, to the stamp's rounding.
    let before = message.at_us - message.captured_us();
    assert!((4_999..=5_001).contains(&before), "{before}");
    for stamp in [1e30, f64::MAX, f64::INFINITY] {
        let later = Said {
            image: ImageRef {
                stamp,
                ..message.image.clone()
            },
            ..message.clone()
        };
        let said_us = message.at_unix_ms * 1_000;
        let expected = if stamp.is_finite() { said_us } else { 0 };
        assert_eq!(later.captured_unix_us(), expected, "{stamp}");
    }
}
