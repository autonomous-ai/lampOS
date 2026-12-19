//! Who is asking, from the kernel, never from the caller's word: the lamp
//! programming protocol's phase 0 (Nine's design on #3504, 27 Oct, §6).
//! Today any process in group `lampos` may claim any sender and priority on
//! the parts' sockets; a part that reads its caller here can name the unit
//! that asked and hold it to that unit's own priority.
//!
//! - A stream socket's peer is read once with `SO_PEERCRED`
//!   ([`of_stream`]): `say.sock`, the actions part's `call.sock`. On macOS
//!   the same call reads `getpeereid` (the uid) and `LOCAL_PEERPID` (the
//!   pid), so the virtual lamp's body knows who holds its lease door; it
//!   names no unit there.
//! - A datagram socket is told to pass credentials ([`pass_credentials`],
//!   `SO_PASSCRED`) and each datagram is received with its sender's
//!   ([`recv_with_caller`], `SCM_CREDENTIALS`): `mood.sock`, `gaze.sock`,
//!   and a bus subscriber that takes its topic from named writers only
//!   (`Bus::subscribe_from`, bound so from before its bind), since the bus
//!   is a socket per subscriber with no process in the middle
//!   (`docs/bus.md`, "Writers checked"). It lives in the bus for that, and
//!   `pai_ipc::caller` is this same module.
//! - The unit is the system service the pid's cgroup names ([`unit_of`]):
//!   only one under `/system.slice/` or `/pai.slice/` (or `/lampos.slice/`,
//!   where lamp-update keeps running on a moved lamp until Names goal 6),
//!   as `pai-skills`' manage helper anchors its paths
//!   (`crates/skills/src/package.rs`), so a
//!   login user's own `systemd-run --user --unit=pai-voice` names none. A
//!   part holding a unit to its priority checks the uid too: a known name
//!   with another unit's uid is unknown.
//! - A sender may attach credentials of its own, but the kernel refuses any
//!   pid but its own unless it is privileged. Root may attach any pid; root
//!   is trusted anyway.
//!
//! Best effort: the unit is read from `/proc/<pid>/cgroup` when the message
//! is received, not when it was sent, so a sender that has already exited
//! names no unit, and in the rare case its pid was reused, another's. A
//! stream's credentials are its connector's, even if the socket was since
//! passed on. `SO_PEERPIDFD` / `SCM_PIDFD` would close both, if needed. A
//! sender in a pid namespace the receiver can't see would come as pid 0; no
//! lamp unit runs in one.
//!
//! Linux and, for a stream's peer only, macOS: elsewhere, and for a
//! datagram's sender on macOS, no caller is known ([`Caller`] is `None`),
//! and a part treats an unknown caller as the least it trusts.
use std::io;
use std::os::unix::net::{UnixDatagram, UnixStream};

/// A caller as the kernel names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub pid: u32,
    pub uid: u32,
    /// The system service its cgroup names (`pai-skills.service`), if its
    /// pid could still be read and it is in one ([`unit_of`]).
    pub unit: Option<String>,
}

/// The system service named by `/proc/<pid>/cgroup`'s text, on the unified
/// hierarchy's line (`0::…`) or systemd's own on a hybrid one
/// (`…:name=systemd:…`): the first part after `/system.slice/`,
/// `/pai.slice/` or `/lampos.slice/` and its sub-slices, if it ends in
/// `.service`. `/lampos.slice/` is the old name: lamp-update keeps it on a
/// moved lamp (the PM's ruling, #9961 c7847882344), and pai-tasks reads
/// lamp-update's unit to answer it the lamp's agent (#8105). A process
/// in a service's own sub-cgroup is that service's, whatever the sub-cgroup
/// is named; anything under `user.slice` or another slice names none.
pub fn unit_of(cgroup: &str) -> Option<String> {
    cgroup.lines().find_map(|line| {
        let mut fields = line.splitn(3, ':');
        let (Some(_), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return None;
        };
        if !(controllers.is_empty() || controllers == "name=systemd") {
            return None;
        }
        let mut parts = path.split('/');
        if parts.next() != Some("")
            || !matches!(
                parts.next(),
                Some("system.slice" | "pai.slice" | "lampos.slice")
            )
        {
            return None;
        }
        parts
            .find(|part| !part.ends_with(".slice"))
            .filter(|part| part.ends_with(".service") && part.len() > ".service".len())
            .map(str::to_owned)
    })
}

