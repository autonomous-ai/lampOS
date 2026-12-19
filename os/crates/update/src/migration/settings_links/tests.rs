use super::*;

fn lamp() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(OLD)).unwrap();
    fs::create_dir_all(tmp.path().join(NEW)).unwrap();
    tmp
}

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn link_of(root: &Path, rel: &str) -> Option<PathBuf> {
    fs::read_link(root.join(OLD).join(rel)).ok()
}

/// tests-9674 on lamp-dbda (#9961 c7861888364): a round's sandbox could
/// not write `/etc/lampOS`, so every link failed. The settings writer that
/// runs this may write all of `/etc`, and reads only the updater's own
/// keys there.
#[test]
fn the_settings_writer_may_write_the_old_settings_root() {
    let text = crate::apply::PRODUCT_TEXT;
    let line = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(text.contains("ProtectSystem=strict"));
    assert!(line("ReadWritePaths=").contains(&"/etc".to_owned()));
    for read_only in line("ReadOnlyPaths=") {
        let rel = read_only
            .trim_start_matches('-')
            .trim_start_matches("/etc/lampOS/");
        assert!(kept(rel), "{read_only} is read-only but not kept");
    }
}

#[test]
fn the_link_text_climbs_to_etc_and_names_the_new_home() {
    assert_eq!(target("body"), PathBuf::from("../pai/body"));
    assert_eq!(
        target("setup/display-name"),
        PathBuf::from("../../pai/setup/display-name")
    );
}

#[test]
fn an_old_file_with_a_new_twin_becomes_its_link_and_reads_the_new() {
    let tmp = lamp();
    let root = tmp.path();
    put(root, "etc/lampOS/setup/display-name", "before the move");
    put(root, "etc/pai/setup/display-name", "now");
    let said = forward(root);
    assert_eq!(
        link_of(root, "setup/display-name"),
        Some(target("setup/display-name"))
    );
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/setup/display-name")).unwrap(),
        "now"
    );
    assert!(
        said.iter()
            .any(|l| l.contains("no return needs the old copy")),
        "{said:?}"
    );
    // No making name is left beside it.
    let left: Vec<_> = fs::read_dir(root.join("etc/lampOS/setup"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("display-name")]);
    // Done once: the next round says nothing.
    assert!(forward(root).is_empty());
}

/// Reviewer 1 on #11655: a build that changes no settings never starts
/// the writer, so a round looks, read only, and starts it while links wait.
#[test]
fn pending_is_what_forward_would_make_and_nothing_it_would_leave() {
    let tmp = lamp();
    let root = tmp.path();
    assert!(!pending(root));
    put(root, "etc/lampOS/only-old.env", "kept");
    put(root, "etc/lampOS/kit", "a file");
    put(root, "etc/pai/kit/x", "a folder");
    put(root, "etc/lampOS/update.env", "old");
    put(root, "etc/pai/update.env", "new");
    assert!(!pending(root), "only what forward leaves");
    put(root, "etc/lampOS/setup/display-name", "old");
    put(root, "etc/pai/setup/display-name", "new");
    assert!(pending(root));
    forward(root);
    assert!(!pending(root));
    put(root, "etc/pai/zone.env", "new");
    assert!(pending(root), "an old name with nothing there");
    forward(root);
    assert!(!pending(root));
}

#[test]
fn an_old_name_with_nothing_there_leads_to_its_new_home() {
    let tmp = lamp();
    let root = tmp.path();
    put(root, "etc/pai/body/lamp.env", "poses");
    put(root, "etc/pai/records.json", "{}");
    forward(root);
    assert_eq!(link_of(root, "body"), Some(target("body")));
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/body/lamp.env")).unwrap(),
        "poses"
    );
    assert_eq!(link_of(root, "records.json"), Some(target("records.json")));
}

