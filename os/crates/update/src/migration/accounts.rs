//! Pure planning for the two local product identities. The caller supplies a
//! locked, consistent snapshot of all four databases and must check non-file
//! NSS sources separately. Nothing here reads or writes the machine's files.

use std::collections::{BTreeMap, BTreeSet};

/// Intentionally no Debug or serialization: these bytes include password data.
#[derive(PartialEq, Eq)]
pub struct Accounts {
    pub passwd: Vec<u8>,
    pub group: Vec<u8>,
    pub shadow: Vec<u8>,
    pub gshadow: Vec<u8>,
}

#[derive(Clone, Copy)]
pub enum Direction {
    Forward,
    Reverse,
}

const OLD: [&[u8]; 2] = [b"lampos", b"lampos-memory"];
const NEW: [&[u8]; 2] = [b"pai", b"pai-memory"];

impl Direction {
    fn names(self) -> ([&'static [u8]; 2], [&'static [u8]; 2]) {
        match self {
            Self::Forward => (OLD, NEW),
            Self::Reverse => (NEW, OLD),
        }
    }

    // A destination in any identity field, even a dangling supplementary
    // membership, could hand a renamed service privileges it didn't have.
    fn translate(self, name: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
        let (from, to) = self.names();
        if name.is_empty()
            || matches!(name[0], b'+' | b'-' | b'#')
            || name
                .iter()
                .any(|b| b.is_ascii_control() || matches!(b, b' ' | b','))
            || to.contains(&name)
        {
            return Err("unsafe account name or conflicting identity".into());
        }
        match from.iter().position(|item| *item == name) {
            Some(index) => out.extend_from_slice(to[index]),
            None => out.extend_from_slice(name),
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Passwd,
    Group,
    Shadow,
    Gshadow,
}

impl Kind {
    fn width(self) -> usize {
        match self {
            Self::Passwd => 7,
            Self::Shadow => 9,
            Self::Group | Self::Gshadow => 4,
        }
    }

    fn members(self, index: usize) -> bool {
        matches!((self, index), (Self::Group, 3) | (Self::Gshadow, 2 | 3))
    }
}

fn number(input: &[u8]) -> Result<u32, String> {
    if input.is_empty() || !input.iter().all(u8::is_ascii_digit) {
        return Err("invalid numeric account field".into());
    }
    std::str::from_utf8(input)
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n != u32::MAX)
        .ok_or_else(|| "invalid account number".into())
}

fn check_product(kind: Kind, fields: &[&[u8]]) -> Result<(), String> {
    // Keep the installer's system-account boundary even on a locally
    // modified image. Never turn a login account into a product principal.
    let valid = match kind {
        Kind::Passwd => {
            fields[1] == b"x"
                && number(fields[2])? != 0
                && number(fields[3])? != 0
                && matches!(
                    fields[6],
                    b"/usr/sbin/nologin" | b"/sbin/nologin" | b"/bin/false"
                )
        }
        Kind::Group => fields[1] == b"x" && number(fields[2])? != 0,
        Kind::Shadow | Kind::Gshadow => matches!(fields[1].first(), Some(b'!' | b'*')),
    };
    if !valid {
        return Err("unexpected product account privileges".into());
    }
    Ok(())
}

type Rows<'a> = BTreeMap<&'a [u8], Vec<&'a [u8]>>;

fn rewrite(bytes: &[u8], kind: Kind, direction: Direction) -> Result<(Vec<u8>, Rows<'_>), String> {
    let mut output = Vec::with_capacity(bytes.len());
    let mut rows = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let (from, _) = direction.names();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if line.contains(&0) || line.contains(&b'\r') {
            return Err("invalid account record".into());
        }
        let record = line.strip_suffix(b"\n").unwrap_or(line);
        if record.is_empty() || record.starts_with(b"#") {
            output.extend_from_slice(line);
            continue;
        }
        let fields: Vec<_> = record.split(|b| *b == b':').collect();
        if fields.len() != kind.width() {
            return Err("invalid account field count".into());
        }
        let name = fields[0];
        if from.contains(&name) {
            check_product(kind, &fields)?;
        }
        if matches!(kind, Kind::Passwd | Kind::Group) && !ids.insert(number(fields[2])?) {
            return Err("ambiguous numeric account identity".into());
        }
        if matches!(kind, Kind::Passwd) {
            number(fields[3])?;
        }
        direction.translate(name, &mut output)?;
        for (index, &value) in fields.iter().enumerate().skip(1) {
            output.push(b':');
            if !kind.members(index) || value.is_empty() {
                output.extend_from_slice(value);
                continue;
            }
            let mut members = BTreeSet::new();
            for member in value.split(|b| *b == b',') {
                if !members.is_empty() {
                    output.push(b',');
                }
                if !members.insert(member) {
                    return Err("duplicate group member".into());
                }
                direction.translate(member, &mut output)?;
            }
        }
        if rows.insert(name, fields).is_some() {
            return Err("duplicate local account name".into());
        }
        if line.ends_with(b"\n") {
            output.push(b'\n');
        }
    }
    if from.iter().any(|name| !rows.contains_key(name)) {
        return Err("incomplete product account set".into());
    }
    Ok((output, rows))
}

