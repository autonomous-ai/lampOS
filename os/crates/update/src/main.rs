//! `lamp-update`: a lamp keeps its lampOS current by itself
//! (docs/updates.md). On the lamp: `check` says what the newest build of
//! its channel would change, `once` does one round, `serve` one round
//! every so often. Where builds are made: `manifest` and `sign`.
use pai_update::{
    Config, Outcome, World,
    fetch::Web,
    install::{self, Host, Install, System},
    judge::UnitState,
    manifest, own, publish, round,
    world::{BusEars, Deaf, Ears, Monotonic, Statvfs, Systemctl, Systemd},
};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::Duration,
};

const USAGE: &str = "\
lamp-update check|once|serve --channel-url URL [--channel NAME] [--key-file PATH] [--lamp NAME]
                             [--apply on|off] [--every-s N] [--quiet-wait-s N] [--watch-s N]
                             [--keep-free-mb N] [--root DIR] [--bus-root DIR]
lamp-update migration-check|migrate --channel-url URL --release-sha256 HEX
lamp-update migrate --check [--root DIR]
lamp-update migrate-back --release-sha256 HEX
lamp-update migration-health
lamp-update install --channel-url URL [--channel NAME] [--key-file PATH] [--setup on|off] [--robot PATH]
lamp-update harness-off
lamp-update harness-on
lamp-update harness-install
lamp-update agents-preinstall
lamp-update back
lamp-update apply
lamp-update writer-probe
lamp-update writer-refresh
lamp-update sdk-refresh
lamp-update retire-rename
lamp-update check-units --cat FILE [--product DIR] [--image DIR [--variant NAME]]
lamp-update manifest --binaries DIR --deploy DIR --skills DIR --channel NAME --sequence N --commit SHA --files-url URL
                     [--min-updater N] [--models FILE] [--settings on|off] [--image DIR | --journal-image DIR]
lamp-update sign --key-file PRIVATE --manifest FILE --out FILE
lamp-update public-key --key-file PRIVATE
lamp-update --help

check   says what the newest build of the channel would change on this lamp, and
        writes nothing (with any --apply).
once    one round: with --apply on, fetches what changed, installs it beside the old
        build, switches at a quiet moment (nobody heard or answered for 45 s, or the
        lamp asleep or muted), watches each part for --watch-s (60) and puts the
        previous build back if one is not well. Without --apply on (the default) it is check.
serve   a round every --every-s (900), until stopped; with --apply on, the app's
        Check for update (update/check) starts the next one sooner.
install lampOS on a blank lamp (docs/install.md): the newest build's binary of every
        product part, in its folder with its current link; the product units, tmpfiles,
        users and zone; enables the lamp and starts nothing. Run again, it changes
        nothing. As root, on the lamp itself.