#[test]
fn the_updaters_kept_names_and_their_folders_are_never_links() {
    let tmp = lamp();
    let root = tmp.path();
    for rel in KEPT {
        let rel = if rel == "update" { "update/feed" } else { rel };
        put(root, &format!("etc/lampOS/{rel}"), "old");
        put(root, &format!("etc/pai/{rel}"), "new");
    }
    put(root, "etc/pai/setup/display-name", "now");
    put(root, "etc/pai/skills/other.env", "now");
    forward(root);
    for rel in KEPT {
        let path = root.join(OLD).join(rel);
        let meta = fs::symlink_metadata(&path).unwrap();
        assert!(!meta.file_type().is_symlink(), "{rel} was linked");
    }
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/setup/auto-update-off")).unwrap(),
        "old"
    );
    // Folders holding a kept name stay folders; their other names are links.
    assert!(
        fs::symlink_metadata(root.join("etc/lampOS/setup"))
            .unwrap()
            .is_dir()
    );
    assert_eq!(
        link_of(root, "setup/display-name"),
        Some(target("setup/display-name"))
    );
    assert_eq!(
        link_of(root, "skills/other.env"),
        Some(target("skills/other.env"))
    );
}

#[test]
fn a_folder_holding_a_kept_name_is_made_not_linked_when_missing() {
    let tmp = lamp();
    let root = tmp.path();
    put(root, "etc/pai/setup/auto-update-off", "new");
    put(root, "etc/pai/setup/display-name", "now");
    forward(root);
    assert!(
        fs::symlink_metadata(root.join("etc/lampOS/setup"))
            .unwrap()
            .is_dir()
    );
    assert!(!root.join("etc/lampOS/setup/auto-update-off").exists());
    assert_eq!(
        link_of(root, "setup/display-name"),
        Some(target("setup/display-name"))
    );
}

#[test]
fn an_old_file_with_no_new_twin_or_not_the_same_kind_is_left() {
    let tmp = lamp();
    let root = tmp.path();
    put(root, "etc/lampOS/only-old.env", "kept");
    put(root, "etc/lampOS/kit", "a file");
    put(root, "etc/pai/kit/x", "a folder");
    fs::create_dir_all(root.join("etc/lampOS/elsewhere")).unwrap();
    std::os::unix::fs::symlink("/somewhere", root.join("etc/lampOS/theirs")).unwrap();
    put(root, "etc/pai/theirs", "new");
    let said = forward(root);
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/only-old.env")).unwrap(),
        "kept"
    );
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/kit")).unwrap(),
        "a file"
    );
    assert!(
        said.iter()
            .any(|l| l.contains("/kit and") && l.contains("not the same kind"))
    );
    assert_eq!(link_of(root, "theirs"), Some(PathBuf::from("/somewhere")));
    assert!(said.iter().any(|l| l.contains("did not make")));
}

#[test]
fn a_cut_between_the_link_and_its_rename_is_finished_by_the_next_round() {
    let tmp = lamp();
    let root = tmp.path();
    put(root, "etc/lampOS/expression/expression.json", "old");
    put(root, "etc/pai/expression/expression.json", "new");
    // As a cut leaves it: the link made beside the old file, not renamed.
    symlink(
        "/wrong",
        root.join("etc/lampOS/expression/.expression.json.pai-link"),
    )
    .unwrap();
    forward(root);
    assert_eq!(
        link_of(root, "expression/expression.json"),
        Some(target("expression/expression.json"))
    );
    assert!(
        !root
            .join("etc/lampOS/expression/.expression.json.pai-link")
            .exists()
    );
    assert_eq!(
        fs::read_to_string(root.join("etc/lampOS/expression/expression.json")).unwrap(),
        "new"
    );
}

#[test]
fn a_lamp_with_no_old_settings_root_or_no_new_one_is_left_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(forward(root).is_empty());
    put(root, "etc/lampOS/setup/display-name", "old");
    assert!(forward(root).is_empty());
    assert!(
        !fs::symlink_metadata(root.join("etc/lampOS/setup/display-name"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}
