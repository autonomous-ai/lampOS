//! The lamp's own small services the kit's programs read, beside a `--kit` lamp as the container's entrypoint starts them
//! (`tools/virtual-lamp/entrypoint.sh`): lamp-schedule (timers and reminders), lamp-expression (`expression/state`) and
//! lamp-controls (`controls/state`). Each is the product's binary with the product unit's switches, if it is beside
//! lamp-sim; what this computer cannot give is left out, in `LEFT_OUT`. None of them ends the lamp by ending.
use std::{
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// The product's expression catalogue (`/etc/lampOS/expression/expression.json` on a lamp), written into the lamp's folder.
const CATALOGUE: &str = include_str!("../../../deploy/product/settings/expression.json");

/// lamp-schedule.service's switches.
const SCHEDULE: &[(&str, &str)] = &[("LAMP_SCHEDULE_EVERY", "on")];
/// lamp-expression.service's switches, less `LEFT_OUT`.
const EXPRESSION: &[(&str, &str)] = &[("LAMP_REST_REQUESTS", "on")];
/// lamp-actions.service's switches for timers, reminders and short answers, given to the lamp-actions beside the kit.
const ACTIONS_SCHEDULE: &[(&str, &str)] = &[
    ("LAMP_SCHEDULE_TOOLS", "on"),
    ("LAMP_SCHEDULE_EVERY", "on"),
    ("LAMP_SCHEDULE_MOVE", "on"),
    ("LAMP_TIMER_ASKS_HOW_LONG", "on"),
    ("LAMP_REMINDERS_HIDDEN_COUNT", "on"),
];
/// The units' switches a desktop lamp does not set, as the container does not: unplugging and the body's energy are set on four parts
/// together.
#[cfg(test)]
const LEFT_OUT: &[&str] = &["LAMP_UNPLUG", "LAMP_BODY_ENERGY"];

/// lamp-body takes lamp-expression's moves only with this (lamp-body.service).
pub const BODY: (&str, &str) = ("LAMP_EXPRESSION_BODY", "on");
pub const EXPRESSION_PROGRAM: &str = "lamp-expression";
const SCHEDULE_PROGRAM: &str = "lamp-schedule";

/// lamp-memory's switches, as its product unit sets them and the container's entrypoint runs it.
const MEMORY: &[(&str, &str)] = &[
    ("LAMP_MEMORY_TIERS", "shadow"),
    ("LAMP_MEMORY_RANK_MATCH_FIRST", "on"),
    ("LAMP_MEMORY_RECALL_FUSED", "on"),
    ("LAMP_MEMORY_CORRECTION_PULL", "on"),
];

/// Whether `--full` was given: memory and the policy run beside the lamp (native-sim.sh fetches them).
pub fn full(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--full")
}

/// With `--full` and lamp-memory beside lamp-sim: its socket and its records' folder, in the lamp's `dir` (the voice is told both).
pub fn memory_of(bin: &Path, dir: &Path, args: &[String]) -> Option<(PathBuf, PathBuf)> {
    (full(args) && bin.join("lamp-memory").is_file())
        .then(|| (dir.join("memory/memory.sock"), dir.join("memory")))
}

/// `--full`'s parts, as the container's entrypoint starts them: lamp-memory, and lamp-policy answering Welcome back's hello by its rules.
/// No judge model is asked: its key file is a placeholder and its address a closed port on this computer, so nothing leaves it.
pub fn full_parts(bin: &Path, bus_root: &Path, dir: &Path) -> io::Result<(Vec<Part>, Vec<String>)> {
    let bus = bus_root.display().to_string();
    let at = |name: &str| dir.join(name).display().to_string();
    let (mut parts, mut missing) = (Vec::new(), Vec::new());
    for (name, without) in [
        ("lamp-memory", "memory is"),
        ("lamp-policy", "Welcome back's hello is"),
    ] {
        let program = bin.join(name);
        if !program.is_file() {
            missing.push(format!("no {name} beside lamp-sim: {without} off"));
            continue;
        }
        let (args, env) = if name == "lamp-memory" {
            private(&dir.join("memory"))?;
            let args = words(&[
                "--dir",
                &at("memory"),
                "--socket",
                &at("memory/memory.sock"),
                "--keep-days",
                "30",
                "--zone",
                "system",
                "--memory-days",
                "--bus-root",
                &bus,
            ]);
            (args, MEMORY)
        } else {
            private(&dir.join("policy/log"))?;
            let key = dir.join("policy/judge-key.placeholder");
            std::fs::write(&key, "placeholder-no-judge-here\n")?;
            std::fs::set_permissions(&key, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
            let args = words(&[
                "--zone",
                "system",
                "--hello",
                "--act",
                "hello",
                "--gate",
                "--hello-by-rule",
                "--rules",
                "--key-file",
                &at("policy/judge-key.placeholder"),
                "--endpoint",
                "http://127.0.0.1:9/decisions",
                "--log-dir",
                &at("policy/log"),
                "--bus-root",
                &bus,
            ]);
            (args, &[] as &[(&str, &str)])
        };
        parts.push(Part {
            name,
            program,
            args,
            env,
        });
    }
    Ok((parts, missing))
}

/// One program to start: what it is called, its arguments and its switches.
#[derive(Debug)]
pub struct Part {
    pub name: &'static str,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: &'static [(&'static str, &'static str)],
}

fn private(folder: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

/// The parts whose binaries are in `bin`, their folders made in the lamp's `dir`, and a line for each one that is not.
/// `controls` is false when lamp-sim already runs one (`--controls`, a real voice).
pub fn parts(
    bin: &Path,
    bus_root: &Path,
    dir: &Path,
    boot_id: &str,
    controls: bool,
) -> io::Result<(Vec<Part>, Vec<String>)> {
    let bus = bus_root.display().to_string();
    let at = |name: &str| dir.join(name).display().to_string();
    let (mut parts, mut missing) = (Vec::new(), Vec::new());
    let mut add = |name: &'static str,
                   without: &str,
                   args: Vec<String>,
                   env: &'static [(&'static str, &'static str)]| {
        let program = bin.join(name);
        if program.is_file() {
            parts.push(Part {
                name,
                program,
                args,
                env,
            });
        } else {
            missing.push(format!("no {name} beside lamp-sim: {without} off"));
        }
    };

    private(&dir.join("schedule/store"))?;
    let mut schedule = words(&[
        "serve",
        "--enable",
        "--dir",
        &at("schedule/store"),
        "--socket",
        &at("schedule/call.sock"),
        "--zone",
        "system",
        "--bus-root",
        &bus,
        "--kernel-clock",
        "--boot-id",
        boot_id,
    ]);
    // Only Linux's kernel says whether the clock is set (`lamp_ipc::clock_synced`); elsewhere the developer's clock is taken.
    if !cfg!(target_os = "linux") {
        schedule.push("--trust-clock".to_owned());
    }
    add(
        SCHEDULE_PROGRAM,
        "timers and reminders are",
        schedule,
        SCHEDULE,
    );

    std::fs::write(dir.join("expression.json"), CATALOGUE)?;
    add(
        EXPRESSION_PROGRAM,
        "idle moves and expression/state are",
        words(&[
            "serve",
            "--enable",
            "--bus-root",
            &bus,
            "--catalogue",
            &at("expression.json"),
            "--zone",
            "system",
            "--kernel-clock",
            "--head-touch",
            "--clock-id",
            boot_id,
        ]),
        EXPRESSION,
    );

    if controls {
        match crate::controls::launch(bin, bus_root, boot_id) {
            Ok(launch) => parts.push(Part {
                name: crate::controls::PROGRAM,
                program: launch.program,
                args: launch.args,
                env: &[crate::controls::ROUTE],
            }),
            Err(_) => missing.push(format!(
                "no {} beside lamp-sim: controls/state is off",
                crate::controls::PROGRAM
            )),
        }
    }
    Ok((parts, missing))
}

/// What lamp-actions beside the kit is also given when lamp-schedule runs there: the unit's switches and the socket.
pub fn actions_environment(bin: &Path, dir: &Path) -> Vec<(String, String)> {
    if !bin.join(SCHEDULE_PROGRAM).is_file() {
        return Vec::new();
    }
    let mut env: Vec<(String, String)> = ACTIONS_SCHEDULE
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    env.push((
        "LAMP_SCHEDULE_SOCKET".to_owned(),
        dir.join("schedule/call.sock").display().to_string(),
    ));
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = crate::test_root().join(format!("lsm-parts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The `Environment=NAME=value` lines of a unit.
    fn switches(unit: &str) -> Vec<(&str, &str)> {
        unit.lines()
            .filter_map(|line| line.strip_prefix("Environment=")?.split_once('='))
            .collect()
    }

    #[test]
    fn each_part_has_its_units_switches_and_the_rest_are_named_as_left_out() {
        for (unit, given) in [
            (
                include_str!("../../../deploy/product/lamp-schedule.service"),
                SCHEDULE,
            ),
            (
                include_str!("../../../deploy/product/lamp-expression.service"),
                EXPRESSION,
            ),
        ] {
            let unit = switches(unit);
            for switch in given {
                assert!(unit.contains(switch), "{switch:?} differs from the unit");
            }
            for (name, _) in unit {
                assert!(
                    given.iter().any(|(given, _)| *given == name) || LEFT_OUT.contains(&name),
                    "{name} is a new switch of a unit: give it to the part or name it in LEFT_OUT"
                );
            }
        }
        let actions = switches(include_str!("../../../deploy/product/lamp-actions.service"));
        for switch in ACTIONS_SCHEDULE {
            assert!(actions.contains(switch), "{switch:?} differs from the unit");
        }
        let body = switches(include_str!("../../../deploy/product/lamp-body.service"));
        assert!(body.contains(&BODY));
    }

    #[test]
    fn only_the_parts_beside_lamp_sim_start_and_the_others_are_said() {
        let dir = folder("few");
        let (none, missing) = parts(&dir, &dir.join("bus"), &dir, "boot", true).unwrap();
        assert!(none.is_empty());
        assert_eq!(missing.len(), 3, "{missing:?}");
        assert!(actions_environment(&dir, &dir).is_empty());

        for name in ["lamp-schedule", "lamp-expression", "lamp-controls"] {
            std::fs::write(dir.join(name), "#!/bin/sh\n").unwrap();
        }
        let (all, missing) = parts(&dir, &dir.join("bus"), &dir, "boot", true).unwrap();
        assert_eq!(
            all.iter().map(|part| part.name).collect::<Vec<_>>(),
            ["lamp-schedule", "lamp-expression", "lamp-controls"]
        );
        assert!(missing.is_empty());
        assert!(dir.join("schedule/store").is_dir());
        assert!(dir.join("expression.json").is_file());
        assert!(
            actions_environment(&dir, &dir)
                .iter()
                .any(|(name, value)| name == "LAMP_SCHEDULE_SOCKET" && value.ends_with("call.sock"))
        );
        // `--controls` or a real voice already runs one.
        let (without, _) = parts(&dir, &dir.join("bus"), &dir, "boot", false).unwrap();
        assert_eq!(without.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
