//! Fetch every signed program into anonymous files before stopping writers.
//! Host staging checks the same bytes again at their final destinations.
use crate::{
    fetch::Channel,
    manifest,
    migration::host::programs::checked_file,
    own,
    world::{Disk, Statvfs},
};
use std::{collections::BTreeMap, fs::File, path::Path};

pub(super) fn fetch(
    folder: &Path,
    build: &manifest::Manifest,
    channel: &mut dyn Channel,
    reserve: u64,
) -> Result<BTreeMap<String, File>, String> {
    fetch_with(folder, build, channel, reserve, &Statvfs)
}

fn fetch_with(
    folder: &Path,
    build: &manifest::Manifest,
    channel: &mut dyn Channel,
    reserve: u64,
    disk: &dyn Disk,
) -> Result<BTreeMap<String, File>, String> {
    let files = build.files.iter().filter(|f| f.name != own::BINARY);
    // The destination has its own check after downloads and before staging.
    let needed = files
        .clone()
        .try_fold(reserve, |n, f| n.checked_add(f.size))
        .ok_or("program length overflow")?;
    if disk.free(folder).map_err(|_| "cannot check space")? < needed {
        return Err("not enough space for program downloads".into());
    }
    let mut payload = BTreeMap::new();
    for file in files {
        download(folder, &mut payload, &build.files_url, file, channel)?;
    }
    Ok(payload)
}

// The updater may die before the first job record. Never give the bytes
// a directory entry or scan unrelated .gate-* directories during recovery.
fn anonymous(folder: &Path) -> std::io::Result<File> {
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{Mode, OFlags, open};
        Ok(File::from(open(
            folder,
            OFlags::TMPFILE | OFlags::EXCL | OFlags::RDWR | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?))
    }
    #[cfg(not(target_os = "linux"))]
    tempfile::tempfile_in(folder)
}

fn download(
    folder: &Path,
    payload: &mut BTreeMap<String, File>,
    url: &str,
    file: &manifest::File,
    channel: &mut dyn Channel,
) -> Result<(), String> {
    if !manifest::is_binary_name(&file.name)
        || !(1..=manifest::MOST_FILE_BYTES).contains(&file.size)
        || payload.contains_key(&file.name)
    {
        return Err("invalid or duplicate program name or size".into());
    }
    use std::os::unix::fs::PermissionsExt;
    let mut out = anonymous(folder).map_err(|_| "cannot create anonymous program stage")?;
    out.set_permissions(std::fs::Permissions::from_mode(0o600))
        .map_err(|_| "cannot set anonymous program mode")?;
    let n = channel
        .fetch(&format!("{url}{}", file.name), file.size, &mut out)
        .map_err(|_| "program download failed")?;
    if n != file.size || checked_file(&out, file, None, None).is_err() {
        return Err("download differs from signed manifest".into());
    }
    payload.insert(file.name.clone(), out);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::Fetch;
    use std::io::Write;
    struct Source;
    impl Channel for Source {
        fn fetch(&mut self, _: &str, _: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
            out.write_all(b"bin").unwrap();
            Ok(3)
        }
    }
    // A subprocess exits without unwinding at each boundary. Give the
    // retry a budget for one copy, charging for every stranded directory entry.
    #[test]
    fn abandoned_download_does_not_consume_the_retry_budget() {
        use crate::migration::host::programs;
        use std::{fs, os::unix::fs::MetadataExt, process};
        const CUT: &str = "PAI_TEST_FETCH_CUT";
        const ROOT: &str = "PAI_TEST_FETCH_ROOT";
        struct Bytes(bool);
        impl Channel for Bytes {
            fn fetch(&mut self, url: &str, _: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
                let data = url.rsplit('/').next().unwrap().as_bytes();
                if self.0 {
                    out.write_all(&data[..1]).unwrap();
                    process::exit(73);
                }
                out.write_all(data).unwrap();
                Ok(data.len() as u64)
            }
        }
        struct Budget(u64);
        impl Disk for Budget {
            fn free(&self, dir: &Path) -> std::io::Result<u64> {
                let leaked = fs::read_dir(dir)?.any(|e| {
                    !matches!(
                        e.unwrap().file_name().to_str(),
                        Some(".gate-unrelated" | "migration-active.json")
                    )
                });
                Ok(if leaked { 0 } else { self.0 })
            }
        }
        let (_tmp, root, _, build) = programs::tests::fixture();
        let budget = Budget(
            build
                .files
                .iter()
                .filter(|f| f.name != own::BINARY)
                .map(|f| f.size)
                .sum(),
        );
        if let Ok(cut) = std::env::var(CUT) {
            let dir = std::path::PathBuf::from(std::env::var_os(ROOT).unwrap());
            let files = fetch_with(&dir, &build, &mut Bytes(cut == "mid"), 0, &budget).unwrap();
            assert!(files.values().all(|f| f.metadata().unwrap().nlink() == 0));
            if cut == "programs" {
                crate::records::write_whole(&dir.join("migration-active.json"), b"Programs", 0o600)
                    .unwrap();
            }
            process::exit(73);
        }
        let dir = root.join("downloads");
        fs::create_dir(&dir).unwrap();
        let other = dir.join(".gate-unrelated");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("sentinel"), b"original").unwrap();
        for cut in ["mid", "before", "programs"] {
            let status = process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "migration::job::payload::tests::abandoned_download_does_not_consume_the_retry_budget"])
                .env(CUT, cut).env(ROOT, &dir).status().unwrap();
            assert_eq!(status.code(), Some(73));
            assert_eq!(
                dir.join("migration-active.json").exists(),
                cut == "programs"
            );
            assert_eq!(fs::read(other.join("sentinel")).unwrap(), b"original");
            let files = fetch_with(&dir, &build, &mut Bytes(false), 0, &budget).unwrap();
            programs::stage_with_reserve(&root, &build, &files, 0).unwrap();
            programs::verify(&root, &build).unwrap();
            programs::restore(&root, &build).unwrap();
        }
    }

    #[test]
    fn only_exact_signed_bytes_and_no_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let mut payload = BTreeMap::new();
        let mut f = manifest::File {
            name: "pai-voice".into(),
            size: 3,
            sha256: manifest::sha256_hex(b"bin"),
        };
        download(dir.path(), &mut payload, "", &f, &mut Source).unwrap();
        assert!(download(dir.path(), &mut payload, "", &f, &mut Source).is_err());
        f.name = "pai-body".into();
        f.sha256 = manifest::sha256_hex(b"bad");
        assert!(download(dir.path(), &mut payload, "", &f, &mut Source).is_err());
        f.name = "../escape".into();
        assert!(download(dir.path(), &mut payload, "", &f, &mut Source).is_err());
    }
}
