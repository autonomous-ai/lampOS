//! The local robot identity belongs to the machine, not the update channel.
use super::{Install, sync_parent, write_whole};
use crate::regular_file;
use lamp_robot_file::{PARTS_DIR, Part, ROBOT_PATH, RobotFile};
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::Path,
};

const LAMP: &[u8] = include_bytes!("../../../../deploy/robots/lamp/robot.toml");
const MAX_ROBOT: u64 = 64 * 1024;

pub(super) struct Profile {
    bytes: Vec<u8>,
    robot: RobotFile,
}

impl Profile {
    /// Read under the install lock, before touching any product files.
    pub(super) fn load(config: &Install, source: Option<&Path>) -> Result<Self, String> {
        let installed = config.on(ROBOT_PATH);
        for dir in [config.on("/etc/lampOS"), config.on(PARTS_DIR)] {
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => (),
                Ok(_) => return Err(format!("{}: expected a directory", dir.display())),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(format!("{}: {e}", dir.display())),
            }
        }
        let path = source.unwrap_or(&installed);
        let bytes = match regular_file::read(path, MAX_ROBOT) {
            Ok(bytes) => bytes,
            Err(e) if source.is_none() && e.kind() == io::ErrorKind::NotFound => LAMP.to_vec(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let text = std::str::from_utf8(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let robot = RobotFile::parse(text).map_err(|e| format!("{}: {e}", path.display()))?;
        if source.is_some() {
            if path.file_name() != Some("robot.toml".as_ref()) {
                return Err("--robot expects robots/<id>/robot.toml".into());
            }
            robot.check_folder(path.parent().unwrap_or(Path::new(".")))?;
        }
        Ok(Self { bytes, robot })
    }

    pub(super) fn place(&self, config: &Install, changed: &mut Vec<String>) -> Result<(), String> {
        let dir = config.on(PARTS_DIR);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(&dir)
            .map_err(|e| format!("{PARTS_DIR}: {e}"))?;
        let meta = dir.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_dir() || meta.uid() != rustix::process::geteuid().as_raw() {
            return Err(format!(
                "{PARTS_DIR}: expected an installer-owned directory"
            ));
        }
        if meta.mode() & 0o7777 != 0o755 {
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
            changed.push(format!("made {PARTS_DIR} 755"));
        }
        // Remove obsolete hardware first. Never sweep unrelated files.
        for part in Part::ALL {
            if !self.robot.has(part) {
                remove(config, &format!("{PARTS_DIR}/{}", part.as_str()), changed)?;
            }
        }
        place(config, ROBOT_PATH, &self.bytes, 0o644, changed)?;
        for part in self.robot.parts() {
            place(
                config,
                &format!("{PARTS_DIR}/{}", part.as_str()),
                &[],
                0o644,
                changed,
            )?;
        }
        Ok(())
    }
}

fn remove(config: &Install, path: &str, changed: &mut Vec<String>) -> Result<(), String> {
    let file = config.on(path);
    match fs::remove_file(&file) {
        Ok(()) => {
            sync_parent(&file).map_err(|e| format!("{path}: {e}"))?;
            changed.push(format!("removed {path}"));
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{path}: {e}")),
    }
}

// Replacing rather than chmod'ing also repairs owner and hard-link drift.
fn place(
    config: &Install,
    path: &str,
    bytes: &[u8],
    mode: u32,
    changed: &mut Vec<String>,
) -> Result<(), String> {
    let file = config.on(path);
    if let Ok(meta) = file.symlink_metadata()
        && meta.is_file()
        && meta.nlink() == 1
        && meta.uid() == rustix::process::geteuid().as_raw()
        && meta.mode() & 0o7777 == mode
        && regular_file::read(&file, bytes.len() as u64).is_ok_and(|now| now == bytes)
    {
        return Ok(());
    }
    write_whole(&file, bytes, mode).map_err(|e| format!("{path}: {e}"))?;
    changed.push(format!("wrote {path}"));
    Ok(())
}
