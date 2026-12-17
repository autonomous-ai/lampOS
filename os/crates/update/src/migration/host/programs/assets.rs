//! Directories below one published part. The program digest directory and
//! its sibling model trees travel under the same rename and inode seal.
use super::*;

#[derive(Default)]
pub(super) struct Tree<'a> {
    dirs: BTreeMap<String, Tree<'a>>,
    files: Vec<Asset<'a>>,
}

struct Asset<'a> {
    file: manifest::File,
    model: Option<&'a manifest::Model>,
}

impl Asset<'_> {
    fn mode(&self) -> u32 {
        if self.model.is_some() { 0o644 } else { 0o755 }
    }

    fn write(&self, dir: &File, payload: Payload<'_>, opt: &File) -> io::Result<()> {
        let mut out = File::from(at::openat(
            dir,
            self.file.name.as_str(),
            OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        if let Some(model) = self.model {
            copy_model(opt, model, &self.file, &mut out)?;
        } else {
            match payload {
                Payload::Directory(dir) => checked(dir, &self.file, Some(&mut out), None)?,
                Payload::Anonymous(files) => {
                    let input = files
                        .get(&self.file.name)
                        .ok_or_else(|| invalid("missing download"))?;
                    checked_file(input, &self.file, Some(&mut out), None)?;
                }
            }
        }
        out.set_permissions(Permissions::from_mode(self.mode()))?;
        out.sync_all()
    }
}

// The two reviewed legacy Voice versions (21233, 21434). Open the
// directory by this name, never through the current symlink.
const VOICE: [&str; 2] = [
    "cc240318173f4fecc46f7edf3703c5ce145e84eab86eb276a32a1815497461bf",
    "709822d9631a408d00a7539d434531b6f3f1cb2d3e88bbab3274b5c2c4c602c4",
];

fn copy_model(
    opt: &File,
    model: &manifest::Model,
    file: &manifest::File,
    out: &mut File,
) -> io::Result<()> {
    let path = model
        .path
        .strip_prefix(manifest::MODELS_ROOT)
        .ok_or_else(|| invalid(FOREIGN))?;
    let (parent, _) = path.rsplit_once('/').ok_or_else(|| invalid(FOREIGN))?;
    let mut dir = destination(opt, "lampOS", false)?;
    for component in parent.split('/') {
        if component == unit::CURRENT {
            let stat = at::statat(&dir, unit::CURRENT, AtFlags::SYMLINK_NOFOLLOW)?;
            let target = at::readlinkat(&dir, unit::CURRENT, Vec::new())?;
            let digest = target.to_str().map_err(|_| invalid(FOREIGN))?;
            if parent != "voice/current"
                || !VOICE.contains(&digest)
                || stat.st_nlink != 1
                || stat.st_uid != rustix::process::geteuid().as_raw()
            {
                return Err(invalid("unknown legacy Voice program link"));
            }
            dir = destination(&dir, digest, false)?;
        } else {
            dir = destination(&dir, component, false)?;
        }
    }
    checked_legacy(&dir, file, out, 0o644)
}

impl<'a> Tree<'a> {
    pub(super) fn new(files: Vec<&manifest::File>) -> Self {
        let mut tree = Self::default();
        let dir = tree.dirs.entry(files[0].sha256.clone()).or_default();
        dir.files.extend(files.into_iter().map(|file| Asset {
            file: file.clone(),
            model: None,
        }));
        tree
    }

    pub(super) fn add(
        &mut self,
        model: &'a manifest::Model,
        path: &str,
        hash: &str,
    ) -> Result<(), String> {
        let (parent, name) = path.rsplit_once('/').ok_or("missing model directory")?;
        let parent = match parent {
            "current" => hash,
            "models" | "models/semantic" | "notices" => parent,
            _ => return Err("unsupported model directory".into()),
        };
        let mut dir = self;
        for part in parent.split('/') {
            if dir.files.iter().any(|f| f.file.name == part) {
                return Err(FOREIGN.into());
            }
            dir = dir.dirs.entry(part.into()).or_default();
        }
        if dir.dirs.contains_key(name) || dir.files.iter().any(|f| f.file.name == name) {
            return Err(FOREIGN.into());
        }
        dir.files.push(Asset {
            file: manifest::File {
                name: name.into(),
                sha256: model.sha256.clone(),
                size: model.bytes,
            },
            model: Some(model),
        });
        Ok(())
    }

    pub(super) fn required(&self, total: u64) -> Option<u64> {
        let subtotal = self
            .files
            .iter()
            .try_fold(total, |n, asset| n.checked_add(asset.file.size))?;
        self.dirs
            .values()
            .try_fold(subtotal, |n, dir| dir.required(n))
    }

    pub(super) fn reserve(&self, dir: &File) -> io::Result<()> {
        for (name, child) in &self.dirs {
            child.reserve(&destination(dir, name, true)?)?;
        }
        for asset in &self.files {
            output(dir, &asset.file.name)?;
        }
        dir.sync_all()
    }

    pub(super) fn populate(&self, dir: &File, payload: Payload<'_>, opt: &File) -> io::Result<()> {
        for (name, child) in &self.dirs {
            child.populate(&destination(dir, name, false)?, payload, opt)?;
        }
        for asset in &self.files {
            asset.write(dir, payload, opt)?;
        }
        Ok(())
    }

    pub(super) fn inspect(&self, dir: &File) -> io::Result<()> {
        if dir.metadata()?.mode() & 0o7777 != 0o755 {
            return Err(invalid("unexpected installed directory permissions"));
        }
        for (name, child) in &self.dirs {
            child.inspect(&destination(dir, name, false)?)?;
        }
        for asset in &self.files {
            checked(dir, &asset.file, None, Some(asset.mode()))?;
        }
        Ok(())
    }

    pub(super) fn inventory(
        &self,
        dir: &File,
        path: &str,
        ids: &mut Ids,
        sealed: bool,
        top: bool,
    ) -> io::Result<()> {
        only(dir, |n| {
            (top && n == unit::CURRENT.as_bytes())
                || self.dirs.keys().any(|d| d.as_bytes() == n)
                || self.files.iter().any(|f| f.file.name.as_bytes() == n)
        })?;
        record(ids, path.into(), dir)?;
        for (name, child) in &self.dirs {
            if present(dir, name)? {
                child.inventory(
                    &destination(dir, name, false)?,
                    &format!("{path}/{name}"),
                    ids,
                    sealed,
                    false,
                )?;
            }
        }
        for asset in &self.files {
            let name = &asset.file.name;
            if present(dir, name)? {
                let f = leaf(
                    dir,
                    name,
                    if sealed { asset.mode() } else { 0o600 },
                    if sealed { manifest::MOST_FILE_BYTES } else { 0 },
                )?;
                record(ids, format!("{path}/{name}"), &f)?;
            }
        }
        Ok(())
    }

    pub(super) fn cleanup(&self, dir: &File) -> io::Result<()> {
        for (name, child) in &self.dirs {
            if present(dir, name)? {
                child.cleanup(&destination(dir, name, false)?)?;
                remove(dir, name, AtFlags::REMOVEDIR)?;
            }
        }
        for asset in &self.files {
            remove(dir, &asset.file.name, AtFlags::empty())?;
        }
        dir.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};

    fn stock(voice: &str) -> (tempfile::TempDir, PathBuf, PathBuf, Manifest) {
        let (tmp, root, files, mut build) = super::super::tests::fixture();
        let old = root.join("opt/lampOS");
        fs::create_dir_all(old.join("voice").join(voice)).unwrap();
        symlink(voice, old.join("voice/current")).unwrap();
        build.models = install::models().unwrap();
        assert_eq!(build.models.len(), 22);
        for m in &mut build.models {
            let path = old.join(m.path.strip_prefix(manifest::MODELS_ROOT).unwrap());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &m.path).unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
            m.bytes = m.path.len() as u64;
            m.sha256 = manifest::sha256_hex(m.path.as_bytes());
        }
        (tmp, root, files, build)
    }

    #[test]
    fn destination_space_counts_all_models_and_preserves_the_floor() {
        let (_tmp, _, _, mut build) = super::super::tests::fixture();
        let binary_bytes = plan(&build)
            .unwrap()
            .iter()
            .try_fold(0, |n, p| p.tree.required(n))
            .unwrap();
        build.models = install::models().unwrap();
        let parts = plan(&build).unwrap();
        let exact = binary_bytes + 244_495_855 + 4096;
        capacity(&parts, 4096, exact).unwrap();
        assert!(capacity(&parts, 4096, exact - 1).is_err());
        assert!(capacity(&parts, u64::MAX, u64::MAX).is_err());
    }

    #[test]
    fn both_legacy_layouts_stage_all_models_and_reverse_without_touching_sources() {
        for voice in VOICE {
            let (_tmp, root, files, build) = stock(voice);
            let old = root.join("opt/lampOS");
            let new = root.join("opt/pai");
            let hash = &build
                .files
                .iter()
                .find(|f| f.name == "pai-voice")
                .unwrap()
                .sha256;
            stage(&root, &build, &files).unwrap();
            verify(&root, &build).unwrap();
            assert_eq!(
                fs::read_link(new.join("voice/current")).unwrap(),
                Path::new(hash)
            );
            for model in &build.models {
                let rel = model.path.strip_prefix(manifest::MODELS_ROOT).unwrap();
                let file = new.join(rel);
                let meta = file.symlink_metadata().unwrap();
                assert!(meta.is_file());
                assert_eq!(meta.mode() & 0o7777, 0o644);
                assert_ne!(meta.ino(), old.join(rel).metadata().unwrap().ino());
                assert_eq!(fs::read(&file).unwrap(), model.path.as_bytes());
                if let Some(name) = rel.strip_prefix("voice/current/") {
                    assert_eq!(
                        file.canonicalize().unwrap(),
                        new.join("voice").join(hash).join(name)
                    );
                }
            }
            // A cut while publishing parts must not split a model from its owner.
            fs::rename(new.join("voice"), new.join(".programs-17/voice")).unwrap();
            stage(&root, &build, &files).unwrap();
            fs::write(new.join("name/models/melspectrogram.onnx"), b"bad").unwrap();
            assert!(verify(&root, &build).is_err());
            restore(&root, &build).unwrap();
            restore(&root, &build).unwrap();
            assert_eq!(new.read_dir().unwrap().count(), 0);
            assert_eq!(
                fs::read_link(old.join("voice/current")).unwrap(),
                Path::new(voice)
            );
            for model in &build.models {
                assert_eq!(
                    fs::read(old.join(model.path.strip_prefix(manifest::MODELS_ROOT).unwrap()))
                        .unwrap(),
                    model.path.as_bytes()
                );
            }
        }
    }

    #[test]
    fn bad_model_sources_leave_no_published_part_or_claim() {
        let (_tmp, root, files, build) = stock(VOICE[0]);
        let old = root.join("opt/lampOS");
        let current = old.join("voice/current");
        let name = old.join("name/models/melspectrogram.onnx");
        let reject = || {
            assert!(stage(&root, &build, &files).is_err());
            assert_eq!(root.join("opt/pai").read_dir().unwrap().count(), 0);
        };
        fs::remove_file(&current).unwrap();
        symlink(old.join("voice").join(VOICE[0]), &current).unwrap();
        reject();
        fs::remove_file(&current).unwrap();
        symlink(VOICE[0], &current).unwrap();
        fs::rename(&name, old.join("saved")).unwrap();
        reject();
        symlink(old.join("saved"), &name).unwrap();
        reject();
        fs::remove_file(&name).unwrap();
        fs::write(
            &name,
            vec![0; old.join("saved").metadata().unwrap().len() as usize],
        )
        .unwrap();
        fs::set_permissions(&name, Permissions::from_mode(0o644)).unwrap();
        reject();
    }

    #[test]
    fn models_a_round_hard_linked_are_copied_with_one_link() {
        // 21233's round links an unchanged model from the build before and
        // keeps it in the model store by its bytes, also by a link.
        for voice in VOICE {
            let (_tmp, root, files, build) = stock(voice);
            let old = root.join("opt/lampOS");
            let before = old.join("voice/before");
            let store = old.join("models-store");
            fs::create_dir_all(&before).unwrap();
            fs::create_dir_all(&store).unwrap();
            for model in &build.models {
                let rel = model.path.strip_prefix(manifest::MODELS_ROOT).unwrap();
                let file = old.join(rel);
                fs::hard_link(&file, store.join(&model.sha256)).unwrap();
                if let Some(name) = rel.strip_prefix("voice/current/") {
                    fs::hard_link(&file, before.join(name)).unwrap();
                }
                assert!(file.metadata().unwrap().nlink() >= 2);
            }
            stage(&root, &build, &files).unwrap();
            verify(&root, &build).unwrap();
            for model in &build.models {
                let rel = model.path.strip_prefix(manifest::MODELS_ROOT).unwrap();
                let copy = root.join("opt/pai").join(rel).metadata().unwrap();
                assert_eq!(copy.nlink(), 1);
                assert_eq!(copy.mode() & 0o7777, 0o644);
                assert!(old.join(rel).metadata().unwrap().nlink() >= 2);
            }
            restore(&root, &build).unwrap();
        }
    }

    #[test]
    fn linked_models_still_refuse_another_mode_or_changed_bytes() {
        let (_tmp, root, files, build) = stock(VOICE[0]);
        let old = root.join("opt/lampOS");
        let name = old.join("name/models/melspectrogram.onnx");
        fs::hard_link(&name, old.join("kept")).unwrap();
        fs::set_permissions(&name, Permissions::from_mode(0o664)).unwrap();
        assert!(stage(&root, &build, &files).is_err());
        assert_eq!(root.join("opt/pai").read_dir().unwrap().count(), 0);
        fs::set_permissions(&name, Permissions::from_mode(0o644)).unwrap();
        let len = name.metadata().unwrap().len() as usize;
        fs::write(old.join("kept"), vec![0; len]).unwrap();
        assert!(stage(&root, &build, &files).is_err());
        assert_eq!(root.join("opt/pai").read_dir().unwrap().count(), 0);
    }

    #[test]
    fn interrupted_model_copy_and_nested_cleanup_resume_from_the_seal() {
        let (_tmp, root, _, build) = stock(VOICE[0]);
        let base = root.join("opt/pai");
        fs::create_dir_all(&base).unwrap();
        let claim = intent(&build).unwrap();
        let parts = plan(&build).unwrap();
        let pending = base.join(".copy-17");
        for cleanup in [false, true] {
            reserve(&anchor(&base).unwrap(), &parts, ".copy-17", &claim).unwrap();
            fs::write(
                pending.join("voice/current/libonnxruntime.so.1.30.0"),
                b"partial",
            )
            .unwrap();
            if cleanup {
                let nested = pending.join("memory/models/semantic");
                fs::remove_file(nested.join("model.onnx")).unwrap();
                fs::remove_file(nested.join("tokenizer.json")).unwrap();
                fs::remove_dir(nested).unwrap();
            }
            restore(&root, &build).unwrap();
            assert_eq!(base.read_dir().unwrap().count(), 0);
        }
    }

    #[test]
    fn withdrawal_refuses_substituted_model_even_when_bytes_match() {
        let (_tmp, root, files, build) = stock(VOICE[1]);
        stage(&root, &build, &files).unwrap();
        let name = root.join("opt/pai/memory/models/semantic/model.onnx");
        fs::rename(&name, root.join("saved")).unwrap();
        fs::copy(root.join("saved"), &name).unwrap();
        assert!(verify(&root, &build).is_err());
        assert!(restore(&root, &build).is_err());
        assert!(name.is_file());
        assert!(root.join("opt/pai/body/current").is_symlink());
    }
}
