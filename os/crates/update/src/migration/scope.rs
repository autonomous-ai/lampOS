//! The owner's rule for the migration (#9961): it is the new OS plus the
//! person's data, and nothing else. Only the person's data not copying
//! right may stop a move. The old OS's own files (programs, services,
//! scripts, models, caches, sockets, links, temporary and half-finished
//! files) are never checked or refused: each is skipped with one log line
//! ([`skip`]). This is the one place that says which is which.

/// The old OS's own stores, by their old path: moved with the rest, never
/// sealed, verified or refused. Every other store in the fixed list holds
/// the person's data: memories, faces and voice prints, people and
/// settings (name, Wi-Fi, mute, volume), reminders, apps they installed,
/// skills and moves they made, and their agents' accounts, sessions and
/// work. When unsure, a store stays data, which keeps its checks. The
/// robot's profile (`robot.toml`, `ROBOT.md`) keeps its seal too: the
/// held return tells the updater's own translated profile from the
/// original by it (`held_stores::restored_profile`).
const OLD_OS: &[&str] = &[
    "var/lib/lampos-locks",
    "var/lib/lampos-peek",
    "var/lib/lampos-cloud",
    "var/lib/lampos-services",
    "var/lib/lampos-bridge",
    "var/lib/lampos-apps-staging",
    "var/lib/lampos-hermes.old",
    "var/lib/lampos-hermes.new",
    "var/lib/lampos-hermes-gateway",
    "var/lib/lampos-openclaw.old",
    "var/lib/lampos-openclaw.next",
    "var/lib/lampos-openclaw.interrupted",
    "var/lib/lampos-openclaw.interrupted-id",
    "var/lib/lampOS/selftest",
    "etc/lampOS/policy/jev.key",
    "etc/lampOS/skills/store.env",
    "etc/lampOS/skills/store-key.pub",
    "etc/lampOS/setup/backend.json",
    "etc/lampOS/sysstat-on",
    "etc/lampos/decisions.key",
    "etc/systemd/system/lamp-peek.service.d/monitor.conf",
    "etc/systemd/system/lamp-cmedia-speaker.service.d/zz-factory-speaker.conf",
    "etc/systemd/system/lamp-cmedia-speaker.service.d/zzz-loudness-boost.conf",
];

/// Whether a store (its old path) holds the person's data.
pub(crate) fn data(old: &str) -> bool {
    !OLD_OS.contains(&old)
}

/// What a seal of an old-OS store is: the same both ways, so it is never
/// compared, never walked and never refused.
pub(crate) const UNCHECKED: &str = "old-os-unchecked";

/// The one log line for an old-OS file that is skipped, not refused.
pub(crate) fn skip(what: &str, why: &str) {
    eprintln!("lamp-update: skipped old-OS {what}: {why}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_old_os_store_is_in_the_fixed_list_and_the_rest_is_data() {
        for old in OLD_OS {
            assert!(
                crate::private_stores::renamed_store(old).is_some(),
                "{old} is not a store"
            );
            assert!(!data(old));
        }
        for old in [
            "var/lib/lampos-memory",
            "var/lib/lampos-eyes",
            "var/lib/lampos-seen",
            "var/lib/lampos-schedule",
            "var/lib/lampos-tasks",
            "var/lib/lampos-hermes",
            "var/lib/lampos-codex",
            "var/lib/lampos-claude",
            "var/lib/lampos-openclaw",
            "var/lib/lampos-actions",
            "var/lib/lampos-control",
            "var/lib/lampos-body",
            "var/lib/lampOS/voice",
            "var/lib/lampOS/skills",
            "etc/lampOS/person",
            "etc/lampOS/setup/wifi-setup.json",
            "opt/lampOS/apps",
        ] {
            assert!(data(old), "{old}");
        }
    }
}
