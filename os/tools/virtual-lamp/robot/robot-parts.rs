// The virtual container has no installer or systemd. Stage the installed
// marker contract using the same reader as the product.
use pai_robot_file::{PARTS_DIR, RobotFile};
use std::{fs, io, path::Path};

fn main() -> io::Result<()> {
    let robot = RobotFile::installed()?.ok_or_else(|| io::Error::other("no robot.toml"))?;
    for part in robot.parts() {
        fs::File::create_new(Path::new(PARTS_DIR).join(part.as_str()))?;
    }
    Ok(())
}
