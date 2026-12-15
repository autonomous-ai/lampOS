//! Check every v2 robot through the same reader used at install time.
use lamp_robot_file::{Part, RobotFile};
use std::{fs, path::Path};

#[test]
fn every_robot_is_compliant() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let robots = workspace.join("../robots");
    let mut found = Vec::new();
    for entry in fs::read_dir(&robots).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let path = dir.join("robot.toml");
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(meta) if meta.is_file() => {}
            _ => panic!("{} must be a readable regular file", path.display()),
        }
        let robot =
            RobotFile::read_robot(&dir).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        assert!(robot.has(Part::Voice), "{} needs voice", robot.id);
        let expected: &[Part] = match robot.id.as_str() {
            "lamp" => &Part::ALL,
            "reachy-mini" => &[Part::Voice, Part::Ears, Part::Eyes, Part::Body],
            "unitree-go2w" => &[Part::Voice],
            _ => continue,
        };
        assert_eq!(robot.parts().count(), expected.len(), "{}", robot.id);
        for &part in expected {
            assert!(robot.has(part), "{} lacks {}", robot.id, part.as_str());
        }
        found.push(robot.id);
    }
    found.sort();
    assert_eq!(found, ["lamp", "reachy-mini", "unitree-go2w"]);
}

#[test]
fn standalone_lamp_matches_the_repository() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lamp = fs::read(workspace.join("../robots/lamp/robot.toml")).unwrap();
    let copy = fs::read(workspace.join("deploy/robots/lamp/robot.toml")).unwrap();
    assert!(
        lamp == copy,
        "standalone lamp manifest differs from robots/lamp/robot.toml"
    );
}

#[test]
fn compliance_uses_the_strict_robot_reader() {
    let fields = "id = \"test\"\nname = \"Test\"\ndescribe = \"A stationary test robot.\"\n";
    let minimal = format!("{fields}[voice]\n");
    let robot = RobotFile::parse(&minimal).unwrap();
    assert_eq!(robot.parts().collect::<Vec<_>>(), [Part::Voice]);
    assert!(robot.check_folder(Path::new("robots/other")).is_err());
    for invalid in [
        fields.to_owned(),
        format!("schema = 2\n{minimal}"),
        format!("parts = [\"voice\"]\n{minimal}"),
        format!("soul = \"SOUL.md\"\n{minimal}"),
        format!("{minimal}[unknown]\n"),
        format!("{minimal}[limits]\nspeed = nan\n"),
    ] {
        assert!(RobotFile::parse(&invalid).is_err(), "accepted {invalid:?}");
    }
}