region  the name and time servers for the region lamp-cloud keeps (docs/install.md, #6256):
        China's only on a lamp placed in China. As root; lamp-region.service runs it.
body-port starts lamp-body again when it had given up after its failed starts, and does
        nothing otherwise (#8594). As root; lamp-body-port.service runs it each time the
        servo port appears.
harness-off undoes install's Harness at boot, and only that: as lampos, the Harness CLI's
        `harness service uninstall` and `harness stop`, then `loginctl disable-linger
        lampos`, then install's record of it. Harness itself, its sign-in and the
        lampos user stay; what Harness still has is said, never stopped. Without the
        record it changes nothing. As root, on the lamp itself.
harness-on puts Harness on a lamp lampOS is installed on: without Harness at
        /usr/local/bin/harness, Harness's own installer run as lampos (HOME
        /var/lib/lampos-tasks) and linked there; then Harness at boot as install sets
        it; then lamp-tasks started again. Signing in is the person's. Run again, it
        changes nothing. As root, on the lamp itself.
harness-install run by lamp-update-harness.service, which a `serve` round starts with
        LAMP_HARNESS_AT_ONBOARDING=on while Harness is missing (#5197): harness-on's
        install alone, through the manifest the round pinned if it named one (its sha256
        checked first), recorded for update/status; no Harness at boot, no daemon. Then
        Hermes after it, pinned, as lampos, only in its quiet window and watched by
        serve while it runs (#5978); with LAMP_HERMES_SKILLS (on by default on a
        product lamp), its namespace shows lamp-skills' socket (#6128); with
        lamp-control's control socket alone (#6306). Then OpenClaw
        after Hermes (off with Harness off): a pinned Node 24 and the pinned openclaw package,
        as lampos, in the same namespace and the same window, taking turns with Hermes,
        with its gateway lamp-openclaw-gateway.service on loopback, enabled and always
        on while the switch is (disabled and stopped with it off); with
        LAMP_OPENCLAW_SKILLS (on by default on a product lamp) its namespace shows
        lamp-skills' socket (#6226). Then Codex and Claude Code, each only when the
        app's tap asked for it with LAMP_CODEX_ON_LAMP / LAMP_CLAUDE_ON_LAMP `tap`
        (off by default; npm runs on OpenClaw's Node, there under Harness): the
        pinned npm package as lampos into its own folder, its wrapper in
        /usr/local/bin (#9646, #9647);
        with the switch off, taken out, its folder with it.
agents-preinstall  on an image being built, in its root after install --setup on
        (#7274): Harness, Hermes and OpenClaw as a round on a product lamp would ask
        for them (each missing one's ask written as the round writes it, OpenClaw's
        gateway unit too), installed by harness-install's one-shot; systemctl is
        skipped (no systemd on an image), so the lamp's first round after setup starts
        the gateway. Ends with 1 unless every part wanted is there. As root, under
        pivot_root (not chroot: the installs need a user namespace).
back    lamp-update-back (installed as /usr/local/lib/lampos/lamp-update-back, started by
        lamp-update.service's failure and its timer): when lamp-update switched to its own
        new build (LAMP_UPDATE_SELF=on) and that build has not confirmed itself, and
        lamp-update is not running or 10 minutes have passed, update/current names the
        old build again, the new one is refused, and lamp-update is started again.
        Otherwise it changes nothing. As root, on the lamp itself.
apply   lamp-update-apply (lamp-update-back apply, started by a round with
        LAMP_UPDATE_APPLY=on): the request the round staged in its records, done. It
        writes the build's settings and tmpfiles, each only where the lamp still has the
        build's before, keeps a file as it was before its first write, and puts them back
        when asked. Without a request it changes nothing. As root, on the lamp itself.
writer-probe prints one line, `lamp-update writer-probe 1 <sha256>`, the SHA-256 of the
        file it runs from, and changes nothing: a copy is run so before it is put at a
        fixed path (#3689).
writer-refresh puts this lamp-update at the settings writer's fixed path, the copy
        there kept as lamp-update-back.prev, once a copy beside it answers writer-probe.
        Run as root by lamp-update-writer.service, which a round starts; by hand only
        with no round at work (#3689).

  --channel-url   the channel's folder, https://.../ or file:///.../, ending in /
  --channel       the channel followed (lamp-voice)
  --key-file      the lamp's public key, base64 (/etc/lampOS/update/key.pub)
  --setup         install: on also writes setup's two settings, so a lamp without
                  setup's marker starts setup at boot (off)
  --lamp          this lamp's name, which of the build's lamp folders is its own
                  (the host name in ROOT/etc/hostname)
  --quiet-wait-s  how long a round waits for a quiet moment (3600)
  --keep-free-mb  room kept free on the disk beyond the new build (256)
  --root          the filesystem the lamp's paths are under (/), for tests
  --bus-root      the bus (LAMP_BUS_ROOT, or /run/lampos-bus)

check-units  says whether a lamp runs exactly the product's units (docs/install.md):
          --cat is what `systemctl cat 'lamp-*.service' 'lamp-*.timer' 'lampos*'`
          printed on it, saved as a file; the product is this program's own units, or
          the `deploy/product/` folder given with --product. Each product unit is
          `same`, `missing` or its differing lines; every drop-in, every unit the
          product has no file for, and every unit not in /etc/systemd/system/ is said.
          The image's own units that updates carry are the image's, not extra: with
          --image (robots/lamp) each is compared with --variant's (standard), else said.
          It ends with 0 when everything is the same and nothing else is found, 1 when
          not, and 2 for a wrong option or a file it cannot read.

manifest  writes DIR/manifest.json for the binaries in --binaries, the units of
          each lamp folder (one with a LAMP.md) in --deploy, copied beside them, and
          the product skills of --skills (skills), written beside them as
          lamp-product-skills.
          --min-updater N: the oldest updater that can apply the build (left out:
          any). It must carry lamp-update, and N is at most this program's updater.
          --models FILE: the models in FILE (deploy/product/models.json's form) are
          carried, and N is then at least 2.
          --settings on: the product's settings and tmpfiles are carried, and N is
          then at least 3; with them setup's reset plan, and N is then at least 5.
          With --deploy/product present this is the default; --settings off
          explicitly leaves them out. Ordinary product services require N >= 6.
          --image DIR: the image's own files of DIR (robots/lamp: its rootfs and each
          variant's override), each listed in --deploy's image/shipped.json, are
          carried, and N is then at least 4.
          --journal-image DIR: carry only the journal files for each variant.
sign      writes the signed envelope (lampos-manifest.json) for a manifest, with a
          private key: an unencrypted PKCS#8 Ed25519 key in base64.
product-skills writes into --out the skill folders a lamp gets from --skills
          (skills), as a round places them: for the native virtual lamp's bundle.
public-key prints the public key of a private key, in base64: what a lamp is given.

check and once end with 0 when up to date, switched, or only saying what they would
do; 1 when refused, put back or failed; 3 when the channel cannot be reached (nothing
changed); 4 when no quiet moment came, or another lamp-update or setup's helper held the
lock (nothing switched). A wrong option ends with 2.
";

fn usage() -> ExitCode {
    eprint!("{USAGE}");
    ExitCode::from(2)
}

// Old oneshots can enter through update/current without going through
// serve. Recovery (back), dry checks, and self-probes remain available.
fn waits_for_product(command: &str, root: &Path) -> bool {
    // An old-OS round's ask to judge a refreshed writer is run: no refresh,
    // no SDK, only its kept copy removed or renamed back (#11603).
    if command == "writer-refresh"
        && pai_update::writer_swap::judgement_asked(
            &root.join(pai_update::install::RECORDS.trim_start_matches('/')),
        )
    {
        return false;
    }
    matches!(
        command,
        "region"
            | "body-port"
            | "harness-install"
            | "harness-on"
            | "harness-off"
            | "agents-preinstall"
            | "writer-refresh"
            | "sdk-refresh"
            | "apply"
    ) && pai_update::migration::updater_only(root)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = arguments.split_first() else {
        return usage();
    };
    // A dry check has a separate grammar. Invalid arguments must never
    // fall through to the command which starts a real switch.
    if command == "migrate" && rest.first().is_some_and(|s| s == "--check") {
        let root = match &rest[1..] {
            [] => None,
            [flag, dir] if flag == "--root" && !dir.is_empty() => Some(Path::new(dir)),
            _ => return usage(),
        };
        return match pai_update::migration::job::precheck_with(
            root,
            |path| println!("will install {path}"),
            |line| println!("{line}"),
        ) {
            Ok(()) => {
                println!(
                    "migration {} checks passed, no grant checked or changes made",
                    if root.is_some() { "snapshot" } else { "host" }
                );
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("lamp-update: {why}");
                ExitCode::FAILURE
            }
        };
    }
    let Some(options) = options(rest) else {
        return usage();
    };
    if waits_for_product(command, Path::new("/")) {
        eprintln!("lamp-update: {command} waits for product migration");
        // These two are boot/device notifications, not acknowledgements
        // of a queued install. Leave the old systemd graph healthy.
        return if matches!(command.as_str(), "region" | "body-port") {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let result = match command.as_str() {
        "--help" => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        "check" | "once" | "serve" => return on_the_lamp(command, &options),
        "migration-health" if options.is_empty() => {
            match pai_update::migration::job::held_health(Path::new("/var/lib/lampos-update")) {
                Ok(report) => {
                    println!("{report}");
                    return ExitCode::FAILURE;
                }
                Err(why) => Err(why),
            }
        }
        "migration-check" | "migrate" | "migrate-back" | "stable-migration-job" => {
            migration(command, &options)
        }
        "install" => install(&options),
        "region" => region(&options),
        "body-port" => body_port(&options),
        "harness-off" => harness_off(&options),
        "harness-on" => harness_on(&options),
        "harness-install" => harness_install(&options),
        "agents-preinstall" => agents_preinstall(&options),
        "back" => back(&options),
        "apply" => apply(&options),
        "writer-probe" => writer_probe(&options),
        "writer-refresh" => writer_refresh(&options),
        "sdk-refresh" if rest.is_empty() => sdk_refresh(),
        "retire-rename" if rest.is_empty() => pai_update::migration::transaction::retire::reset(),
        "check-units" => return check_units(&options),
        "manifest" => make_manifest(&options),
        "product-skills" => write_product_skills(&options),
        "sign" => sign(&options),
        "public-key" => public_key(&options),
        _ => return usage(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("lamp-update: {why}");
            ExitCode::FAILURE
        }
    }
}

/// `lamp-update check-units`: 0 when the lamp runs exactly the product's
/// units, 1 when not, 2 for a wrong option or a file that cannot be read, so
/// a script tells a bad input from a lamp that differs (Twelve on #1346).
fn check_units(options: &BTreeMap<String, String>) -> ExitCode {
    use pai_update::check_units;
    if options
        .keys()
        .any(|name| !["cat", "product", "image", "variant"].contains(&name.as_str()))
    {
        return usage();
    }
    let Some(cat) = options.get("cat") else {
        return usage();
    };
    let product = match options.get("product") {
        Some(folder) => match check_units::from_folder(Path::new(folder)) {
            Ok(units) => units,
            Err(why) => {
                eprintln!("lamp-update: {why}");
                return ExitCode::from(2);
            }
        },
        None => check_units::embedded(),
    };
    let printed = match fs::read_to_string(cat) {
        Ok(text) => check_units::parse(&text),
        Err(error) => {
            eprintln!("lamp-update: {cat}: {error}");
            return ExitCode::from(2);
        }
    };
    let image = match options.get("image") {
        None => None,
        Some(lamp) => {
            let shipped = pai_update::image::shipped_from(pai_update::image::SHIPPED)
                .and_then(|shipped| pai_update::image::from_tree(Path::new(lamp), &shipped));
            match shipped {
                Ok(files) => Some(check_units::image_units(
                    &files,
                    options
                        .get("variant")
                        .map_or(pai_update::image::STANDARD, String::as_str),
                )),
                Err(error) => {
                    eprintln!("lamp-update: {lamp}: {error}");
                    return ExitCode::from(2);
                }
            }
        }
    };
    let report = check_units::check_with_image(&product, image.as_ref(), &printed);
    print!("{}", report.said());
    if report.passes() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `--name value` pairs, each name once.
fn options(words: &[String]) -> Option<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    let mut words = words.iter();
    while let Some(name) = words.next() {
        let name = name.strip_prefix("--")?;
        let value = words.next()?;
        if found.insert(name.to_owned(), value.clone()).is_some() {
            return None;
        }
    }
    Some(found)
}

fn wanted<'a>(options: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str, String> {
    options
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| format!("--{name} is needed"))
}

fn manifest_settings_on(deploy: &Path, choice: Option<&str>) -> Result<bool, String> {
    match choice {
        None => Ok(deploy.join(manifest::PRODUCT_LAMP).is_dir()),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(_) => Err("--settings is on or off".into()),
    }
}

/// Only an absent switch may inherit the authenticated product default.
/// An explicit off, invalid value, or non-UTF8 value never enables it.
fn settings_switches(choice: Option<&std::ffi::OsStr>, self_switch: bool) -> (bool, bool) {
    (
        pai_update::apply::on(choice.and_then(std::ffi::OsStr::to_str)),
        choice.is_none() && self_switch,
    )
}

fn write_product_skills(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &["skills", "out"])?;
    let bundle = pai_update::product_skills::make(
        Path::new(wanted(options, "skills")?),
        install::PRODUCT_SKILLS,
    )
    .map_err(|error| error.to_string())?;
    let out = Path::new(wanted(options, "out")?);
    for file in &bundle.files {
        let at = out.join(&file.path);
        fs::create_dir_all(at.parent().ok_or("a skill file with no folder")?)
            .and_then(|()| fs::write(&at, &file.text))
            .map_err(|error| format!("{}: {error}", at.display()))?;
    }
    println!("{} skills", bundle.skills.len());
    Ok(())
}

fn make_manifest(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(
        options,
        &[
            "binaries",
            "deploy",
            "skills",
            "channel",
            "sequence",
            "commit",
            "files-url",
            "min-updater",
            "models",
            "settings",
            "image",
            "journal-image",
        ],
    )?;
    let journal = options.get("journal-image");
    if journal.is_some() && options.contains_key("image") {
        return Err("choose either --image or --journal-image".into());
    }
    let image = match options.get("image").or(journal) {
        None => Vec::new(),
        Some(lamp) => {
            let deploy = Path::new(wanted(options, "deploy")?);
            let shipped_path = deploy.join("image/shipped.json");
            let shipped = std::fs::read_to_string(&shipped_path)
                .and_then(|text| pai_update::image::shipped_from(&text))
                .map_err(|error| format!("{}: {error}", shipped_path.display()))?;
            let mut files = pai_update::image::from_tree(Path::new(lamp), &shipped)
                .map_err(|error| format!("{lamp}: {error}"))?;
            if journal.is_some() {
                let paths = pai_update::manifest::JOURNAL_FILES;
                files.retain(|file| paths.contains(&file.path.as_str()));
                for variant in shipped.keys() {
                    if files.iter().filter(|file| &file.variant == variant).count() != paths.len() {
                        return Err(format!("incomplete journal files for {variant}"));
                    }
                }
            }
            files
        }
    };
    // With the settings, setup's reset plan, in its own field (#806), and
    // the Skills Store's key when the repository has one (#3692).
    let deploy = Path::new(wanted(options, "deploy")?);
    let (settings, reset_plan) =
        if manifest_settings_on(deploy, options.get("settings").map(String::as_str))? {
            let mut settings = install::product_settings();
            settings.extend(install::store_key_setting(deploy)?);
            (settings, Some(install::reset_plan_setting()))
        } else {
            (Vec::new(), None)
        };
    let models = match options.get("models") {
        None => Vec::new(),
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
            pai_update::install::models_from(&text).map_err(|error| format!("{path}: {error}"))?
        }
    };
    let min_updater = match options.get("min-updater") {
        None => None,
        Some(value) => Some(
            value
                .parse::<u64>()
                .ok()
                .filter(|level| *level >= 1)
                .ok_or("--min-updater is a whole number from 1")?,
        ),
    };
    let sequence = wanted(options, "sequence")?
        .parse()
        .map_err(|_| "--sequence is a whole number".to_owned())?;
    let made = publish::make_with(
        Path::new(wanted(options, "binaries")?),
        Path::new(wanted(options, "deploy")?),
        Path::new(wanted(options, "skills")?),
        wanted(options, "channel")?,
        sequence,
        wanted(options, "commit")?,
        wanted(options, "files-url")?,
        min_updater,
        models,
        settings,
        image,
        reset_plan,
    )
    .map_err(|error| error.to_string())?;
    println!(
        "manifest of build {} of {}: {} binaries, {} units, {} models, {} settings, {} of the image's files",
        made.sequence,
        made.channel,
        made.files.len(),
        made.units.len(),
        made.models.len(),
        made.settings.len(),
        made.image.len()
    );
    Ok(())
}

fn install(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(
        options,
        &["channel-url", "channel", "key-file", "setup", "robot"],
    )?;
    let setup = match options.get("setup").map(String::as_str) {
        None | Some("off") => false,
        Some("on") => true,
        Some(_) => return Err("--setup is on or off".into()),
    };
    let channel_url = wanted(options, "channel-url")?.to_owned();
    if !(channel_url.starts_with("https://") || channel_url.starts_with("file:///"))
        || !channel_url.ends_with('/')
    {
        return Err("--channel-url is an https:// or file:/// folder, ending in /".into());
    }
    let channel = options.get("channel").map_or("lamp-voice", String::as_str);
    if !manifest::is_token(channel) {
        return Err("--channel is a plain name".into());
    }
    // The image's key: a trust root never comes from the channel (#806).
    let key_file = options
        .get("key-file")
        .map_or("/etc/lampOS/update/key.pub", String::as_str);
    let key = fs::read_to_string(key_file).map_err(|error| format!("{key_file}: {error}"))?;
    let key = manifest::read_public_key(&key).map_err(|why| format!("{key_file}: {why}"))?;
    let config = Install {
        root: PathBuf::from("/"),
        channel: channel.to_owned(),
        channel_url,
        key,
        records: pai_update::install::RECORDS.into(),
        setup,
        models: install::models()?,
    };
    let mut channel = Web::new().map_err(|error| format!("TLS cannot be set up: {error}"))?;
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    let done = install::install_with_robot(
        &config,
        options.get("robot").map(Path::new),
        &mut channel,
        &mut System,
        &mut say,
    )?;
    if done.changed.is_empty() {
        println!("build {} is installed; nothing changed", done.sequence);
    } else {
        println!(
            "build {} installed: {} changes; nothing started",
            done.sequence,
            done.changed.len()
        );
    }
    Ok(())
}

fn region(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    let mut changed = Vec::new();
    let servers = install::region_servers(Path::new("/"), &mut System, &mut changed, &mut say);
    // sysstat's collection off (#7254), this unit being the one a lamp in a
    // home runs from `update/current` at every boot.
    let sysstat = install::sysstat_quiet(Path::new("/"), &mut System, &mut changed, &mut say);
    // The first time sync's servers, retry and lease hook (#8874), the same
    // way, so a lamp set up again after a reset syncs within a second of its
    // lease.
    let time = install::fast_time_sync(Path::new("/"), &mut System, &mut changed, &mut say);
    // What sysstat already kept (#7254 part 2), at every boot, as the
    // drop-ins are; a round runs the same removal too (crate::round), for a
    // lamp that updates with no reboot. Each file is said by name and size
    // as it goes, so nothing more here.
    let kept =
        install::sysstat_kept_removed(Path::new("/"), &mut |argv| System.refresh(argv), &mut say)
            .map(|_| ());
    for line in &changed {
        println!("{line}");
    }
    servers.and(sysstat).and(time).and(kept)
}

fn body_port(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let said = install::body_port(&mut |argv: &[&str]| {
        Command::new(argv[0])
            .args(&argv[1..])
            .status()
            .map(|status| status.success())
            .map_err(|error| format!("{}: {error}", argv.join(" ")))
    })?;
    eprintln!("lamp-update: {said}");
    Ok(())
}

fn harness_off(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    let left = install::harness_off(
        Path::new("/"),
        pai_update::install::RECORDS,
        &mut System,
        &mut say,
    )?;
    if left.is_empty() {
        println!("Harness does not start at boot as lampos");
    } else {
        println!(
            "Harness does not start at boot as lampos; {} left, said above, is Harness's own to stop",
            left.len()
        );
    }
    Ok(())
}

fn harness_on(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    let changed = install::harness_on(
        Path::new("/"),
        pai_update::install::RECORDS,
        &mut System,
        &mut say,
    )?;
    if changed.is_empty() {
        println!("Harness was already on and starts at boot as lampos: nothing changed");
    } else {
        println!(
            "Harness is on and starts at boot as lampos; it is not signed in until the person signs it in"
        );
    }
    Ok(())
}

/// `lamp-update harness-install`: Harness's one-shot (#5197), Hermes
/// after it (#5978), and OpenClaw after Hermes (#6226). Ends with 1 when Harness's install failed or another
/// held its lock; the records say why. Hermes's failure is its own record's.
fn harness_install(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    pai_update::hermes_install::one_shot(
        Path::new("/"),
        Path::new(pai_update::install::RECORDS),
        &mut install::output_of,
        &mut pai_update::records::unix_ms,
        &mut say,
    )
}

/// `lamp-update agents-preinstall` (#7274): on an image being built, in
/// its root, after `install --setup on`: Harness, Hermes and OpenClaw as
/// lamp-update's switches on a product lamp want them, each missing one
/// asked for as a round asks (crate::preinstall) and installed by
/// `harness-install`'s one-shot. Nothing is started. Ends with 1 unless
/// every part wanted is there after.
fn agents_preinstall(options: &BTreeMap<String, String>) -> Result<(), String> {
    use pai_update::{harness_install::product, preinstall};
    known(options, &[])?;
    let root = Path::new("/");
    let records = Path::new(pai_update::install::RECORDS);
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    if !product::product_lamp(root, Path::new(pai_update::install::UNITS)) {
        return Err("not a product lamp: run `lamp-update install --setup on` first".into());
    }
    // lamp-update's own unit's environment, as a round on this image will
    // run with it; one set here wins, as for a round started by hand.
    let unit = preinstall::unit_environment(root);
    let env = |name: &str| {
        std::env::var(name).ok().or_else(|| {
            unit.iter()
                .find(|(set, _)| set == name)
                .map(|(_, value)| value.clone())
        })
    };
    let switches = pai_update::switches::update_switches(root, true, |name| {
        env(name).map(std::ffi::OsString::from)
    });
    let wanted = preinstall::wanted(true, switches, &env);
    say(&format!(
        "the agents pre-install: Hermes shows {:?}, OpenClaw {:?}",
        wanted.hermes.1, wanted.openclaw.1
    ));
    if preinstall::write_units(root, &wanted)? {
        say("the agents pre-install: OpenClaw's gateway unit written, as a round writes it");
    }
    let asked = preinstall::ask_missing(root, records, &wanted)?;
    if asked.is_empty() {
        say("the agents pre-install: every part wanted is there already");
    } else {
        say(&format!(
            "the agents pre-install: {} asked for",
            asked.join(", ")
        ));
        let mut output_of = install::output_of;
        let mut skipped = Vec::new();
        let ended = {
            let mut run = preinstall::on_image(&mut output_of, &mut skipped);
            pai_update::hermes_install::one_shot(
                root,
                records,
                &mut run,
                &mut pai_update::records::unix_ms,
                &mut say,
            )
        };
        for command in &skipped {
            say(&format!(
                "the agents pre-install: `{command}` skipped: no systemd on an image"
            ));
        }
        ended?;
    }
    preinstall::check(root, &wanted)?;
    say("the agents pre-install: every part wanted is there");
    Ok(())
}

/// `lamp-update back`: lamp-update-back, at its fixed path (#1680).
fn back(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let records = Path::new(pai_update::install::RECORDS);
    let unit = pai_update::round::OWN_UNIT;
    let state = Systemctl::default()
        .states(&[unit.to_owned()])?
        .into_iter()
        .find(|state| state.unit == unit)
        .unwrap_or_default();
    let mut say = |line: &str| eprintln!("lamp-update-back: {line}");
    let back = own::back(
        records,
        Path::new("/"),
        pai_update::records::unix_ms(),
        &state,
        &mut say,
    )?;
    let busy = back == own::Back::Busy;
    match back {
        // A self.json set aside leaves lamp-update to be started too: it
        // may have failed on it.
        own::Back::PutBack(_) | own::Back::Unreadable(_) => {
            // Started again whatever brought it here: its start limit may
            // have been reached.
            let _ = Command::new("systemctl")
                .args(["reset-failed", unit])
                .status();
            let started = Command::new("systemctl")
                .args(["restart", "--no-block", unit])
                .status()
                .map_err(|error| format!("systemctl: {error}"))?;
            if !started.success() {
                return Err(format!("{unit} could not be started again"));
            }
        }
        own::Back::Busy => say("another lamp-update is at work; the timer comes again"),
        own::Back::Nothing | own::Back::Waiting => {}
    }
    // A `back` that ended well proves a refreshed writer (#3689): noted with
    // its own bytes, which a round reads before it removes the copy kept.
    // One that found the lock held ran no more than its start, which
    // proves nothing (Seventh's P3 on #4107).
    if !busy
        && let Ok(own_bytes) = pai_update::fixed_copy::own_bytes()
        && let Err(error) =
            pai_update::writer_swap::note_back(records, &own_bytes, pai_update::records::unix_ms())
    {
        say(&format!("{}: {error}", pai_update::writer_swap::BACK_OK));
    }
    Ok(())
}

/// `lamp-update writer-probe`: a copy of lamp-update says it starts here,
/// and which bytes it runs from, before it is put at a fixed path (#3689).
fn writer_probe(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    println!("{}", pai_update::fixed_copy::own_answer()?);
    Ok(())
}

fn sdk_refresh() -> Result<(), String> {
    let root = Path::new("/");
    if !pai_update::sdk_tree::admitted(root) {
        return Err("SDK waits for product admission".into());
    }
    pai_update::writer_swap::sdk_write(
        root,
        Path::new(pai_update::install::RECORDS),
        &pai_update::fixed_copy::own_bytes()?,
        &pai_update::records::unix_ms,
    )?
    .ok_or("missing SDK request")?;
    Ok(())
}

/// `lamp-update writer-refresh`: the running lamp-update put at the settings
/// writer's fixed path, the copy there kept (#3689), and the build's lampos
/// SDK put in place when it differs (#7415). Run as root by
/// `lamp-update-writer.service`, which a round starts; by hand only when no
/// round is at work.
fn writer_refresh(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let running = pai_update::fixed_copy::own_bytes()?;
    let sdk_dir = pai_update::sdk_tree::directory(Path::new("/"));
    // Before the product's migration only a round's judgement is run
    // (`writer_swap::judge`, which decides again): never a refresh or the SDK.
    if pai_update::migration::updater_only(Path::new("/")) {
        let done = pai_update::writer_swap::judge(
            Path::new("/"),
            Path::new(pai_update::install::RECORDS),
            &running,
            &pai_update::records::unix_ms,
        )?;
        println!(
            "the settings writer is judged before the product's migration: build {} is the writer",
            &done.build[..done.build.len().min(12)]
        );
        return Ok(());
    }
    let ran = pai_update::writer_swap::unit_run(
        Path::new("/"),
        Path::new(pai_update::install::RECORDS),
        &running,
        &pai_update::records::unix_ms,
        &mut |path: &Path| pai_update::fixed_copy::run_probe(path),
    )?;
    let (done, sdk) = match ran {
        pai_update::writer_swap::UnitRun::Sdk { written: true } => {
            println!("the build's lampos SDK is written at {sdk_dir}");
            return Ok(());
        }
        pai_update::writer_swap::UnitRun::Sdk { written: false } => {
            println!("the build's lampos SDK already is at {sdk_dir}");
            return Ok(());
        }
        pai_update::writer_swap::UnitRun::Writer { done, sdk } => (done, sdk),
    };
    // A new writer is judged by its own `back` only: a failure systemd
    // still shows from the copy before is cleared (Seventh's P3 on #4107).
    if done.before.is_some() && !done.proven {
        let _ = Command::new("systemctl")
            .args(["reset-failed", pai_update::writer_swap::BACK_UNIT])
            .status();
    }
    let build = &done.build[..12];
    match (&done.before, done.synced) {
        (None, _) => println!("the settings writer already is build {build}"),
        (Some(before), true) => println!(
            "the settings writer is build {build}, and build {} is kept at {}",
            &before[..12],
            pai_update::writer_swap::PREV
        ),
        (Some(_), false) => {
            println!("the settings writer is build {build}, but its folder could not be synced")
        }
    }
    match sdk {
        None => {}
        Some(Ok(())) => println!("the build's lampos SDK is written at {sdk_dir}"),
        Some(Err(why)) => println!("the build's lampos SDK is not written: {why}"),
    }
    Ok(())
}

/// `lamp-update apply`: lamp-update-apply, from lamp-update-back's fixed
/// path (#1680).
fn apply(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &[])?;
    let key_file = "/etc/lampOS/update/key.pub";
    let key = fs::read_to_string(key_file).map_err(|error| format!("{key_file}: {error}"))?;
    let key = manifest::read_public_key(&key).map_err(|why| format!("{key_file}: {why}"))?;
    let mut say = |line: &str| eprintln!("lamp-update-apply: {line}");
    // Each command has passed pai_update::image::guard in apply::run.
    let mut command = |parts: &[&str]| {
        let status = Command::new(parts[0])
            .args(&parts[1..])
            .status()
            .map_err(|error| format!("{}: {error}", parts[0]))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{}: {status}", parts.join(" ")))
        }
    };
    pai_update::apply::run(
        Path::new("/"),
        Path::new(pai_update::install::RECORDS),
        &key,
        &mut command,
        &mut say,
    )
}

fn sign(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &["key-file", "manifest", "out"])?;
    let key =
        fs::read_to_string(wanted(options, "key-file")?).map_err(|error| error.to_string())?;
    let key = manifest::read_private_key(&key).map_err(|why| why.0)?;
    let bytes = fs::read(wanted(options, "manifest")?).map_err(|error| error.to_string())?;
    let envelope = manifest::seal(&bytes, &key).map_err(|why| why.0)?;
    fs::write(wanted(options, "out")?, envelope).map_err(|error| error.to_string())?;
    let public =
        manifest::read_public_key(&manifest::public_key_text(&key)).map_err(|why| why.0)?;
    println!("signed with key {}", manifest::fingerprint(&public));
    Ok(())
}

fn public_key(options: &BTreeMap<String, String>) -> Result<(), String> {
    known(options, &["key-file"])?;
    let key =
        fs::read_to_string(wanted(options, "key-file")?).map_err(|error| error.to_string())?;
    let key = manifest::read_private_key(&key).map_err(|why| why.0)?;
    println!("{}", manifest::public_key_text(&key));
    Ok(())
}

fn known(options: &BTreeMap<String, String>, names: &[&str]) -> Result<(), String> {
    match options.keys().find(|name| !names.contains(&name.as_str())) {
        Some(name) => Err(format!("--{name} is not an option here")),
        None => Ok(()),
    }
}

fn seconds(
    options: &BTreeMap<String, String>,
    name: &str,
    default: u64,
) -> Result<Duration, String> {
    match options.get(name) {
        None => Ok(Duration::from_secs(default)),
        Some(value) => value
            .parse::<u64>()
            .ok()
            .filter(|seconds| (1..=86_400).contains(seconds))
            .map(Duration::from_secs)
            .ok_or_else(|| format!("--{name} is 1 to 86400 seconds")),
    }
}

/// The configuration of a round on the lamp, from its options.
fn config(
    command: &str,
    options: &BTreeMap<String, String>,
) -> Result<(Config, Duration, PathBuf), String> {
    known(
        options,
        &[
            "channel-url",
            "channel",
            "key-file",
            "lamp",
            "apply",
            "every-s",
            "quiet-wait-s",
            "watch-s",
            "keep-free-mb",
            "root",
            "bus-root",
        ],
    )?;
    let root = PathBuf::from(options.get("root").map_or("/", String::as_str));
    let on = |path: &str| root.join(path.trim_start_matches('/'));
    let channel_url = wanted(options, "channel-url")?.to_owned();
    if !(channel_url.starts_with("https://") || channel_url.starts_with("file:///"))
        || !channel_url.ends_with('/')
    {
        return Err("--channel-url is an https:// or file:/// folder, ending in /".into());
    }
    let channel = options.get("channel").map_or("lamp-voice", String::as_str);
    if !manifest::is_token(channel) {
        return Err("--channel is a plain name".into());
    }
    let key_file = options
        .get("key-file")
        .cloned()
        .unwrap_or_else(|| on("/etc/lampOS/update/key.pub").display().to_string());
    let key = fs::read_to_string(&key_file).map_err(|error| format!("{key_file}: {error}"))?;
    let key = manifest::read_public_key(&key).map_err(|why| format!("{key_file}: {why}"))?;
    let lamp = match options.get("lamp") {
        Some(lamp) => lamp.clone(),
        None => fs::read_to_string(on("/etc/hostname"))
            .map(|name| name.trim().to_owned())
            .map_err(|error| format!("the host name cannot be read ({error}); give --lamp"))?,
    };
    if !manifest::is_token(&lamp) {
        return Err(format!("{lamp:?} is not a lamp's name"));
    }
    let apply = match options.get("apply").map(String::as_str) {
        None | Some("off") => false,
        Some("on") => command != "check",
        Some(_) => return Err("--apply is on or off".into()),
    };
    let keep_free_mb: u64 = match options.get("keep-free-mb") {
        None => 256,
        Some(value) => value
            .parse()
            .ok()
            .filter(|mb| *mb <= 1_000_000)
            .ok_or("--keep-free-mb is a whole number of MB")?,
    };
    let bus_root = options
        .get("bus-root")
        .cloned()
        .or_else(|| std::env::var(pai_update::UPDATE_BUS_VARIABLE).ok())
        .unwrap_or_else(|| pai_update::UPDATE_BUS_ROOT.to_owned());
    let running = running_folder(&root);
    let self_switch = own::on(std::env::var(own::SWITCH).ok().as_deref());
    let settings_env = std::env::var_os(pai_update::apply::SWITCH);
    let (settings, product_settings) = settings_switches(settings_env.as_deref(), self_switch);
    let mut config = Config {
        root,
        units: "/etc/systemd/system/".into(),
        records: pai_update::install::RECORDS.into(),
        channel: channel.to_owned(),
        channel_url,
        key,
        lamp,
        apply,
        quiet_wait: seconds(options, "quiet-wait-s", 3600)?,
        watch: seconds(options, "watch-s", 60)?,
        keep_free: keep_free_mb * 1_000_000,
        self_switch,
        running,
        updater: manifest::UPDATER,
        models: pai_update::models::on(std::env::var(pai_update::models::SWITCH).ok().as_deref()),
        // Not set at all: the switch file a round carries decides.
        models_file: std::env::var_os(pai_update::models::SWITCH).is_none(),
        settings,
        product_settings,
        image: pai_update::image::on(std::env::var(pai_update::image::SWITCH).ok().as_deref()),
        // Set below: the product default needs the config's root and units.
        first_update: false,
        auto_update: false,
        writer_from: pai_update::fixed_copy::own_bytes()
            .ok()
            .map(pai_update::writer_swap::Running::new),
    };
    // The first update after setup (#6284): on by this build's default on a
    // product lamp, since lamp-update's own unit is never carried by a round
    // (own_unit_line_tests) and so can't be given the switch on a lamp in a
    // home; LAMP_FIRST_UPDATE=off turns it off, and another lamp needs `on`.
    config.first_update = pai_update::hermes_install::wanted(
        std::env::var(pai_update::first_update::SWITCH)
            .ok()
            .as_deref(),
        config.apply
            && pai_update::harness_install::product::product_lamp(
                &config.root,
                &config.on(&config.units),
            ),
        pai_update::first_update::PRODUCT_DEFAULT,
    );
    // The owner's Auto update (#8769): on by this build's default on a
    // product lamp, for the same reason; LAMP_UPDATE_AUTO=off turns it off.
    config.auto_update = pai_update::hermes_install::wanted(
        std::env::var(pai_update::auto::SWITCH).ok().as_deref(),
        config.apply
            && pai_update::harness_install::product::product_lamp(
                &config.root,
                &config.on(&config.units),
            ),
        pai_update::auto::PRODUCT_DEFAULT,
    );
    Ok((
        config,
        seconds(options, "every-s", 900)?,
        PathBuf::from(bus_root),
    ))
}

/// A `serve` whose own binary is not `update/current`'s (#6898: a `once`
/// switched and confirmed beside it) starts that one in its own place, with
/// the same options, at most once per build ([`own::REEXECED`], and `tried`
/// for an `exec` that failed). No records' lock is held here, and it is
/// close-on-exec anyway, as in phase 1. An `exec` that fails is said, and
/// this build serves on.
fn onto_current(config: &Config, tried: &mut Option<String>) {
    let marker = tried.clone().or_else(|| std::env::var(own::REEXECED).ok());
    match own::reexec(
        &config.root,
        &config.on(own::SELF_EXE),
        &config.on(&config.records),
        marker.as_deref(),
    ) {
        own::Reexec::To { program, build } => {
            eprintln!(
                "lamp-update: this program is not {}'s build {}: it starts that one in its place",
                own::CURRENT,
                &build[..12]
            );
            *tried = Some(build.clone());
            let error = Command::new(&program)
                .args(std::env::args_os().skip(1))
                .env(own::REEXECED, &build)
                .exec();
            eprintln!(
                "lamp-update: {} cannot be started: {error}; this build serves on",
                program.display()
            );
        }
        own::Reexec::Looped(build) => {
            if tried.as_deref() != Some(build.as_str()) {
                eprintln!(
                    "lamp-update: still runs another build than {}'s {} after starting it in its place: it serves on",
                    own::CURRENT,
                    &build[..12]
                );
                *tried = Some(build);
            }
        }
        own::Reexec::Outside(running) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                eprintln!(
                    "lamp-update: this program ({}) is no build's under {}: it serves on, not {}'s",
                    running.display(),
                    own::FOLDER,
                    own::CURRENT
                )
            });
        }
        own::Reexec::Same | own::Reexec::Waits => {}
    }
}

/// The folder this binary runs from, as the lamp names it under `root`:
/// `/opt/lampOS/update/<sha256>/` on a product lamp.
fn running_folder(root: &Path) -> Option<String> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let root = root.canonicalize().ok()?;
    let folder = exe.parent()?.strip_prefix(&root).ok()?;
    Some(format!("/{}/", folder.display()))
}

