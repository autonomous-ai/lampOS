//! The board's fastest cores, and keeping the eyes' speech thread on them
//! (`own_speech`; the owner's yes, 18 Dec). The lamp's Allwinner A733 has
//! two Cortex-A76 cores (cpu6, cpu7) and six Cortex-A55 cores, and the
//! speech detector's Silero ran a window in 1.71 ms on the second kind and
//! 0.59 on the first (lamp-9e5f, 18 Dec, `silero_bench` under tract): with a
//! face at the desk it took 7.6 points of a core, nearly all on the small
//! cores. Linux gives each core a relative `cpu_capacity` (1024 for the
//! fastest); the cores with the largest value are the fast ones. When every
//! core reports the same capacity, or none reports one, there is nothing to
//! choose and the thread runs where the scheduler puts it. The reading of
//! the cores is pai-turn-end's own (`pai_turn_end::cores`, the endpoint
//! worker's), kept here so the eyes do not take on that crate.
use std::path::Path;

/// Where Linux describes the cores.
pub const CPU_DIR: &str = "/sys/devices/system/cpu";

/// Each online core's number and its capacity, from a sysfs CPU directory
/// (normally [`CPU_DIR`]). Falls back to the highest frequency a core can
/// run at when the kernel reports no capacity.
pub fn capacities(cpu_dir: &Path) -> Vec<(usize, u64)> {
    let Ok(entries) = std::fs::read_dir(cpu_dir) else {
        return Vec::new();
    };
    let read = |path: std::path::PathBuf| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
    };
    let mut cores = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let cpu = name.to_str()?.strip_prefix("cpu")?.parse::<usize>().ok()?;
            let path = entry.path();
            // cpu0 often has no `online` file; a 0 in it means offline.
            if read(path.join("online")) == Some(0) {
                return None;
            }
            read(path.join("cpu_capacity"))
                .or_else(|| read(path.join("cpufreq/cpuinfo_max_freq")))
                .map(|capacity| (cpu, capacity))
        })
        .collect::<Vec<_>>();
    cores.sort_unstable();
    cores
}

/// How far under the fastest a core may be and still count as fast, in
/// tenths: binned cores of one kind report capacities a little apart.
const FAST_TENTHS: u64 = 9;

/// The fast cores among those the thread may run on (`allowed`, all when
/// unknown): those within a tenth of the largest capacity, and never fewer
/// than two (a board with one core faster than the rest, as a prime core
/// on a three-kind board, takes the next kind too, so the thread never
/// waits on a single core); `None` when they would be all of them or none
/// (nothing to choose).
pub fn fastest(cores: &[(usize, u64)], allowed: Option<&[usize]>) -> Option<Vec<usize>> {
    let mut usable: Vec<(usize, u64)> = cores
        .iter()
        .copied()
        .filter(|(cpu, _)| allowed.is_none_or(|allowed| allowed.contains(cpu)))
        .collect();
    // Fastest first; among equals, the lower number first.
    usable.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top = usable.first()?.1;
    let mut bar = top.saturating_mul(FAST_TENTHS) / 10;
    let within = |bar: u64| {
        usable
            .iter()
            .filter(|&&(_, capacity)| capacity >= bar)
            .count()
    };
    if within(bar) < 2 {
        // The next kind's capacity: the largest under the bar.
        if let Some(&(_, next)) = usable.iter().find(|&&(_, capacity)| capacity < bar) {
            bar = next.saturating_mul(FAST_TENTHS) / 10;
        }
    }
    let mut fast: Vec<usize> = usable
        .iter()
        .filter(|&&(_, capacity)| capacity >= bar)
        .map(|&(cpu, _)| cpu)
        .collect();
    fast.sort_unstable();
    (fast.len() < usable.len()).then_some(fast)
}

/// Keeps the calling thread, and every thread it starts afterwards, on
/// `cpus`. Linux only; elsewhere it does nothing.
#[cfg(target_os = "linux")]
pub fn keep_on(cpus: &[usize]) -> Result<(), String> {
    use rustix::thread::{CpuSet, sched_setaffinity};
    let mut set = CpuSet::new();
    for &cpu in cpus {
        if cpu >= CpuSet::MAX_CPU {
            return Err(format!("core {cpu} is out of range"));
        }
        set.set(cpu);
    }
    sched_setaffinity(None, &set).map_err(|error| format!("core affinity: {error}"))
}

#[cfg(not(target_os = "linux"))]
pub fn keep_on(_cpus: &[usize]) -> Result<(), String> {
    Ok(())
}

/// The cores the calling thread may run on, as Linux reports them.
#[cfg(target_os = "linux")]
pub fn allowed() -> Option<Vec<usize>> {
    use rustix::thread::{CpuSet, sched_getaffinity};
    let set = sched_getaffinity(None).ok()?;
    Some(
        (0..CpuSet::MAX_CPU)
            .filter(|&cpu| set.is_set(cpu))
            .collect(),
    )
}

#[cfg(not(target_os = "linux"))]
pub fn allowed() -> Option<Vec<usize>> {
    None
}

/// Keeps the calling thread on the fastest cores it may run on
/// ([`fastest`]), and says what it did, for the journal: the cores and
/// their capacity against the slowest it may run on, or why it runs where
/// the scheduler puts it (no core's capacity known, its cores alike, or
/// the call refused: never a reason to stop). Once, at the thread's start,
/// from the cores online then: one offline at the start is never chosen. A
/// chosen core taken offline later stays in the thread's cores and is used
/// again when it comes back; if every chosen core goes offline, Linux
/// widens the thread's cores to all, and the pin is gone until the eyes
/// restart.
pub fn keep_on_fastest(cpu_dir: &Path) -> String {
    let cores = capacities(cpu_dir);
    if cores.is_empty() {
        return "runs where the scheduler puts it: no core's capacity is known".to_owned();
    }
    let allowed = allowed();
    let Some(chosen) = fastest(&cores, allowed.as_deref()) else {
        return "runs where the scheduler puts it: the cores it may run on are alike".to_owned();
    };
    let list = chosen
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let usable = |cpu: &usize| allowed.as_ref().is_none_or(|allowed| allowed.contains(cpu));
    let capacity = |cpu: usize| cores.iter().find(|(c, _)| *c == cpu).map_or(0, |(_, v)| *v);
    let least = cores
        .iter()
        .filter(|(cpu, _)| usable(cpu))
        .map(|&(_, v)| v)
        .min()
        .unwrap_or(0);
    match keep_on(&chosen) {
        Ok(()) => format!(
            "runs on the fastest cores, {list} (capacity {} against {least})",
            chosen.iter().map(|&cpu| capacity(cpu)).max().unwrap_or(0)
        ),
        Err(error) => format!(
            "could not be kept on the fastest cores, {list} ({error}): runs where the scheduler puts it"
        ),
    }
}

#[cfg(test)]
mod tests;
