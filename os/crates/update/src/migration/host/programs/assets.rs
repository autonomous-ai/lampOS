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
            copy_model(opt, model, &self.file, Some(&mut out))?;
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

// A legacy model is read from where the old updater laid it out. Any other
// layout is the old OS's own and is never judged: the same signed bytes are
// read from its model store by digest, still hashed while they are copied.
fn copy_model(
    opt: &File,
    model: &manifest::Model,
    file: &manifest::File,
    out: Option<&mut File>,
) -> io::Result<()> {
    let (dir, entry) = legacy_source(opt, model, file).or_else(|why| {
        crate::migration::scope::skip("legacy model layout", &why.to_string());
        let store = destination(&destination(opt, "lampOS", false)?, "models", false)?;
        let entry = manifest::File {
            name: file.sha256.clone(),
            ..file.clone()
        };
        Ok::<_, io::Error>((store, entry))
    })?;
    checked_legacy(&dir, &entry, out, 0o644)
}

fn legacy_source(
    opt: &File,
    model: &manifest::Model,
    file: &manifest::File,
) -> io::Result<(File, manifest::File)> {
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
    let stat = at::statat(&dir, file.name.as_str(), AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(stat.st_mode) == FileType::Symlink {
        // 21233's round points a model outside a part at its store entry
        // by a relative link (`models::target`): exactly that text, for
        // this path and the signed digest, made by the updater. The entry
        // is opened in the store, never through the link.
        let link = at::readlinkat(&dir, file.name.as_str(), Vec::new())?;
        let want = format!(
            "{}models/{}",
            "../".repeat(path.matches('/').count()),
            file.sha256
        );
        if parent.split('/').any(|part| part == unit::CURRENT)
            || link.as_bytes() != want.as_bytes()
            || stat.st_uid != rustix::process::geteuid().as_raw()
        {
            return Err(invalid("unknown legacy model link"));
        }
        let store = destination(&destination(opt, "lampOS", false)?, "models", false)?;
        let entry = manifest::File {
            name: file.sha256.clone(),
            ..file.clone()
        };
        return Ok((store, entry));
    }
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(invalid("not a regular legacy model"));
    }
    Ok((dir, file.clone()))
}

/// The Programs preflight of `migrate --check`: each legacy model read as
/// the switch reads it to copy it, hashed against its signed digest,
/// nothing written. A refusal names the legacy path.
pub(in crate::migration) fn check_models(root: &Path, models: &[manifest::Model]) -> Vec<String> {
    let opt = match anchor(root)
        .and_then(|anchored| destination_at(&anchored, "opt", false, Some(root)))
    {
        Ok(opt) => opt,
        Err(why) => return vec![format!("legacy programs: {why}")],
    };
    let mut errors = Vec::new();
    for model in models {
        let legacy = model
            .path
            .replacen(manifest::MODELS_ROOT, "/opt/lampOS/", 1);
        let Some((_, name)) = model.path.rsplit_once('/') else {
            errors.push(format!("legacy model {legacy}: {FOREIGN}"));
            continue;
        };
        let file = manifest::File {
            name: name.into(),
            sha256: model.sha256.clone(),
            size: model.bytes,
        };
        if let Err(why) = copy_model(&opt, model, &file, None) {
            errors.push(format!("legacy model {legacy}: {why}"));
        }
    }
    errors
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

    // 21233's layout after its own rounds: a model outside a part is a
    // relative link to its store entry (`models::target`), and a model in
    // Voice's folder a hard link of the store's.
    fn stepped(root: &Path, build: &Manifest) -> Vec<PathBuf> {
        let old = root.join("opt/lampOS");
        let store = old.join("models");
        fs::create_dir_all(&store).unwrap();
        let mut links = Vec::new();
        for model in &build.models {
            let rel = model.path.strip_prefix(manifest::MODELS_ROOT).unwrap();
            let file = old.join(rel);
            let entry = store.join(&model.sha256);
            if rel.split('/').any(|part| part == unit::CURRENT) {
                fs::hard_link(&file, &entry).unwrap();
                continue;
            }
            fs::rename(&file, &entry).unwrap();
            let depth = rel.matches('/').count();
            symlink(
                format!("{}models/{}", "../".repeat(depth), model.sha256),
                &file,
            )
            .unwrap();
            links.push(file);
        }
        links
    }

    #[test]
    fn models_a_round_linked_into_the_store_are_copied_and_pass_the_preflight() {
        for voice in VOICE {
            let (_tmp, root, files, build) = stock(voice);
            let links = stepped(&root, &build);
            assert!(links.len() >= 4, "{}", links.len());
            assert!(check_models(&root, &build.models).is_empty());
            stage(&root, &build, &files).unwrap();
            verify(&root, &build).unwrap();
            for model in &build.models {
                let rel = model.path.strip_prefix(manifest::MODELS_ROOT).unwrap();
                let copy = root.join("opt/pai").join(rel);
                let meta = copy.symlink_metadata().unwrap();
                assert!(meta.is_file());
                assert_eq!(meta.nlink(), 1);
                assert_eq!(fs::read(&copy).unwrap(), model.path.as_bytes());
            }
            restore(&root, &build).unwrap();
            for link in &links {
                assert!(link.symlink_metadata().unwrap().is_symlink());
            }
        }
    }

    /// A link 21233 would not write is the old OS's own layout: the model
    /// is read from the store by its digest. Only bytes that are not the
    /// signed ones refuse, with the model's path.
    #[test]
    fn a_model_link_21233_would_not_write_reads_the_store_by_digest() {
        let (_tmp, root, files, build) = stock(VOICE[0]);
        let links = stepped(&root, &build);
        let link = &links[0];
        let rel = link.strip_prefix(root.join("opt/lampOS")).unwrap();
        let model = build
            .models
            .iter()
            .find(|m| m.path.ends_with(rel.to_str().unwrap()))
            .unwrap();
        let other = &build
            .models
            .iter()
            .find(|m| m.sha256 != model.sha256)
            .unwrap()
            .sha256;
        let text = fs::read_link(link).unwrap();
        let store = root.join("opt/lampOS/models").join(&model.sha256);
        for bad in [
            store.clone(),
            text.to_str().unwrap().replace(&model.sha256, other).into(),
            PathBuf::from(format!("../{}", text.display())),
        ] {
            fs::remove_file(link).unwrap();
            symlink(&bad, link).unwrap();
            assert!(check_models(&root, &build.models).is_empty());
            stage(&root, &build, &files).unwrap();
            let copy = root.join("opt/pai").join(rel);
            assert_eq!(fs::read(&copy).unwrap(), fs::read(&store).unwrap());
            restore(&root, &build).unwrap();
        }
        // The right text to a store entry of other bytes.
        fs::remove_file(link).unwrap();
        symlink(&text, link).unwrap();
        assert!(check_models(&root, &build.models).is_empty());
        let len = store.metadata().unwrap().len() as usize;
        fs::write(&store, vec![0; len]).unwrap();
        let named = format!("legacy model /opt/lampOS/{}: ", rel.display());
        let errors = check_models(&root, &build.models);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].starts_with(&named), "{errors:?}");
        assert!(stage(&root, &build, &files).is_err());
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
