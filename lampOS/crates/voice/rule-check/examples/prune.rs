//! Print only surviving entries, never authorize a new site.
use std::{collections::BTreeMap, path::Path};

fn main() {
    let voice = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut remaining = BTreeMap::<String, usize>::new();
    for entry in lamp_voice_rule_check::check(
        &voice.join("src"),
        include_str!("../../../../docs/rules.md"),
        "",
    ) {
        let (_, key) = entry.split_once(": ").unwrap();
        *remaining.entry(key.to_owned()).or_default() += 1;
    }
    for key in include_str!("../legacy.txt").lines() {
        if let Some(count) = remaining.get_mut(key)
            && *count > 0
        {
            println!("{key}");
            *count -= 1;
        }
    }
}