fn status(outcome: &Outcome) -> u8 {
    match outcome {
        Outcome::UpToDate(_)
        | Outcome::Switched(_)
        | Outcome::Held { .. }
        | Outcome::SelfSwitched { .. }
        | Outcome::Climbs { .. }
        | Outcome::Would(_)
        | Outcome::NothingPublished => 0,
        Outcome::Unreachable(_) => 3,
        Outcome::NotQuiet(_) => 4,
        Outcome::Refused(_)
        | Outcome::WaitsForModels(_)
        | Outcome::RolledBack { .. }
        | Outcome::Failed(_) => 1,
    }
}

fn restart_switched(config: &Config, outcome: &Outcome, say: &mut dyn FnMut(&str)) -> bool {
    if let Outcome::SelfSwitched { .. } | Outcome::Climbs { .. } = outcome {
        // Phase 1 done: the new build runs in this program's place,
        // with the same options. An exec that fails returns here.
        eprintln!("lamp-update: {outcome}");
        let program = config.on(own::CURRENT).join(own::BINARY);
        let error = Command::new(&program)
            .args(std::env::args_os().skip(1))
            .exec();
        eprintln!(
            "lamp-update: {} cannot be started: {error}",
            program.display()
        );
        let not_running = UnitState::default();
        let records = config.on(&config.records);
        if let Err(why) = own::back(&records, &config.root, u64::MAX, &not_running, say) {
            eprintln!("lamp-update: its own build cannot be put back: {why}");
        }
        return true;
    }
    false
}

