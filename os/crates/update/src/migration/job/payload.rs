//! Fetch every signed program into a private directory before stopping writers.
//! Host staging checks the same bytes again at their final destinations.
use crate::{
    fetch::Channel,
    manifest, own,
    round::file_sha256,
    world::{Disk, Statvfs},
};
use std::{fs, os::unix::fs::OpenOptionsExt, path::Path};
use tempfile::TempDir;

pub(super) fn fetch(
    folder: &Path,
    build: &manifest::Manifest,
    channel: &mut dyn Channel,
    reserve: u64,
) -> Result<TempDir, String> {
    let files = build.files.iter().filter(|f| f.name != own::BINARY);
    let reserve = build
        .models
        .iter()
        .try_fold(reserve, |n, m| n.checked_add(m.bytes))
        .ok_or("model length overflow")?;
    let needed = files
        .clone()
        .try_fold(reserve, |n, f| n.checked_add(f.size)?.checked_add(f.size))
        .ok_or("program length overflow")?;
    if Statvfs.free(folder).map_err(|_| "cannot check space")? < needed {
        return Err("not enough space for programs and staging".into());
    }
    let dir = tempfile::Builder::new()
        .prefix(".gate-")
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(folder)
        .map_err(|_| "cannot create private program stage")?;
    for file in files {
        download(dir.path(), &build.files_url, file, channel)?;
    }
    Ok(dir)
}

fn download(
    dir: &Path,
    url: &str,
    file: &manifest::File,
    channel: &mut dyn Channel,
) -> Result<(), String> {
    if !manifest::is_binary_name(&file.name)
        || !(1..=manifest::MOST_FILE_BYTES).contains(&file.size)
    {
        return Err("invalid program name or size".into());
    }
    let path = dir.join(&file.name);
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| "cannot stage program")?;
    let n = channel
        .fetch(&format!("{url}{}", file.name), file.size, &mut out)
        .map_err(|_| "program download failed")?;
    if n != file.size
        || out.metadata().map_err(|_| "missing download")?.len() != n
        || file_sha256(&path).map_err(|_| "cannot verify program")? != file.sha256
    {
        return Err("download differs from signed manifest".into());
    }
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
    #[test]
    fn only_exact_signed_bytes_and_no_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = manifest::File {
            name: "pai-voice".into(),
            size: 3,
            sha256: manifest::sha256_hex(b"bin"),
        };
        download(dir.path(), "", &f, &mut Source).unwrap();
        assert!(download(dir.path(), "", &f, &mut Source).is_err());
        f.name = "pai-body".into();
        f.sha256 = manifest::sha256_hex(b"bad");
        assert!(download(dir.path(), "", &f, &mut Source).is_err());
        f.name = "../escape".into();
        assert!(download(dir.path(), "", &f, &mut Source).is_err());
    }
}