/// Whether the kernel named `caller` as the system service `unit` run as
/// `uid`: both, never one alone (another unit as the same user, or a login
/// user's own unit of that name, is not it). No caller (off Linux, or its
/// pid gone) or no uid known is never it.
pub fn is_unit_as(caller: Option<&Caller>, uid: Option<u32>, unit: &str) -> bool {
    caller.is_some_and(|caller| {
        uid.is_some_and(|uid| caller.uid == uid) && caller.unit.as_deref() == Some(unit)
    })
}

/// The uid of the user `name` in `passwd`'s text (`/etc/passwd`'s form),
/// for a part that holds a unit to the user it runs as (`lampos`).
pub fn uid_in_passwd(passwd: &str, name: &str) -> Option<u32> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next() == Some(name))
            .then(|| fields.nth(1)?.parse().ok())
            .flatten()
    })
}

/// [`uid_in_passwd`] of `/etc/passwd`, read now; `None` if it can't be.
pub fn uid_named(name: &str) -> Option<u32> {
    uid_in_passwd(&std::fs::read_to_string("/etc/passwd").ok()?, name)
}

/// Whether `/proc/<pid>/cgroup`'s text puts the process in a login
/// session, and nothing else: its unified line (`0::…`), or systemd's on a
/// hybrid hierarchy (`…:name=systemd:…`), is exactly
/// `/user.slice/user-N.slice/session-M.scope`, as `pam_systemd` places an
/// ssh login and what it runs (`sudo` included). A system unit, a scope
/// under `system.slice` (`systemd-run --scope`, `docker-*.scope`),
/// `init.scope`, a user's own manager (`user@N.service`) and anything under
/// a session scope are not one (#10557).
pub fn login_session(cgroup: &str) -> bool {
    let numbered = |part: &str, before: &str, after: &str| {
        part.strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
            .is_some_and(|middle| !middle.is_empty() && middle.bytes().all(|b| b.is_ascii_digit()))
    };
    cgroup
        .lines()
        .find_map(|line| {
            let mut fields = line.splitn(3, ':');
            let (Some(_), Some(controllers), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return None;
            };
            (controllers.is_empty() || controllers == "name=systemd").then_some(path)
        })
        .is_some_and(|path| {
            let parts: Vec<&str> = path.split('/').collect();
            matches!(
                parts.as_slice(),
                ["", "user.slice", user, session]
                    if numbered(user, "user-", ".slice")
                        && session
                            .strip_prefix("session-")
                            .and_then(|rest| rest.strip_suffix(".scope"))
                            .is_some_and(|id| {
                                !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())
                            })
            )
        })
}

/// Whether `caller` is root in no system service whose cgroup, read now, is
/// a login session's ([`login_session`]): a person's own root shell on the
/// lamp (`sudo` over ssh). A cgroup that can't be read (the caller already
/// gone, off Linux) is no evidence, and so not one.
pub fn in_login_session(caller: &Caller) -> bool {
    caller.uid == 0
        && caller.unit.is_none()
        && cgroup_of(caller.pid).is_some_and(|cgroup| login_session(&cgroup))
}

