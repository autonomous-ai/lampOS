//! Exercise the three runtime links shipped with Harness on 21233.
//! This offline diagnostic does not switch a product or follow a link.
use pai_update::migration::inventory::preflight;
use std::{fs, os::unix::fs::symlink};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut refused = Vec::new();
    for (name, target) in [
        ("corepack", "lib/node_modules/corepack/dist/corepack.js"),
        ("npm", "lib/node_modules/npm/bin/npm-cli.js"),
        ("npx", "lib/node_modules/npm/bin/npx-cli.js"),
    ] {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let runtime = root.join("var/lib/lampos-tasks/.harness/runtime/node-v24.22.2-linux-arm64");
        let file = runtime.join(target);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::create_dir(runtime.join("bin"))?;
        fs::write(file, b"synthetic fixture")?;
        let check = || preflight(&root, &[1; 32]);
        check().map_err(|why| format!("baseline for {name}: {why}"))?;
        let link = runtime.join("bin").join(name);
        symlink(format!("../{target}"), &link)?;
        if let Err(why) = check() {
            eprintln!("{name}: {why}");
            refused.push(name);
        }
        fs::remove_file(&link)?;
        symlink("../../../../../outside", link)?;
        if check().is_ok() {
            return Err(format!("{name}: accepted a link outside the store").into());
        }
    }
    if !refused.is_empty() {
        return Err(format!("blocked internal links: {refused:?}").into());
    }
    Ok(())
}
