//! Whether Harness's own self-update is held on this lamp (#6300, (B)),
//! decided here once for every writer of the hold: lamp-tasks' hold file,
//! the environment it gives each Harness command and Harness's launcher at
//! its start (crates/tasks/src/hold.rs), and the launcher lamp-update
//! writes after an install or a move
//! (crates/update/src/harness_install/launcher.rs).
//!
//! Harness's updates are held on every lamp. A lamp whose updater follows the lamp-voice feed
//! (either exact repository address: a dev or beta lamp, which takes each lamp-voice
//! publish) is the canary: there the hold is lifted, so Harness's own
//! updater runs. Every other lamp keeps it exactly as before: one on the
//! stable feed (its CDN mirror or `lampos-stable`, every product lamp), a local `file:///`
//! feed, any other feed, and a lamp whose feed can't be read.
//!
//! The feed is the `--channel-url` of lamp-update's own `ExecStart`, which
//! no round switches (crates/update `round::OWN_UNIT`): the line its image
//! or its owner installed. The signed `--channel` is `lamp-voice` on every
//! feed (docs/updates.md), so it says nothing of which one a lamp follows.

/// The lamp-voice feed, exactly. A lamp's updater following it is a dev or
/// beta lamp: the canary for Harness's own releases.
pub const CANARY_FEED: &str =
    "https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice/";

/// The same canary after the planned repository rename.
const PHYSICAL_AI_CANARY_FEED: &str =
    "https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/";

/// The stable CDN feed keeps the hold, as does GitHub stable.
pub const STABLE_FEED: &str = "https://cdn.autonomous.ai/lampos/stable/";

/// What a writer of the hold does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessHold {
    /// The lamp is not the canary: the hold, as before.
    Held,
    /// The lamp is the canary: the hold taken off, so
    /// Harness's own updater runs (its hold file and launcher written
    /// without it).
    Lifted,
}

/// The line a held launcher carries before its `exec` line (#5957): `harness
/// update` refused, with one line on stderr and exit 1, before Harness runs.
/// The daemon's hold (`ADAPTER_UPDATE_DISABLE`) holds only its own
/// self-update; `harness update` from a shell (by hand, or an agent's
/// terminal tool, as the tasks user) installs the newest Harness whatever
/// it says, which put lamp-c0a4 above the pin on 11 Nov. lamp-update moves
/// Harness to the pin itself and never calls it. Harness takes its command
/// from its first argument (`const [, , cmd, ...rest] = process.argv`,
/// openharness `cli/src/cli.ts`), so only that is read. Written and taken
/// out with the hold by every writer of the launcher: lamp-tasks
/// (crates/tasks/src/hold.rs) and lamp-update
/// (crates/update/src/harness_install/launcher.rs).
pub const REFUSE_UPDATE: &str = "case \"${1-}\" in update) echo \"harness: this lamp keeps Harness at its pinned version and updates it itself; nothing was changed\" >&2; exit 1 ;; esac";

/// The `--channel-url` in `exec_start`, lamp-update's `ExecStart` as its
/// unit file has it or as `systemctl show --property=ExecStart --value`
/// gives it (the same words, in `argv[]=… ;`).
pub fn feed(exec_start: &str) -> Option<&str> {
    let mut words = exec_start.split_whitespace();
    words.find(|word| *word == "--channel-url")?;
    words.next()
}

/// The hold, from lamp-update's `ExecStart` (`None` when it could not be
/// read: held).
pub fn harness_hold(lamp_update_exec_start: Option<&str>) -> HarnessHold {
    match lamp_update_exec_start.and_then(feed) {
        Some(CANARY_FEED | PHYSICAL_AI_CANARY_FEED) => HarnessHold::Lifted,
        _ => HarnessHold::Held,
    }
}

/// The variable that keeps Harness's home in `~/.harness` (#7906):
/// Harness 0.6.72 (openharness#4469) moves `~/.harness` into the XDG
/// folders at a daemon start unless a name in its `OVERRIDE_NAMES`
/// (`cli/src/homeMove/conditions.ts`) points inside it (`skipped-override`).
pub const DATA_DIR: &str = "ADAPTER_DATA_DIR";
/// Its value under Harness's home, Harness's own default
/// (`harnessPath('cli') + '/data'`, `cli/src/config/env.ts`).
pub const HARNESS_DATA: &str = ".harness/cli/data";

/// `ADAPTER_DATA_DIR=<data>` and its newline: the one line `harness-hold.env`
/// carries for Harness's data folder (#7906), written alike by lamp-tasks
/// (crates/tasks/src/hold.rs) and lamp-update after an install or a move
/// (crates/update/src/harness_install/launcher.rs).
pub fn data_line(data: &str) -> String {
    format!("{DATA_DIR}={data}\n")
}