/// `/proc/<pid>/cgroup`'s text, if it can be read (Linux only).
fn cgroup_of(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        (pid != 0)
            .then(|| std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok())
            .flatten()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// The caller `pid` and `uid` name, its unit read now.
#[cfg(target_os = "linux")]
pub(crate) fn named(pid: u32, uid: u32) -> Caller {
    let unit = std::fs::read_to_string(format!("/proc/{pid}/cgroup"))
        .ok()
        .and_then(|text| unit_of(&text));
    Caller { pid, uid, unit }
}

/// The caller a macOS stream's peer is, from what `getpeereid` and
/// `LOCAL_PEERPID` gave: none without a uid (the uid is what a part holds
/// a caller to), and pid 0 when the pid alone could not be read. macOS has
/// no cgroups, so no unit.
#[cfg(any(target_os = "macos", test))]
fn peer_caller(uid: Option<u32>, pid: Option<i32>) -> Option<Caller> {
    Some(Caller {
        pid: pid
            .and_then(|pid| u32::try_from(pid).ok())
            .unwrap_or_default(),
        uid: uid?,
        unit: None,
    })
}

/// The peer of a connected stream socket on macOS: its uid by
/// `getpeereid` (the effective uid it connected with) and its pid by
/// `LOCAL_PEERPID`. The only unsafe calls here: neither the standard
/// library nor rustix wraps them on macOS (`UnixStream::peer_cred` is
/// unstable), and each only reads into a variable it is given.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn of_stream_macos(stream: &UnixStream) -> Option<Caller> {
    use std::os::fd::AsRawFd;
    let fd = stream.as_raw_fd();
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: `fd` is a socket `stream` keeps open for the call, and `uid`
    // and `gid` are valid, exclusively borrowed integers it fills in.
    let named = unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } == 0;
    let mut pid: libc::pid_t = 0;
    let mut length = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: `fd` as above; `pid` is a valid, exclusively borrowed
    // `pid_t` and `length` is its size, which the call may only lower.
    let read = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &mut length,
        )
    } == 0;
    peer_caller(named.then_some(uid), read.then_some(pid))
}

/// The peer of a connected stream socket, by `SO_PEERCRED` (macOS:
/// `getpeereid` and `LOCAL_PEERPID`).
pub fn of_stream(stream: &UnixStream) -> Option<Caller> {
    #[cfg(target_os = "linux")]
    {
        let peer = rustix::net::sockopt::socket_peercred(stream).ok()?;
        Some(named(
            peer.pid.as_raw_nonzero().get() as u32,
            peer.uid.as_raw(),
        ))
    }
    #[cfg(target_os = "macos")]
    {
        of_stream_macos(stream)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = stream;
        None
    }
}

/// Have the kernel attach each sender's credentials to the datagrams
/// `socket` receives (`SO_PASSCRED`), for [`recv_with_caller`].
pub fn pass_credentials(socket: &UnixDatagram) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        rustix::net::sockopt::set_socket_passcred(socket, true)?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = socket;
    Ok(())
}

/// A datagram socket bound at `path` that passes credentials
/// ([`pass_credentials`]) from before its bind, so no datagram is ever
/// queued on it without its sender's: one queued before `SO_PASSCRED` is set
/// would come with pid 0 and uid 0, which name no sender and must never be
/// read as root. The path must be free (a stale socket removed first).
pub fn bind_passing_credentials(path: &std::path::Path) -> io::Result<UnixDatagram> {
    let socket = UnixDatagram::unbound()?;
    pass_credentials(&socket)?;
    rustix::net::bind(&socket, &rustix::net::SocketAddrUnix::new(path)?)?;
    Ok(socket)
}

