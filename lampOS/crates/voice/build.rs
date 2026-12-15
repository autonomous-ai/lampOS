#[path = "../skills/src/reflex/build.rs"]
mod reflex;

fn main() {
    reflex::main();
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../../docs/rules.md");
    println!("cargo:rerun-if-changed=rule-check/legacy.txt");
    let errors = lamp_voice_rule_check::check(
        std::path::Path::new("src"),
        include_str!("../../docs/rules.md"),
        include_str!("rule-check/legacy.txt"),
    );
    assert!(
        errors.is_empty(),
        "Voice decision outside docs/rules.md. Move the decision into its component. Line, file, function and effect:\n{}",
        errors.join("\n")
    );
}
