//! The virtual lamp's own reach map: the V1 lamp's map (lamp-4ace's CAD and masses, the same one lamp-75c9's per-lamp file
//! carries) with this body's `unit` and `frame`, written into the run's folder at each start of lamp-body, so that its holds
//! and looks are held where a real V1 lamp's would be and the app's reach (`LAMP_BODY_APP_REACH`) is taken as on a real lamp.
//! A per-lamp file is the same map with the lamp's counts minus `frame.offset` as the map's (tools/reach README, `query.py
//! --export --unit --folded --head-home`); this module does what that export does for the virtual lamp's counts.

use crate::servo::Counts;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

/// The unit lamp-sim starts lamp-body as (`--unit-id`): the only lamp the file names.
pub const UNIT: &str = "lamp-sim";

/// The file's name in the run's folder, given to lamp-body as `LAMP_BODY_REACH_MAP_FILE`.
pub const FILE: &str = "reach-map.json";

/// The map, version 2 (its `turn` tables too), as the try-it page ships it.
const MAP: &str = include_str!("../../../sdk/js/examples/twin/reach-map-4ace-v2.json");

/// lamp-4ace's counts the map is judged in: its folded shoulder and elbow and its head's home pitch (the same `frame.map`
/// lamp-75c9's file has).
pub const MAP_FRAME: [f64; 3] = [2048.0, 2047.0, 1772.0];

/// The per-lamp file for a body with these counts: the map, `unit` [`UNIT`], and `frame` from its folded arm and home pitch.
pub fn map_for(counts: &Counts) -> String {
    let mut map: serde_json::Value =
        serde_json::from_str(MAP).expect("the shipped reach map is JSON");
    let lamp = [
        f64::from(counts.folded_arm[0]),
        f64::from(counts.folded_arm[1]),
        f64::from(counts.home[0]),
    ];
    let pose = |[shoulder, elbow, pitch]: [f64; 3]| serde_json::json!({ "shoulder": shoulder, "elbow": elbow, "pitch": pitch });
    map["unit"] = serde_json::json!(UNIT);
    map["frame"] = serde_json::json!({
        "unit": UNIT,
        "map": pose(MAP_FRAME),
        "lamp": pose(lamp),
        "offset": pose([lamp[0] - MAP_FRAME[0], lamp[1] - MAP_FRAME[1], lamp[2] - MAP_FRAME[2]]),
    });
    map["label"] = serde_json::json!(format!(
        "{} | per-lamp file for {UNIT} (frame only; CAD and masses are lamp-4ace/V1), written by lamp-sim",
        map["label"].as_str().unwrap_or("V1")
    ));
    map.to_string()
}

/// Writes [`map_for`] to `dir`/[`FILE`], replacing one there: this user's, read only for everyone else (lamp-body takes only
/// a map no one else can write, `reach_map::read_trusted`).
pub fn write_map(dir: &Path, counts: &Counts) -> std::io::Result<PathBuf> {
    let path = dir.join(FILE);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&path)?;
    file.write_all(map_for(counts).as_bytes())?;
    // The mode a umask may have narrowed, never widened: set it whole.
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o644))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servo::{FC4B, L75C9};

    /// The frame is the body's counts minus lamp-4ace's: on 75c9's counts, the offset lamp-75c9's own file has for the arm and
    /// its pitch (its home pitch 1791 against the map's 1772).
    #[test]
    fn the_map_names_this_lamp_and_its_frame_is_this_bodys_counts() {
        let map: serde_json::Value = serde_json::from_str(&map_for(&L75C9)).unwrap();
        assert_eq!(map["unit"], UNIT);
        assert_eq!(map["frame"]["offset"]["shoulder"], 28.0);
        assert_eq!(map["frame"]["offset"]["elbow"], -2.0);
        assert_eq!(map["frame"]["offset"]["pitch"], 19.0);
        let fc4b: serde_json::Value = serde_json::from_str(&map_for(&FC4B)).unwrap();
        assert_eq!(
            fc4b["frame"]["lamp"]["shoulder"],
            f64::from(FC4B.folded_arm[0])
        );
        assert_eq!(fc4b["frame"]["lamp"]["pitch"], f64::from(FC4B.home[0]));
        // The map itself is the shipped one, whole.
        let shipped: serde_json::Value = serde_json::from_str(MAP).unwrap();
        assert_eq!(fc4b["safe_pitch_runs"], shipped["safe_pitch_runs"]);
        assert_eq!(fc4b["axes"], shipped["axes"]);
    }

    /// Written as lamp-body will take it: a regular file, this user's, no one else may write it; and a second start replaces
    /// the first.
    #[test]
    fn the_file_is_this_users_and_read_only_for_others() {
        use std::os::unix::fs::MetadataExt as _;
        let dir = std::env::temp_dir().join(format!("lamp-sim-reach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = write_map(&dir, &FC4B).unwrap();
        let path_again = write_map(&dir, &L75C9).unwrap();
        assert_eq!(path, path_again);
        let meta = std::fs::symlink_metadata(&path).unwrap();
        assert!(meta.is_file());
        assert_eq!(meta.uid(), rustix::process::geteuid().as_raw());
        assert_eq!(meta.mode() & 0o022, 0);
        let map: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(map["frame"]["offset"]["pitch"], 19.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
