//! Rehearse the installed setting transition without changing the test
//! runner's environment. No frame is submitted to the body worker.
use pai_eyes::{bodies::Worker, dark::LightOut};
use std::{env, fs, process::Command};

#[test]
fn both_publishers_follow_the_installed_bus_setting() {
    const CHILD: &str = "EYES_TEST_BUS_EXPECTED";
    if let Ok(expected) = env::var(CHILD) {
        let enabled = expected == "on";
        // The body's `npu/body` caller on the child's own bus; nothing is asked.
        let bus = pai_bus::Bus::from_environment().unwrap();
        let body = Worker::start(pai_eyes::npu::Link::body(&bus));
        let light = LightOut::from_environment();
        assert_eq!((body.is_some(), light.is_some()), (enabled, enabled));
        return;
    }

    for (old, new, expected) in [
        (None, None, "off"),
        (Some("on"), None, "on"),
        (None, Some("on"), "on"),
        (Some("off"), Some("on"), "on"),
        (Some("on"), Some("off"), "off"),
        (Some("on"), Some(""), "off"),
    ] {
        let root = env::temp_dir().join(format!("eyes-bus-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .env_clear()
            .current_dir(&root)
            .env(CHILD, expected)
            .env(pai_bus::ROOT_VARIABLE, &root);
        if let Some(value) = old {
            child.env(concat!("LAMP_", "BUS"), value);
        }
        if let Some(value) = new {
            child.env("PAI_BUS", value);
        }
        let out = child.output().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(out.status.success(), "old={old:?} new={new:?} {out:?}");
    }
}
