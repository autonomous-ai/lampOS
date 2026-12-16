//! Each folder below the bus root is reached through its parent's handle:
//! one put in a folder's place is refused, and nothing is sent, made or
//! removed in it (`files`).
use crate::{Bus, Kind};
use std::{
    fs,
    os::unix::{fs::symlink, net::UnixDatagram},
    path::PathBuf,
    time::{Duration, SystemTime},
};

/// A short root (a socket's path must be short) and a folder beside it.
fn place(name: &str) -> (PathBuf, PathBuf) {
    let base = PathBuf::from(format!("/tmp/lbh-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (root, away) = (base.join("bus"), base.join("away"));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&away).unwrap();
    (root, away)
}

fn names(folder: &std::path::Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    found
}

#[test]
fn updater_and_product_share_one_bus_through_a_root_alias() {
    let (root, away) = place("update-alias");
    let alias = away.join("product");
    symlink(&root, &alias).unwrap();
    let updater = Bus::new(&root).unwrap();
    let product = Bus::new(&alias).unwrap();
    for (sender, receiver, topic) in [
        (&updater, &product, "update/status"),
        (&product, &updater, "update/request"),
    ] {
        let mut reader = receiver.subscribe(topic, "reader").unwrap();
        let mut writer = sender.publisher(topic, Kind::Event, "writer").unwrap();
        assert_eq!(writer.publish_json(1, &42).unwrap().delivered, 1);
        let msg = reader.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(msg.json().unwrap(), 42);
    }
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

#[test]
fn a_topic_folder_put_in_its_place_is_refused_and_nothing_is_made_in_it() {
    let (root, away) = place("topic");
    symlink(&away, root.join("servos")).unwrap();
    let bus = Bus::new(&root).unwrap();
    let made = bus
        .publisher("servos", Kind::Latest, "body")
        .and_then(|mut out| out.publish_json(1, &1).map(|_| ()));
    assert!(made.is_err());
    assert!(names(&away).is_empty(), "{:?}", names(&away));
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

#[test]
fn a_subs_folder_put_in_its_place_is_refused_and_nothing_is_sent_or_removed_in_it() {
    let (root, away) = place("subs");
    let bus = Bus::new(&root).unwrap();
    let mut out = bus.publisher("people", Kind::Event, "eyes").unwrap();
    out.publish_json(1, &1).unwrap();
    // A listening socket and a dead one in the folder put in `subs/`'s place.
    let listening = UnixDatagram::bind(away.join("one.1.sock")).unwrap();
    listening.set_nonblocking(true).unwrap();
    drop(UnixDatagram::bind(away.join("two.2.sock")).unwrap());
    let _ = fs::remove_dir_all(root.join("people/subs"));
    symlink(&away, root.join("people/subs")).unwrap();
    // A fresh publisher, so it looks at once.
    let mut fresh = bus.publisher("people", Kind::Event, "eyes").unwrap();
    let _ = fresh.publish_json(2, &2);
    let mut buffer = [0u8; 256];
    assert!(
        listening.recv(&mut buffer).is_err(),
        "something was sent through it"
    );
    assert_eq!(names(&away), ["one.1.sock", "two.2.sock"]);
    drop((out, fresh));
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

#[test]
fn a_pubs_folder_put_in_its_place_is_refused_and_nothing_is_made_or_removed_in_it() {
    let (root, away) = place("pubs");
    let bus = Bus::new(&root).unwrap();
    let mut first = bus.publisher("people", Kind::Event, "eyes").unwrap();
    first.publish_json(1, &1).unwrap();
    drop(first);
    // A long-stale entry in the folder put in `pubs/`'s place.
    let stale = away.join("old.1.0123456789abcdef");
    fs::write(&stale, b"").unwrap();
    fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(3_600))
        .unwrap();
    let _ = fs::remove_dir_all(root.join("people/pubs"));
    symlink(&away, root.join("people/pubs")).unwrap();
    assert!(bus.publishers("people").is_err());
    assert!(bus.drops("people").is_err());
    let made = bus
        .publisher("people", Kind::Event, "eyes")
        .and_then(|mut out| out.publish_json(1, &1).map(|_| ()));
    let _ = made;
    assert_eq!(names(&away), ["old.1.0123456789abcdef"]);
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// A link at a subscriber's own name in `subs/` is never sent through, never
/// probed and never removed through: its target hears nothing and stays, and
/// the link itself is only a name nobody is bound to.
#[test]
fn a_link_at_a_subscribers_name_gets_no_datagram_at_its_target() {
    let (root, away) = place("sublink");
    let bus = Bus::new(&root).unwrap();
    let mut first = bus.subscribe("people", "first").unwrap();
    let mut out = bus.publisher("people", Kind::Event, "eyes").unwrap();
    out.publish_json(1, &1).unwrap();
    let mut buffer = [0u8; 4096];
    let _ = first.recv(Duration::from_millis(200));
    // A socket somebody listens on outside the bus, and a link to it under a
    // subscriber's name.
    let target = away.join("target.sock");
    let listening = UnixDatagram::bind(&target).unwrap();
    listening.set_nonblocking(true).unwrap();
    symlink(&target, root.join("people/subs/planted.9.9.sock")).unwrap();
    // A fresh publisher looks at once; the old one at its next look.
    let mut fresh = bus.publisher("people", Kind::Event, "eyes").unwrap();
    fresh.publish_json(2, &2).unwrap();
    out.publish_json(3, &3).unwrap();
    assert!(
        listening.recv(&mut buffer).is_err(),
        "a datagram reached the link's target"
    );
    assert!(target.exists(), "removed through the link");
    // The real subscriber still hears both.
    assert!(first.recv(Duration::from_millis(500)).unwrap().is_some());
    // Nor do the read-only looks connect through it: the link is no
    // subscriber of the topic.
    let subscribers = bus.subscribers("people").unwrap();
    assert!(
        subscribers
            .iter()
            .all(|one| !one.socket.contains("planted")),
        "{subscribers:?}"
    );
    drop(first);
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// A subscriber's `subs/` swapped for a link is refused when it subscribes,
/// and nothing is bound, named or removed in the folder the link points to.
#[test]
fn a_subs_folder_put_in_its_place_is_refused_at_subscribe() {
    let (root, away) = place("subsub");
    let bus = Bus::new(&root).unwrap();
    fs::create_dir_all(root.join("people")).unwrap();
    symlink(&away, root.join("people/subs")).unwrap();
    assert!(bus.subscribe("people", "first").is_err());
    assert!(names(&away).is_empty(), "{:?}", names(&away));
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// The topic list never goes through a link: a topic folder that is a link
/// is not listed, and nothing behind it is probed.
#[test]
fn the_topic_list_does_not_follow_a_link() {
    let (root, away) = place("toplist");
    let bus = Bus::new(&root).unwrap();
    let mut out = bus.publisher("people", Kind::Latest, "eyes").unwrap();
    out.publish_json(1, &1).unwrap();
    // A folder outside the bus shaped as a topic, under a topic's name.
    fs::create_dir_all(away.join("subs")).unwrap();
    fs::write(away.join("latest"), b"x").unwrap();
    symlink(&away, root.join("faces")).unwrap();
    let topics = bus.topics().unwrap();
    let names: Vec<&str> = topics.iter().map(|topic| topic.name.as_str()).collect();
    assert!(names.contains(&"people"), "{names:?}");
    assert!(!names.contains(&"faces"), "{names:?}");
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// A subscriber's name swapped for a link after a publisher found it: the
/// publisher's socket is connected to the subscriber's own socket, so the
/// link's target hears nothing, and the subscriber is never removed through
/// the link.
#[test]
fn a_subscribers_name_swapped_for_a_link_later_is_not_sent_through() {
    let (root, away) = place("swaplink");
    let bus = Bus::new(&root).unwrap();
    let mut first = bus.subscribe("people", "first").unwrap();
    let mut out = bus.publisher("people", Kind::Event, "eyes").unwrap();
    out.publish_json(1, &1).unwrap();
    assert!(first.recv(Duration::from_millis(500)).unwrap().is_some());
    let target = away.join("target.sock");
    let listening = UnixDatagram::bind(&target).unwrap();
    listening.set_nonblocking(true).unwrap();
    let name = root.join("people/subs").join(first.socket_name());
    fs::remove_file(&name).unwrap();
    symlink(&target, &name).unwrap();
    out.publish_json(2, &2).unwrap();
    let mut buffer = [0u8; 4096];
    assert!(
        listening.recv(&mut buffer).is_err(),
        "a datagram reached the link's target"
    );
    assert!(target.exists(), "removed through the link");
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// A link where a subscriber's socket is about to be named (`{stem}.new`,
/// a predictable name in a folder its group may write): its mode is never
/// set through the link, nor is anything connected through it, and the file
/// it points to keeps its mode.
#[test]
fn a_link_at_a_sockets_name_is_never_chmodded_or_connected_through() {
    use std::os::unix::fs::PermissionsExt;
    let (root, away) = place("chmodlink");
    let subs = root.join("people/subs");
    fs::create_dir_all(&subs).unwrap();
    let file = away.join("kept");
    fs::write(&file, b"kept").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let target = away.join("target.sock");
    let listening = UnixDatagram::bind(&target).unwrap();
    listening.set_nonblocking(true).unwrap();
    symlink(&file, subs.join("planted.9.9.new")).unwrap();
    symlink(&target, subs.join("planted.9.9.sock")).unwrap();
    let held = crate::files::Held::open(&root, &subs).unwrap();
    assert!(held.chmod_socket("planted.9.9.new", 0o660).is_err());
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let probe = UnixDatagram::unbound().unwrap();
    assert!(held.connect(&probe, "planted.9.9.sock").is_err());
    let _ = probe.send(b"x");
    let mut buffer = [0u8; 16];
    assert!(listening.recv(&mut buffer).is_err());
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// A clock a test moves: the publisher's looks fall when it says.
fn still_clock() -> (
    std::sync::Arc<std::sync::Mutex<std::time::Instant>>,
    impl Fn() -> std::time::Instant + Send + Sync + 'static,
) {
    let at = std::sync::Arc::new(std::sync::Mutex::new(std::time::Instant::now()));
    let read = std::sync::Arc::clone(&at);
    (at, move || *read.lock().unwrap())
}

fn kept_seq(bus: &Bus, topic: &str) -> u64 {
    bus.latest(topic).unwrap().expect("a kept value").header.seq
}

/// A kept topic's folder is held by its handle between looks: one swapped
/// for a link meanwhile is never gone through (the value goes to the folder
/// held), and the next look at `subs/` lets it go, so the value is refused.
#[test]
fn a_held_topic_folder_swapped_for_a_link_is_never_gone_through() {
    let (root, away) = place("heldlink");
    let bus = Bus::new(&root).unwrap();
    let (clock, now) = still_clock();
    let mut out = bus
        .publisher_with_cadence_clock("servos", Kind::Latest, "body", now)
        .unwrap();
    out.publish_json(1, &1).unwrap();
    assert!(out.holds_folder(), "the topic's folder is held");
    // The folder moved, and a link to a folder outside the bus at its name.
    fs::rename(root.join("servos"), root.join("moved")).unwrap();
    symlink(&away, root.join("servos")).unwrap();
    // Before the next look: the folder held takes it, never the link.
    out.publish_json(2, &2).unwrap();
    assert!(names(&away).is_empty(), "{:?}", names(&away));
    let moved = fs::read_to_string(root.join("moved/latest")).unwrap();
    assert!(moved.contains("\"seq\":2"), "{moved}");
    // The next look finds a link at the name: let go, and refused.
    *clock.lock().unwrap() += Duration::from_secs(1);
    assert!(out.publish_json(3, &3).is_err());
    assert!(!out.holds_folder(), "a link at its name lets it go");
    assert!(names(&away).is_empty(), "{:?}", names(&away));
    let moved = fs::read_to_string(root.join("moved/latest")).unwrap();
    assert!(moved.contains("\"seq\":2"), "{moved}");
    drop(out);
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// The bus emptied under a publisher holding its kept topic's folder: the
/// next value is in the folder at the topic's name at once, whether the
/// publisher makes it again or another program made it first, never in the
/// one removed; with the bus's mode, whatever the umask.
#[test]
fn a_held_topic_folder_removed_gives_the_next_value_to_the_one_at_its_name_at_once() {
    use std::os::unix::fs::PermissionsExt;
    let (root, _away) = place("heldgone");
    let bus = Bus::new(&root).unwrap();
    // A clock that never moves: no look falls between the publishes.
    let (_clock, now) = still_clock();
    let mut out = bus
        .publisher_with_cadence_clock("servos", Kind::Latest, "body", now)
        .unwrap();
    out.publish_json(1, &1).unwrap();
    assert_eq!(kept_seq(&bus, "servos"), 1);
    fs::remove_dir_all(root.join("servos")).unwrap();
    out.publish_json(2, &2).unwrap();
    assert_eq!(kept_seq(&bus, "servos"), 2);
    // Emptied, and made again by another program before the next value.
    fs::remove_dir_all(root.join("servos")).unwrap();
    fs::create_dir(root.join("servos")).unwrap();
    out.publish_json(3, &3).unwrap();
    assert_eq!(kept_seq(&bus, "servos"), 3);
    let mode = fs::metadata(root.join("servos/latest"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o660);
    // Nothing left beside it.
    assert_eq!(names(&root.join("servos")), ["latest"]);
    drop(out);
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// Another folder put at a kept topic's name, the one held moved away: the
/// next look holds the new one, and the value is there from then on.
#[test]
fn another_folder_at_a_kept_topics_name_is_held_from_the_next_look() {
    let (root, _away) = place("heldnew");
    let bus = Bus::new(&root).unwrap();
    let (clock, now) = still_clock();
    let mut out = bus
        .publisher_with_cadence_clock("servos", Kind::Latest, "body", now)
        .unwrap();
    let mut first = bus.subscribe("servos", "first").unwrap();
    out.publish_json(1, &1).unwrap();
    assert!(first.recv(Duration::from_millis(500)).unwrap().is_some());
    fs::rename(root.join("servos"), root.join("moved")).unwrap();
    fs::create_dir(root.join("servos")).unwrap();
    *clock.lock().unwrap() += Duration::from_secs(1);
    out.publish_json(2, &2).unwrap();
    assert_eq!(kept_seq(&bus, "servos"), 2);
    drop((out, first));
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// An event topic keeps no value: its folder is looked at for `subs/` and
/// not held.
#[test]
fn an_event_topics_folder_is_not_held() {
    let (root, _away) = place("heldevent");
    let bus = Bus::new(&root).unwrap();
    let mut first = bus.subscribe("people", "first").unwrap();
    let mut out = bus.publisher("people", Kind::Event, "eyes").unwrap();
    out.publish_json(1, &1).unwrap();
    assert!(first.recv(Duration::from_millis(500)).unwrap().is_some());
    assert!(!out.holds_folder());
    drop((out, first));
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}