/// Receive one datagram into `buffer`: its length, and its sender as the
/// kernel named it, if `socket` passes credentials ([`pass_credentials`]).
/// A datagram longer than `buffer` is consumed and refused
/// (`InvalidData`), never handed on half read; one whose credentials were
/// cut off comes with no caller.
pub fn recv_with_caller(
    socket: &UnixDatagram,
    buffer: &mut [u8],
) -> io::Result<(usize, Option<Caller>)> {
    #[cfg(target_os = "linux")]
    {
        use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags};
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        use rustix::net::ReturnFlags;
        let received = rustix::net::recvmsg(
            socket,
            &mut [io::IoSliceMut::new(buffer)],
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        )?;
        if received.flags.contains(ReturnFlags::TRUNC) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("a datagram longer than {} bytes", buffer.len()),
            ));
        }
        if received.flags.contains(ReturnFlags::CTRUNC) {
            return Ok((received.bytes, None));
        }
        let caller = control.drain().find_map(|message| match message {
            RecvAncillaryMessage::ScmCredentials(sender) => Some(named(
                sender.pid.as_raw_nonzero().get() as u32,
                sender.uid.as_raw(),
            )),
            _ => None,
        });
        Ok((received.bytes, caller))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok((socket.recv(buffer)?, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #10557: a login session's scope alone, on either hierarchy's line.
    #[test]
    fn a_login_session_is_a_session_scope_and_nothing_else() {
        for (cgroup, session) in [
            ("0::/user.slice/user-0.slice/session-12.scope\n", true),
            (
                "1:name=systemd:/user.slice/user-1000.slice/session-c3.scope\n",
                true,
            ),
            ("0::/system.slice/pai-voice.service\n", false),
            (
                "0::/user.slice/user-0.slice/user@0.service/app.slice\n",
                false,
            ),
            ("0::/user.slice/user-0.slice/session-12.scope/sub\n", false),
            ("0::/system.slice/run-u5.scope\n", false),
            ("0::/init.scope\n", false),
            ("", false),
        ] {
            assert_eq!(login_session(cgroup), session, "{cgroup}");
        }
        // No unit and root, but no cgroup to read: no evidence.
        assert!(!in_login_session(&Caller {
            pid: 0,
            uid: 0,
            unit: None
        }));
    }

    /// A unit and its user, both, from the kernel's naming only.
    #[test]
    fn a_unit_as_its_user_is_both_never_one_alone() {
        let caller = |uid, unit: Option<&str>| Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        };
        let seen = Some("pai-seen.service");
        assert!(is_unit_as(
            Some(&caller(990, seen)),
            Some(990),
            "pai-seen.service"
        ));
        assert!(!is_unit_as(
            Some(&caller(990, Some("pai-skills.service"))),
            Some(990),
            "pai-seen.service"
        ));
        assert!(!is_unit_as(
            Some(&caller(1000, seen)),
            Some(990),
            "pai-seen.service"
        ));
        assert!(!is_unit_as(
            Some(&caller(990, None)),
            Some(990),
            "pai-seen.service"
        ));
        assert!(!is_unit_as(
            Some(&caller(990, seen)),
            None,
            "pai-seen.service"
        ));
        assert!(!is_unit_as(None, Some(990), "pai-seen.service"));
    }

    /// The unit from either hierarchy's line, a service's own sub-cgroup
    /// included; none outside a service.
    #[test]
    fn the_unit_is_the_service_the_cgroup_names() {
        assert_eq!(
            unit_of("0::/pai.slice/pai-parts.slice/pai-skills.service\n").as_deref(),
            Some("pai-skills.service")
        );
        assert_eq!(
            unit_of("12:cpu:/x\n1:name=systemd:/system.slice/pai-voice.service\n").as_deref(),
            Some("pai-voice.service")
        );
        assert_eq!(
            unit_of("0::/system.slice/pai-voice.service/worker\n").as_deref(),
            Some("pai-voice.service"),
            "a service's own sub-cgroup is the service's"
        );
        assert_eq!(
            unit_of("0::/user.slice/user-1000.slice/session-3.scope\n"),
            None
        );
        assert_eq!(
            unit_of("12:cpu:/system.slice/pai-voice.service\n"),
            None,
            "not systemd's line"
        );
        assert_eq!(unit_of(""), None);
    }

    /// lamp-update on a moved lamp keeps its old slice until Names goal 6
    /// (fifth on #9961 c7860739930: Finn 22301, Alex 22385): it is still
    /// named, so pai-tasks answers it the lamp's agent.
    #[test]
    fn lamp_update_in_its_kept_old_slice_is_still_named() {
        assert_eq!(
            unit_of("0::/lampos.slice/lampos-parts.slice/lamp-update.service\n").as_deref(),
            Some("lamp-update.service")
        );
        assert_eq!(
            unit_of("0::/lampos.slice/lamp-update-harness.service\n").as_deref(),
            Some("lamp-update-harness.service")
        );
        assert_eq!(unit_of("0::/lampos.slice/\n"), None);
    }

    /// Only a system service names a unit: a login user's own
    /// `systemd-run --user --unit=pai-voice`, or a `*.service` sub-cgroup a
    /// delegated unit made under itself, is not the part it is named after.
    #[test]
    fn a_user_or_delegated_unit_is_not_a_lamp_part() {
        assert_eq!(
            unit_of(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/pai-voice.service\n"
            ),
            None,
            "a login user's own unit"
        );
        assert_eq!(
            unit_of(
                "1:name=systemd:/user.slice/user-1000.slice/user@1000.service/pai-cloud.service\n"
            ),
            None
        );
        assert_eq!(
            unit_of("0::/system.slice/pai-skills.service/x.service\n").as_deref(),
            Some("pai-skills.service"),
            "the first service, not one made under it"
        );
        assert_eq!(
            unit_of("0::/system.slice/docker.service/pai-voice.service\n").as_deref(),
            Some("docker.service")
        );
        assert_eq!(
            unit_of("0::/pai.slice/pai-parts.slice/pai-cloud.service/a.slice/b.service\n")
                .as_deref(),
            Some("pai-cloud.service")
        );
        assert_eq!(
            unit_of("0::/machine.slice/pai-voice.service\n"),
            None,
            "only the system, pai and lampos slices"
        );
        assert_eq!(unit_of("0::/pai.slice/\n"), None);
        assert_eq!(unit_of("0::/system.slice/.service\n"), None);
    }

    #[test]
    fn a_users_uid_is_read_from_passwd() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\npai:x:990:990::/nonexistent:/usr/sbin/nologin\npaix:x:7:7::/:/bin/false\nbad:x:nan:1::/:/bin/false\n";
        assert_eq!(uid_in_passwd(passwd, "pai"), Some(990));
        assert_eq!(uid_in_passwd(passwd, "root"), Some(0));
        assert_eq!(uid_in_passwd(passwd, "pa"), None);
        assert_eq!(uid_in_passwd(passwd, "bad"), None);
        assert_eq!(uid_in_passwd("", "pai"), None);
    }

    #[cfg(target_os = "linux")]
    fn me() -> (u32, u32) {
        (std::process::id(), rustix::process::getuid().as_raw())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_stream_peer_is_read_from_the_kernel() {
        let (one, other) = UnixStream::pair().unwrap();
        let caller = of_stream(&one).expect("a connected peer");
        assert_eq!((caller.pid, caller.uid), me());
        let mine = std::fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|text| unit_of(&text));
        assert_eq!(caller.unit, mine);
        drop(other);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_datagram_comes_with_its_sender_only_when_credentials_are_passed() {
        let directory =
            std::env::temp_dir().join(format!("lamp-ipc-caller-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("in.sock");
        let receiver = UnixDatagram::bind(&path).unwrap();
        let sender = UnixDatagram::unbound().unwrap();
        let mut buffer = [0u8; 64];
        // Without SO_PASSCRED the kernel names nobody.
        sender.send_to(b"plain", &path).unwrap();
        let (length, caller) = recv_with_caller(&receiver, &mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"plain");
        assert_eq!(caller, None);
        // With it, every datagram says who sent it.
        pass_credentials(&receiver).unwrap();
        sender.send_to(b"{\"gesture\":\"nod\"}", &path).unwrap();
        let (length, caller) = recv_with_caller(&receiver, &mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"{\"gesture\":\"nod\"}");
        let caller = caller.expect("the sender, from the kernel");
        assert_eq!((caller.pid, caller.uid), me());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A socket bound passing credentials names the sender of its very first
    /// datagram, and only that sender.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_socket_bound_passing_credentials_names_its_first_sender() {
        let directory = std::env::temp_dir().join(format!("lamp-ipc-bound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("in.sock");
        let receiver = bind_passing_credentials(&path).unwrap();
        assert!(
            bind_passing_credentials(&path).is_err(),
            "the path is taken"
        );
        UnixDatagram::unbound()
            .unwrap()
            .send_to(br#"{"camera":true}"#, &path)
            .unwrap();
        let mut buffer = [0u8; 64];
        let (length, caller) = recv_with_caller(&receiver, &mut buffer).unwrap();
        assert_eq!(&buffer[..length], br#"{"camera":true}"#);
        let caller = caller.expect("the first datagram's sender, from the kernel");
        assert_eq!((caller.pid, caller.uid), me());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A datagram longer than the buffer is refused, not half read.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_datagram_too_long_for_the_buffer_is_refused() {
        let (one, other) = UnixDatagram::pair().unwrap();
        pass_credentials(&other).unwrap();
        one.send(b"{\"gesture\":\"nod\"}").unwrap();
        let mut buffer = [0u8; 4];
        let refused = recv_with_caller(&other, &mut buffer).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        // The next one, short enough, reads whole.
        one.send(b"ok").unwrap();
        let (length, caller) = recv_with_caller(&other, &mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"ok");
        assert!(caller.is_some());
    }

    /// A sender can't claim another pid: the kernel refuses credentials
    /// not its own to an unprivileged sender.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_sender_cannot_claim_another_pid() {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, UCred};
        if rustix::process::geteuid().is_root() {
            return; // root may send any pid: nothing to show.
        }
        let (one, other) = UnixDatagram::pair().unwrap();
        pass_credentials(&other).unwrap();
        let forged = UCred {
            pid: rustix::process::Pid::from_raw(1).unwrap(),
            uid: rustix::process::getuid(),
            gid: rustix::process::getgid(),
        };
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        assert!(control.push(SendAncillaryMessage::ScmCredentials(forged)));
        let sent = rustix::net::sendmsg(
            &one,
            &[std::io::IoSlice::new(b"x")],
            &mut control,
            SendFlags::empty(),
        );
        assert!(sent.is_err(), "the kernel let a forged pid through");
    }

    /// macOS names a stream's peer by uid and pid; the uid is what a part
    /// holds a caller to, so none without it, and pid 0 when only the pid
    /// failed. No unit off Linux. (The logic, run on any host.)
    #[test]
    fn a_macos_peer_is_its_uid_and_pid_and_names_no_unit() {
        assert_eq!(
            peer_caller(Some(501), Some(4242)),
            Some(Caller {
                pid: 4242,
                uid: 501,
                unit: None
            })
        );
        assert_eq!(
            peer_caller(Some(501), None).map(|caller| (caller.uid, caller.pid)),
            Some((501, 0)),
            "the pid alone unread: still the uid"
        );
        assert_eq!(
            peer_caller(Some(0), Some(-1)).map(|caller| (caller.uid, caller.pid)),
            Some((0, 0)),
            "a pid that is not one: 0"
        );
        assert_eq!(peer_caller(None, Some(4242)), None, "no uid, no caller");
        assert_eq!(peer_caller(None, None), None);
    }

    /// On macOS a connected stream's peer is this process: its uid and pid,
    /// no unit. (macOS only; not run on Linux.)
    #[cfg(target_os = "macos")]
    #[test]
    fn a_stream_peer_on_macos_is_this_process() {
        let folder = std::env::temp_dir().join(format!("lamp-ipc-peer-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("peer.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let _client = UnixStream::connect(&socket).unwrap();
        let (accepted, _) = listener.accept().unwrap();
        let caller = of_stream(&accepted).expect("the peer's credentials");
        assert_eq!(caller.uid, rustix::process::getuid().as_raw());
        assert_eq!(caller.pid, std::process::id());
        assert_eq!(caller.unit, None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
