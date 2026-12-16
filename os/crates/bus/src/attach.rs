//! Attachments: the bytes of a private call's request or reply that never go
//! inside a message (a frame, a face's crop, a JPEG), sent with its datagram
//! as a sealed memory file (`memfd_create`, `SCM_RIGHTS`; F3 of #10152's
//! plan, `docs/bus.md`, "Attachments").
//!
//! - **No path.** The file has no name in any folder: it lives while a
//!   descriptor to it does, so nothing is left on disk and no folder has to
//!   be hidden from other programs. Only the socket the datagram is sent to
//!   receives the descriptor, and only a private call's directed request or
//!   reply carries one.
//! - **Sealed** (Linux): the sender writes the bytes, then seals the file
//!   against writes, growing and shrinking (`F_SEAL_WRITE`, `F_SEAL_GROW`,
//!   `F_SEAL_SHRINK`, `F_SEAL_SEAL`) before it is sent. A reader takes only a
//!   regular file sealed so, of at most the size it asks for, and reads it
//!   once into its own memory: the sender can change nothing after the send.
//! - **The copies are today's:** one write in and one read out, as a stream
//!   socket's write and read were.
//!
//! Elsewhere (the Mac, for development and tests) an unlinked temporary file
//! stands in, with no seals.
use crate::caller::Caller;
use std::{
    io::{self, IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::UnixDatagram,
    },
};

/// The most bytes one attachment holds: 4 MiB, past the largest input the
/// NPU takes (Light-ASD's second of crops, 1,254,400 bytes).
pub const MOST_BYTES: usize = 4 << 20;

/// A sealed memory file holding `bytes`.
pub fn sealed(bytes: &[u8]) -> io::Result<OwnedFd> {
    if bytes.len() > MOST_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "an attachment of {} bytes is over the bus's {MOST_BYTES}",
                bytes.len()
            ),
        ));
    }
    let fd = memory()?;
    write_all(&fd, bytes)?;
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::SealFlags;
        rustix::fs::fcntl_add_seals(
            &fd,
            SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE | SealFlags::SEAL,
        )?;
    }
    Ok(fd)
}

/// A new memory file, never named in any folder.
#[cfg(target_os = "linux")]
fn memory() -> io::Result<OwnedFd> {
    use rustix::fs::MemfdFlags;
    use std::sync::atomic::{AtomicBool, Ordering};
    // `MFD_NOEXEC_SEAL` (Linux 6.3) keeps the kernel from saying a memory
    // file was made executable; an older kernel refuses the flag, and then
    // a file is made without it, once found, for good.
    static OLD_KERNEL: AtomicBool = AtomicBool::new(false);
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    if !OLD_KERNEL.load(Ordering::Relaxed) {
        match rustix::fs::memfd_create("pai-bus", flags | MemfdFlags::NOEXEC_SEAL) {
            Err(rustix::io::Errno::INVAL) => OLD_KERNEL.store(true, Ordering::Relaxed),
            made => return Ok(made?),
        }
    }
    Ok(rustix::fs::memfd_create("pai-bus", flags)?)
}

/// A new temporary file, unlinked at once: the Mac's stand-in.
#[cfg(not(target_os = "linux"))]
fn memory() -> io::Result<OwnedFd> {
    use rustix::fs::{Mode, OFlags};
    use std::sync::atomic::{AtomicU64, Ordering};
    static MADE: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir();
    for _ in 0..8 {
        let path = dir.join(format!(
            "pai-bus-attach.{}.{}.{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed),
            crate::publish::boot()
        ));
        match rustix::fs::open(
            &path,
            OFlags::CREATE | OFlags::EXCL | OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::from_bits_truncate(0o600),
        ) {
            Ok(fd) => {
                rustix::fs::unlink(&path)?;
                return Ok(fd);
            }
            Err(rustix::io::Errno::EXIST) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for an attachment's file",
    ))
}

