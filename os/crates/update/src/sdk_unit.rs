//! Refresh only the admitted product SDK. The original recovery writer
//! keeps its exact sandbox and cannot write into the renamed product.
use crate::{sdk_tree, world::Systemd, writer_unit};
use std::path::Path;

pub(crate) const UNIT: &str = "pai-sdk-refresh.service";

pub(crate) const TEXT: &str = "[Unit]
Description=Refresh the installed product Python SDK
ConditionPathExists=/etc/systemd/system/pai.target
ConditionPathExists=!/etc/systemd/system/.lampos-rename-fence

[Service]
Type=oneshot
User=root
Group=root
ExecStart=/opt/lampOS/update/current/lamp-update sdk-refresh
TimeoutStartSec=120
NoNewPrivileges=yes
PrivateNetwork=yes
ProtectSystem=strict
ReadWritePaths=/usr/local/lib/pai /var/lib/lampos-update
ProtectHome=yes
PrivateTmp=yes
";

pub(crate) fn run(root: &Path, manager: &mut dyn Systemd) -> Result<(), String> {
    if !sdk_tree::admitted(root) {
        return Err("SDK waits for product admission".into());
    }
    if writer_unit::write_unit(root, UNIT, TEXT)? {
        manager.reload()?;
    }
    writer_unit::loaded_as(&manager.sdk_unit_properties()?, UNIT, "SDK unit")?;
    manager.start_sdk_unit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn a_waiting_product_keeps_its_sdk_and_a_fenced_switch_stages_a_separate_import() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let units = root.join(writer_unit::FOLDER);
        let original = root.join("usr/local/lib/lampos/sdk-python");
        fs::create_dir_all(&units).unwrap();
        fs::create_dir_all(&original).unwrap();
        fs::write(original.join("previous"), b"keep").unwrap();
        let target = units.join("lampos.target");
        fs::write(&target, "original").unwrap();
        assert!(!sdk_tree::standalone(root));
        assert!(!sdk_tree::admitted(root));
        let marker = units.join(".lampos-rename-fence");
        fs::write(&marker, "hold").unwrap();
        sdk_tree::stage_product(root).unwrap();
        fs::write(units.join("pai.target"), "renamed").unwrap();
        fs::remove_file(&target).unwrap();
        symlink("pai.target", &target).unwrap();
        assert!(!sdk_tree::admitted(root));
        fs::remove_file(marker).unwrap();
        assert!(sdk_tree::admitted(root));
        assert!(sdk_tree::present(root));
        assert_eq!(fs::read(original.join("previous")).unwrap(), b"keep");
        let path = root.join(sdk_tree::PRODUCT.trim_start_matches('/'));
        let status = std::process::Command::new("python3")
            .args(["-B","-S","-c","import lampos, pathlib, sys; assert pathlib.Path(lampos.__file__).resolve().is_relative_to(pathlib.Path(sys.argv[1]).resolve())"])
            .arg(&path).current_dir(root).env("PYTHONPATH", &path).status().unwrap();
        assert!(status.success());
        assert!(TEXT.contains("ProtectSystem=strict"));
        assert!(!writer_unit::TEXT.contains("/usr/local/lib/pai"));
    }

    #[test]
    fn a_redirected_parent_cannot_replace_the_legacy_sdk() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("usr/local/lib/lampos")).unwrap();
        symlink("lampos", root.join("usr/local/lib/pai")).unwrap();
        assert!(sdk_tree::stage_product(root).is_err());
        assert!(!root.join("usr/local/lib/lampos/sdk-python").exists());
    }
}
