//! Product files overlay the verified private copy only while writers are
//! stopped. Undo removes the overlay before sealing post-switch changes.
use crate::{
    manifest::{self, Manifest},
    private_stores::present,
    product_skills::{self as product, Act, Bundle, FOLDER, Step},
    records::{self, SkillBack, State},
    regular_file,
};
use std::{collections::BTreeMap, fs, path::Path};

const OLD: &str = "/var/lib/lampOS/skills";
const BAD: &str = "cannot verify signed product skills";

pub(super) fn read(dir: &Path, build: &Manifest) -> Result<Bundle, String> {
    let file = build
        .files
        .iter()
        .find(|f| f.name == product::BUNDLE)
        .ok_or(BAD)?;
    let bytes =
        regular_file::read(&dir.join(product::BUNDLE), product::MOST_BYTES).map_err(|_| BAD)?;
    if bytes.len() as u64 != file.size || manifest::sha256_hex(&bytes) != file.sha256 {
        return Err(BAD.into());
    }
    let bundle = product::parse(&bytes).map_err(|_| BAD)?;
    if bundle.files.is_empty() {
        return Err(BAD.into());
    }
    Ok(bundle)
}

fn check_path(root: &Path, path: &str) -> Result<(), String> {
    let relative = path
        .strip_prefix(FOLDER)
        .and_then(|s| s.strip_prefix('/'))
        .ok_or(BAD)?;
    if !product::is_skill_path(relative) {
        return Err(BAD.into());
    }
    // The ordinary planner reads through links. Require plain ancestors
    // and a plain leaf here, including on a later offline restore.
    present(&root.join(&path[1..]))?;
    Ok(())
}

pub(super) fn plan(
    root: &Path,
    bundle: &Bundle,
    next: &mut State,
) -> Result<(Vec<Step>, Vec<SkillBack>), String> {
    let mut recorded = BTreeMap::new();
    for file in &bundle.files {
        let path = format!("{FOLDER}/{}", file.path);
        check_path(root, &path)?;
        if let Some(old) = next.settings.remove(&format!("{OLD}/{}", file.path)) {
            recorded.insert(path.clone(), old);
        }
        next.settings
            .insert(path, manifest::sha256_hex(file.text.as_bytes()));
    }
    let steps = product::plan(root, bundle, &recorded, &BTreeMap::new()).map_err(|_| BAD)?;
    for step in &steps {
        if matches!(step.act, Act::PutBack(_)) {
            return Err("local edit or deletion conflicts with signed product skills".into());
        }
        let path = root.join(&step.path[1..]);
        if step.act.writes() && !super::absent(&scratch(&path)?) {
            return Err("occupied skill staging file".into());
        }
    }
    let backs = product::backs(root, &steps).map_err(|_| BAD)?;
    Ok((steps, backs))
}

fn scratch(path: &Path) -> Result<std::path::PathBuf, String> {
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(BAD)?;
    Ok(path.with_file_name(format!(".{name}.lamp-update")))
}

pub(super) fn install(
    root: &Path,
    steps: &[Step],
    bundle: &Bundle,
    state: &State,
) -> Result<(), String> {
    product::write(root, steps).map_err(|_| BAD)?;
    for file in &bundle.files {
        let name = format!("{FOLDER}/{}", file.path);
        let path = root.join(&name[1..]);
        let bytes = regular_file::read(&path, product::MOST_BYTES).map_err(|_| BAD)?;
        if bytes != file.text.as_bytes()
            || state.settings.get(&name) != Some(&manifest::sha256_hex(&bytes))
        {
            return Err(BAD.into());
        }
    }
    Ok(())
}

// A rearmed barrier alone cannot establish ownership after a cut.
pub(super) fn check_scratch(root: &Path, backs: &[SkillBack]) -> Result<(), String> {
    for back in backs {
        check_path(root, &back.path)?;
        if !super::absent(&scratch(&root.join(&back.path[1..]))?) {
            return Err("unexpected skill staging file".into());
        }
    }
    Ok(())
}