/// The variable Harness's daemon holds its updates by.
pub const DISABLE: &str = "ADAPTER_UPDATE_DISABLE";
/// The variable naming the one file Harness loads.
pub const ENV_FILE: &str = "HARNESS_ENV_FILE";

/// `text`, a Harness launcher, in the one shape both of its lampOS writers
/// give it, lamp-tasks at its start (crates/tasks/src/hold.rs) and
/// lamp-update after an install (crates/update/src/harness_install/launcher.rs).
/// Before its first `exec` line, every `export ADAPTER_UPDATE_DISABLE=`,
/// `export HARNESS_ENV_FILE=` and `export ADAPTER_DATA_DIR=` line and the
/// [`REFUSE_UPDATE`] line are taken out. Then, held (`env_file` given),
/// `export ADAPTER_UPDATE_DISABLE=true`, `export HARNESS_ENV_FILE=<env_file>`
/// and [`REFUSE_UPDATE`] go back, and in both shapes
/// `export ADAPTER_DATA_DIR=<data>` (#7906). They go after every other line
/// but Harness's own `unset NODE_OPTIONS …` line, which stays straight
/// before `exec` (#11541): Harness's cli.js (`ensureLauncherLine`, at every
/// run) takes that line out and puts it back just before `exec`, writing the
/// launcher anew (a new inode) whenever its text changes, so any other order
/// had the two writers rewrite it in turn. The `exec` line and every other
/// line are kept as they are, so a launcher already in this shape comes
/// back byte for byte. The `exec` line is the first starting `exec ` at its
/// first column, as Harness finds it (`/^exec .*$/m`). `None` when there is
/// none.
pub fn launcher_shaped(text: &str, env_file: Option<&str>, data: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let exec = lines.iter().position(|line| line.starts_with("exec "))?;
    let mut shaped = String::with_capacity(text.len() + 96);
    let mut unset = String::new();
    for line in &lines[..exec] {
        if harness_unset_line(line) {
            unset.push_str(line);
            continue;
        }
        let line_text = line.trim();
        if line_text.starts_with(&format!("export {DISABLE}="))
            || line_text.starts_with(&format!("export {ENV_FILE}="))
            || line_text.starts_with(&format!("export {DATA_DIR}="))
            || line_text == REFUSE_UPDATE
        {
            continue;
        }
        shaped.push_str(line);
    }
    if let Some(env_file) = env_file {
        shaped.push_str(&format!("export {DISABLE}=true\n"));
        shaped.push_str(&format!("export {ENV_FILE}={env_file}\n"));
        shaped.push_str(REFUSE_UPDATE);
        shaped.push('\n');
    }
    shaped.push_str(&format!("export {DATA_DIR}={data}\n"));
    shaped.push_str(&unset);
    for line in &lines[exec..] {
        shaped.push_str(line);
    }
    Some(shaped)
}

/// Whether `line` is Harness's own `unset NODE_OPTIONS …` line, as its
/// cli.js matches it (`/^unset NODE_OPTIONS( [A-Za-z][A-Za-z0-9_]*)*\n/m`).
fn harness_unset_line(line: &str) -> bool {
    let name = |word: &str| {
        word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    line.strip_suffix('\n')
        .and_then(|line| line.strip_prefix("unset NODE_OPTIONS"))
        .is_some_and(|rest| {
            rest.is_empty()
                || rest
                    .strip_prefix(' ')
                    .is_some_and(|rest| rest.split(' ').all(name))
        })
}

/// `text`, an env file's words, with [`data_line`] of `data` last (#7906):
/// any earlier `ADAPTER_DATA_DIR=` line taken out, every other line kept
/// as it is, a last line with no newline given one.
pub fn with_data_line(text: &str, data: &str) -> String {
    let mut kept = String::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with(&format!("{DATA_DIR}=")) {
            continue;
        }
        kept.push_str(line);
        if !line.ends_with('\n') {
            kept.push('\n');
        }
    }
    kept.push_str(&data_line(data));
    kept
}

/// Which sign says Harness's home under `home` was moved to the XDG
/// folders after all (#7906): Harness's bridge record, its data root's
/// marker, or an entry of `~/.harness` left as a link. `None` when none is
/// there. Nothing is moved back.
pub fn home_moved(home: &std::path::Path) -> Option<&'static str> {
    if home.join(".local/state/harness/bridge.json").exists() {
        return Some(".local/state/harness/bridge.json");
    }
    if home.join(".local/share/harness/.harness-root").exists() {
        return Some(".local/share/harness/.harness-root");
    }
    let link = |entry: &str| {
        std::fs::symlink_metadata(home.join(".harness").join(entry))
            .is_ok_and(|meta| meta.file_type().is_symlink())
    };
    if link("runtime") {
        return Some(".harness/runtime is a link");
    }
    if link("cli") {
        return Some(".harness/cli is a link");
    }
    None
}

