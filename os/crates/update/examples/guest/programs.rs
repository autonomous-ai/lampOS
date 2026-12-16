//! Offline first install in a fenced, disposable guest. The caller authenticates
//! the manifest and running updater. Never stage or relink the recovery chain.
use pai_update::{
    install,
    manifest::{self, Manifest},
    own, rollout, unit,
};
use ring::digest;
use rustix::fs::{self as at, AtFlags, FileType, Mode, OFlags};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path},
};

struct Part<'a> {
    name: String,
    files: Vec<&'a manifest::File>,
}

fn plan(build: &Manifest) -> Result<Vec<Part<'_>>, String> {
    rollout::check_policy(build)?;
    let mut signed = BTreeMap::new();
    for file in &build.files {
        if !manifest::is_binary_name(&file.name)
            || file.sha256.len() != 64
            || !manifest::is_lower_hex(&file.sha256)
            || !(1..=manifest::MOST_FILE_BYTES).contains(&file.size)
            || signed.insert(file.name.as_str(), file).is_some()
        {
            return Err("invalid or duplicate signed program".into());
        }
    }
    let required = |name: &str| {
        signed
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing signed program {name}"))
    };
    let mut result = Vec::new();
    for part in install::parts() {
        if part.binary == own::BINARY {
            continue;
        }
        let name = part
            .binary
            .strip_prefix("pai-")
            .ok_or("unexpected product program")?;
        if !manifest::is_token(name)
            || name == "update"
            || part.folder != format!("{}{name}/", unit::RENAMED)
        {
            return Err("unexpected product destination".into());
        }
        let mut files = vec![required(&part.binary)?];
        for &(owner, extras) in install::BESIDE {
            if owner == part.binary {
                for extra in extras {
                    files.push(required(extra)?);
                }
            }
        }
        for &(owner, extras) in install::BESIDE_IF_CARRIED {
            if owner == part.binary {
                files.extend(
                    extras
                        .iter()
                        .filter_map(|&extra| signed.get(extra).copied()),
                );
            }
        }
        result.push(Part {
            name: name.to_owned(),
            files,
        });
    }
    Ok(result)
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

// Anchor every lookup to an open directory, including the payload path.
fn directory(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(at::openat(
        parent,
        name,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

fn anchor(path: &Path) -> io::Result<File> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid("expected an absolute guest path"));
    }
    let mut dir = File::open("/")?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid("invalid guest path"));
        };
        dir = directory(&dir, name)?;
    }
    Ok(dir)
}

fn destination(parent: &File, name: &str, create: bool) -> io::Result<File> {
    let dir = match directory(parent, name.as_ref()) {
        Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
            at::mkdirat(parent, name, Mode::RWXU)?;
            let dir = directory(parent, name.as_ref())?;
            dir.set_permissions(Permissions::from_mode(0o755))?;
            dir.sync_all()?;
            parent.sync_all()?;
            dir
        }
        other => other?,
    };
    let meta = dir.metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o022 != 0 {
        return Err(invalid("unsafe program directory"));
    }
    Ok(dir)
}

// Copy and hash the same bounded stream. Re-open independently for the
// installed proof, including mode and hard-link checks on the destination.
fn checked(
    dir: &File,
    file: &manifest::File,
    mut out: Option<&mut File>,
    mode: u32,
) -> io::Result<()> {
    let name = file.name.as_str();
    let stat = at::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(invalid("expected a regular program"));
    }
    let input = File::from(at::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let meta = input.metadata()?;
    if !meta.is_file()
        || meta.len() != file.size
        || (out.is_none()
            && (meta.nlink() != 1
                || meta.uid() != rustix::process::geteuid().as_raw()
                || meta.mode() & 0o7777 != mode))
    {
        return Err(invalid("unexpected program metadata"));
    }
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut stream = input.take(file.size + 1);
    let mut buffer = [0; 32768];
    let mut total = 0;
    loop {
        let n = stream.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&buffer[..n]);
        if let Some(writer) = out.as_mut() {
            writer.write_all(&buffer[..n])?;
        }
    }
    if total != file.size || manifest::hex(hash.finish().as_ref()) != file.sha256 {
        return Err(invalid("program differs from signed manifest"));
    }
    Ok(())
}

