//! The factory's per-lamp body step (#1682): one read-only inspection of the
//! lamp at rest, torque off, made into the body's own `lamp.env`
//! (`pai_body::poses`). Never a motion controller: it writes no register.

use pai_body::calibration::UnitId;
use std::{ffi::OsString, path::PathBuf};

const USAGE: &str = "pai-body-measure --device ABSOLUTE_PATH --unit-id EXPLICIT_ID --lock-directory PRIVATE_ABSOLUTE_DIRECTORY [--write ABSOLUTE_FILE] [--seated | --low-stand]\n\nThe factory's per-lamp body step: reads the lamp at rest with torque off (pai-body-inspect's\nread-only plan: no register writes, no torque, no motion) and prints this lamp's own\nlamp.env (BODY_POSES: --home, --folded-arm, --stand, --pitch-window, --torque). With --write\nit also writes that file, which must not exist yet (/etc/pai/body/lamp.env on the product).\nRefused, with why, where the body would refuse the poses. {home}--gaze is not measured here (body.md).\nWith --seated the file holds only --home, --pitch-window and --torque on: a lamp whose first stand\nno person has confirmed yet, whose body then holds and moves the head and base only, never the arm (#2163).\nWith --low-stand it is lamp body v2's: the low stand from this lamp's own rest, servos let go at rest (--rest-lets-go on).\nStop the body and every other bus owner first. Linux only.\n\npai-body-measure first-stand --device ABSOLUTE_PATH --unit-id EXPLICIT_ID --lock-directory PRIVATE_ABSOLUTE_DIRECTORY --body-user USER [--bus-root DIR] [--say-socket FILE] [--lamp-env FILE] [--record FILE]\n\nA seated lamp's first stand, confirmed at the lamp (pai_body::first_stand, #2396): once someone is near\n(eyes/near on --bus-root's bus)\nit asks through the voice's say service, and a touch on the head or a button held a second, or a short\nspoken yes with a face near, is the yes;\nthen the body is stopped, the arm stood at 30% and 100% as the factory's steps stand it, this arm's\nstand written into --lamp-env (/etc/pai/body/lamp.env), and the body started again. A second touch\nwhile it moves stops it, and nothing is written. Nothing moves without the yes. As root.\n\npai-body-measure sweep --device ABSOLUTE_PATH --unit-id EXPLICIT_ID --lock-directory PRIVATE_ABSOLUTE_DIRECTORY --seconds N [--write ABSOLUTE_FILE]\n\nA hand sweep of each joint's range of motion (#3504, #3558): the same read-only plan, run again and\nagain on one open port for N seconds (1 to 600) while a person moves each joint from end to end. No\nregister is written; refused, with why, unless torque is off on all five. Prints each joint's arc, the\npositive way from one end to the other (one across the 0/4095 seam says so: elbow 3900-300), and a\nlamp.env comment line, \"# Swept by hand: ...\". With --write it appends that line to an existing\nlamp.env that has none yet, and changes nothing else. Stop the body and every other bus owner first.\nLinux only.\n\npai-body-measure let-go --device ABSOLUTE_PATH --unit-id EXPLICIT_ID --lock-directory PRIVATE_ABSOLUTE_DIRECTORY [--lamp-env FILE]\n\nBefore the power goes (#3697, docs/shutdown.md), once the body has stopped: reads each joint and, only\nfor a lamp that is down (the head within 20 counts of --lamp-env's --home, the arm of its --folded-arm\nwhen it has one), writes torque off to all five and reads each joint's torque back. A lamp found up keeps\nits torque. Prints one JSON line, each joint with where it was and its torque; exits 0 only when every\njoint reads back let go. As the body's user, never root. Linux only.\n";

/// [`USAGE`] with the home pitch clamp said from the code's own numbers
/// (`Limits::FOLDED.pitch_home`, `poses::HOME_PITCH_TOLERANCE`,
/// `body::WAKE_REACH`), never a copy of them. Linux only, as the body and
/// the read are.
#[cfg(target_os = "linux")]
fn usage() -> String {
    let (low, high) = pai_body::body::Limits::FOLDED.pitch_home;
    let tolerance = pai_body::poses::HOME_PITCH_TOLERANCE;
    let reach = pai_body::body::WAKE_REACH;
    USAGE.replacen(
        "{home}",
        &format!(
            "A home pitch\nwithin {tolerance} counts outside the body's home range ({low}..{high}) is the head on its stop: --home\ntakes the nearest edge and the file says so in a comment line. One over it (the side the head\nfalls) by more, within {reach}, is a head moved off home by a hand: --home keeps {high} and says so.\nFarther out it is refused, a head off its stop: fold it onto its stop and measure again. The clamp helps a body that wakes (pai-body's\n--wake, on unless given off): its start check also reads the live pitch, and lets it through\nonly to wake it home. "
        ),
        1,
    )
}

