use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A core's number, capacity, highest frequency and `online` value.
type Core = (usize, Option<u64>, Option<u64>, Option<u8>);

/// A made-up sysfs CPU folder, its own each call.
fn sysfs(cores: &[Core]) -> std::path::PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "pai-eyes-cores-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&root);
    for &(cpu, capacity, frequency, online) in cores {
        let dir = root.join(format!("cpu{cpu}"));
        std::fs::create_dir_all(dir.join("cpufreq")).unwrap();
        if let Some(capacity) = capacity {
            std::fs::write(dir.join("cpu_capacity"), format!("{capacity}\n")).unwrap();
        }
        if let Some(frequency) = frequency {
            std::fs::write(
                dir.join("cpufreq/cpuinfo_max_freq"),
                format!("{frequency}\n"),
            )
            .unwrap();
        }
        if let Some(online) = online {
            std::fs::write(dir.join("online"), format!("{online}\n")).unwrap();
        }
    }
    // Entries that are not cores.
    std::fs::create_dir_all(root.join("cpufreq")).unwrap();
    std::fs::create_dir_all(root.join("cpuidle")).unwrap();
    std::fs::write(root.join("online"), "0-7\n").unwrap();
    root
}

/// The A733 as lamp-9e5f reports it: six A55 at 385, two A76 at 1024.
fn a733() -> Vec<Core> {
    (0..8)
        .map(|cpu| (cpu, Some(if cpu >= 6 { 1024 } else { 385 }), None, None))
        .collect()
}

#[test]
fn the_a733_keeps_the_speech_on_cpu6_and_cpu7() {
    let root = sysfs(&a733());
    let cores = capacities(&root);
    assert_eq!(cores.len(), 8);
    assert_eq!(fastest(&cores, None), Some(vec![6, 7]));
    let all: Vec<usize> = (0..8).collect();
    assert_eq!(fastest(&cores, Some(&all)), Some(vec![6, 7]));
    std::fs::remove_dir_all(root).unwrap();
}

/// Only the cores the thread may run on count: both fast ones among more
/// are kept; one fast core alone is never a pin (it takes the next kind
/// too, here all of them); only one kind, or none, leaves nothing to choose.
#[test]
fn only_the_cores_the_thread_may_run_on_are_chosen_from() {
    let root = sysfs(&a733());
    let cores = capacities(&root);
    assert_eq!(fastest(&cores, Some(&[0, 1, 6, 7])), Some(vec![6, 7]));
    assert_eq!(fastest(&cores, Some(&[0, 1, 7])), None);
    assert_eq!(fastest(&cores, Some(&[0, 1, 2, 3, 4, 5])), None);
    assert_eq!(fastest(&cores, Some(&[6, 7])), None);
    assert_eq!(fastest(&cores, Some(&[])), None);
    std::fs::remove_dir_all(root).unwrap();
}

/// Binned cores of one kind, a little apart, are one kind; a board's one
/// prime core takes the next kind with it, never alone.
#[test]
fn cores_within_a_tenth_are_one_kind_and_a_pin_is_never_one_core() {
    // Two A76s binned 1024 and 1000, six A55s.
    let binned: Vec<(usize, u64)> = (0..8)
        .map(|cpu| (cpu, [385, 385, 385, 385, 385, 385, 1024, 1000][cpu]))
        .collect();
    assert_eq!(fastest(&binned, None), Some(vec![6, 7]));
    // A prime core, three big ones and four small ones.
    let three: Vec<(usize, u64)> = (0..8)
        .map(|cpu| (cpu, [400, 400, 400, 400, 900, 900, 900, 1024][cpu]))
        .collect();
    assert_eq!(fastest(&three, None), Some(vec![4, 5, 6, 7]));
    // The prime alone allowed with the small ones: nothing to choose.
    assert_eq!(fastest(&three, Some(&[0, 1, 7])), None);
}

#[test]
fn frequency_stands_in_for_a_missing_capacity_and_offline_cores_are_skipped() {
    let root = sysfs(&[
        (0, None, Some(1_794_000), None),
        (1, None, Some(1_794_000), Some(1)),
        (2, None, Some(2_002_000), Some(1)),
        (3, None, Some(2_002_000), Some(0)),
    ]);
    let cores = capacities(&root);
    assert_eq!(cores, [(0, 1_794_000), (1, 1_794_000), (2, 2_002_000)]);
    // One fast core alone is never a pin: it takes the next kind, all.
    assert_eq!(fastest(&cores, None), None);
    std::fs::remove_dir_all(root).unwrap();
}

/// Cores all alike, or none described: nothing is chosen, nothing touched,
/// and the line says the thread runs where the scheduler puts it.
#[test]
fn equal_or_unknown_cores_leave_the_thread_where_it_is() {
    assert_eq!(fastest(&[], None), None);
    assert_eq!(fastest(&[(0, 1024), (1, 1024)], None), None);
    let root = sysfs(&[(0, None, None, None), (1, None, None, None)]);
    assert!(capacities(&root).is_empty());
    std::thread::spawn(move || {
        let before = allowed();
        let said = keep_on_fastest(&root);
        assert!(
            said.starts_with("runs where the scheduler puts it"),
            "{said}"
        );
        assert_eq!(allowed(), before);
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
    assert!(capacities(Path::new("/nonexistent/cpu")).is_empty());
}

/// On Linux the thread is kept on the cores chosen and says so; here on a
/// made-up board whose two fast cores are the first two this thread may run
/// on, so the test narrows only its own fresh thread. A runner with fewer
/// than three cores has nothing to choose: the thread stays where it is.
#[cfg(target_os = "linux")]
#[test]
fn a_thread_is_kept_on_its_fastest_cores_and_says_so() {
    std::thread::spawn(|| {
        let mine = allowed().unwrap();
        let fast: Vec<usize> = mine.iter().copied().take(2).collect();
        let board: Vec<Core> = mine
            .iter()
            .map(|&cpu| {
                let capacity = if fast.contains(&cpu) { 1024 } else { 385 };
                (cpu, Some(capacity), None, None)
            })
            .collect();
        let root = sysfs(&board);
        let said = keep_on_fastest(&root);
        if mine.len() < 3 {
            assert!(
                said.starts_with("runs where the scheduler puts it"),
                "{said}"
            );
            assert_eq!(allowed().unwrap(), mine);
        } else {
            assert_eq!(allowed().unwrap(), fast);
            let list = fast
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let want = format!("runs on the fastest cores, {list} (capacity 1024 against 385)");
            assert_eq!(said, want);
        }
        assert!(keep_on(&[usize::MAX]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
}
