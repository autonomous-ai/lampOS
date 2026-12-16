use pai_update::{
    install, manifest,
    migration::{catalog, inventory, people},
    own,
    records::Records,
    rollout,
    world::{Systemctl, Systemd},
};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const GUEST: &str = "m3-trusted-test";
pub const SERVICE: &str = "lamp-update.service";
const GRANT: &str = "/etc/systemd/system/lamp-update.service.d/90-pai-product.conf";

fn pid() -> Result<u32, String> {
    let out = Command::new("systemctl")
        .args(["show", "-p", "MainPID", "--value", SERVICE])
        .output()
        .map_err(|_| "cannot query updater")?;
    std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|n| out.status.success() && *n > 1)
        .ok_or_else(|| "updater not running".into())
}

pub fn mounts(previous: u32, forward: bool) -> Result<u32, String> {
    let current = pid()?;
    if current == previous
        || Path::new(GRANT)
            .try_exists()
            .map_err(|_| "cannot check grant")?
            != forward
    {
        return Err("updater did not change namespace or grant".into());
    }
    // Test actual writes in the updater mount namespace. Require EROFS for
    // the negative controls, never treat a missing folder as protection.
    let probe = r#"
import errno, sys, tempfile
for path in ['/opt/pai', '/var/lib/pai/skills', '/var/lib/pai-skills-state', '/var/lib/pai']:
    want = sys.argv[1] == 'forward' and path != '/var/lib/pai'
    if not want and path in ['/var/lib/pai/skills','/var/lib/pai-skills-state']:
        continue  # withdrawn with the private copy
    try:
        with tempfile.NamedTemporaryFile(dir=path):
            pass
    except OSError as e:
        if want or e.errno != errno.EROFS:
            raise
    else:
        if not want:
            sys.exit('unexpected writable folder: ' + path)
"#;
    let status = Command::new("nsenter")
        .args([
            "--mount",
            "--target",
            &current.to_string(),
            "--",
            "/usr/bin/python3",
            "-I",
            "-B",
            "-c",
            probe,
            if forward { "forward" } else { "back" },
        ])
        .status()
        .map_err(|_| "cannot enter updater mount namespace")?;
    if !status.success() || pid()? != current {
        return Err("mount probe failed or updater exited".into());
    }
    eprintln!("updater pid {current}, product writes {forward}");
    Ok(current)
}

pub fn proof(prefix: &str, key: &[u8; 32]) -> Result<people::Proof, String> {
    let path = |name| Path::new("/var/lib").join(format!("{prefix}-{name}"));
    people::inspect(&path("memory"), &path("eyes"), key)
}

fn pinned(expected: Option<&str>, release: &[u8]) -> bool {
    expected == Some(manifest::sha256_hex(release).as_str())
}

#[test]
fn only_the_envelope_reviewed_before_compilation_can_enter() {
    let hash = manifest::sha256_hex(b"guest");
    assert!(!pinned(None, b"guest"));
    assert!(!pinned(Some(&hash), b"changed"));
    assert!(pinned(Some(&hash), b"guest"));
}

pub struct Guest {
    pub build: manifest::Manifest,
    pub files: std::path::PathBuf,
    pub records: Records,
    pub manager: Systemctl,
    _lock: pai_update::records::Lock,
    release: Vec<u8>,
    key: [u8; 32],
}

pub fn synthetic() -> Result<(), String> {
    if !cfg!(all(target_os = "linux", target_arch = "aarch64"))
        || fs::read_to_string("/proc/sys/kernel/hostname")
            .unwrap_or_default()
            .trim()
            != GUEST
        || !Command::new("systemd-detect-virt")
            .arg("--quiet")
            .status()
            .is_ok_and(|s| s.success())
        || fs::read_to_string("/run/pai-guest-rollback")
            .unwrap_or_default()
            .trim()
            != "synthetic stores only"
    {
        return Err("requires the disposable synthetic guest".into());
    }
    Ok(())
}

impl Guest {
    pub fn open() -> Result<Self, String> {
        let guest = Path::new("/opt/pai-bench");
        let files = guest.join("build");
        synthetic()?;
        let release =
            fs::read(files.join(manifest::ENVELOPE)).map_err(|_| "missing signed guest release")?;
        if !pinned(option_env!("GUEST_ENVELOPE_SHA256"), &release) {
            return Err("build this example against the reviewed guest envelope digest".into());
        }
        let key = manifest::read_public_key(
            &fs::read_to_string(guest.join("key.pub")).map_err(|_| "missing guest key")?,
        )
        .map_err(|e| e.0)?;
        let (build, _) = manifest::open(&release, &key).map_err(|e| e.0)?;
        if build.files_url != "file:///opt/pai-bench/build/" {
            return Err("not a guest release".into());
        }
        let records = Records::new(install::RECORDS.into());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(110);
        let _lock = loop {
            match records.lock() {
                Ok(lock) => break lock,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(500))
                }
                Err(_) => return Err("update lock unavailable".into()),
            }
        };
        let updater = fs::read(Path::new(own::CURRENT).join("lamp-update"))
            .map_err(|_| "missing climbed updater")?;
        catalog::verify_release(&build, &updater)?;
        let mut manager = Systemctl::default();
        manager.self_recovery_ready()?;
        Ok(Self {
            build,
            files,
            records,
            manager,
            _lock,
            release,
            key,
        })
    }

    pub fn admit(&self) -> Result<(), String> {
        let files = &self.files;
        let release = &self.release;
        let key = &self.key;
        let grant = fs::read(files.join(rollout::ASSET)).map_err(|_| "missing guest grant")?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "clock")?
            .as_secs();
        if !rollout::admit(release, &grant, key, "lamp-voice", GUEST, now, None)?.allowed {
            return Err("guest outside grant".into());
        }
        Ok(())
    }

    pub fn fresh(&self) -> Result<([u8; 32], people::Proof), String> {
        let root = Path::new("/");
        if self
            .records
            .journal()
            .map_err(|_| "cannot check update journal")?
            .is_some()
        {
            return Err("active round journal".into());
        }
        self.admit()?;
        for path in [
            "/var/lib/lampos-update/rename-data.json",
            "/etc/systemd/system/.lampos-rename-fence",
            "/etc/systemd/system/pai.target",
        ] {
            if !fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err("requires a fresh guest without a prior migration".into());
            }
        }
        let mut secret = [0; 32];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut secret)
            .map_err(|_| "no proof key")?;
        let before = proof("lampos", &secret)?;
        if before == people::Proof::default() {
            return Err("missing synthetic stores".into());
        }
        for path in ["/var/lib/lampOS/skills", "/var/lib/lampos-skills-state"] {
            if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
                return Err(format!(
                    "before copy: missing legacy skill directory {path}"
                ));
            }
        }
        let plan = inventory::preflight(root, &secret)?;
        // Only create empty parents in this disposable image. The migration itself
        // owns all copied leaves, including the two writable skill directories.
        for dir in [Path::new("/opt/pai"), Path::new("/var/lib/pai")]
            .into_iter()
            .chain(plan.paths().filter_map(|(_, new)| Path::new(new).parent()))
        {
            let mut path = root.to_owned();
            for part in dir.components() {
                path.push(part);
                if fs::symlink_metadata(&path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    fs::create_dir(&path).map_err(|_| "cannot create guest parent")?;
                }
                if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
                    return Err("non-directory guest parent".into());
                }
            }
        }
        Ok((secret, before))
    }
}
