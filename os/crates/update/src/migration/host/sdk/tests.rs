use super::*;
use crate::migration::{
    fence::tests::Manager,
    host::{self, helpers::scratch, tests::stock},
};
use std::os::unix::fs::{MetadataExt, symlink};

#[test]
fn occupied_sdk_names_are_rejected_at_capture_and_again_before_the_fence() {
    let (tmp, state, build) = stock();
    let root = tmp.path();
    let live = path(root, PRODUCT, true).unwrap();
    let baseline = host::capture(root, &state).unwrap();
    let graph = baseline.graph(root, build.sequence).unwrap();
    let units = baseline.originals(root).unwrap();
    for dir in [
        &live,
        &live.with_extension("new"),
        &live.with_extension("old"),
    ] {
        fs::create_dir(dir).unwrap();
        let sentinel = dir.join("mine");
        fs::write(&sentinel, b"untouched").unwrap();
        assert!(host::capture(root, &state).is_err());
        assert_eq!(
            graph
                .prepare(&units, 0, &mut Manager::default())
                .unwrap_err(),
            BAD
        );
        assert!(Plan::stage(root).is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
        fs::remove_file(sentinel).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    symlink("missing", &live).unwrap();
    assert!(host::capture(root, &state).is_err());
}

#[test]
fn matching_sdk_survives_install_and_reversal_with_its_original_inodes() {
    let (tmp, state, build) = stock();
    let root = tmp.path();
    Plan::stage(root).unwrap();
    let live = path(root, PRODUCT, false).unwrap();
    let inodes = || [live.clone(), live.join(FILES[0].0)].map(|p| fs::metadata(p).unwrap().ino());
    let kept = inodes();
    let baseline = host::capture(root, &state).unwrap();
    assert_eq!(baseline.sdk, Some(Plan::Keep));
    Plan::stage(root).unwrap();
    baseline.restore(root, &build).unwrap();
    baseline.verify_restored(root).unwrap();
    assert_eq!(inodes(), kept);
    fs::create_dir(live.join("other")).unwrap();
    assert!(Plan::capture(root).is_err());
}

#[test]
fn undo_recovers_short_write_publish_and_reverse_cuts_then_retries_in_place() {
    let (tmp, state, build) = stock();
    let root = tmp.path();
    let live = path(root, PRODUCT, false).unwrap();
    let stage = live.with_extension("new");
    let baseline = host::capture(root, &state).unwrap();
    let receipt = serde_json::to_vec(&baseline).unwrap();
    let (name, data) = FILES[1];
    for cut in 0..=5 {
        if cut < 3 {
            let file = path(root, &format!("{PRODUCT}.new/{name}"), true).unwrap();
            records::write_whole(&stage.join(FILES[0].0), FILES[0].1, 0o644).unwrap();
            let len = [0, data.len() / 2, data.len()][cut];
            records::write_whole(&scratch(&file), &data[..len], 0o644).unwrap();
        } else {
            Plan::stage(root).unwrap();
            if cut >= 4 {
                publish(&live, &stage).unwrap();
            }
            if cut == 5 {
                fs::remove_file(stage.join(name)).unwrap();
            }
        }
        let job: host::Baseline = serde_json::from_slice(&receipt).unwrap();
        job.restore(root, &build).unwrap();
        job.restore(root, &build).unwrap();
        job.verify_restored(root).unwrap();
        assert!(!live.parent().unwrap().exists());
        let retry = host::capture(root, &state).unwrap();
        Plan::stage(root).unwrap();
        retry.restore(root, &build).unwrap();
        assert!(!live.parent().unwrap().exists());
    }
}

#[test]
fn withdrawal_preserves_changed_files_and_an_existing_parent() {
    let (tmp, _, _) = stock();
    let root = tmp.path();
    let live = path(root, PRODUCT, true).unwrap();
    let plan = Plan::capture(root).unwrap();
    Plan::stage(root).unwrap();
    let (name, bytes) = FILES[0];
    let file = live.join(name);
    fs::write(&file, b"foreign").unwrap();
    assert!(plan.restore(root).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"foreign");
    fs::write(file, bytes).unwrap();
    plan.restore(root).unwrap();
    assert!(live.parent().unwrap().is_dir());
}

#[test]
fn reversing_the_graph_before_settings_withdraws_the_published_sdk() {
    let (tmp, state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let mut manager = Manager::default();
    let baseline = host::capture(&root, &state).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    let mut parents = host::Parents::capture(&root).unwrap();
    parents.record_units(&root, &graph).unwrap();
    parents.create(&root).unwrap();
    graph
        .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
        .unwrap();
    let live = path(&root, PRODUCT, false).unwrap();
    assert!(live.is_dir());
    graph.finish(false, &mut manager).unwrap();
    assert!(!live.parent().unwrap().exists());
    baseline.verify_restored(&root).unwrap();
}
