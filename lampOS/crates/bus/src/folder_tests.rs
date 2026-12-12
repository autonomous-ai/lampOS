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
