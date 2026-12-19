use super::*;

/// A moved lamp: for each of `names`, the old folder with an old program
/// and the new one with its new program.
fn lamp(names: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for name in names {
        for (top, program) in [("opt/lampOS", "lamp"), ("opt/pai", "pai")] {
            let folder = root.path().join(top).join(name).join("current");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("{program}-{name}")), program).unwrap();
        }
    }
    root
}

fn part() -> String {
    names().into_iter().find(|name| name != "models").unwrap()
}

#[test]
fn the_folders_are_the_parts_and_the_models_never_lamp_updates_own() {
    let names = names();
    assert!(names.contains(&"models".to_owned()));
    assert!(names.len() > 1, "{names:?}");
    assert!(!names.contains(&"update".to_owned()));
    assert!(
        names
            .iter()
            .all(|name| !name.contains('/') && !name.starts_with('.'))
    );
}

#[test]
fn a_moved_lamps_old_folders_lead_to_the_new_ones_and_a_return_puts_them_back() {
    let part = part();
    let lamp = lamp(&[&part, "models"]);
    let root = lamp.path();
    let lines = forward(root);
    assert_eq!(lines.len(), 2, "{lines:?}");
    for name in [part.as_str(), "models"] {
        let at = root.join("opt/lampOS").join(name);
        assert_eq!(fs::read_link(&at).unwrap(), Path::new("../pai").join(name));
        // The old path reaches the new program, and the old program is kept.
        assert_eq!(
            fs::read_to_string(at.join(format!("current/pai-{name}"))).unwrap(),
            "pai"
        );
        let kept = root.join("opt/lampOS").join(format!(".{name}.before-pai"));
        assert_eq!(
            fs::read_to_string(kept.join(format!("current/lamp-{name}"))).unwrap(),
            "lamp"
        );
    }
    // Run again, by the next round: nothing to do and nothing said.
    assert_eq!(forward(root), Vec::<String>::new());
    let lines = back(root);
    assert_eq!(lines.len(), 2, "{lines:?}");
    for name in [part.as_str(), "models"] {
        let at = root.join("opt/lampOS").join(name);
        assert!(fs::symlink_metadata(&at).unwrap().is_dir());
        assert_eq!(
            fs::read_to_string(at.join(format!("current/lamp-{name}"))).unwrap(),
            "lamp"
        );
        assert!(
            !root
                .join("opt/lampOS")
                .join(format!(".{name}.before-pai"))
                .exists()
        );
    }
    assert_eq!(back(root), Vec::<String>::new());
}

#[test]
fn a_step_cut_between_its_two_halves_is_finished_by_the_next_run() {
    let part = part();
    let lamp = lamp(&[&part]);
    let root = lamp.path();
    let (at, kept) = (
        root.join("opt/lampOS").join(&part),
        root.join("opt/lampOS").join(format!(".{part}.before-pai")),
    );
    // Cut after the rename aside, before the link.
    fs::rename(&at, &kept).unwrap();
    assert_eq!(forward(root).len(), 1);
    assert_eq!(fs::read_link(&at).unwrap(), Path::new("../pai").join(&part));
    // Cut after the link was taken away, before the rename back.
    fs::remove_file(&at).unwrap();
    assert_eq!(back(root).len(), 1);
    assert!(fs::symlink_metadata(&at).unwrap().is_dir());
    assert!(!kept.exists());
}

#[test]
fn what_this_move_did_not_make_is_left_and_said() {
    let part = part();
    let lamp = lamp(&[&part, "models"]);
    let root = lamp.path();
    let old = root.join("opt/lampOS");
    // lamp-update's own folder, even with a new one beside it.
    for top in ["opt/lampOS", "opt/pai"] {
        fs::create_dir_all(root.join(top).join("update/current")).unwrap();
    }
    // A folder already kept aside: the real one stays.
    fs::create_dir(old.join(format!(".{part}.before-pai"))).unwrap();
    // No new home: nothing to lead to.
    fs::remove_dir_all(root.join("opt/pai/models")).unwrap();
    let lines = forward(root);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("left a real folder"), "{lines:?}");
    for name in [part.as_str(), "models", "update"] {
        assert!(
            fs::symlink_metadata(old.join(name)).unwrap().is_dir(),
            "{name}"
        );
    }
    // A link someone else made is never taken for this move's.
    fs::remove_dir(old.join(format!(".{part}.before-pai"))).unwrap();
    fs::remove_dir_all(old.join(&part)).unwrap();
    symlink("/elsewhere", old.join(&part)).unwrap();
    let lines = forward(root);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("left as it is"), "{lines:?}");
    assert_eq!(back(root), Vec::<String>::new());
    assert_eq!(
        fs::read_link(old.join(&part)).unwrap(),
        Path::new("/elsewhere")
    );
}

#[test]
fn a_lamp_with_no_old_folders_is_left_as_it_is() {
    let lamp = tempfile::tempdir().unwrap();
    assert_eq!(forward(lamp.path()), Vec::<String>::new());
    assert_eq!(back(lamp.path()), Vec::<String>::new());
    assert!(!lamp.path().join("opt").exists());
}

/// Every old start puts the folders back first (Reviewer 1 on #11623): a
/// retry past the return's own step finds them linked and puts them back,
/// and one already back says nothing. A link with no folder kept aside
/// cannot be put back by waiting, so it does not hold the start.
#[test]
fn every_old_start_puts_the_folders_back_first() {
    let part = part();
    let lamp = lamp(&[&part]);
    let root = lamp.path();
    let at = root.join("opt/lampOS").join(&part);
    assert_eq!(forward(root).len(), 1);
    back_before_old_starts(root).unwrap();
    assert!(fs::symlink_metadata(&at).unwrap().is_dir());
    assert_eq!(
        fs::read_to_string(at.join(format!("current/lamp-{part}"))).unwrap(),
        "lamp"
    );
    back_before_old_starts(root).unwrap();
    assert_eq!(back(root), Vec::<String>::new());
    assert_eq!(forward(root).len(), 1);
    fs::remove_dir_all(root.join("opt/lampOS").join(format!(".{part}.before-pai"))).unwrap();
    back_before_old_starts(root).unwrap();
    assert!(fs::symlink_metadata(&at).unwrap().file_type().is_symlink());
}
