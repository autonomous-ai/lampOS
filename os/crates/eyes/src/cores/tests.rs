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

/// Only the cores the thread may run on count: one fast core allowed is
/// kept; none allowed, or only one kind, leaves nothing to choose.
#[test]
fn only_the_cores_the_thread_may_run_on_are_chosen_from() {
    let root = sysfs(&a733());
    let cores = capacities(&root);
    assert_eq!(fastest(&cores, Some(&[0, 1, 7])), Some(vec![7]));
    assert_eq!(fastest(&cores, Some(&[0, 1, 2, 3, 4, 5])), None);
    assert_eq!(fastest(&cores, Some(&[6, 7])), None);
    assert_eq!(fastest(&cores, Some(&[])), None);
    std::fs::remove_dir_all(root).unwrap();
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
    assert_eq!(fastest(&cores, None), Some(vec![2]));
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
/// made-up board whose fast core is the first this thread may run on, so
/// the test narrows only its own fresh thread.
#[cfg(target_os = "linux")]
#[test]
fn a_thread_is_kept_on_its_fastest_core_and_says_so() {
    std::thread::spawn(|| {
        let mine = allowed().unwrap();
        let fast = mine[0];
        let board: Vec<Core> = mine
            .iter()
            .map(|&cpu| (cpu, Some(if cpu == fast { 1024 } else { 385 }), None, None))
            .chain((mine.len() == 1).then_some((fast + 1, Some(385), None, None)))
            .collect();
        let root = sysfs(&board);
        let said = keep_on_fastest(&root);
        assert_eq!(allowed().unwrap(), [fast]);
        assert!(
            said.starts_with(&format!(
                "runs on the fastest cores, {fast} (capacity 1024 against 385)"
            )),
            "{said}"
        );
        assert!(keep_on(&[usize::MAX]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
}