fn write_all(fd: &OwnedFd, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        match rustix::io::write(fd, bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(wrote) => bytes = &bytes[wrote..],
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// The bytes of an attachment received: exactly `expected` of them, at most
/// `most`. Anything but a regular file of that size is refused
/// (`InvalidData`), and on Linux anything not sealed against writes,
/// growing and shrinking, so what is read is what was sent.
pub fn read(fd: &OwnedFd, expected: usize, most: usize) -> io::Result<Vec<u8>> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    if expected > most.min(MOST_BYTES) {
        return Err(refused(format!(
            "an attachment of {expected} bytes, past the {} taken",
            most.min(MOST_BYTES)
        )));
    }
    let stat = rustix::fs::fstat(fd)?;
    if rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::RegularFile {
        return Err(refused("an attachment that is not a file".into()));
    }
    if u64::try_from(stat.st_size).ok() != Some(expected as u64) {
        return Err(refused(format!(
            "an attachment of {} bytes, not the {expected} said",
            stat.st_size
        )));
    }
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::SealFlags;
        let needed = SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
        if !rustix::fs::fcntl_get_seals(fd).is_ok_and(|seals| seals.contains(needed)) {
            return Err(refused("an attachment that is not sealed".into()));
        }
    }
    let mut bytes = vec![0u8; expected];
    let mut at = 0;
    while at < expected {
        match rustix::io::pread(fd, &mut bytes[at..], at as u64) {
            Ok(0) => return Err(refused("an attachment shorter than it said".into())),
            Ok(read) => at += read,
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(bytes)
}

/// Sends `bytes` on the connected `socket`, with `attached` if given, in
/// one datagram.
pub(crate) fn send(
    socket: &UnixDatagram,
    bytes: &[u8],
    attached: Option<BorrowedFd<'_>>,
) -> io::Result<usize> {
    let Some(attached) = attached else {
        return socket.send(bytes);
    };
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
    let fds = [attached];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmRights(&fds)) {
        return Err(io::Error::other("no room for an attachment"));
    }
    #[cfg(target_os = "linux")]
    let flags = SendFlags::NOSIGNAL;
    #[cfg(not(target_os = "linux"))]
    let flags = SendFlags::empty();
    Ok(rustix::net::sendmsg(
        socket,
        &[IoSlice::new(bytes)],
        &mut control,
        flags,
    )?)
}

/// One datagram received into `buffer`: its length, its sender as the
/// kernel named it (Linux, on a socket that passes credentials), and the one
/// memory file attached to it, if any. A datagram longer than `buffer` is
/// consumed and refused (`InvalidData`). One whose control data was cut off
/// (credentials, or more than one file) comes with neither: its files are
/// closed, and a part that acts on who sent it drops it.
pub(crate) fn recv(
    socket: &UnixDatagram,
    buffer: &mut [u8],
) -> io::Result<(usize, Option<Caller>, Option<OwnedFd>)> {
    use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags};
    #[cfg(target_os = "linux")]
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1), ScmRights(1))];
    #[cfg(not(target_os = "linux"))]
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    #[cfg(target_os = "linux")]
    let flags = RecvFlags::CMSG_CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    let flags = RecvFlags::empty();
    let received =
        rustix::net::recvmsg(socket, &mut [IoSliceMut::new(buffer)], &mut control, flags)?;
    if received.flags.contains(ReturnFlags::TRUNC) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a datagram longer than {} bytes", buffer.len()),
        ));
    }
    if received.flags.contains(ReturnFlags::CTRUNC) {
        return Ok((received.bytes, None, None));
    }
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut caller = None;
    let mut attached = None;
    let mut files = 0;
    for message in control.drain() {
        match message {
            #[cfg(target_os = "linux")]
            RecvAncillaryMessage::ScmCredentials(sender) => {
                caller = Some(crate::caller::named(
                    sender.pid.as_raw_nonzero().get() as u32,
                    sender.uid.as_raw(),
                ));
            }
            RecvAncillaryMessage::ScmRights(fds) => {
                for fd in fds {
                    files += 1;
                    attached.get_or_insert(fd);
                }
            }
            _ => {}
        }
    }
    if files > 1 {
        return Ok((received.bytes, None, None));
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(fd) = &attached {
        rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC)?;
    }
    Ok((received.bytes, caller, attached))
}

/// `fd` borrowed, for [`send`].
pub(crate) fn borrowed(fd: Option<&OwnedFd>) -> Option<BorrowedFd<'_>> {
    fd.map(AsFd::as_fd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attachment_reads_back_exactly_and_only_at_its_size() {
        let bytes: Vec<u8> = (0..245_760).map(|i| (i % 251) as u8).collect();
        let fd = sealed(&bytes).unwrap();
        assert_eq!(read(&fd, bytes.len(), bytes.len()).unwrap(), bytes);
        // Read twice: the file is read by its offset, never its position.
        assert_eq!(read(&fd, bytes.len(), MOST_BYTES).unwrap(), bytes);
        for (expected, most) in [(bytes.len() - 1, MOST_BYTES), (bytes.len(), 1000)] {
            assert_eq!(
                read(&fd, expected, most).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        assert!(sealed(&vec![0; MOST_BYTES + 1]).is_err());
        let empty = sealed(&[]).unwrap();
        assert_eq!(read(&empty, 0, 0).unwrap(), Vec::<u8>::new());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sealed_attachment_cannot_be_changed_and_an_unsealed_file_is_refused() {
        let fd = sealed(b"frame").unwrap();
        assert!(rustix::io::pwrite(&fd, b"other", 0).is_err());
        assert!(rustix::fs::ftruncate(&fd, 1).is_err());
        let open = rustix::fs::memfd_create("open", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
        write_all(&open, b"frame").unwrap();
        assert_eq!(
            read(&open, 5, 5).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn a_datagram_carries_one_file_and_one_without_carries_none() {
        let (a, b) = UnixDatagram::pair().unwrap();
        let fd = sealed(b"crop").unwrap();
        send(&a, b"ask", borrowed(Some(&fd))).unwrap();
        drop(fd);
        let mut buffer = [0u8; 16];
        let (length, _, attached) = recv(&b, &mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"ask");
        assert_eq!(read(&attached.unwrap(), 4, 4).unwrap(), b"crop");
        send(&a, b"plain", None).unwrap();
        let (length, _, attached) = recv(&b, &mut buffer).unwrap();
        assert_eq!(
            (&buffer[..length], attached.is_none()),
            (&b"plain"[..], true)
        );
    }

    #[test]
    fn two_files_on_one_datagram_are_both_closed_and_neither_taken() {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
        let (a, b) = UnixDatagram::pair().unwrap();
        let (one, two) = (sealed(b"1").unwrap(), sealed(b"2").unwrap());
        let fds = [one.as_fd(), two.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
        rustix::net::sendmsg(&a, &[IoSlice::new(b"x")], &mut control, SendFlags::empty()).unwrap();
        let mut buffer = [0u8; 4];
        let (length, caller, attached) = recv(&b, &mut buffer).unwrap();
        assert_eq!((length, caller, attached.is_none()), (1, None, true));
    }
}