fn migration(command: &str, options: &BTreeMap<String, String>) -> Result<(), String> {
    use pai_update::migration::job;
    let pin = wanted(options, "release-sha256")?;
    let url = if command == "migrate-back" {
        known(options, &["release-sha256"])?;
        "file:///" // Offline recovery uses only the recorded signed envelope.
    } else {
        known(options, &["channel-url", "release-sha256"])?;
        wanted(options, "channel-url")?
    };
    let (config, _, _) = config(
        command,
        &BTreeMap::from([("channel-url".into(), url.into())]),
    )?;
    let mut manager = Systemctl::default();
    if command == "migrate-back" {
        return job::restore(&config, pin, &mut manager);
    }
    let mut channel = Web::new().map_err(|_| "cannot set up TLS")?;
    if command == "stable-migration-job" {
        return job::continue_stable(&config, pin, &mut channel, &mut manager);
    }
    if command == "migrate" {
        return job::migrate(&config, pin, &mut channel, &mut manager);
    }
    let sequence = job::check(&config, pin, &mut channel, &mut manager)?;
    println!("gate admission checked for build {sequence}, product unchanged");
    Ok(())
}

fn on_the_lamp(command: &str, options: &BTreeMap<String, String>) -> ExitCode {
    let (config, every, bus_root) = match config(command, options) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("lamp-update: {why}");
            return usage();
        }
    };
    let mut say = |line: &str| eprintln!("lamp-update: {line}");
    let mut channel = match Web::new() {
        Ok(web) => web,
        Err(error) => {
            eprintln!("lamp-update: TLS cannot be set up: {error}");
            return ExitCode::FAILURE;
        }
    };
    // Without --apply on nothing is waited for or watched: the bus is not
    // even subscribed to.
    // Self-confirmation and an updater-only round need no product bus sockets.
    let mut ears: Box<dyn Ears> = Box::new(Deaf);
    let mut systemd = Systemctl::default();
    let clock = Monotonic::default();
    eprintln!(
        "lamp-update: {command} channel={} url={} lamp={} apply={} self={} key={}",
        config.channel,
        config.channel_url,
        config.lamp,
        if config.apply { "on" } else { "off" },
        if config.self_switch { "on" } else { "off" },
        manifest::fingerprint(&config.key)
    );
    if config.apply {
        // Phase 2 of a switch of its own: confirmed only once a dry round
        // has checked the channel's manifest. Until then no round acts;
        // lamp-update-back's deadline puts the old build back if it never is.
        let running = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.file_name()?.to_string_lossy().into_owned()));
        let mut told = String::new();
        loop {
            let confirmed = {
                let mut world = World {
                    channel: &mut channel,
                    systemd: &mut systemd,
                    ears: ears.as_mut(),
                    disk: &Statvfs,
                    clock: &clock,
                    say: &mut say,
                    phase: &mut |_| {},
                    target: &mut |_| {},
                    now: None,
                };
                let confirmed = own::confirm(&config, &mut world, running.as_deref());
                // A new build taken from GitHub while the CDN is down
                // (#7728) confirms on GitHub too, the CDN read first.
                if matches!(confirmed, Ok(own::Confirm::NotProven(_)))
                    && pai_update::cdn_feed::falls_back(&config, true)
                    && pai_update::cdn_feed::due(
                        &config.on(&config.records),
                        pai_update::records::unix_ms(),
                    )
                {
                    own::confirm(
                        &pai_update::cdn_feed::on_github(&config),
                        &mut world,
                        running.as_deref(),
                    )
                } else {
                    confirmed
                }
            };
            let why = match confirmed {
                Ok(own::Confirm::Confirmed) => {
                    eprintln!("lamp-update: confirmed: lamp-update runs its new build");
                    break;
                }
                Ok(own::Confirm::Nothing | own::Confirm::NotOwn) => break,
                Ok(own::Confirm::Unreadable(own::Unreadable::SetAside)) => break,
                Ok(own::Confirm::Unreadable(own::Unreadable::PutBack { .. })) => {
                    // This build is refused: the old one runs in its place.
                    let program = config.on(own::CURRENT).join(own::BINARY);
                    let error = Command::new(&program)
                        .args(std::env::args_os().skip(1))
                        .exec();
                    eprintln!(
                        "lamp-update: {} cannot be started: {error}",
                        program.display()
                    );
                    return ExitCode::FAILURE;
                }
                Ok(own::Confirm::NotProven(why)) => format!("not confirmed yet: {why}"),
                Ok(own::Confirm::Busy) => {
                    "not confirmed yet: another lamp-update is at work".into()
                }
                Err(why) => format!("not confirmed: {why}"),
            };
            if why != told {
                eprintln!("lamp-update: {why}");
                told = why;
            }
            let _ = ears.listen(Duration::from_secs(30));
        }
    }
    // At serve's start, after its own confirmation (#6898).
    let mut reexec_tried = None;
    if command == "serve" {
        onto_current(&config, &mut reexec_tried);
    }
    if command == "serve"
        && config.apply
        && let Err(why) = pai_update::migration::job::cleanup_completed(
            &pai_update::records::Records::new(config.on(&config.records)),
        )
    {
        eprintln!("lamp-update: reserve cleanup deferred: {why}");
    }
    use pai_update::migration::job::guard;
    // Audit R4: with Auto update off, the owner's Update now starts the
    // migration. While the old product runs, its cloud marks the ask at the
    // old path and says `lamp_msgs/UpdateCheck`, which the bus takes as ours;
    // the build that waits for it is said on `update/status` as an ordinary
    // round with Auto update off says it, so the app offers Update now.
    let mut migration_check = (config.apply
        && command == "serve"
        && config.self_switch
        && pai_update::migration::updater_only(&config.root)
        && pai_update::switches::update_switches(
            &config.root,
            pai_update::harness_install::product::product_lamp(
                &config.root,
                &config.on(&config.units),
            ),
            |name| std::env::var_os(name),
        )
        .now)
        .then(|| {
            pai_update::app_check::AppCheck::new(&bus_root, &mut say)
                .with_now(pai_update::update_now::Marks::legacy_under(&config.root))
        });
    let mut migration_telling: Option<pai_update::status::Telling> = None;
    let mut lease = None;
    let mut recovery_attempts = 0;
    let mut retry = std::time::Instant::now();
    // A refusal at manifest admission is too late. Startup, background
    // watchers and even the disabled-agent paths maintain product files.
    // Stay outside that entire lifetime while the old layout is in use.
    while config.apply && pai_update::migration::updater_only(&config.root) {
        if command == "serve" && lease.is_none() && guard::pending(&config) {
            match guard::acknowledge(&config) {
                Ok(file) => {
                    lease = Some(file);
                    eprintln!("lamp-update: migration guard held");
                }
                Err(error) => {
                    eprintln!("lamp-update: cannot hold migration guard: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        let outcome = round::round(
            &config,
            &mut World {
                channel: &mut channel,
                systemd: &mut systemd,
                ears: ears.as_mut(),
                disk: &Statvfs,
                clock: &clock,
                say: &mut say,
                phase: &mut |_| {},
                target: &mut |_| {},
                now: None,
            },
        );
        if restart_switched(&config, &outcome, &mut say) {
            continue;
        }
        if command != "serve" {
            println!("{outcome}");
            return ExitCode::from(status(&outcome));
        }
        let asked_now = migration_check
            .as_mut()
            .is_some_and(|check| check.take_now(&mut say));
        let mut waits = None;
        if lease.is_none()
            && config.self_switch
            && matches!(outcome, round::Outcome::Refused(_))
            && let Err(why) = pai_update::migration::job::advance(
                &config,
                &mut channel,
                &mut systemd,
                asked_now,
                &mut waits,
            )
        {
            eprintln!("lamp-update: automatic migration deferred: {why}");
        }
        if let Some(build) = waits {
            let telling = migration_telling.get_or_insert_with(|| {
                pai_update::status::Telling::start(
                    &bus_root,
                    &config.on(&config.records),
                    false,
                    None,
                    &mut say,
                )
            });
            telling.phase("switching");
            telling.target(&build);
            telling.ended(
                &round::Outcome::NotQuiet(pai_update::auto::OFF_WAITS.into()),
                pai_update::records::unix_ms(),
            );
        }
        eprintln!("lamp-update: {outcome}");
        // A namespace restart midway through the job must observe the
        // durable decision promptly without polling the release channel.
        let until = std::time::Instant::now() + every;
        while std::time::Instant::now() < until && pai_update::migration::updater_only(&config.root)
        {
            if recovery_attempts < 3 && std::time::Instant::now() >= retry {
                // The forward process can exit after this daemon was
                // already restarted. Busy locks never consume a retry.
                match pai_update::migration::job::recover_if_abandoned(&config) {
                    Ok(false) => {}
                    result => {
                        recovery_attempts += 1;
                        retry = std::time::Instant::now() + Duration::from_secs(30);
                        if let Err(why) = result {
                            eprintln!("lamp-update: {why}");
                        }
                    }
                }
            }
            std::thread::sleep(
                until
                    .saturating_duration_since(std::time::Instant::now())
                    .min(Duration::from_secs(2)),
            );
            // The app's check, or the owner's Update now, starts the next
            // try at once; its mark is at most seconds old when taken.
            if migration_check
                .as_mut()
                .is_some_and(|check| check.asked(std::time::Instant::now()))
            {
                break;
            }
        }
        onto_current(&config, &mut reexec_tried);
    }
    // One reader of `update/check` and one teller of `update/status`.
    drop(migration_check);
    drop(migration_telling);
    drop(lease);
    // A reversal can publish its receipt after ordinary service started,
    // then die before restarting us. Replace this process (and all its
    // watchers) before acknowledging the guard or queuing recovery.
    let reversing = || config.apply && command == "serve" && guard::pending(&config);
    let reenter = || {
        let error = match std::env::current_exe() {
            Ok(exe) => Command::new(exe).args(std::env::args_os().skip(1)).exec(),
            Err(error) => error,
        };
        eprintln!("lamp-update: cannot re-enter migration guard: {error}");
        ExitCode::FAILURE
    };
    if config.apply {
        ears = Box::new(BusEars::new(&bus_root, &mut say));
    }
    let mut last = String::new();
    let records = config.on(&config.records);
    // The app's Check for update (#4153): read between rounds only by a
    // `serve` that acts, the one that says `update/status`.
    let mut app_check = (config.apply && command == "serve")
        .then(|| pai_update::app_check::AppCheck::new(&bus_root, &mut say));
    // The first update after setup (#6284, LAMP_FIRST_UPDATE=on): only
    // the `serve` that acts, the one the app's check is read by.
    let mut first = app_check
        .is_some()
        .then(|| pai_update::first_update::First::new(&config))
        .flatten();
    // lamp-update's own switches (#6607): set in its environment, or not set
    // there, from the carried /etc/lampOS/update.env (no round rewrites this
    // unit); skill tasks from the file only on a product lamp. Read here once,
    // and again after each round: a round that writes or changes the file
    // starts lamp-update again (below), so they take effect with no reboot.
    let switches_product =
        pai_update::harness_install::product::product_lamp(&config.root, &config.on(&config.units));
    let read_switches = || {
        pai_update::switches::update_switches(&config.root, switches_product, |name| {
            std::env::var_os(name)
        })
    };
    let switches = read_switches();
    // The owner's Update now (#7517): only with its switch on (`switches.now`,
    // so the carried /etc/lampOS/update.env turns it on for a lamp in a home,
    // whose unit no round rewrites), vouched for by lamp-cloud's mark under
    // the lamp's root.
    if switches.now {
        app_check = app_check
            .map(|check| check.with_now(pai_update::update_now::Marks::under(&config.root)));
    }
    // Only an applying service can move its own legacy stable feed.
    let cdn_feed = config.apply && command == "serve";
    let mut cdn_feed_said = String::new();
    // Every lamp on the CDN feed: GitHub after an hour of
    // CDN failures (#7728).
    let falls_back = pai_update::cdn_feed::falls_back(&config, command == "serve");
    // The agents' switches (#5197, #5978, #6226), read in the one place the
    // image's pre-install reads them too (#7274): only a `serve` that acts
    // takes a product lamp's defaults.
    let agents = pai_update::preinstall::wanted(
        config.apply
            && command == "serve"
            && pai_update::harness_install::product::product_lamp(
                &config.root,
                &config.on(&config.units),
            ),
        switches,
        &|name| std::env::var(name).ok(),
    );
    // Harness before the sign-in (#5197): only a `serve` that acts, with
    // its switch on.
    let harness = {
        use pai_update::harness_install::{self as harness, product};
        let acts = config.apply && command == "serve";
        // A lamp installed as the product takes this build's own default
        // and pin when its environment sets none (#5229).
        let wanted = agents.harness.clone();
        let on = acts && wanted.on;
        if acts {
            harness::at_start(&config.root, &records, on, pai_update::records::unix_ms());
            if wanted.source == product::Source::Build {
                say(&format!(
                    "Harness before the sign-in: {} by this build's default on a product lamp",
                    if on { "on" } else { "off" }
                ));
            }
        }
        on.then_some(wanted.pin)
    };
    // Hermes on the lamp (#5978): only with Harness's install on too, as it
    // rides on Harness's one-shot.
    let hermes = {
        use pai_update::hermes_install as hermes;
        let acts = config.apply && command == "serve";
        // Always on (the product owner's decision, 10 Nov, with the first builder's
        // schedule: crate::hermes_schedule). Its skills switch
        // (#6128) the product's default; a skill's tasks (#6306) and the one run path (#6685) as
        // lamp-update's switches read them (#6607). All in crate::preinstall::wanted.
        let (wanted, shown) = agents.hermes;
        if acts && wanted && harness.is_none() {
            say("Hermes on the lamp: off, as Harness before the sign-in is off");
        }
        let on = acts && wanted && harness.is_some();
        if acts {
            hermes::at_start(
                &config.root,
                &records,
                on,
                shown,
                pai_update::records::unix_ms(),
            );
        }
        // Off, a `serve` that acts still takes out what an earlier install
        // left for lampos to run (its wrapper and namespace script).
        acts.then_some((on, shown))
    };
    // OpenClaw on the lamp (#6226): as Hermes, beside it, on Harness's one-shot.
    let openclaw = {
        use pai_update::openclaw_install as openclaw;
        let acts = config.apply && command == "serve";
        // Always on, beside Hermes, the default engine, under Harness (#6498). Its skills
        // switch is read as the product's default, and the one run path
        // (#6685) as Hermes's. All in crate::preinstall::wanted.
        let (wanted, shown) = agents.openclaw;
        if acts && wanted && harness.is_none() {
            say("OpenClaw on the lamp: off, as Harness before the sign-in is off");
        }
        let on = acts && wanted && harness.is_some();
        if acts {
            openclaw::at_start(
                &config.root,
                &records,
                on,
                shown,
                pai_update::records::unix_ms(),
            );
        }
        acts.then_some((on, shown))
    };
    // One agent gateway at a time (crate::gateway_keeper): OpenClaw's only
    // while OpenClaw is the lamp's default agent (#8105,
    // LAMP_HERMES_GATEWAY), Hermes's API gateway (Hermes direct,
    // LAMP_HERMES_GATEWAY) only while Hermes is; with Hermes's on, OpenClaw's
    // follows the default as well. One thread keeps both: every KEEP_EVERY
    // it asks lamp-tasks once, stops the unwanted gateway, then starts the
    // wanted one once the other is down, so a choice in the app moves the
    // gateway within seconds. A round asks once more for its own gateway
    // step. One lock is held by the round for its whole run and by the
    // thread for each look, so the two never touch a gateway at once
    // (Twelve's P3 on #8116); a look never waits for a gateway to be ready.
    // Read with the others, so a round that turns a switch on in the carried
    // file restarts lamp-update (switches::restart_for).
    let hermes_gateway_switch = switches.hermes_gateway;
    let hermes_gateway = matches!(hermes, Some((true, _))) && hermes_gateway_switch;
    let gateway_by_default = matches!(openclaw, Some((true, _))) && hermes_gateway_switch;
    let tasks_app_socket = config
        .root
        .join(pai_update::openclaw_install::TASKS_APP_SOCKET.trim_start_matches('/'));
    let gateway_lock = std::sync::Arc::new(std::sync::Mutex::new(()));
    if gateway_by_default || hermes_gateway {
        use pai_update::{gateway_keeper, openclaw_install as openclaw};
        if gateway_by_default {
            say(
                "OpenClaw's gateway runs only while OpenClaw is the lamp's agent (LAMP_HERMES_GATEWAY)",
            );
        }
        if hermes_gateway {
            say(
                "Hermes's gateway runs only while Hermes is the lamp's agent (LAMP_HERMES_GATEWAY)",
            );
        }
        let root = config.root.clone();
        let records = records.clone();
        let socket = tasks_app_socket.clone();
        let one_path = openclaw
            .map(|(_, shown)| shown)
            .unwrap_or_default()
            .one_path;
        let mut keeper = gateway_keeper::Keeper::new(gateway_keeper::Kept {
            openclaw: gateway_by_default.then_some(one_path),
            hermes: hermes_gateway,
        });
        let gateway_lock = gateway_lock.clone();
        let started = std::thread::Builder::new()
            .name("gateway-keeper".into())
            .spawn(move || {
                let mut systemd = Systemctl::default();
                let mut said = |line: &str| eprintln!("lamp-update: {line}");
                loop {
                    // A round holds the lock: this look is skipped.
                    if let Ok(_look) = gateway_lock.try_lock() {
                        keeper.look(
                            &root,
                            &records,
                            &mut systemd,
                            openclaw::said_default(&socket),
                            &mut pai_update::install::output_of,
                            &mut said,
                        );
                    }
                    std::thread::sleep(openclaw::KEEP_EVERY);
                }
            });
        if let Err(error) = started {
            say(&format!(
                "the agent gateways are not kept to the lamp's agent: no thread: {error}"
            ));
        }
    }
    // Codex and Claude Code (#9646, #9647): on only with their switch `tap`
    // (`switches.taps`: lamp-update's environment, else the carried
    // /etc/lampOS/update.env) and OpenClaw on for this `serve` (its Node;
    // always on under Harness), by a `serve` that acts; installed only on
    // the app's tap, never by a round on its own.
    let taps = switches
        .taps
        .map(|on| on && matches!(openclaw, Some((true, _))));
    // Hermes's schedule (#5978): each install watched while it runs, the
    // voice heard from the start, so speech freezes it and a lost privacy
    // reading stops it; one watch for Hermes's and OpenClaw's both (#6226).
    let hermes_watch = (matches!(hermes, Some((true, _))) || matches!(openclaw, Some((true, _))))
        .then(|| pai_update::hermes_schedule::Watcher::start(&bus_root, &records));
    // The lamp's agents for the app (#6240). Hermes's state on update/status, and the app's tap heard beside
    // the app's checks.
    let engines = pai_update::engines::Engines {
        root: config.root.clone(),
        hermes_on: matches!(hermes, Some((true, _))),
        frozen: hermes_watch
            .as_ref()
            .map(pai_update::hermes_schedule::Watcher::frozen)
            .unwrap_or_default(),
        pending: Default::default(),
        // OpenClaw beside Hermes, said and installed as Hermes is (#6240,
        // V2's ask of 12 Nov): on as its install is (its switch, Harness's).
        openclaw_on: matches!(openclaw, Some((true, _))),
        openclaw_pending: Default::default(),
        taps: taps.map(|on| pai_update::engines::Tap {
            on,
            pending: Default::default(),
        }),
        harness: Default::default(),
    };
    {
        // Every other engine the lamp's Harness has (the lead's rule of 12
        // Nov: the list is Harness's, never a fixed two), looked at on a
        // thread of its own every five minutes (`HARNESS_LOOK_EVERY`), only by a `serve` that acts.
        if config.apply && command == "serve" {
            engines.look_at_harness_every(
                pai_update::engines::HARNESS_LOOK_EVERY,
                pai_update::engines::harness_run(),
                |line: &str| eprintln!("lamp-update: {line}"),
            );
        }
        app_check = app_check.map(|check| {
            check.with_engines(pai_update::engines::Asks::new(
                &bus_root,
                &records,
                engines.clone(),
                &mut say,
            ))
        });
    }
    // `update/status` (#2194): where each round is, and how the last ended,
    // only for a round that acts; Harness's record looked at often only
    // with its switch on.
    // Held in a cell: the round's phase and target both tell it (#5473).
    let telling = std::cell::RefCell::new(config.apply.then(|| {
        pai_update::status::Telling::start(
            &bus_root,
            &records,
            harness.is_some(),
            Some(engines.clone()),
            &mut say,
        )
    }));
    loop {
        if reversing() {
            return reenter();
        }
        // Held for the round and its after-steps (#8105).
        let round_lock = gateway_lock.lock().unwrap_or_else(|e| e.into_inner());
        let before_setup = pai_update::first_update::before_setup(&config);
        if let Some(first) = &mut first {
            first.begin(pai_update::records::unix_ms(), &mut say);
        }
        let mut result = None;
        let outcome = {
            let mut phase = |now: &'static str| {
                if let Some(telling) = telling.borrow_mut().as_mut() {
                    telling.phase(now);
                }
            };
            let mut target = |build: &pai_update::records::Build| {
                if let Some(telling) = telling.borrow_mut().as_mut() {
                    telling.target(build);
                }
            };
            let mut asked_now = app_check.as_mut().map(|check| NowAsked {
                check,
                telling: &telling,
            });
            let mut world = World {
                channel: &mut channel,
                systemd: &mut systemd,
                ears: ears.as_mut(),
                disk: &Statvfs,
                clock: &clock,
                say: &mut say,
                phase: &mut phase,
                target: &mut target,
                now: asked_now
                    .as_mut()
                    .map(|asked| asked as &mut dyn pai_update::update_now::NowAsk),
            };
            if falls_back {
                // On the CDN feed, GitHub after an hour of CDN failures
                // (#7728): the CDN first on every round, never sticky.
                let mut say = |line: &str| eprintln!("lamp-update: {line}");
                pai_update::cdn_feed::round_on(
                    &config,
                    &records,
                    pai_update::records::unix_ms(),
                    &mut |config| round::round_with_result(config, &mut world, &mut result),
                    &mut say,
                )
            } else {
                round::round_with_result(&config, &mut world, &mut result)
            }
        };
        if reversing() {
            return reenter();
        }
        // Hermes's gateway switched off: taken out before OpenClaw's step may
        // start OpenClaw's, so the two never run together (one agent gateway
        // at a time, crate::gateway_keeper).
        if hermes.is_some()
            && !hermes_gateway
            && !matches!(
                outcome,
                Outcome::Unreachable(_) | Outcome::SelfSwitched { .. } | Outcome::Climbs { .. }
            )
        {
            pai_update::hermes_gateway::after_round_off(&config.root, &mut systemd, &mut say);
        }
        // Once the channel was reached, so the lamp has its network; never
        // before a switch of its own, whose new build does its own round.
        if let Some(pin) = &harness
            && !matches!(
                outcome,
                Outcome::Unreachable(_) | Outcome::SelfSwitched { .. } | Outcome::Climbs { .. }
            )
        {
            // A move to a newer pin waits while Harness is in use (#5957):
            // tasks/status on the bus, and Harness's own processes.
            pai_update::harness_install::after_round_when(
                &config.root,
                &records,
                pin,
                &mut systemd,
                pai_update::records::unix_ms(),
                &mut || {
                    pai_update::harness_install::busy::in_use(
                        &config.root,
                        Some(bus_root.as_path()),
                    )
                },
                &mut say,
            );
            // The gateways stop before start (crate::gateway_keeper): the
            // default read once for both, the unwanted gateway stopped here
            // first, and a wanted one passed on as unknown (left as it is)
            // while the other still runs, so neither step below starts its
            // gateway beside the other's.
            let (openclaw_gateway, hermes_gateway_wanted) = {
                use pai_update::{gateway_keeper, openclaw_install};
                let said = (gateway_by_default || hermes_gateway)
                    .then(|| openclaw_install::said_default(&tasks_app_socket))
                    .flatten();
                let openclaw_on = hermes_watch.is_some() && matches!(openclaw, Some((true, _)));
                let hermes_on = hermes_watch.is_some() && matches!(hermes, Some((true, _)));
                gateway_keeper::round_gateways(
                    &config.root,
                    &mut systemd,
                    openclaw_on.then(|| {
                        openclaw_install::gateway_wanted(gateway_by_default, said.clone())
                    }),
                    (hermes_on && hermes_gateway)
                        .then(|| pai_update::hermes_gateway::gateway_wanted(said)),
                    &mut say,
                )
            };
            if let (Some(_), Some((true, shown))) = (&hermes_watch, hermes) {
                use pai_update::{hermes_install, hermes_schedule};
                let now_unix_ms = pai_update::records::unix_ms();
                let window = hermes_schedule::window(&hermes_schedule::Moment {
                    walk_under_way: pai_update::walk::holds_agents(&config),
                })
                // The app's tap (#6240): a recent failure does not hold it.
                .map(|window| {
                    if engines.pending() {
                        hermes_schedule::Window::Asked
                    } else {
                        window
                    }
                });
                // With Hermes's gateway on, Hermes's own install asks for
                // the gateway's script too, so a Hermes put back this round
                // is served between rounds, not after the next round.
                hermes_install::after_round_asking(
                    &config.root,
                    &records,
                    shown,
                    hermes_gateway,
                    &mut systemd,
                    now_unix_ms,
                    window,
                    &mut say,
                );
                engines.settle(&records);
                // Hermes's gateway after Hermes's own step (LAMP_HERMES_GATEWAY).
                if let (true, Some(wanted)) = (hermes_gateway, hermes_gateway_wanted) {
                    pai_update::hermes_gateway::after_round(
                        &config.root,
                        &records,
                        shown,
                        wanted,
                        &mut systemd,
                        pai_update::records::unix_ms(),
                        &mut say,
                    );
                }
            }
            // OpenClaw after Hermes, in its own window by its own record's
            // last try; Hermes's install under way holds it to a later round.
            if let (Some(_), Some((true, shown))) = (&hermes_watch, openclaw) {
                use pai_update::{hermes_schedule, openclaw_install};
                let now_unix_ms = pai_update::records::unix_ms();
                let window = hermes_schedule::window(&hermes_schedule::Moment {
                    walk_under_way: pai_update::walk::holds_agents(&config),
                })
                // The app's tap (#6240): a recent failure does not hold it.
                .map(|window| {
                    if engines.openclaw_pending() {
                        hermes_schedule::Window::Asked
                    } else {
                        window
                    }
                });
                openclaw_install::after_round_with(
                    &config.root,
                    &records,
                    shown,
                    openclaw_gateway.unwrap_or(openclaw_install::Gateway::Wanted),
                    gateway_by_default,
                    &mut systemd,
                    &mut pai_update::install::output_of,
                    now_unix_ms,
                    window,
                    &mut say,
                );
                engines.settle_openclaw(&records);
            }
            // Codex and Claude Code after OpenClaw (#9646, #9647): only a
            // tap the round has not taken up yet installs one; its window
            // is then `Asked`, never while the setup walk is under way on
            // a lamp (a robot of another id is not held, `walk::holds_agents`).
            for (engine, on) in pai_update::tap_install::ENGINES.into_iter().zip(taps) {
                use pai_update::hermes_schedule;
                if !on || hermes_watch.is_none() {
                    continue;
                }
                let asked = engines.tap_pending(engine);
                let window = hermes_schedule::window(&hermes_schedule::Moment {
                    walk_under_way: pai_update::walk::holds_agents(&config),
                })
                .map(|window| {
                    if asked {
                        hermes_schedule::Window::Asked
                    } else {
                        window
                    }
                });
                // Hermes's skills and tasks switches, as read for Hermes's
                // gateway: the namespace shows the lamp's sockets by them.
                pai_update::tap_install::after_round(
                    &config.root,
                    &records,
                    engine,
                    asked,
                    agents.hermes.1,
                    &mut systemd,
                    pai_update::records::unix_ms(),
                    window,
                    &mut say,
                );
                engines.settle_tap(&records, engine);
            }
        }
        if matches!(hermes, Some((false, _)))
            && !matches!(
                outcome,
                Outcome::Unreachable(_) | Outcome::SelfSwitched { .. } | Outcome::Climbs { .. }
            )
        {
            pai_update::hermes_install::after_round_off(
                &config.root,
                &records,
                &mut systemd,
                &mut say,
            );
        }
        if matches!(openclaw, Some((false, _)))
            && !matches!(
                outcome,
                Outcome::Unreachable(_) | Outcome::SelfSwitched { .. } | Outcome::Climbs { .. }
            )
        {
            pai_update::openclaw_install::after_round_off(
                &config.root,
                &records,
                &mut systemd,
                &mut say,
            );
        }
        // Codex or Claude Code off (#9646, #9647): what an install left is
        // taken out by the one-shot, its folder with it (the disk freed).
        if openclaw.is_some()
            && !matches!(
                outcome,
                Outcome::Unreachable(_) | Outcome::SelfSwitched { .. } | Outcome::Climbs { .. }
            )
        {
            for (engine, on) in pai_update::tap_install::ENGINES.into_iter().zip(taps) {
                if !on {
                    pai_update::tap_install::after_round_off(
                        &config.root,
                        &records,
                        engine,
                        &mut systemd,
                        &mut say,
                    );
                }
            }
        }
        let kept = pai_update::first_update::kept(before_setup, &outcome);
        if let Some(telling) = telling.borrow_mut().as_mut() {
            if kept {
                let at_unix_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis() as u64);
                if let Some(end) = result {
                    telling.finish(&outcome, end);
                } else {
                    telling.ended(&outcome, at_unix_ms);
                }
            } else {
                telling.let_go();
            }
        }
        // Before setup, a channel out of reach is asked again soon, not
        // after the whole interval: the lamp has no internet yet.
        let every = if kept {
            every
        } else {
            say(&format!(
                "setup is not done: the channel is out of reach, not told, asked again in {} s",
                pai_update::first_update::BEFORE_SETUP_AGAIN.as_secs()
            ));
            every.min(pai_update::first_update::BEFORE_SETUP_AGAIN)
        };
        if let Some(first) = &mut first {
            first.ended(&outcome, &mut say);
        }
        let text = outcome.to_string();
        if restart_switched(&config, &outcome, &mut say) {
            continue;
        }
        if command != "serve" {
            println!("{text}");
            return ExitCode::from(status(&outcome));
        }
        // A round that wrote or changed /etc/lampOS/update.env (#6607): this
        // program starts again in its own place, with the same options, so
        // its switches take effect with no reboot. An exec that fails returns
        // here, and the switches wait for the next start.
        if pai_update::switches::restart_for(switches, read_switches()) {
            eprintln!("lamp-update: {text}");
            eprintln!(
                "lamp-update: {} changed: lamp-update starts again",
                pai_update::manifest::UPDATE_ENV
            );
            match std::env::current_exe() {
                Ok(program) => {
                    let error = Command::new(&program)
                        .args(std::env::args_os().skip(1))
                        .exec();
                    eprintln!(
                        "lamp-update: {} cannot be started: {error}",
                        program.display()
                    );
                }
                Err(error) => eprintln!("lamp-update: its own program is not known: {error}"),
            }
        }
        // After any round, an up-to-date or unreachable one too (#7018's
        // rule: the build that carries it acts itself, not one build late).
        if cdn_feed {
            use pai_update::cdn_feed::{self, Moved};
            match cdn_feed::move_to_cdn(
                &config.on(&config.units),
                &config.channel_url,
                &config.key,
                &config.channel,
                &mut channel,
                &mut || systemd.reload(),
            ) {
                Moved::Moved => {
                    eprintln!(
                        "lamp-update: {} follows {} now (#7728): lamp-update starts again on it",
                        pai_update::round::OWN_UNIT,
                        cdn_feed::CDN
                    );
                    match std::env::current_exe() {
                        Ok(program) => {
                            let error = Command::new(&program)
                                .args(cdn_feed::args_on_cdn(std::env::args_os().skip(1)))
                                .exec();
                            eprintln!(
                                "lamp-update: {} cannot be started: {error}; the CDN feed waits for the next start",
                                program.display()
                            );
                        }
                        Err(error) => {
                            eprintln!("lamp-update: its own program is not known: {error}")
                        }
                    }
                }
                Moved::Kept(why) if why != cdn_feed_said => {
                    eprintln!("lamp-update: kept on the GitHub stable feed: {why}");
                    cdn_feed_said = why;
                }
                Moved::Kept(_) | Moved::NotGitHub => {}
            }
        }
        // A round that says what the one before said is not said again.
        if text != last {
            eprintln!("lamp-update: {text}");
            last = text;
        }
        // After each round: `update/current` may have moved and been
        // confirmed by another lamp-update meanwhile (#6898).
        onto_current(&config, &mut reexec_tried);
        drop(round_lock);
        // Between rounds the bus is still read, so that what the voice said
        // meanwhile does not wait in the sockets. A check from the app ends
        // the wait (#4153); one that came during the round is dropped.
        match (&mut app_check, &mut first) {
            (Some(app_check), Some(first)) => {
                use pai_update::app_check::Woken;
                app_check.forget(&mut say);
                let mut due = |say: &mut dyn FnMut(&str)| {
                    reversing() || first.due(pai_update::records::unix_ms(), say)
                };
                match app_check.wait_or(ears.as_mut(), every, &mut say, &mut due) {
                    Woken::Asked => {
                        eprintln!("lamp-update: the app asked for a check: a round now");
                        // The owner's retry of a refused build (#6266) drops
                        // its refusal before the round, as without the first
                        // update (#6800).
                        app_check.retry_asked(
                            &pai_update::records::Records::new(records.clone()),
                            &mut say,
                        );
                    }
                    Woken::Due | Woken::Waited => {}
                }
            }
            (Some(app_check), None) => {
                app_check.forget(&mut say);
                if matches!(
                    app_check.wait_or(ears.as_mut(), every, &mut say, &mut |_| reversing()),
                    pai_update::app_check::Woken::Asked
                ) {
                    eprintln!("lamp-update: the app asked for a check: a round now");
                    // The owner's retry of a refused build (#6266) drops its
                    // refusal before the round.
                    app_check.retry_asked(
                        &pai_update::records::Records::new(records.clone()),
                        &mut say,
                    );
                }
            }
            (None, _) => {
                let _ = ears.listen(every);
            }
        }
    }
}