// Model payloads are not in the offline binary bundle. Reuse only bytes
// present on the original guest and pinned by the product catalog. Never
// follow a link except by opening the expected store entry independently.
fn eye_model(root: &Path, file: &manifest::File, stage: bool) -> io::Result<()> {
    let old = anchor(&root.join("opt/lampOS/eyes/models"))?;
    let old_name = file.name.as_str();
    let stat = at::statat(&old, old_name, AtFlags::SYMLINK_NOFOLLOW)?;
    let (input, src) = if FileType::from_raw_mode(stat.st_mode) == FileType::Symlink {
        let link = at::readlinkat(&old, old_name, Vec::new())?;
        if link.as_bytes() != format!("../../models/{}", file.sha256).as_bytes() {
            return Err(invalid("unknown legacy model link"));
        }
        let mut src = file.clone();
        src.name.clone_from(&file.sha256);
        (anchor(&root.join("opt/lampOS/models"))?, src)
    } else {
        (old, file.clone())
    };
    let dir = destination(&anchor(&root.join("opt/pai/eyes"))?, "models", stage)?;
    if stage {
        let mut copy = File::from(at::openat(
            &dir,
            old_name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?);
        checked(&input, &src, Some(&mut copy), 0o644)?;
        copy.set_permissions(Permissions::from_mode(0o644))?;
        copy.sync_all()?;
        dir.sync_all()?;
    }
    checked(&dir, file, None, 0o644)
}

pub fn eyes(root: &Path, build: &Manifest, stage: bool) -> Result<(), String> {
    for model in install::models()? {
        let Some(name) = model.path.strip_prefix("/opt/pai/eyes/models/") else {
            continue;
        };
        if !manifest::is_model_path(&model.path)
            || name.contains('/')
            || build.models.iter().any(|m| {
                m.path == model.path && (m.sha256 != model.sha256 || m.bytes != model.bytes)
            })
        {
            return Err("unverified guest eye model".into());
        }
        let file = manifest::File {
            name: name.into(),
            size: model.bytes,
            sha256: model.sha256,
        };
        match eye_model(root, &file, stage) {
            Ok(()) => (),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && !name.starts_with("face_")
                    && root
                        .join("opt/lampOS/eyes/models")
                        .join(name)
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound) =>
            {
                ()
            }
            Err(e) => return Err(format!("eye model {name}: {e}")),
        }
    }
    Ok(())
}

fn run(root: &Path, build: &Manifest, source: Option<&Path>) -> Result<(), String> {
    let parts = plan(build)?;
    let prepare = || -> io::Result<_> {
        let payload = source.map(anchor).transpose()?;
        let opt = destination(&anchor(root)?, "opt", payload.is_some())?;
        let base = destination(&opt, "pai", payload.is_some())?;
        Ok((payload, base))
    };
    let (payload, base) = prepare().map_err(|e| format!("guest program roots: {e}"))?;
    let mut links = Vec::new();
    for part in &parts {
        let hash = part.files[0].sha256.as_str();
        let mut process = || -> io::Result<()> {
            let parent = destination(&base, &part.name, payload.is_some())?;
            if payload.is_some() {
                match at::statat(&parent, unit::CURRENT, AtFlags::SYMLINK_NOFOLLOW) {
                    Err(rustix::io::Errno::NOENT) => (),
                    _ => return Err(invalid("current already present or unreadable")),
                }
                // A fresh guest has no staged build. Never reuse a tree left
                // by a previous attempt or replace a file under it.
                at::mkdirat(&parent, hash, Mode::RWXU)?;
            } else if at::readlinkat(&parent, unit::CURRENT, Vec::new())?.as_bytes()
                != hash.as_bytes()
            {
                return Err(invalid("current does not name the signed program"));
            }
            let folder = destination(&parent, hash, false)?;
            for file in &part.files {
                if let Some(input) = &payload {
                    let mut output = File::from(at::openat(
                        &folder,
                        file.name.as_str(),
                        OFlags::WRONLY
                            | OFlags::CREATE
                            | OFlags::EXCL
                            | OFlags::NOFOLLOW
                            | OFlags::CLOEXEC,
                        Mode::RUSR | Mode::WUSR,
                    )?);
                    checked(input, file, Some(&mut output), 0o755)?;
                    output.set_permissions(Permissions::from_mode(0o755))?;
                    output.sync_all()?;
                }
                checked(&folder, file, None, 0o755)?;
            }
            // An unsigned optional helper must not be discoverable beside
            // a verified program. All expected names were opened above.
            let mut entries = 0;
            for entry in at::Dir::read_from(&folder)? {
                let entry = entry?;
                let name = entry.file_name().to_bytes();
                if name != b"." && name != b".." {
                    entries += 1;
                }
            }
            if entries != part.files.len() {
                return Err(invalid("unexpected files in signed program directory"));
            }
            if payload.is_some() {
                folder.set_permissions(Permissions::from_mode(0o755))?;
                folder.sync_all()?;
                parent.sync_all()?;
                links.push((parent, hash));
            } else if folder.metadata()?.mode() & 0o7777 != 0o755 {
                return Err(invalid("unexpected installed directory permissions"));
            }
            Ok(())
        };
        process().map_err(|e| format!("guest program {}: {e}", part.name))?;
    }
    for (parent, hash) in links {
        at::symlinkat(hash, &parent, unit::CURRENT).map_err(|e| format!("publish current: {e}"))?;
        parent
            .sync_all()
            .map_err(|e| format!("sync current: {e}"))?;
    }
    Ok(())
}