#[cfg(not(target_os = "linux"))]
fn usage() -> String {
    USAGE.replacen("{home}", "", 1)
}

#[derive(Debug)]
struct Arguments {
    device: PathBuf,
    unit_id: UnitId,
    lock_directory: PathBuf,
    write: Option<PathBuf>,
    /// Only the head's poses: no stand, no folded arm (#2163).
    seated: bool,
    /// Lamp body v2's poses (`poses::low_stand_lamp_env`).
    low_stand: bool,
}

fn bounded(path: &std::path::Path) -> bool {
    path.is_absolute()
        && path.as_os_str().len() <= 4096
        && path.to_str().is_some()
        && path.components().count() <= 64
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, &'static str> {
    let mut args = args.into_iter();
    let (mut device, mut unit_id, mut lock_directory, mut write) = (None, None, None, None);
    let (mut seated, mut low_stand) = (false, false);
    while let Some(key) = args.next() {
        if key == "--seated" {
            if seated {
                return Err("unknown or duplicate option");
            }
            seated = true;
            continue;
        }
        if key == "--low-stand" {
            if low_stand {
                return Err("unknown or duplicate option");
            }
            low_stand = true;
            continue;
        }
        if key == "--help" {
            if device.is_some()
                || unit_id.is_some()
                || lock_directory.is_some()
                || write.is_some()
                || seated
                || low_stand
            {
                return Err("--help must be used alone");
            }
            return if args.next().is_some() {
                Err("--help must be used alone")
            } else {
                Ok(None)
            };
        }
        let value = args.next().ok_or("every option requires a value")?;
        match key.to_str() {
            Some("--device") if device.is_none() => device = Some(PathBuf::from(value)),
            Some("--lock-directory") if lock_directory.is_none() => {
                lock_directory = Some(PathBuf::from(value))
            }
            Some("--write") if write.is_none() => write = Some(PathBuf::from(value)),
            Some("--unit-id") if unit_id.is_none() => {
                unit_id = Some(
                    UnitId::new(value.to_str().ok_or("unit ID must be UTF-8")?)
                        .map_err(|_| "invalid explicit unit ID")?,
                );
            }
            _ => return Err("unknown or duplicate option"),
        }
    }
    if seated && low_stand {
        return Err("--seated never stands: give it or --low-stand, not both");
    }
    let result = Arguments {
        device: device.ok_or("--device is required")?,
        unit_id: unit_id.ok_or("--unit-id is required")?,
        lock_directory: lock_directory.ok_or("--lock-directory is required")?,
        write,
        seated,
        low_stand,
    };
    if ![&result.device, &result.lock_directory]
        .into_iter()
        .chain(result.write.as_ref())
        .all(|path| bounded(path))
    {
        return Err("paths must be bounded absolute UTF-8 paths without parent traversal");
    }
    Ok(Some(result))
}

/// The file, written once: never over one already there (another lamp's
/// poses, or this one's measured before), readable by the body's unit.
fn write_new(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// When it was measured, for the file's comment: the wall clock in UTC.
fn measured_at() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60
    )
}

/// `first-stand`'s options, with the product's paths where none is given.
fn first_stand_options(
    args: impl IntoIterator<Item = OsString>,
) -> Result<pai_body::first_stand::Options, &'static str> {
    let mut args = args.into_iter();
    let mut values = std::collections::BTreeMap::new();
    while let Some(key) = args.next() {
        let key = key
            .into_string()
            .map_err(|_| "every option must be UTF-8")?;
        let value = args.next().ok_or("every option requires a value")?;
        let value = value
            .into_string()
            .map_err(|_| "every value must be UTF-8")?;
        if !matches!(
            key.as_str(),
            "--device"
                | "--unit-id"
                | "--lock-directory"
                | "--body-user"
                | "--bus-root"
                | "--say-socket"
                | "--lamp-env"
                | "--record"
                | "--presence-file"
        ) || values.insert(key, value).is_some()
        {
            return Err("unknown or duplicate option");
        }
    }
    // A first-stand line from before #10152 may still pass it: taken and ignored (eyes/near now).
    if values.remove("--presence-file").is_some() {
        eprintln!("pai-body-measure: --presence-file is no longer used: eyes/near (#10152)");
    }
    let mut take = |key: &str, default: Option<&str>| {
        values
            .remove(key)
            .or_else(|| default.map(str::to_owned))
            .ok_or("--device, --unit-id, --lock-directory and --body-user are required")
    };
    let unit_id = take("--unit-id", None)?;
    UnitId::new(&unit_id).map_err(|_| "invalid explicit unit ID")?;
    let exe = std::env::current_exe().map_err(|_| "cannot find this program's own path")?;
    let options = pai_body::first_stand::Options {
        unit_id,
        device: take("--device", None)?.into(),
        lock_directory: take("--lock-directory", None)?.into(),
        body_user: take("--body-user", None)?,
        bus_root: take("--bus-root", Some("/run/pai-bus"))?.into(),
        say_socket: take("--say-socket", Some("/run/pai-say/say.sock"))?.into(),
        lamp_env: take("--lamp-env", Some("/etc/pai/body/lamp.env"))?.into(),
        record: take("--record", Some("/var/lib/pai-body/first-stand.json"))?.into(),
        body: exe.with_file_name("pai-body"),
        measure: exe,
    };
    if ![
        &options.device,
        &options.lock_directory,
        &options.bus_root,
        &options.say_socket,
        &options.lamp_env,
        &options.record,
    ]
    .into_iter()
    .all(|path| bounded(path))
    {
        return Err("paths must be bounded absolute UTF-8 paths without parent traversal");
    }
    Ok(options)
}

