//! Keep the architecture map's explicit inventory tied to shipped units and crates.
use std::{collections::BTreeSet, fs, path::Path};

fn unit_names(root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(root).expect("read product units") {
        let path = entry.expect("product entry").path();
        if path.is_dir() {
            names.extend(unit_names(&path));
        } else if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some(
                "service"
                    | "socket"
                    | "timer"
                    | "target"
                    | "path"
                    | "mount"
                    | "automount"
                    | "swap"
                    | "slice"
                    | "scope"
                    | "device"
            )
        ) {
            names.insert(path.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    names
}

fn crate_names(root: &Path) -> BTreeSet<String> {
    fs::read_dir(root)
        .expect("read crates")
        .map(|entry| entry.expect("crate entry").path())
        .filter(|path| path.join("Cargo.toml").is_file())
        .map(|path| format!("crates/{}", path.file_name().unwrap().to_str().unwrap()))
        .collect()
}

fn missing(doc: &str, expected: &BTreeSet<String>) -> Vec<String> {
    // Comments are not visible documentation. Inventory entries use exact code spans,
    // so a longer name, a prose substring, or the historical map cannot satisfy one.
    let mut visible = String::new();
    let mut rest = doc;
    while let Some((before, comment)) = rest.split_once("<!--") {
        visible.push_str(before);
        rest = comment.split_once("-->").map_or("", |(_, after)| after);
    }
    visible.push_str(rest);
    let named: BTreeSet<_> = visible.split('`').skip(1).step_by(2).collect();
    expected
        .iter()
        .filter(|name| !named.contains(name.as_str()))
        .cloned()
        .collect()
}

#[test]
fn architecture_names_every_product_unit_and_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let doc = fs::read_to_string(root.join("docs/architecture.md")).expect("architecture map");
    let mut expected = unit_names(&root.join("deploy/product"));
    assert!(!expected.is_empty(), "product inventory must not be empty");
    let crates = crate_names(&root.join("crates"));
    assert!(!crates.is_empty(), "crate inventory must not be empty");
    expected.extend(crates);
    let absent = missing(&doc, &expected);
    assert!(
        absent.is_empty(),
        "Name these entries in docs/architecture.md: {}",
        absent.join(", ")
    );
}

#[test]
fn new_unit_or_crate_requires_its_own_visible_name() {
    let expected = ["lamp-new@.service", "crates/new"]
        .map(str::to_owned)
        .into();
    assert_eq!(
        missing("`lamp-new@.service` `crates/new`", &expected).len(),
        0
    );
    assert_eq!(missing("`lamp-new@.service`", &expected), ["crates/new"]);
    assert_eq!(missing("`crates/new`", &expected), ["lamp-new@.service"]);
    assert_eq!(
        missing("`lamp-new@.service-extra` `crates/newer`", &expected).len(),
        2
    );
    assert_eq!(
        missing("<!-- `lamp-new@.service` `crates/new` -->", &expected).len(),
        2
    );
}

#[test]
fn inventory_discovers_added_units_and_crates() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("architecture-{}-{stamp}", std::process::id()));
    fs::create_dir_all(root.join("product/helpers")).unwrap();
    fs::create_dir_all(root.join("crates/new")).unwrap();
    fs::write(root.join("product/helpers/lamp-new@.service"), "").unwrap();
    fs::write(root.join("product/README.md"), "not a unit").unwrap();
    fs::write(root.join("crates/new/Cargo.toml"), "[package]").unwrap();
    let mut expected = unit_names(&root.join("product"));
    expected.extend(crate_names(&root.join("crates")));
    assert_eq!(missing("", &expected), ["crates/new", "lamp-new@.service"]);
    assert!(missing("`crates/new` `lamp-new@.service`", &expected).is_empty());
    fs::remove_dir_all(root).unwrap();
}
