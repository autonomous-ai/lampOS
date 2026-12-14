use super::*;

fn folder() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // Short: a bus's socket path is at most 103 bytes.
    let dir = std::env::temp_dir().join(format!(
        "lct-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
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
        at_us: lamp_ipc::monotonic_us(),
        at_unix_ms,
    }
}

/// The SOF's sampling of each component: (id, across, down).
fn sampling(jpeg: &[u8]) -> Vec<(u8, u8, u8)> {
    let mut at = 2usize;
    while let Some(&[0xff, marker, high, low]) = jpeg.get(at..at + 4) {
        if marker == 0xc0 {
            let count = usize::from(jpeg[at + 9]);
            return (0..count)
                .map(|index| {
                    let entry = at + 10 + index * 3;
                    (jpeg[entry], jpeg[entry + 1] >> 4, jpeg[entry + 1] & 15)
                })
                .collect();
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    Vec::new()
}

#[test]
fn half_gives_the_camera_frame_at_half_size_its_sampling_kept() {
    let frame = synthetic(1_280, 960);
    assert_eq!(jpeg_size(&frame), Some((1_280, 960)));
    let (halved, size) = half(&frame).unwrap();
    assert_eq!(size, (640, 480));
    assert!(whole_jpeg(&halved));
    assert_eq!(jpeg_size(&halved), Some((640, 480)));
    // Y 2 by 1 and each colour 1 by 1, as the camera samples them.
    assert_eq!(sampling(&halved), sampling(&frame));
    assert_eq!(sampling(&halved), [(1, 2, 1), (2, 1, 1), (3, 1, 1)]);
    assert!(
        halved.len() < frame.len(),
        "{} {}",
        halved.len(),
        frame.len()
    );
}

#[test]
fn half_refuses_what_is_not_a_jpeg_and_never_panics_out() {
    assert!(half(b"not a jpeg").is_err());
    let frame = synthetic(640, 480);
    // Cut short: libjpeg may fill the rest or refuse it; either way the
    // call returns.
    let _ = half(&frame[..frame.len() / 3]);
    assert!(half(&[]).is_err());
}

#[test]
fn only_a_frame_twice_the_size_asked_is_halved() {
    let big = synthetic(1_280, 960);
    let (sent, size) = for_size(big.clone(), (1_280, 960), (640, 480)).unwrap();
    assert_eq!((size, jpeg_size(&sent)), ((640, 480), Some((640, 480))));
    // 1280x720 asked: the camera's own frame, as it is.
    let (sent, size) = for_size(big.clone(), (1_280, 960), (1_280, 720)).unwrap();
    assert_eq!((size, sent), ((1_280, 960), big));
    // A camera at a smaller size (its working one, 320 by 240): as it is.
    let small = synthetic(320, 240);
    let (sent, size) = for_size(small.clone(), (320, 240), (640, 480)).unwrap();
    assert_eq!((size, sent), ((320, 240), small));
}

#[test]
fn a_frame_is_read_only_as_the_eyes_said_it() {
    let dir = folder();
    let file = dir.join(FILE);
    let frame = synthetic(1_280, 960);
    std::fs::write(&file, &frame).unwrap();
    let good = said(&file, (1_280, 960), 5);
    let now = lamp_ipc::monotonic_us();
    assert_eq!(read(&file, &good, now).unwrap(), frame);
    // Not the eyes'.
    let other = Said {
        source: "seen".to_owned(),
        ..good.clone()
    };
    assert_eq!(read(&file, &other, now), Err("not the eyes' frame"));
    let raw = Said {
        image: ImageRef {
            encoding: "rgb8".to_owned(),
            ..good.image.clone()
        },
        ..good.clone()
    };
    assert_eq!(read(&file, &raw, now), Err("not the eyes' frame"));
    // Another file than the eyes' one.
    let elsewhere = dir.join("other.jpg");
    std::fs::write(&elsewhere, &frame).unwrap();
    let named = said(&elsewhere, (1_280, 960), 5);
    assert_eq!(read(&file, &named, now), Err("not the eyes' file"));
    // Captured over a second before it is handled.
    let stale = said(&file, (1_280, 960), 1_500);
    assert_eq!(read(&file, &stale, lamp_ipc::monotonic_us()), Err("stale"));
    // Its header says another size.
    let wrong = said(&file, (640, 480), 5);
    assert_eq!(
        read(&file, &wrong, lamp_ipc::monotonic_us()),
        Err("not the size its message says")
    );
    // Cut short: not whole.
    std::fs::write(&file, &frame[..frame.len() / 2]).unwrap();
    let cut = said(&file, (1_280, 960), 5);
    assert_eq!(
        read(&file, &cut, lamp_ipc::monotonic_us()),
        Err("not whole")
    );
    // Larger than any frame sent.
    std::fs::write(&file, vec![0u8; crate::camera::CAMERA_FRAME_MAX + 1]).unwrap();
    let large = said(&file, (1_280, 960), 5);
    assert_eq!(
        read(&file, &large, lamp_ipc::monotonic_us()),
        Err("too large")
    );
    // Gone: the camera closed.
    std::fs::remove_file(&file).unwrap();
    let gone = said(&file, (1_280, 960), 5);
    assert_eq!(read(&file, &gone, lamp_ipc::monotonic_us()), Err("no file"));
}

#[test]
fn a_link_or_a_folder_in_the_files_place_is_never_read() {
    let dir = folder();
    let file = dir.join(FILE);
    let target = dir.join("elsewhere.jpg");
    std::fs::write(&target, synthetic(640, 480)).unwrap();
    std::os::unix::fs::symlink(&target, &file).unwrap();
    let message = said(&file, (640, 480), 5);
    assert_eq!(
        read(&file, &message, lamp_ipc::monotonic_us()),
        Err("no file")
    );
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(read(&file, &message, lamp_ipc::monotonic_us()).is_err());
}

#[test]
fn a_file_written_after_its_message_is_the_next_frame_not_this_one() {
    let dir = folder();
    let file = dir.join(FILE);
    let message = said(&file, (640, 480), 5);
    // Past the file system's coarsest clock tick (Linux's 4 to 10 ms).
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&file, synthetic(640, 480)).unwrap();
    assert_eq!(
        read(&file, &message, lamp_ipc::monotonic_us()),
        Err("replaced")
    );
}

#[test]
fn the_topic_is_read_only_where_the_eyes_folder_is_seen() {
    let root = folder();
    let bus = Bus::new(root.join("bus")).unwrap();
    assert!(Topic::at(bus.clone(), &root.join("hidden")).is_none());
    assert!(Topic::at(bus.clone(), Path::new("relative")).is_none());
    let topic = Topic::at(bus, &root).unwrap();
    assert_eq!(topic.file(), root.join(FILE));
}

#[test]
fn a_reading_takes_the_newest_message_and_counts_each() {
    let root = folder();
    let bus = Bus::new(root.join("bus")).unwrap();
    let topic = Topic::at(bus.clone(), &root).unwrap();
    let mut reading = topic.subscribe().unwrap();
    let mut eyes = bus
        .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), EYES_SOURCE)
        .unwrap();
    eyes.expires_after(Some(Duration::from_secs(2)));
    let file = topic.file().to_str().unwrap().to_owned();
    let mut counted = 0;
    let mut newest = None;
    // The eyes find a new subscriber at their next scan: until then the
    // topic's kept value is read.
    for frame in 0..20u32 {
        eyes.publish_json(
            lamp_ipc::monotonic_us(),
            &ImageRef {
                path: file.clone(),
                width: 1_280,
                height: 960,
                encoding: "jpeg".to_owned(),
                stamp: f64::from(frame) + 1.0,
            },
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(30));
        if let Some(said) = reading
            .newest(Duration::from_millis(20), &mut |_| counted += 1)
            .unwrap()
        {
            newest = Some(said);
        }
    }
    let newest = newest.expect("a message came");
    assert_eq!(newest.source, EYES_SOURCE);
    assert_eq!(newest.image.stamp, 20.0);
    assert!(counted >= 10, "{counted}");
    assert_eq!(
        newest.stamp(),
        SystemTime::UNIX_EPOCH + Duration::from_secs(20)
    );
}

#[test]
fn a_message_with_any_stamp_never_panics_the_stream() {
    let file = folder().join(FILE);
    for stamp in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e300, 1.8e19] {
        let mut message = said(&file, (640, 480), 5);
        message.image.stamp = stamp;
        let _ = message.stamp();
        let _ = message.captured_us();
        let _ = read(&file, &message, lamp_ipc::monotonic_us());
    }
}

#[test]
fn a_progressive_or_oversized_file_is_never_read_or_halved() {
    let dir = folder();
    let file = dir.join(FILE);
    let mut frame = synthetic(640, 480);
    assert!(sequential(&frame));
    // The same file with a progressive frame header (SOF2).
    let at = frame
        .windows(2)
        .position(|pair| pair == [0xff, 0xc0])
        .unwrap();
    frame[at + 1] = 0xc2;
    assert!(!sequential(&frame));
    std::fs::write(&file, &frame).unwrap();
    let message = said(&file, (640, 480), 5);
    assert_eq!(
        read(&file, &message, lamp_ipc::monotonic_us()),
        Err("not a camera frame")
    );
    // Wider than any camera frame: refused by `half` before it decodes.
    let wide = synthetic(4_112, 16);
    assert!(half(&wide).is_err());
}
