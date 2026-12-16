use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "bus-name-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir_all(path.join("crates/fixture/src")).unwrap();
        Self(path)
    }
    fn source(&self, text: &str) {
        fs::write(self.0.join("crates/fixture/src/lib.rs"), text).unwrap();
    }
    fn scan(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_lamp-bus-name-check"))
            .arg(&self.0)
            .arg("--inventory")
            .output()
            .unwrap()
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ci_command_fails_on_a_bad_name_and_succeeds_after_its_repair() {
    let root = Root::new();
    root.source(
        r#"const NAME:&str="second-name-steps";fn run(bus:Bus){bus.subscribe("name/steps",NAME);}"#,
    );
    let bad = root.scan();
    assert!(!bad.status.success());
    let output = String::from_utf8(bad.stdout).unwrap();
    assert!(output.contains("REJECT"));
    assert!(output.contains("second-name-steps"));
    assert!(output.contains("crates/fixture/src/lib.rs:1"));
    root.source(
        r#"const NAME:&str="second_name_steps";fn run(bus:Bus){bus.subscribe("name/steps",NAME);}"#,
    );
    let good = root.scan();
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    assert!(!String::from_utf8(good.stdout).unwrap().contains("REJECT"));
}

#[test]
fn renamed_crates_qualified_names_are_checked() {
    let root = Root::new();
    root.source(r#"pub const NAME: &str = "bad-name";"#);
    fs::create_dir_all(root.0.join("crates/pai-env/src")).unwrap();
    fs::write(
        root.0.join("crates/pai-env/src/lib.rs"),
        r#"pub const TOPIC: &str = "bad.topic";"#,
    )
    .unwrap();
    fs::write(
        root.0.join("crates/fixture/src/main.rs"),
        "fn run(bus: Bus) { bus.subscribe(pai_env::TOPIC, pai_fixture::NAME); }",
    )
    .unwrap();
    let bad = root.scan();
    assert!(!bad.status.success());
    let output = String::from_utf8(bad.stdout).unwrap();
    for value in ["bad.topic", "bad-name"] {
        assert!(output.contains(&format!("REJECT\t{value:?}")), "{output}");
    }
}

#[test]
fn unresolved_runtime_values_are_reported_separately_not_certified() {
    let root = Root::new();
    root.source(r#"fn run(bus:Bus,name:&str){bus.subscribe("name/steps",name);}"#);
    let output = root.scan();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("DYNAMIC")
    );
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("1 unresolved")
    );
}

#[test]
fn empty_and_unparseable_source_trees_fail_the_ci_command() {
    let root = Root::new();
    let empty = root.scan();
    assert!(!empty.status.success());
    assert!(
        String::from_utf8(empty.stderr)
            .unwrap()
            .contains("no crate Rust sources")
    );
    root.source("fn incomplete(");
    let invalid = root.scan();
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("lib.rs")
    );
}

#[test]
fn independent_scope_and_evaluation_probes_are_not_falsely_certified() {
    // These language-semantics cases were also compiled and executed:
    // each subscription receives bad-name, never the earlier good binding.
    for source in [
        r#"const NAME:&str="good"; mod bad {pub const NAME:&str="bad-name";}
        mod child {use crate::{Bus,bad::NAME};fn f(bus:&Bus){bus.subscribe("voice/state",NAME);}}"#,
        r#"const NAME:&str="good"; mod bad {pub const NAME:&str="bad-name";}
        fn f(bus:&Bus){use bad::NAME;bus.subscribe("voice/state",NAME);}"#,
        r#"fn f(bus:&Bus){let mut name="good";
        bus.subscribe({name="bad-name";"voice/state"},name);}"#,
        r#"fn f(bus:&Bus){let mut name="good";
        ({name="bad-name";bus}).subscribe("voice/state",name);}"#,
        r#"fn f(bus:&Bus){let mut names=["good"];
        bus.subscribe("voice/state",names[{names[0]="bad-name";0}]);}"#,
        r#"fn f(bus:&Bus){let mut name="good";let mut names=["unused"];
        names[{name="bad-name";0}]={name="good";"unused"};
        bus.subscribe("voice/state",name);}"#,
        r#"fn f(bus:&Bus){let mut name="good";let mut names=[0];
        names[{name="bad-name";0}]+={name="good";1};
        bus.subscribe("voice/state",name);}"#,
        r#"fn f(bus:&Bus){let mut n="good";
        bus.subscribe("voice/state",{let unused={n="bad-name";0};n});}"#,
        r#"fn f(bus:&Bus){let mut n="good";let mut other="unused";
        bus.subscribe("voice/state",{other={n="bad-name";"unused"};n});}"#,
        r#"fn f(bus:&Bus){let mut n="good";
        bus.subscribe("voice/state",if {n="bad-name";true}{n}else{n});}"#,
        r#"fn f(bus:&Bus){let mut n="good";
        bus.subscribe("voice/state",match {n="bad-name";true}{true=>n,false=>n});}"#,
        r#"fn f(bus:&Bus){let mut n="good";
        bus.subscribe("voice/state",[{n="bad-name";"unused"},n][1]);}"#,
        r#"fn f(bus:&Bus){let mut n="good";
        bus.subscribe("voice/state",({n="bad-name";"unused"},n).1);}"#,
        r#"fn f(bus:&Bus){let mut n="good";let mut change=||{n="bad-name";};
        change();bus.subscribe("voice/state",n);}"#,
        r#"mod unrelated{pub const NAME:&str="good";}
        macro_rules! name_here {()=>{const NAME:&str="bad-name";};}
        name_here!();fn f(bus:&Bus){bus.subscribe("voice/state",NAME);}"#,
    ] {
        let root = Root::new();
        root.source(source);
        let output = root.scan();
        let inventory = String::from_utf8(output.stdout).unwrap();
        assert!(
            !inventory.contains("Subscriber\tOK\t\"good\""),
            "{source}\n{inventory}"
        );
        assert!(
            inventory.contains("Subscriber\tDYNAMIC")
                || inventory.contains("Subscriber\tREJECT\t\"bad-name\""),
            "{source}\n{inventory}"
        );
    }
}

#[test]
fn known_array_index_does_not_refuse_an_unused_element() {
    let root = Root::new();
    root.source(
        r#"fn f(bus:&Bus){let names=["bad-name","good"];
        bus.subscribe("voice/state",names[1]);}"#,
    );
    let output = root.scan();
    let inventory = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{inventory}");
    assert!(
        inventory.contains("Subscriber\tOK\t\"good\"") || inventory.contains("Subscriber\tDYNAMIC"),
        "{inventory}"
    );
}
