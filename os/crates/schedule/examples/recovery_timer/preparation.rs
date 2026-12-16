//! Fresh stage creation and its durable empty generation ledger.
use super::*;
use std::io::Write;

pub(super) fn run_locked(
    stage_path: &Path,
    generation: &str,
    _held: File,
) -> Result<(), Incomplete> {
    if !hex32(generation) {
        return Err(Incomplete::Input);
    }
    let parent = directory(stage_path.parent().ok_or(Incomplete::Storage)?, false)?;
    // An existing or partly prepared stage is retained, never initialized again.
    unix::mkdirat(
        &parent,
        stage_path.file_name().ok_or(Incomplete::Storage)?,
        Mode::from_bits_retain(0o700),
    )
    .map_err(|_| Incomplete::Storage)?;
    parent.sync_all().map_err(|_| Incomplete::Storage)?;
    let stage = directory(stage_path, true)?;
    let mut store = Store::open(&stage_path.join("intents")).map_err(|_| Incomplete::Storage)?;
    save(
        &mut store,
        &Ledger {
            version: 2,
            generation: generation.into(),
            records: Vec::new(),
        },
    )?;
    drop(store);
    // Generation is written last: creation first requires this exact file,
    // then an existing durable snapshot. Preparation makes no Schedule calls.
    let mut file: File = unix::openat(
        &stage,
        "generation",
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_bits_retain(0o600),
    )
    .map_err(|_| Incomplete::Storage)?
    .into();
    regular(&file, true)?;
    file.write_all(format!("{generation}\n").as_bytes())
        .map_err(|_| Incomplete::Storage)?;
    file.sync_all().map_err(|_| Incomplete::Storage)?;
    stage.sync_all().map_err(|_| Incomplete::Storage)
}

pub(crate) fn run(args: &[String]) -> Result<(), Incomplete> {
    let [generation] = args else {
        return Err(Incomplete::Input);
    };
    if !cfg!(target_os = "linux") || !rustix::process::geteuid().is_root() {
        return Err(Incomplete::Platform);
    }
    if !hex32(generation) {
        return Err(Incomplete::Input);
    }
    let held = restoration::shared_lock(Path::new(LOCK), &std::io::stdin())?;
    run_locked(Path::new(STAGE), generation, held)
}

pub(crate) fn output(result: Result<(), Incomplete>) -> (Value, i32) {
    match result {
        Ok(()) => (
            json!({"version":1,"state":3,"code":0,"revision":0,"id":0,"delivery":0,"due_unix_ms":0}),
            0,
        ),
        Err(error) => super::super::output(Err(error)),
    }
}

#[cfg(test)]
#[path = "preparation_tests.rs"]
mod tests;