pub(super) fn restore(root: &Path, backs: &[SkillBack]) -> Result<(), String> {
    for back in backs {
        check_path(root, &back.path)?;
        let path = root.join(&back.path[1..]);
        for folder in &back.made {
            if !folder.starts_with(&format!("{FOLDER}/"))
                || !Path::new(&back.path).starts_with(folder)
                || Path::new(folder) == Path::new(&back.path)
                || folder.split('/').any(|s| s == "." || s == "..")
            {
                return Err(BAD.into());
            }
        }
        // A torn write before barrier release can leave its private scratch.
        // Never remove a later writer's file on a kept product.
        let tmp = scratch(&path)?;
        if !super::absent(&tmp) {
            if !fs::symlink_metadata(&tmp).is_ok_and(|m| m.is_file()) {
                return Err("unexpected skill staging file".into());
            }
            fs::remove_file(&tmp)
                .and_then(|()| records::sync_parent(&tmp))
                .map_err(|_| BAD)?;
        }
    }
    product::restore(root, backs, &mut |_| {}).map_err(|_| BAD.to_owned())?;
    // Make removal of new files and empty directories durable before
    // copy-back records a seal that no longer includes them.
    for back in backs.iter().filter(|b| b.before.is_none()) {
        let path = root.join(&back.path[1..]);
        for parent in path.ancestors().skip(1) {
            if !super::absent(parent) {
                records::sync_folder(parent).map_err(|_| BAD)?;
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use product::SkillFile;
    fn fixture() -> (tempfile::TempDir, Bundle, State) {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join(&FOLDER[1..]).join("faq");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("skill.toml"), "old").unwrap();
        fs::write(folder.join("mine"), "personal").unwrap();
        let mut state = State::default();
        state.settings.insert(
            format!("{OLD}/faq/skill.toml"),
            manifest::sha256_hex(b"old"),
        );
        let bundle = Bundle {
            format: product::FORMAT.into(),
            skills: vec!["faq".into()],
            files: ["faq/skill.toml", "faq/docs/readme"]
                .map(|name| SkillFile {
                    path: name.into(),
                    text: "new".into(),
                })
                .into(),
        };
        (tmp, bundle, state)
    }

    #[test]
    fn stock_switch_checks_the_entire_release_before_start_and_reverses_its_files() {
        use crate::migration::{fence::tests::Manager, host};
        let (tmp, mut state, mut build) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let all = product::make(&source, crate::install::PRODUCT_SKILLS).unwrap();
        let bytes = product::bytes(&all).unwrap();
        build.files.push(manifest::File {
            name: product::BUNDLE.into(),
            size: bytes.len() as u64,
            sha256: manifest::sha256_hex(&bytes),
        });
        let path = root.join(product::BUNDLE);
        fs::write(&path, b"wrong").unwrap();
        assert!(read(&root, &build).is_err());
        fs::write(&path, &bytes).unwrap();
        let bundle = read(&root, &build).unwrap();
        let old = root.join(&OLD[1..]);
        for (n, file) in bundle.files.iter().enumerate() {
            // Mix already current and older recorded defaults.
            let value = if n < 38 {
                file.text.as_bytes()
            } else {
                b"prior product"
            };
            let at = old.join(&file.path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, value).unwrap();
            state
                .settings
                .insert(format!("{OLD}/{}", file.path), manifest::sha256_hex(value));
        }
        fs::write(old.join("personal"), "untouched").unwrap();
        let baseline = host::capture(&root, &state).unwrap();
        let mut parents = host::Parents::capture(&root).unwrap();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        parents.record_units(&root, &graph).unwrap();
        parents.create(&root).unwrap();
        let mut manager = Manager::default();
        graph
            .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
            .unwrap();
        baseline.install(&root, &build, &mut state).unwrap();
        let (steps, backs) = plan(&root, &bundle, &mut state).unwrap();
        assert_eq!(backs.len(), bundle.files.len() - 38);
        graph
            .finish_with(true, &mut manager, || {
                install(&root, &steps, &bundle, &state)
            })
            .unwrap();
        let live = root.join(&FOLDER[1..]);
        for file in &bundle.files {
            assert_eq!(
                fs::read(live.join(&file.path)).unwrap(),
                file.text.as_bytes()
            );
            assert_eq!(
                state.settings[&format!("{FOLDER}/{}", file.path)],
                manifest::sha256_hex(file.text.as_bytes())
            );
        }
        let edited = &bundle.files.last().unwrap().path;
        fs::write(live.join(edited), "after").unwrap();
        graph
            .restore_inner(
                &mut manager,
                || baseline.restore(&root, &build),
                Some(&mut || restore(&root, &backs)),
            )
            .unwrap();
        assert_eq!(fs::read(old.join(edited)).unwrap(), b"after");
        assert_eq!(
            fs::read(old.join(&bundle.files[38].path)).unwrap(),
            b"prior product"
        );
        assert_eq!(fs::read(old.join("personal")).unwrap(), b"untouched");
        assert!(!live.exists());
    }

    #[test]
    fn each_interruption_restores_the_old_skill_and_keeps_personal_files() {
        for stop in 0..=2 {
            let (tmp, bundle, mut next) = fixture();
            let root = tmp.path().canonicalize().unwrap();
            let (steps, backs) = plan(&root, &bundle, &mut next).unwrap();
            let folder = root.join(&FOLDER[1..]).join("faq");
            product::write(&root, &steps[..stop]).unwrap();
            if stop == 0 {
                fs::write(folder.join(".skill.toml.lamp-update"), "torn").unwrap();
            }
            restore(&root, &backs).unwrap();
            restore(&root, &backs).unwrap();
            assert_eq!(fs::read(folder.join("skill.toml")).unwrap(), b"old");
            assert_eq!(fs::read(folder.join("mine")).unwrap(), b"personal");
            assert!(!folder.join("docs").exists());
            assert!(!folder.join(".skill.toml.lamp-update").exists());
        }
    }

    #[test]
    fn refuse_local_edits_deletions_links_and_foreign_scratch_even_on_retry() {
        let (tmp, bundle, state) = fixture();
        let root = tmp.path().canonicalize().unwrap();
        let folder = root.join(&FOLDER[1..]).join("faq");
        let file = folder.join("skill.toml");
        let (_, backs) = plan(&root, &bundle, &mut state.clone()).unwrap();
        let tmp_file = scratch(&file).unwrap();
        fs::write(&tmp_file, "personal").unwrap();
        for _ in 0..2 {
            assert!(check_scratch(&root, &backs).is_err());
            assert!(plan(&root, &bundle, &mut state.clone()).is_err());
            assert_eq!(fs::read(&tmp_file).unwrap(), b"personal");
        }
        fs::remove_file(tmp_file).unwrap();
        fs::write(&file, "personal").unwrap();
        assert!(plan(&root, &bundle, &mut state.clone()).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"personal");
        fs::remove_file(&file).unwrap();
        assert!(plan(&root, &bundle, &mut state.clone()).is_err());
        std::os::unix::fs::symlink("mine", &file).unwrap();
        assert!(plan(&root, &bundle, &mut state.clone()).is_err());
        assert!(restore(&root, &backs).is_err());
        assert_eq!(fs::read(folder.join("mine")).unwrap(), b"personal");
    }

    #[test]
    fn every_signed_file_is_recorded_and_later_edits_and_deletions_survive() {
        let (tmp, bundle, mut next) = fixture();
        let root = tmp.path().canonicalize().unwrap();
        let folder = root.join(&FOLDER[1..]).join("faq");
        let (steps, backs) = plan(&root, &bundle, &mut next).unwrap();
        install(&root, &steps, &bundle, &next).unwrap();
        assert_eq!(next.settings.len(), 2);
        fs::write(folder.join("skill.toml"), "edited").unwrap();
        fs::remove_file(folder.join("docs/readme")).unwrap();
        restore(&root, &backs).unwrap();
        assert_eq!(fs::read(folder.join("skill.toml")).unwrap(), b"edited");
        assert!(!folder.join("docs/readme").exists());
        assert!(plan(&root, &bundle, &mut next).is_err());
    }
}