#[cfg(test)]
mod product_settings_tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn legacy_oneshots_wait_without_blocking_recovery_or_the_migrated_alias() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("lampos.target");
        let new = dir.join("pai.target");
        let guarded = [
            "region",
            "body-port",
            "harness-install",
            "agents-preinstall",
            "writer-refresh",
            "sdk-refresh",
            "apply",
            "harness-on",
            "harness-off",
        ];
        let blocked = || guarded.iter().all(|c| waits_for_product(c, tmp.path()));
        fs::write(&old, "old").unwrap();
        assert!(blocked());
        for command in ["back", "writer-probe", "serve", "check", "once"] {
            assert!(!waits_for_product(command, tmp.path()));
        }
        fs::write(&new, "new").unwrap();
        assert!(blocked());
        fs::remove_file(&old).unwrap();
        std::os::unix::fs::symlink("pai.target", &old).unwrap();
        assert!(guarded.iter().all(|c| !waits_for_product(c, tmp.path())));
        fs::write(dir.join(".lampos-rename-fence"), "active").unwrap();
        assert!(blocked());
    }

    #[test]
    fn manifest_defaults_follow_the_product_tree_but_explicit_choices_win() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!manifest_settings_on(folder.path(), None).unwrap());
        assert!(manifest_settings_on(folder.path(), Some("on")).unwrap());
        std::fs::create_dir(folder.path().join(manifest::PRODUCT_LAMP)).unwrap();
        assert!(manifest_settings_on(folder.path(), None).unwrap());
        assert!(!manifest_settings_on(folder.path(), Some("off")).unwrap());
        assert!(manifest_settings_on(folder.path(), Some("on")).unwrap());
        assert!(manifest_settings_on(folder.path(), Some("auto")).is_err());
    }

    #[test]
    fn only_an_absent_apply_switch_and_self_switch_allow_the_product_default() {
        assert_eq!(settings_switches(None, true), (false, true));
        assert_eq!(settings_switches(None, false), (false, false));
        for self_switch in [false, true] {
            assert_eq!(
                settings_switches(Some(OsStr::new("on")), self_switch),
                (true, false)
            );
            for value in ["off", "", "invalid"] {
                assert_eq!(
                    settings_switches(Some(OsStr::new(value)), self_switch),
                    (false, false)
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_apply_value_is_present_and_never_enables_product_settings() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(
            settings_switches(Some(OsStr::from_bytes(&[0xff])), true),
            (false, false)
        );
    }
}

/// The updater's own unit is one no round switches (`round::OWN_UNIT`): a
/// lamp keeps the line its image installed, and every `lamp-update` it
/// climbs to is started by it. On the 7071 image (#3689) that is
/// `aa9ec9e27a`'s `deploy/product/lamp-update.service:26`. If this program
/// no longer took it, a climbed updater would end with 2 at each start,
/// unconfirmed, and `lamp-update-back` would put 7071's back at its
/// deadline: every 7071 lamp would climb and fall back, round after round.
/// The round's side of the owner's Update now (#7517): the app's check heard
/// during the round, and what the round says of it on `update/status`.
struct NowAsked<'a, 'b> {
    check: &'a mut pai_update::app_check::AppCheck,
    telling: &'b std::cell::RefCell<Option<pai_update::status::Telling>>,
}

impl pai_update::update_now::NowAsk for NowAsked<'_, '_> {
    fn heard(&mut self) -> bool {
        self.check
            .hear_now(&mut |line| eprintln!("lamp-update: {line}"))
    }

    fn waiting(&mut self, waiting: Option<&'static str>) {
        if let Some(telling) = self.telling.borrow_mut().as_mut() {
            telling.waiting(waiting);
        }
    }

    fn asked(&mut self) {
        if let Some(telling) = self.telling.borrow_mut().as_mut() {
            telling.asked_now();
        }
    }

    fn auto(&mut self) {
        if let Some(telling) = self.telling.borrow_mut().as_mut() {
            telling.asked_auto();
        }
    }
}

#[cfg(test)]
mod own_unit_line_tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    const LINE_7071: &str = "/opt/lampOS/update/current/lamp-update serve \
        --channel-url https://github.com/autonomous-ai/lampOS/releases/download/lampos-stable/ \
        --channel lamp-voice --key-file /etc/lampOS/update/key.pub --apply on";
    const PRODUCT_UNIT: &str = include_str!("../../../deploy/product/lamp-update.service");

    /// The line's command and options, as this program reads them, on a
    /// lamp whose key and host name are under `root`.
    fn read(line: &str, root: &Path) -> Result<(String, Config), String> {
        let words: Vec<String> = line.split_whitespace().skip(1).map(String::from).collect();
        let (command, rest) = words.split_first().ok_or("no command")?;
        let mut options = options(rest).ok_or("not --name value pairs")?;
        // Its key is at an absolute path: the same file, under `root`.
        let key = options.get_mut("key-file").ok_or("no --key-file")?;
        *key = root.join(key.trim_start_matches('/')).display().to_string();
        options.insert("root".into(), root.display().to_string());
        let (config, _, _) = config(command, &options)?;
        Ok((command.clone(), config))
    }

    #[test]
    fn the_7071_images_own_unit_line_still_starts_this_updater() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("etc/lampOS/update")).unwrap();
        fs::write(
            root.path().join("etc/lampOS/update/key.pub"),
            format!("{}\n", STANDARD.encode([7_u8; 32])),
        )
        .unwrap();
        fs::write(root.path().join("etc/hostname"), "lamp-7071\n").unwrap();
        let product = PRODUCT_UNIT
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        for (line, feed) in [
            (
                LINE_7071,
                "https://github.com/autonomous-ai/lampOS/releases/download/lampos-stable/",
            ),
            // The product unit follows the stable feed's CDN mirror (#6256 F2).
            (product, "https://cdn.autonomous.ai/lampos/stable/"),
        ] {
            let (command, config) =
                read(line, root.path()).unwrap_or_else(|why| panic!("{line}: {why}"));
            assert_eq!(command, "serve", "{line}");
            assert_eq!(config.channel_url, feed, "{line}");
            assert_eq!(config.channel, "lamp-voice", "{line}");
            assert_eq!(config.key, [7_u8; 32], "{line}");
            assert_eq!(config.lamp, "lamp-7071", "{line}");
            assert!(config.apply, "{line}");
        }
    }

    /// The sandbox lines of `aa9ec9e27a`'s `deploy/product/lamp-update.service`,
    /// the unit every 7071 lamp runs each round under.
    const SANDBOX_7071: [&str; 7] = [
        "User=root",
        "NoNewPrivileges=yes",
        "ProtectSystem=strict",
        "ReadWritePaths=/opt/lampOS /etc/systemd/system -/var/lib/lampOS/skills -/var/lib/lampos-skills-state -/run/lampos-bus",
        "ProtectHome=yes",
        "PrivateTmp=yes",
        "StateDirectory=lampos-update",
    ];

    /// Whether a round, run under `sandbox`'s lines, may write `path`.
    fn writable(sandbox: &[&str], path: &str) -> bool {
        let mut writes: Vec<String> = sandbox
            .iter()
            .filter_map(|line| line.strip_prefix("ReadWritePaths="))
            .flat_map(str::split_whitespace)
            .map(|at| at.trim_start_matches('-').to_owned())
            .collect();
        writes.extend(
            sandbox
                .iter()
                .filter_map(|line| line.strip_prefix("StateDirectory="))
                .map(|name| format!("/var/lib/{name}")),
        );
        let path = path.trim_end_matches('/');
        writes
            .iter()
            .any(|at| path == at || path.starts_with(&format!("{at}/")))
    }

    /// No round switches lamp-update's own unit, so the sandbox a round
    /// runs in on a lamp is the one its image installed, whatever this file
    /// says. A path a round needs to write that isn't in 7071's
    /// `ReadWritePaths` needs a one-shot unit of its own, as the settings
    /// writer's (`writer_unit`) and the apply's: widening this file's line
    /// never reaches a shipped lamp (Second's P2 on #4503).
    #[test]
    fn the_updaters_own_sandbox_is_still_the_7071_images() {
        assert_eq!(round::OWN_UNIT, "lamp-update.service");
        let sandbox: Vec<&str> = PRODUCT_UNIT
            .lines()
            .filter(|line| {
                SANDBOX_7071
                    .iter()
                    .any(|kept| line.split('=').next() == kept.split('=').next())
            })
            .collect();
        assert_eq!(sandbox, SANDBOX_7071);
    }

    /// What a round writes itself fits 7071's sandbox; what it writes
    /// through a one-shot unit of its own, and Harness's place, don't.
    #[test]
    fn a_round_writes_itself_only_where_the_7071_sandbox_lets_it() {
        use pai_update::{added, install, manifest, own, product_skills, unit, writer_swap};
        let grant = pai_update::migration::graph::PRODUCT_GRANT;
        let mut effective = SANDBOX_7071.to_vec();
        effective.extend(grant.lines());
        for path in [
            unit::RENAMED,
            manifest::MODELS_ROOT,
            manifest::STORE,
            product_skills::FOLDER,
            product_skills::ON,
        ] {
            assert!(!writable(&SANDBOX_7071, path), "{path}");
            assert!(writable(&effective, path), "{path}");
        }
        for path in [
            install::RECORDS,
            install::UNITS,
            added::UNITS,
            own::FOLDER,
            own::CURRENT,
            "/opt/lampOS/models/",
            "/var/lib/lampOS/skills",
            "/var/lib/lampos-skills-state/on",
            unit::INSTALLED,
            "/run/lampos-bus",
        ] {
            assert!(writable(&SANDBOX_7071, path), "{path}");
            assert!(writable(&effective, path), "{path}");
        }
        for path in [
            "/opt/pai-other",
            "/var/lib/pai",
            "/var/lib/pai/skills-dev",
            "/var/lib/pai-skills-state-other",
            own::BACK,
            writer_swap::PREV,
            manifest::RESET_PLAN,
            install::ZONE_PATH,
            install::HARNESS,
            install::HARNESS_HOME,
            // Setup's first-update file goes by a unit of its own (#8874).
            pai_msgs::FIRST_UPDATE_FILE,
        ] {
            assert!(!writable(&SANDBOX_7071, path), "{path}");
            assert!(!writable(&effective, path), "{path}");
        }
        // OpenClaw's config (#7868): a round's check of its `gateway`
        // block only reads it; Harness's one-shot writes it.
        let openclaw_config = std::path::Path::new(pai_update::openclaw_install::CONFIG)
            .parent()
            .unwrap()
            .to_str()
            .unwrap();
        assert!(!writable(&effective, openclaw_config), "{openclaw_config}");
    }
}