/// Plan all four replacements together. Only exact names in identity fields
/// and member lists change. A reverse plan preserves all other bytes, including
/// locally maintained comments, hash fields, home paths and record order.
pub fn remap(input: &Accounts, direction: Direction) -> Result<Accounts, String> {
    let (passwd, users) = rewrite(&input.passwd, Kind::Passwd, direction)?;
    let (group, groups) = rewrite(&input.group, Kind::Group, direction)?;
    let (shadow, _) = rewrite(&input.shadow, Kind::Shadow, direction)?;
    let (gshadow, protected) = rewrite(&input.gshadow, Kind::Gshadow, direction)?;
    let (from, _) = direction.names();
    for name in from {
        let gid = number(groups[name][2])?;
        if number(users[name][3])? != gid {
            return Err("unexpected primary group for product user".into());
        }
    }
    // Group members may be listed in different orders. Check the groups
    // touched by either identity, in both directions, without sorting output.
    for (name, fields) in groups.iter().chain(&protected) {
        if from.contains(name) || fields[3].split(|b| *b == b',').any(|m| from.contains(&m)) {
            let members = |rows: &Rows<'_>| {
                rows.get(name).map(|row| {
                    row[3]
                        .split(|b| *b == b',')
                        .map(<[u8]>::to_vec)
                        .collect::<BTreeSet<_>>()
                })
            };
            if members(&groups) != members(&protected) {
                return Err("inconsistent product group memberships".into());
            }
        }
    }
    Ok(Accounts {
        passwd,
        group,
        shadow,
        gshadow,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Forward, Reverse};

    fn sample() -> Accounts {
        Accounts {
            passwd: b"# lampos\nroot:x:0:0::/root:/bin/sh\nlampos:x:996:990:lampos:/var/lib/lampos:/usr/sbin/nologin\nlampos-memory:x:995:991::/nonexistent:/bin/false\n\nlampos-other:x:42:42:\xff:/tmp:/bin/sh".to_vec(),
            group: b"lampos:x:990:lampos-memory\nlampos-memory:x:991:\naudio:x:29:lampos-other,lampos\n".to_vec(),
            shadow: b"lampos:!$6$lampos:21100:0:99999:7:::\nlampos-memory:*:21100::::::\n".to_vec(),
            gshadow: b"lampos:!::lampos-memory\nlampos-memory:!::\naudio:!:lampos:lampos,lampos-other\n".to_vec(),
        }
    }

    #[test]
    fn forward_and_reverse_change_identity_fields_only() {
        let old = sample();
        let new = remap(&old, Forward).unwrap();
        assert!(new.passwd == b"# lampos\nroot:x:0:0::/root:/bin/sh\npai:x:996:990:lampos:/var/lib/lampos:/usr/sbin/nologin\npai-memory:x:995:991::/nonexistent:/bin/false\n\nlampos-other:x:42:42:\xff:/tmp:/bin/sh");
        assert!(
            new.group == b"pai:x:990:pai-memory\npai-memory:x:991:\naudio:x:29:lampos-other,pai\n"
        );
        assert!(new.shadow == b"pai:!$6$lampos:21100:0:99999:7:::\npai-memory:*:21100::::::\n");
        assert!(
            new.gshadow == b"pai:!::pai-memory\npai-memory:!::\naudio:!:pai:pai,lampos-other\n"
        );
        assert!(remap(&new, Forward).is_err());
        assert!(remap(&new, Reverse).unwrap() == old);
    }

    #[test]
    fn destination_collisions_in_any_file_or_member_list_are_refused() {
        for edit in [
            (|a: &mut Accounts| a.passwd.extend_from_slice(b"\npai:x:65:65::/:/bin/sh"))
                as fn(&mut Accounts),
            |a| a.group.extend_from_slice(b"pai-memory:x:100:\n"),
            |a| a.gshadow.extend_from_slice(b"pai:!::\n"),
            |a| a.shadow.extend_from_slice(b"pai:!:::::::\n"),
            |a| a.group.extend_from_slice(b"sudo:x:27:pai-memory\n"),
            |a| a.gshadow.extend_from_slice(b"sudo:!:pai:\n"),
            |a| a.gshadow.extend_from_slice(b"sudo:!::pai\n"),
        ] {
            let mut input = sample();
            edit(&mut input);
            assert!(remap(&input, Forward).is_err());
        }
        let mut new = remap(&sample(), Forward).unwrap();
        new.group.extend_from_slice(b"sudo:x:27:lampos\n");
        assert!(remap(&new, Reverse).is_err());
    }

    #[test]
    fn incomplete_ambiguous_or_unsafe_records_cannot_produce_a_plan() {
        for edit in [
            (|a: &mut Accounts| a.shadow.clear()) as fn(&mut Accounts),
            |a| a.group.extend_from_slice(b"lampos:x:25:\n"),
            |a| a.group.extend_from_slice(b"other:x:0990:\n"),
            |a| a.passwd.extend_from_slice(b"\nother:x:0995:55::/:/bin/sh"),
            |a| a.group.extend_from_slice(b"extra:x:25:lampos,lampos\n"),
            |a| a.group.extend_from_slice(b"extra:x:25:lampos\n"),
            |a| a.gshadow.extend_from_slice(b"+:!::\n"),
            |a| a.shadow.extend_from_slice(b"private-secret\n"),
            |a| a.shadow[7] = b'$',
            |a| {
                a.passwd =
                    b"lampos:x:0:990::/:/bin/false\nlampos-memory:x:995:991::/:/bin/false".to_vec()
            },
            |a| {
                a.passwd =
                    b"lampos:x:996:990::/:/bin/sh\nlampos-memory:x:995:991::/:/bin/false".to_vec()
            },
            |a| {
                a.passwd = b"lampos:x:996:991::/:/bin/false\nlampos-memory:x:995:991::/:/bin/false"
                    .to_vec()
            },
        ] {
            let mut input = sample();
            edit(&mut input);
            let Err(reason) = remap(&input, Forward) else {
                panic!("unexpected plan")
            };
            assert!(!reason.contains("private-secret") && !reason.contains("lampos"));
        }
    }
}