/// The one fixed line said when [`home_moved`] finds a sign.
pub fn home_moved_line(home: &std::path::Path) -> Option<String> {
    home_moved(home)
        .map(|sign| format!("harness: home moved to XDG ({sign}): lampOS paths need ~/.harness"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The updater keeps its installed binary and trust root across the rename.
    fn line(feed: &str) -> String {
        format!(
            "/opt/lampOS/update/current/lamp-update serve --channel-url {feed} --channel lamp-voice --key-file /etc/lampOS/update/key.pub --apply on"
        )
    }

    #[test]
    fn stable_and_any_other_feed_keep_the_hold_and_only_lamp_voice_lifts_it() {
        let product = include_str!("../../../deploy/product/lamp-update.service")
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        assert_eq!(product, line(STABLE_FEED));
        assert_eq!(feed(product), Some(STABLE_FEED));
        assert_eq!(harness_hold(Some(product)), HarnessHold::Held);
        for kept in [
            STABLE_FEED,
            "https://github.com/autonomous-ai/physical-ai/releases/download/lampos-stable/",
            "https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice-11308/",
            "https://github.com/other/physical-ai/releases/download/lampos-lamp-voice/",
            "https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/?x",
            "https://github.com/autonomous-ai/lampOS/releases/download/lampos-stable/",
            "file:///var/tmp/lampos-channel/",
            "https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice-11308/",
            "https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice",
            "https://example.test/lampos-lamp-voice/",
        ] {
            assert_eq!(harness_hold(Some(&line(kept))), HarnessHold::Held, "{kept}");
        }
        assert_eq!(harness_hold(None), HarnessHold::Held);
        assert_eq!(harness_hold(Some("")), HarnessHold::Held);
        assert_eq!(
            harness_hold(Some("lamp-update serve --channel-url")),
            HarnessHold::Held
        );
        for url in [CANARY_FEED, PHYSICAL_AI_CANARY_FEED] {
            assert_eq!(harness_hold(Some(&line(url))), HarnessHold::Lifted);
        }
        // As `systemctl show --property=ExecStart --value` gives it.
        let shown = format!(
            "{{ path=/opt/lampOS/update/current/lamp-update ; argv[]={} ; ignore_errors=no ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }}",
            line(CANARY_FEED)
        );
        assert_eq!(harness_hold(Some(&shown)), HarnessHold::Lifted);
    }

    /// #7906: the env file's data line put last, once, every other line kept.
    #[test]
    fn the_data_line_is_put_last_once_and_other_lines_are_kept() {
        let data = "/var/lib/pai-tasks/.harness/cli/data";
        let line = format!("ADAPTER_DATA_DIR={data}\n");
        assert_eq!(data_line(data), line);
        assert_eq!(with_data_line("", data), line);
        let held = "ADAPTER_UPDATE_DISABLE=true\nHERMES_HOME=/h\n";
        assert_eq!(with_data_line(held, data), format!("{held}{line}"));
        assert_eq!(
            with_data_line("ADAPTER_DATA_DIR=/old\nSHELL=/bin/sh", data),
            format!("SHELL=/bin/sh\n{line}")
        );
        let done = with_data_line(held, data);
        assert_eq!(with_data_line(&done, data), done);
    }

    #[test]
    fn each_sign_of_a_moved_home_is_said_and_none_without() {
        let home = std::env::temp_dir().join(format!("lampos-home-moved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let at = home.as_path();
        std::fs::create_dir_all(at.join(".harness/cli/data")).unwrap();
        std::fs::create_dir_all(at.join(".harness/runtime")).unwrap();
        assert_eq!(home_moved(at), None);
        assert_eq!(home_moved_line(at), None);
        std::fs::remove_dir_all(at.join(".harness/cli")).unwrap();
        std::os::unix::fs::symlink(at.join(".local/share/harness/cli"), at.join(".harness/cli"))
            .unwrap();
        assert_eq!(home_moved(at), Some(".harness/cli is a link"));
        std::fs::remove_dir(at.join(".harness/runtime")).unwrap();
        std::os::unix::fs::symlink("/elsewhere", at.join(".harness/runtime")).unwrap();
        assert_eq!(home_moved(at), Some(".harness/runtime is a link"));
        std::fs::create_dir_all(at.join(".local/share/harness")).unwrap();
        std::fs::write(at.join(".local/share/harness/.harness-root"), b"").unwrap();
        assert_eq!(home_moved(at), Some(".local/share/harness/.harness-root"));
        std::fs::create_dir_all(at.join(".local/state/harness")).unwrap();
        std::fs::write(at.join(".local/state/harness/bridge.json"), b"{}").unwrap();
        assert_eq!(
            home_moved_line(at).unwrap(),
            "harness: home moved to XDG (.local/state/harness/bridge.json): lampOS paths need ~/.harness"
        );
        std::fs::remove_dir_all(&home).unwrap();
    }
}