/// `sweep`'s options (#3504).
#[derive(Debug)]
struct Sweep {
    device: PathBuf,
    unit_id: UnitId,
    lock_directory: PathBuf,
    seconds: u64,
    write: Option<PathBuf>,
}

fn sweep_options(args: impl IntoIterator<Item = OsString>) -> Result<Sweep, &'static str> {
    let mut args = args.into_iter();
    let mut values = std::collections::BTreeMap::new();
    while let Some(key) = args.next() {
        let key = key
            .into_string()
            .map_err(|_| "every option must be UTF-8")?;
        let value = args.next().ok_or("every option requires a value")?;
        let value = value
            .into_string()
            .map_err(|_| "every value must be UTF-8")?;
        if !matches!(
            key.as_str(),
            "--device" | "--unit-id" | "--lock-directory" | "--seconds" | "--write"
        ) || values.insert(key, value).is_some()
        {
            return Err("unknown or duplicate option");
        }
    }
    let required = "--device, --unit-id, --lock-directory and --seconds are required";
    let mut take = |key: &str| values.remove(key);
    let options = Sweep {
        device: take("--device").ok_or(required)?.into(),
        unit_id: UnitId::new(&take("--unit-id").ok_or(required)?)
            .map_err(|_| "invalid explicit unit ID")?,
        lock_directory: take("--lock-directory").ok_or(required)?.into(),
        seconds: take("--seconds")
            .ok_or(required)?
            .parse()
            .ok()
            .filter(|seconds| (1..=600).contains(seconds))
            .ok_or("--seconds must be a whole number from 1 to 600")?,
        write: take("--write").map(PathBuf::from),
    };
    if ![&options.device, &options.lock_directory]
        .into_iter()
        .chain(options.write.as_ref())
        .all(|path| bounded(path))
    {
        return Err("paths must be bounded absolute UTF-8 paths without parent traversal");
    }
    Ok(options)
}

/// Appends the sweep's line to a `lamp.env` already there, once: never
/// creates the file, never a second sweep line (one starting as `line`
/// does up to its colon, `poses::SWEPT_PREFIX`), nothing else changed.
fn append_swept(path: &std::path::Path, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    let prefix = line.split_inclusive(':').next().unwrap_or(line);
    let text = std::fs::read_to_string(path)?;
    if text.lines().any(|old| old.starts_with(prefix)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "it already has a sweep line; nothing was changed",
        ));
    }
    let gap = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let mut file = std::fs::OpenOptions::new().append(true).open(path)?;
    file.write_all(format!("{gap}{line}\n").as_bytes())?;
    file.sync_all()
}

#[cfg(not(target_os = "linux"))]
fn sweep(options: &Sweep) -> Result<(), Box<dyn std::error::Error>> {
    let _ = (
        &options.device,
        &options.unit_id,
        &options.lock_directory,
        options.seconds,
        &options.write,
        append_swept as fn(&std::path::Path, &str) -> std::io::Result<()>,
    );
    Err("the hand sweep requires Linux; no device was opened".into())
}

