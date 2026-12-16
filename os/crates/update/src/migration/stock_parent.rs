//! The two stock Orange Pi images ship four root:root directories as
//! 0775. Only those exact parents can use this policy. Never change modes.
use crate::regular_file;
use std::{fs, os::unix::fs::MetadataExt, path::Path};

fn stock(relative: &Path, uid: u32, gid: u32, mode: u32) -> bool {
    uid == 0
        && gid == 0
        && mode & 0o7777 == 0o775
        && matches!(
            relative.to_str(),
            Some("usr" | "usr/local" | "usr/local/bin" | "opt")
        )
}

fn exclusive(bytes: &[u8], passwd: bool) -> bool {
    let mut found = false;
    for row in bytes.split(|&b| b == b'\n').filter(|r| !r.is_empty()) {
        let fields: Vec<_> = row.split(|&b| b == b':').take(8).collect();
        if fields.len() != if passwd { 7 } else { 4 } || fields[0].is_empty() {
            return false;
        }
        let id = |field: &[u8]| std::str::from_utf8(field).ok()?.parse::<u32>().ok();
        let Some(gid) = id(fields[if passwd { 3 } else { 2 }]) else {
            return false;
        };
        if gid == 0 {
            if found
                || fields[0] != b"root"
                || (passwd && fields[2] != b"0")
                || (!passwd && !fields[3].is_empty())
            {
                return false;
            }
            found = true;
        } else if fields[0] == b"root" || (passwd && !matches!(id(fields[2]), Some(1..))) {
            return false;
        }
    }
    found
}

fn no_acl(attrs: &[u8]) -> bool {
    !attrs.split(|&b| b == 0).any(|name| {
        matches!(
            name,
            b"system.posix_acl_access" | b"system.posix_acl_default"
        )
    })
}

pub(crate) fn allowed(root: &Path, relative: &Path, meta: &fs::Metadata) -> bool {
    if !meta.is_dir() || !stock(relative, meta.uid(), meta.gid(), meta.mode()) {
        return false;
    }
    let Ok(fd) = rustix::fs::open(
        root.join(relative),
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    ) else {
        return false;
    };
    let file = fs::File::from(fd);
    let mut attrs = vec![0u8; 65536];
    if !file.metadata().is_ok_and(|m| {
        m.dev() == meta.dev()
            && m.ino() == meta.ino()
            && stock(relative, m.uid(), m.gid(), m.mode())
    }) || !rustix::fs::flistxattr(&file, attrs.as_mut_slice()).is_ok_and(|n| no_acl(&attrs[..n]))
    {
        return false;
    }
    root_only_group(root)
}

// The systemd provider allocates dynamic IDs, outside the root group.
// Keep the full product-account collision check in the locked transaction.
fn root_only_group(root: &Path) -> bool {
    if super::accounts::files::check_sources(root, |_| true).is_err() {
        return false;
    }
    ["passwd", "group"].iter().all(|name| {
        regular_file::read(&root.join("etc").join(name), 4 * 1024 * 1024)
            .is_ok_and(|bytes| exclusive(&bytes, *name == "passwd"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_four_stock_root_parents_without_acls() {
        for name in ["usr", "usr/local", "usr/local/bin", "opt"] {
            let path = Path::new(name);
            assert!(stock(path, 0, 0, 0o40775));
            for (uid, gid, mode) in [
                (1, 0, 0o775),
                (0, 1, 0o775),
                (0, 0, 0o777),
                (0, 0, 0o2775),
                (0, 0, 0o770),
            ] {
                assert!(!stock(path, uid, gid, mode));
            }
        }
        for name in [
            "opt/pai",
            "opt/lampOS",
            "usr/local/lib",
            "usr/bin",
            "etc",
            "var/lib",
            "opt/pai/opt",
        ] {
            assert!(!stock(Path::new(name), 0, 0, 0o775));
        }
        assert!(no_acl(b"user.example\0"));
        assert!(!no_acl(b"user.example\0system.posix_acl_access\0"));
        assert!(!no_acl(b"system.posix_acl_default\0"));
    }

    #[test]
    fn host_databases_must_prove_exclusive_membership() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let etc = root.join("etc");
        fs::create_dir(&etc).unwrap();
        fs::write(etc.join("passwd"), "root:x:0:0:root:/root:/bin/bash\n").unwrap();
        fs::write(etc.join("group"), "root:x:0:\n").unwrap();
        assert!(!root_only_group(&root));
        fs::write(
            etc.join("nsswitch.conf"),
            "passwd: files\ngroup: files ldap\n",
        )
        .unwrap();
        assert!(!root_only_group(&root));
        fs::write(etc.join("nsswitch.conf"), "passwd: files\ngroup: files\n").unwrap();
        assert!(root_only_group(&root));
        let opt = root.join("opt");
        fs::create_dir(&opt).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&opt, fs::Permissions::from_mode(0o775)).unwrap();
        let meta = opt.metadata().unwrap();
        assert_eq!(
            allowed(&root, Path::new("opt"), &meta),
            meta.uid() == 0 && meta.gid() == 0
        );
        fs::write(etc.join("group"), "root:x:0:other\n").unwrap();
        assert!(!root_only_group(&root));
        assert!(!allowed(&root, Path::new("opt"), &meta));
    }

    #[test]
    fn exactly_one_root_identity_and_no_extra_group_members() {
        let user = "root:x:0:0:root:/root:/bin/bash\n";
        let group = "root:x:0:\n";
        assert!(exclusive(
            format!("{user}lamp:x:1:1::/:/bin/false\n").as_bytes(),
            true
        ));
        assert!(exclusive(format!("{group}daemon:x:1:\n").as_bytes(), false));
        for extra in [
            user,
            "other:x:1:00::/:/bin/sh",
            "other:x:0:2::/:/bin/sh",
            "bad",
        ] {
            assert!(!exclusive(format!("{user}{extra}").as_bytes(), true));
        }
        for groups in [
            "",
            "root:x:0:other",
            "other:x:0:",
            "root:x:0:\nother:x:0:",
            "root:x:0:\nroot:x:1:",
        ] {
            assert!(!exclusive(groups.as_bytes(), false));
        }
    }
}
