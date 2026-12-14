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
fn a_progressive_or_oversized_file_is_never_read() {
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
    // Wider than any camera frame.
    let wide = synthetic(4_112, 16);
    std::fs::write(&file, &wide).unwrap();
    let message = said(&file, (4_112, 16), 5);
    assert_eq!(
        read(&file, &message, lamp_ipc::monotonic_us()),
        Err("not a camera frame")
    );
}

/// A snapshot reads the topic's kept frame, with no subscription: none
/// before one is said, the eyes' once said, and none once it has expired.
#[test]
fn latest_is_the_frame_the_bus_keeps_until_it_expires() {
    let place = folder();
    let bus = Bus::new(place.join("bus")).unwrap();
    let topic = Topic::at(bus.clone(), &place).unwrap();
    assert!(topic.latest().unwrap().is_none());
    let mut eyes = bus
        .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), EYES_SOURCE)
        .unwrap();
    eyes.expires_after(Some(Duration::from_millis(300)));
    let frame = synthetic(640, 480);
    std::fs::write(topic.file(), &frame).unwrap();
    let image = said(topic.file(), (640, 480), 0).image;
    eyes.publish_json(lamp_ipc::monotonic_us(), &image).unwrap();
    let kept = topic.latest().unwrap().expect("kept");
    assert_eq!((kept.source.as_str(), &kept.image), (EYES_SOURCE, &image));
    assert_eq!(topic.read(&kept, lamp_ipc::monotonic_us()), Ok(frame));
    assert_eq!(topic.reads(), 1);
    std::thread::sleep(Duration::from_millis(400));
    assert!(topic.latest().unwrap().is_none());
}