/// The hand sweep (#3504): the read-only plan on one open port for the
/// given seconds, each read's five positions fed to their joint's arc.
/// Every read must show torque off on all five (`poses::rest_read`), or
/// the sweep stops there, refused.
#[cfg(target_os = "linux")]
fn sweep(options: &Sweep) -> Result<(), Box<dyn std::error::Error>> {
    use pai_body::linux::{InspectionConfig, inspect_repeatedly};
    use pai_body::poses::{ArcTracker, JOINT_NAMES, rest_read, swept_line};
    let config = InspectionConfig::new(
        options.device.clone(),
        options.unit_id.clone(),
        options.lock_directory.clone(),
    )?;
    let mut arcs = [ArcTracker::default(); 5];
    let (mut reads, mut refused) = (0_u32, None);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(options.seconds);
    eprintln!(
        "pai-body-measure sweep: reading for {} s: move each joint by hand from one end to the other",
        options.seconds
    );
    let result = inspect_repeatedly(
        &config,
        || Ok(false),
        |report| match rest_read(report) {
            Ok(read) => {
                let positions = [read.yaw, read.shoulder, read.elbow, read.roll, read.pitch];
                for (arc, position) in arcs.iter_mut().zip(positions) {
                    arc.feed(position);
                }
                reads += 1;
                std::time::Instant::now() < until
            }
            Err(why) => {
                refused = Some(why);
                false
            }
        },
    );
    if let Some(why) = refused {
        return Err(format!("refused: {why}; nothing was written").into());
    }
    if !result.completed {
        let why = why_not(
            result.preparation_error.as_ref(),
            result
                .inspection
                .as_ref()
                .and_then(|report| report.fault.as_ref()),
            &result.cleanup.errors,
        );
        return Err(format!(
            "the read-only reads did not complete after {reads} ({why}); nothing was written"
        )
        .into());
    }
    let swept = arcs.map(|arc| arc.swept());
    println!("{reads} reads in {} s.", options.seconds);
    for (name, swept) in JOINT_NAMES.iter().zip(&swept) {
        match swept {
            Some(swept) => println!("{name}: {swept}, {}", swept.span()),
            None => println!("{name}: not read"),
        }
    }
    let line = swept_line(&swept);
    println!("{line}");
    if let Some(path) = &options.write {
        append_swept(path, &line).map_err(|error| format!("{}: {error}", path.display()))?;
        eprintln!(
            "pai-body-measure sweep: added the line to {}",
            path.display()
        );
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|first| first == "first-stand") {
        args.next();
        return match first_stand_options(args) {
            Err(error) => {
                eprintln!("{error}\n{}", usage());
                std::process::ExitCode::from(2)
            }
            Ok(options) => first_stand(&options),
        };
    }
    if args.peek().is_some_and(|first| first == "sweep") {
        args.next();
        let result = match sweep_options(args) {
            Err(error) => {
                eprintln!("{error}\n{}", usage());
                return std::process::ExitCode::from(2);
            }
            Ok(options) => sweep(&options),
        };
        return match result {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("pai-body-measure sweep: {error}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if args.peek().is_some_and(|first| first == "let-go") {
        args.next();
        return match let_go_arguments(args) {
            Err(error) => {
                eprintln!("{error}\n{}", usage());
                std::process::ExitCode::from(2)
            }
            Ok((arguments, lamp_env)) => let_go(&arguments, &lamp_env),
        };
    }
    let arguments = match parse(args) {
        Ok(None) => {
            print!("{}", usage());
            return std::process::ExitCode::SUCCESS;
        }
        Ok(Some(arguments)) => arguments,
        Err(error) => {
            eprintln!("{error}\n{}", usage());
            return std::process::ExitCode::from(2);
        }
    };
    match run(arguments) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pai-body-measure: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn first_stand(options: &pai_body::first_stand::Options) -> std::process::ExitCode {
    match pai_body::first_stand::run(options) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-first-stand: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn first_stand(_: &pai_body::first_stand::Options) -> std::process::ExitCode {
    eprintln!("pai-body-measure: first-stand is Linux only");
    std::process::ExitCode::FAILURE
}

/// `let-go`'s options: the rest read's port options, and `--lamp-env`
/// (the product's by default) in place of `--write` and `--seated`.
fn let_go_arguments(
    args: impl IntoIterator<Item = OsString>,
) -> Result<(Arguments, PathBuf), &'static str> {
    let mut rest = Vec::new();
    let mut lamp_env = None;
    let mut args = args.into_iter();
    while let Some(key) = args.next() {
        if key == "--lamp-env" && lamp_env.is_none() {
            lamp_env = Some(PathBuf::from(
                args.next().ok_or("every option requires a value")?,
            ));
        } else {
            rest.push(key);
        }
    }
    let arguments = parse(rest)?.ok_or("let-go takes options")?;
    let lamp_env = lamp_env.unwrap_or_else(|| PathBuf::from("/etc/pai/body/lamp.env"));
    if arguments.write.is_some() || arguments.seated || arguments.low_stand || !bounded(&lamp_env) {
        return Err("let-go takes --device, --unit-id, --lock-directory and --lamp-env");
    }
    Ok((arguments, lamp_env))
}

/// `--home` and `--folded-arm` of a lamp.env's `BODY_POSES`: the poses the
/// body runs on, so that the let-go judges the lamp down as its stop does.
/// A seated lamp has no `--folded-arm`, and its arm is not judged.
fn let_go_poses(lamp_env: &str) -> Result<([u16; 3], Option<[u16; 2]>), &'static str> {
    let poses = lamp_env
        .lines()
        .find_map(|line| {
            line.trim_end()
                .strip_prefix("BODY_POSES=\"")?
                .strip_suffix('"')
        })
        .ok_or("lamp.env has no BODY_POSES")?;
    let words: Vec<&str> = poses.split_whitespace().collect();
    let value = |key: &str| {
        words
            .windows(2)
            .find(|pair| pair[0] == key)
            .map(|pair| pair[1])
    };
    let numbers = |text: &str| -> Option<Vec<u16>> {
        text.split(',').map(|number| number.parse().ok()).collect()
    };
    let home = value("--home")
        .and_then(numbers)
        .and_then(|home| <[u16; 3]>::try_from(home).ok())
        .ok_or("BODY_POSES has no --home PITCH,ROLL,YAW")?;
    let folded = match value("--folded-arm") {
        None => None,
        Some(text) => Some(
            numbers(text)
                .and_then(|folded| <[u16; 2]>::try_from(folded).ok())
                .ok_or("BODY_POSES's --folded-arm is not SHOULDER,ELBOW")?,
        ),
    };
    Ok((home, folded))
}

/// `let-go` (#3697): once the body has stopped, a lamp found down is let
/// go, torque off on all five, and each joint read back; one found up keeps
/// its torque. Prints one JSON line; exits 0 only when every joint reads
/// back let go.
#[cfg(target_os = "linux")]
fn let_go(arguments: &Arguments, lamp_env: &std::path::Path) -> std::process::ExitCode {
    let poses = std::fs::read_to_string(lamp_env)
        .map_err(|error| format!("{}: {error}", lamp_env.display()))
        .and_then(|text| let_go_poses(&text).map_err(str::to_owned));
    let (home, folded) = match poses {
        Ok(poses) => poses,
        Err(error) => {
            eprintln!("pai-body-measure: let-go: {error}; nothing was written");
            return std::process::ExitCode::FAILURE;
        }
    };
    let config = match pai_body::linux::InspectionConfig::new(
        arguments.device.clone(),
        arguments.unit_id.clone(),
        arguments.lock_directory.clone(),
    ) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("pai-body-measure: let-go: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let result = pai_body::linux::let_go_once(&config, home, folded);
    println!("{}", serde_json::to_string(&result).unwrap_or_default());
    if result.let_go.as_ref().is_some_and(|out| out.let_go) {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(not(target_os = "linux"))]
fn let_go(_: &Arguments, _: &std::path::Path) -> std::process::ExitCode {
    let _ = let_go_poses as fn(&str) -> Result<([u16; 3], Option<[u16; 2]>), &'static str>;
    eprintln!("pai-body-measure: let-go is Linux only");
    std::process::ExitCode::FAILURE
}

/// The poses from a rest read, printed, and written when asked.
#[cfg(target_os = "linux")]
fn finish(
    arguments: &Arguments,
    report: &pai_body::inspection::InspectionReport,
) -> Result<(), Box<dyn std::error::Error>> {
    let read = pai_body::poses::rest_read(report)?;
    let form = if arguments.seated {
        pai_body::poses::seated_lamp_env
    } else if arguments.low_stand {
        pai_body::poses::low_stand_lamp_env
    } else {
        pai_body::poses::lamp_env
    };
    let text = form(arguments.unit_id.as_str(), &read, &measured_at())?;
    print!("{text}");
    if let Some(path) = &arguments.write {
        write_new(path, &text).map_err(|error| format!("{}: {error}", path.display()))?;
        eprintln!("pai-body-measure: wrote {}", path.display());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error>> {
    // The host parser is testable (the poses in the library's tests); no
    // device backend here.
    let _ = (
        arguments.unit_id,
        arguments.write,
        arguments.seated,
        arguments.low_stand,
        write_new as fn(&std::path::Path, &str) -> std::io::Result<()>,
        measured_at as fn() -> String,
    );
    Err("the read-only rest read requires Linux; no device was opened".into())
}

/// Why a read-only read stopped short, as its result says: the port's
/// preparation (the lock folder, the device, its settings) first, then the
/// plan's own fault, then the port's cleanup; never only "did not complete"
/// (lamp-75c9, 28 Oct: a lock folder refused, twice, with no word of why).
#[cfg(target_os = "linux")]
fn why_not(
    preparation: Option<&pai_body::linux::Diagnostic>,
    fault: Option<&pai_body::inspection::Fault>,
    cleanup: &[pai_body::linux::Diagnostic],
) -> String {
    let said = |diagnostic: &pai_body::linux::Diagnostic| {
        format!("{}: {}", diagnostic.operation, diagnostic.detail)
    };
    match (preparation, fault, cleanup.first()) {
        (Some(preparation), _, _) => said(preparation),
        (None, Some(fault), _) => fault_said(fault),
        (None, None, Some(cleanup)) => said(cleanup),
        (None, None, None) => "no reason was reported".into(),
    }
}

/// The read plan's fault in words, from its serialized form, for a person
/// at the lamp (Sixth's P3 on #3919): `plan: clock regression`, or
/// `plan: deadline (partial_bytes 2, pending_ids [3, 4])`, its fields by
/// name and one with no value left out.
#[cfg(target_os = "linux")]
fn fault_said(fault: &pai_body::inspection::Fault) -> String {
    let Ok(serde_json::Value::Object(mut fields)) = serde_json::to_value(fault) else {
        return format!("plan: {fault:?}");
    };
    let kind = match fields.remove("kind") {
        Some(serde_json::Value::String(kind)) => kind.replace('_', " "),
        _ => format!("{fault:?}"),
    };
    let mut fields: Vec<_> = fields
        .into_iter()
        .filter(|(_, value)| !value.is_null())
        .collect();
    fields.sort_by(|(one, _), (other, _)| one.cmp(other));
    let rest: Vec<String> = fields
        .iter()
        .map(|(name, value)| match value {
            serde_json::Value::String(text) => format!("{name} {text}"),
            serde_json::Value::Array(items) => format!(
                "{name} [{}]",
                items
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            other => format!("{name} {other}"),
        })
        .collect();
    if rest.is_empty() {
        format!("plan: {kind}")
    } else {
        format!("plan: {kind} ({})", rest.join(", "))
    }
}

#[cfg(target_os = "linux")]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error>> {
    use pai_body::linux::{InspectionConfig, inspect_once};
    let config = InspectionConfig::new(
        arguments.device.clone(),
        arguments.unit_id.clone(),
        arguments.lock_directory.clone(),
    )?;
    let result = inspect_once(&config, || Ok(false));
    let report = result
        .inspection
        .as_ref()
        .filter(|_| result.completed)
        .ok_or_else(|| {
            format!(
                "the read-only inspection did not complete ({}); nothing was written",
                why_not(
                    result.preparation_error.as_ref(),
                    result
                        .inspection
                        .as_ref()
                        .and_then(|report| report.fault.as_ref()),
                    &result.cleanup.errors,
                )
            )
        })?;
    finish(&arguments, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read that stops short says why (lamp-75c9, 28 Oct): the port's
    /// preparation first, then the plan's fault, then its cleanup.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_read_that_stops_short_says_why() {
        let lock = pai_body::linux::Diagnostic {
            operation: "pre_open_lock",
            code: None,
            detail: "lock directory ancestor has an untrusted owner".into(),
        };
        let close = pai_body::linux::Diagnostic {
            operation: "tty_close",
            code: Some(5),
            detail: "input/output error".into(),
        };
        assert_eq!(
            why_not(Some(&lock), None, std::slice::from_ref(&close)),
            "pre_open_lock: lock directory ancestor has an untrusted owner"
        );
        assert_eq!(
            why_not(
                None,
                Some(&pai_body::inspection::Fault::ClockRegression),
                &[]
            ),
            "plan: clock regression"
        );
        assert_eq!(
            why_not(
                None,
                Some(&pai_body::inspection::Fault::Deadline {
                    pending_ids: vec![3, 4],
                    partial_bytes: 2,
                }),
                &[]
            ),
            "plan: deadline (partial_bytes 2, pending_ids [3, 4])"
        );
        assert_eq!(
            why_not(
                None,
                Some(&pai_body::inspection::Fault::Io {
                    operation: "tty_read",
                    code: None,
                    detail: "input/output error".into(),
                }),
                &[]
            ),
            "plan: io (detail input/output error, operation tty_read)"
        );
        assert_eq!(
            why_not(None, None, &[close]),
            "tty_close: input/output error"
        );
        assert_eq!(why_not(None, None, &[]), "no reason was reported");
    }
    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    /// #5759: the let-go reads `--home` and `--folded-arm` from every kept
    /// `lamp.env` and `measured.env` (tests/fixtures/stores), so a later build still judges a
    /// shipped lamp down before the power goes.
    #[test]
    fn let_go_reads_every_kept_lamp_env() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/stores");
        let mut read = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !(name.starts_with("lamp-env-") || name.starts_with("measured-env-")) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Written out by hand, so a reader that changes what a kept
            // number means fails.
            let pinned = match name.as_str() {
                "lamp-env-06c1-by-hand-2026-10-16" => ([1772, 2057, 2034], Some([2050, 2059])),
                "lamp-env-fc4b-factory-2026-10-30" => ([1817, 2085, 2028], Some([2048, 1946])),
                "lamp-env-standing-2026-11-09" | "lamp-env-stood-swept-2026-11-09" => {
                    ([1772, 2057, 2034], Some([2050, 2059]))
                }
                "measured-env-seated-2026-11-09" => ([1772, 2057, 2034], None),
                _ => panic!("{name}: a kept poses file with no numbers pinned here"),
            };
            assert_eq!(let_go_poses(&text), Ok(pinned), "{name}");
            read += 1;
        }
        assert!(read >= 5, "{read}");
    }

    #[test]
    fn let_go_reads_home_and_the_folded_arm_from_lamp_env() {
        let standing = "# read\nBODY_POSES=\"--home 1916,2049,2041 --folded-arm 2046,2046 --stand 1772,2049,2041,2633,2603 --pitch-window 1740,2030 --torque on\"\n";
        assert_eq!(
            let_go_poses(standing),
            Ok(([1916, 2049, 2041], Some([2046, 2046])))
        );
        let seated = "BODY_POSES=\"--home 1772,2057,2034 --pitch-window 1740,2030 --torque on\"\n";
        assert_eq!(let_go_poses(seated), Ok(([1772, 2057, 2034], None)));
        for bad in [
            "",
            "BODY_POSES=\"--pitch-window 1740,2030\"",
            "BODY_POSES=\"--home 1,2\"",
            "BODY_POSES=\"--home 1,2,3 --folded-arm 4\"",
        ] {
            assert!(let_go_poses(bad).is_err(), "{bad}");
        }
        let base = [
            "--device",
            "/dev/ttyACM0",
            "--unit-id",
            "lamp-a63e",
            "--lock-directory",
            "/run/pai-locks/motor",
        ];
        let (_, lamp_env) = let_go_arguments(args(&base)).unwrap();
        assert_eq!(lamp_env, PathBuf::from("/etc/pai/body/lamp.env"));
        let mut more = base.to_vec();
        more.extend(["--lamp-env", "/tmp/lamp.env"]);
        assert_eq!(
            let_go_arguments(args(&more)).unwrap().1,
            PathBuf::from("/tmp/lamp.env")
        );
        for flag in ["--seated", "--low-stand"] {
            assert!(let_go_arguments(args(&[&more[..], &[flag]].concat())).is_err());
        }
    }

    #[test]
    fn it_needs_its_device_unit_and_lock_and_takes_nothing_that_moves() {
        let base = [
            "--device",
            "/dev/ttyACM0",
            "--unit-id",
            "lamp-cb94",
            "--lock-directory",
            "/home/orangepi/locks",
        ];
        assert!(parse(args(&base)).unwrap().unwrap().write.is_none());
        let mut writing = base.to_vec();
        writing.extend(["--write", "/etc/pai/body/lamp.env"]);
        assert_eq!(
            parse(args(&writing)).unwrap().unwrap().write.as_deref(),
            Some(std::path::Path::new("/etc/pai/body/lamp.env"))
        );
        for bad in [
            vec![],
            base[..4].to_vec(),
            [&base[..], &["--torque", "on"]].concat(),
            [&base[..], &["--write", "lamp.env"]].concat(),
            [&base[..], &["--write", "/etc/../lamp.env"]].concat(),
        ] {
            assert!(parse(args(&bad)).is_err(), "{bad:?}");
        }
        assert!(parse(args(&["--help"])).unwrap().is_none());
    }

    /// #2163: `--seated` takes no value, once, anywhere; the plain form stays the default.
    #[test]
    fn seated_is_a_flag_given_once() {
        let base = [
            "--device",
            "/dev/ttyACM0",
            "--unit-id",
            "lamp-a63e",
            "--lock-directory",
            "/var/lib/pai-locks/motor",
        ];
        assert!(!parse(args(&base)).unwrap().unwrap().seated);
        let seated = parse(args(
            &[
                &["--seated"][..],
                &base[..],
                &["--write", "/var/lib/pai-body/measured.env"],
            ]
            .concat(),
        ))
        .unwrap()
        .unwrap();
        assert!(seated.seated);
        assert_eq!(
            seated.write.as_deref(),
            Some(std::path::Path::new("/var/lib/pai-body/measured.env"))
        );
        for bad in [
            [&base[..], &["--seated", "--seated"]].concat(),
            vec!["--seated", "--help"],
            vec!["--seated"],
        ] {
            assert!(parse(args(&bad)).is_err(), "{bad:?}");
        }
    }

    /// Lamp body v2: `--low-stand` is a flag given once, never with `--seated`, and off unless given.
    #[test]
    fn low_stand_is_a_flag_given_once_and_never_seated() {
        let base = [
            "--device",
            "/dev/ttyACM0",
            "--unit-id",
            "lamp-a63e",
            "--lock-directory",
            "/run/pai-locks/motor",
        ];
        assert!(!parse(args(&base)).unwrap().unwrap().low_stand);
        let low = parse(args(&[&["--low-stand"][..], &base[..]].concat()))
            .unwrap()
            .unwrap();
        assert!(low.low_stand && !low.seated);
        for bad in [
            [&base[..], &["--low-stand", "--low-stand"]].concat(),
            [&base[..], &["--low-stand", "--seated"]].concat(),
            [&base[..], &["--low-stand", "on"]].concat(),
            vec!["--low-stand", "--help"],
        ] {
            assert!(parse(args(&bad)).is_err(), "{bad:?}");
        }
    }

    /// #2163: the generic package's oneshot reads seated, into its own
    /// state folder and never the confirmed file, as the parts' account, and
    /// stays active so the keeper does not wait on it; the generic body
    /// requires it and takes the confirmed poses over the seated ones. Read
    /// from the unit files themselves.
    #[test]
    fn the_generic_units_read_seated_once_and_the_confirmed_poses_win() {
        const MEASURE: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/units/pai-body-measure.service"
        ));
        const BODY: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/units/pai-body.service"
        ));
        let settings = |unit: &'static str, key: &str| -> Vec<&'static str> {
            unit.lines()
                .filter_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                .collect()
        };
        assert_eq!(settings(MEASURE, "Type"), ["oneshot"]);
        assert_eq!(settings(MEASURE, "RemainAfterExit"), ["yes"]);
        assert_eq!(settings(MEASURE, "User"), ["@LAMP_USER@"]);
        assert_eq!(settings(MEASURE, "StateDirectory"), ["pai-body"]);
        let exec = settings(MEASURE, "ExecStart")[0];
        // Nothing read where either file is there.
        for path in [
            "[ -e /etc/pai/body/lamp.env ]",
            "[ -e /var/lib/pai-body/measured.env ]",
        ] {
            assert!(exec.contains(path), "{path}");
        }
        let command = exec
            .split_once("exec ")
            .and_then(|(_, rest)| rest.strip_suffix('\''))
            .expect("the read is exec'd last");
        let words: Vec<&str> = command
            .split_whitespace()
            .skip(1)
            .map(|word| match word {
                "@SERVO_DEVICE@" => "/dev/ttyACM0",
                "@UNIT_ID@" => "lamp-a63e",
                "@MOTOR_LOCK_DIR@" => "/var/lib/pai-locks/motor",
                word => word,
            })
            .collect();
        let read = parse(args(&words)).unwrap().unwrap();
        assert!(read.seated);
        assert_eq!(
            read.write.as_deref(),
            Some(std::path::Path::new("/var/lib/pai-body/measured.env"))
        );
        assert!(!MEASURE.contains("--write /etc/"));

        assert!(settings(BODY, "Requires").contains(&"pai-body-measure.service"));
        assert!(
            settings(BODY, "After")
                .iter()
                .any(|after| after.contains("pai-body-measure.service"))
        );
        // The later EnvironmentFile wins: the confirmed poses over the seated.
        assert_eq!(
            settings(BODY, "EnvironmentFile"),
            ["-/var/lib/pai-body/measured.env", "-/etc/pai/body/lamp.env"]
        );
        assert!(settings(BODY, "ExecStart")[0].ends_with(" $BODY_POSES"));
    }

    #[test]
    fn the_file_is_written_once_and_never_over_another() {
        let path = std::env::temp_dir().join(format!("lamp-env-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        write_new(&path, "BODY_POSES=\"--home 1,2,3\"\n").unwrap();
        assert!(write_new(&path, "BODY_POSES=\"--home 4,5,6\"\n").is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "BODY_POSES=\"--home 1,2,3\"\n"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sweep_needs_its_device_unit_lock_and_seconds() {
        let base = [
            "--device",
            "/dev/ttyACM0",
            "--unit-id",
            "lamp-3e83",
            "--lock-directory",
            "/var/lib/pai-locks/motor",
            "--seconds",
            "25",
        ];
        let options = sweep_options(args(&base)).unwrap();
        assert_eq!((options.seconds, options.write), (25, None));
        let writing = sweep_options(args(
            &[&base[..], &["--write", "/etc/pai/body/lamp.env"]].concat(),
        ))
        .unwrap();
        assert_eq!(
            writing.write.as_deref(),
            Some(std::path::Path::new("/etc/pai/body/lamp.env"))
        );
        for bad in [
            base[..6].to_vec(),
            [&base[..6], &["--seconds", "0"]].concat(),
            [&base[..6], &["--seconds", "601"]].concat(),
            [&base[..6], &["--seconds", "ten"]].concat(),
            [&base[..], &["--seconds", "25"]].concat(),
            [&base[..], &["--torque", "on"]].concat(),
            [&base[..], &["--write", "lamp.env"]].concat(),
        ] {
            assert!(sweep_options(args(&bad)).is_err(), "{bad:?}");
        }
    }

    /// The sweep's line goes only into a file already there, once, after
    /// what it holds, which stays as it was.
    #[test]
    fn the_sweep_line_is_appended_once_to_an_existing_file() {
        let path = std::env::temp_dir().join(format!("lamp-env-sweep-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let line = "# Swept by hand: yaw 855-3283, shoulder 2056-3989, elbow 3900-300 (across the seam), roll 1223-3237, pitch 1470-3103.";
        assert!(append_swept(&path, line).is_err());
        assert!(!path.exists());
        let poses = "# lamp-3e83\nBODY_POSES=\"--home 1,2,3\"";
        std::fs::write(&path, poses).unwrap();
        append_swept(&path, line).unwrap();
        assert!(append_swept(&path, line).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{poses}\n{line}\n")
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn measured_at_is_a_utc_minute() {
        let at = measured_at();
        assert_eq!(at.len(), 17, "{at}");
        assert!(at.starts_with("20") && at.ends_with('Z') && at.as_bytes()[10] == b'T');
    }
}