/// `files` is the directory containing the manifest's binary names directly.
pub fn stage(root: &Path, build: &Manifest, files: &Path) -> Result<(), String> {
    run(root, build, Some(files))
}

pub fn verify(root: &Path, build: &Manifest) -> Result<(), String> {
    run(root, build, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, Manifest) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let files = root.join("files");
        fs::create_dir(&files).unwrap();
        let mut names: Vec<_> = install::parts()
            .into_iter()
            .map(|part| part.binary)
            .collect();
        for (_, extras) in install::BESIDE.iter().chain(install::BESIDE_IF_CARRIED) {
            names.extend(extras.iter().map(|name| (*name).to_owned()));
        }
        let build = Manifest {
            schema: manifest::SCHEMA,
            channel: "test".into(),
            sequence: 17,
            commit: "1".repeat(40),
            files_url: "file:///fixtures/".into(),
            files: names
                .into_iter()
                .map(|name| {
                    if name != own::BINARY {
                        fs::write(files.join(&name), &name).unwrap();
                    }
                    manifest::File {
                        sha256: manifest::sha256_hex(name.as_bytes()),
                        size: name.len() as u64,
                        name,
                    }
                })
                .collect(),
            units: vec![],
            min_updater: Some(rollout::LEVEL),
            rollout_bps: Some(rollout::FIRST_WAVE),
            models: vec![],
            settings: vec![],
            image: vec![],
            reset_plan: None,
        };
        (tmp, root, files, build)
    }

    #[test]
    fn eye_models_are_independent_verified_copies_of_pinned_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let old = root.join("opt/lampOS/eyes/models");
        let store = root.join("opt/lampOS/models");
        for path in [&old, &store, &root.join("opt/pai/eyes")] {
            fs::create_dir_all(path).unwrap()
        }
        let mut f = manifest::File {
            name: "face.onnx".into(),
            sha256: manifest::sha256_hex(b"good"),
            size: 4,
        };
        fs::write(old.join(&f.name), "good").unwrap();
        eye_model(&root, &f, true).unwrap();
        eye_model(&root, &f, false).unwrap();
        assert!(eye_model(&root, &f, true).is_err());
        fs::write(root.join("opt/pai/eyes/models/face.onnx"), "evil").unwrap();
        assert!(eye_model(&root, &f, false).is_err());
        assert_eq!(fs::read(old.join(&f.name)).unwrap(), b"good");
        f.name = "mesh.onnx".into();
        fs::write(store.join(&f.sha256), "good").unwrap();
        symlink(format!("../../models/{}", f.sha256), old.join(&f.name)).unwrap();
        eye_model(&root, &f, true).unwrap();
        f.name = "other.onnx".into();
        symlink("face.onnx", old.join(&f.name)).unwrap();
        assert!(eye_model(&root, &f, true).is_err());
        f.name = "bad.onnx".into();
        fs::write(old.join(&f.name), "evil").unwrap();
        assert!(eye_model(&root, &f, true).is_err());
    }

    #[test]
    fn guest_stages_product_and_companions_but_never_the_updater() {
        let (_tmp, root, files, build) = fixture();
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        for (owner, name) in [
            ("body", "pai-body-measure"),
            ("body", "pai-body-mood"),
            ("voice", "pai-turn-end"),
            ("voice", "pai-same-voice"),
        ] {
            assert_eq!(
                fs::read(root.join(format!("opt/pai/{owner}/current/{name}"))).unwrap(),
                name.as_bytes()
            );
        }
        assert!(!root.join("opt/lampOS").exists());
        assert!(!root.join("opt/pai/update").exists());
        assert!(stage(&root, &build, &files).is_err());
        verify(&root, &build).unwrap();
    }

    #[test]
    fn guest_rejects_unsafe_names_duplicates_and_missing_required_workers() {
        let (_tmp, root, files, mut build) = fixture();
        let mut extra = build.files[0].clone();
        build.files.push(extra.clone());
        assert!(stage(&root, &build, &files).is_err());
        build.files.pop();
        extra.name = "pai-../escape".into();
        build.files.push(extra);
        assert!(stage(&root, &build, &files).is_err());
        build.files.pop();
        build.files.retain(|f| f.name != "pai-turn-end");
        assert!(stage(&root, &build, &files).is_err());
        assert!(!root.join("opt").exists());
    }

    #[test]
    fn guest_rejects_substituted_bytes_and_redirects_before_any_link() {
        for fault in [
            "bad digest",
            "bad size",
            "leaf link",
            "source redirect",
            "destination redirect",
            "existing current",
        ] {
            let (_tmp, root, files, build) = fixture();
            let worker = files.join("pai-turn-end");
            let current = root.join("opt/pai/voice/current");
            match fault {
                "bad digest" => fs::write(&worker, b"pai-turn-enX").unwrap(),
                "bad size" => fs::write(&worker, b"bad").unwrap(),
                "leaf link" => {
                    fs::rename(&worker, files.join("real")).unwrap();
                    symlink("real", &worker).unwrap();
                }
                "source redirect" => {
                    fs::rename(&files, root.join("real")).unwrap();
                    symlink("real", &files).unwrap();
                }
                "destination redirect" => symlink(&files, root.join("opt")).unwrap(),
                "existing current" => {
                    fs::create_dir_all(current.parent().unwrap()).unwrap();
                    symlink("untouched", &current).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(stage(&root, &build, &files).is_err(), "{fault}");
            if fault == "existing current" {
                assert_eq!(fs::read_link(current).unwrap(), Path::new("untouched"));
            } else {
                assert!(!current.is_symlink());
            }
            assert!(!root.join("opt/pai/body/current").is_symlink());
        }
    }

    #[test]
    fn guest_postboot_rechecks_links_modes_and_companion_bytes() {
        let (_tmp, root, files, mut build) = fixture();
        build.files.retain(|f| f.name != "pai-same-voice");
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        let current = root.join("opt/pai/voice/current");
        let unsigned = current.join("pai-same-voice");
        fs::write(&unsigned, b"pai-same-voice").unwrap();
        assert!(verify(&root, &build).is_err());
        fs::remove_file(unsigned).unwrap();
        let target = fs::read_link(&current).unwrap();
        fs::remove_file(&current).unwrap();
        symlink(current.parent().unwrap().join(&target), &current).unwrap();
        assert!(verify(&root, &build).is_err());
        fs::remove_file(&current).unwrap();
        symlink(&target, &current).unwrap();
        let worker = current.join("pai-turn-end");
        fs::set_permissions(&worker, Permissions::from_mode(0o644)).unwrap();
        assert!(verify(&root, &build).is_err());
        fs::set_permissions(&worker, Permissions::from_mode(0o755)).unwrap();
        fs::write(&worker, b"pai-turn-enX").unwrap();
        assert!(verify(&root, &build).is_err());
    }
}
