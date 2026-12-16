//! CSI capture for lamp-eyes. One child and pipe per permitted capture.
//! The child has no preview, files or network sink. A lost stream fails
//! back to the owner's normal close and permission-checked reopen.
use crate::{
    CaptureConfig, CaptureId, FRAME_SILENCE_DEADLINE_US, NegotiatedMode, OperationBudget,
    PixelFormat, PortError, PortFrame, PortIo, SourceId, jpeg::mjpeg_size,
};
use pai_ipc::monotonic_us;
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

fn io_error(error: io::Error) -> PortError {
    PortError::Io(error.raw_os_error().unwrap_or(-1))
}

fn check(budget: OperationBudget) -> Result<(), PortError> {
    if monotonic_us() >= budget.deadline.as_micros() {
        return Err(PortError::DeadlineExceeded);
    }
    Ok(())
}

fn camera(config: CaptureConfig) -> Command {
    let mut command = Command::new("/usr/bin/rpicam-vid");
    command
        .args(["--codec", "mjpeg", "--width"])
        .arg(config.width.to_string())
        .arg("--height")
        .arg(config.height.to_string())
        .args(["--framerate", "15", "-t", "0", "--nopreview", "-o", "-"]);
    command
}

// Keep the previous byte across reads, including while skipping noise or
// an oversized JPEG. A new SOI always supersedes a truncated picture.
struct Splitter {
    bytes: Vec<u8>,
    limit: usize,
    ff: bool,
}
impl Splitter {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit),
            limit,
            ff: false,
        }
    }

    fn push(&mut self, byte: u8) -> bool {
        let marker = self.ff;
        self.ff = byte == 0xff;
        if marker && byte == 0xd8 {
            self.bytes.clear();
            self.bytes.extend_from_slice(&[0xff, 0xd8]);
        } else if self.bytes.len() == self.limit {
            self.bytes.clear();
        } else if !self.bytes.is_empty() {
            self.bytes.push(byte);
            return marker && byte == 0xd9;
        }
        false
    }
}

struct Stream {
    child: Option<Child>,
    capture: CaptureId,
    config: CaptureConfig,
    sequence: u32,
    last_frame: u64,
    jpeg: Splitter,
    chunk: Vec<u8>,
    unread: std::ops::Range<usize>,
}

impl Stream {
    // One nonblocking read at most. Preserve bytes following an EOI for
    // the next call. Never touch the owner's last frame on a partial read.
    fn next(&mut self, budget: OperationBudget) -> Result<bool, PortError> {
        check(budget)?;
        if self.last_frame != 0
            && monotonic_us().saturating_sub(self.last_frame) >= FRAME_SILENCE_DEADLINE_US
        {
            return Err(PortError::Disconnected);
        }
        if self.unread.is_empty() {
            let pipe = self
                .child
                .as_mut()
                .and_then(|child| child.stdout.as_mut())
                .ok_or(PortError::Disconnected)?;
            match pipe.read(&mut self.chunk) {
                Ok(0) => return Err(PortError::Disconnected),
                Ok(n) => self.unread = 0..n,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    return Ok(false);
                }
                Err(e) => return Err(io_error(e)),
            }
        }
        for i in self.unread.by_ref() {
            if self.jpeg.push(self.chunk[i]) {
                check(budget)?;
                if mjpeg_size(&self.jpeg.bytes) == Some((self.config.width, self.config.height)) {
                    self.last_frame = monotonic_us();
                    self.sequence = self.sequence.wrapping_add(1);
                    return Ok(true);
                }
                self.jpeg.bytes.clear();
            }
        }
        check(budget)?;
        Ok(false)
    }

    fn close(&mut self, deadline: u64) -> Result<(), PortError> {
        let Some(mut child) = self.child.take() else {
            return Ok(());
        };
        drop(child.stdout.take());
        let killed = child.kill();
        loop {
            if child.try_wait().map_err(io_error)?.is_some() {
                return Ok(());
            }
            if killed.is_err() || monotonic_us() >= deadline {
                // Never let a stuck driver hold up the permission loop. Only
                // the process handle survives, with no pipe or picture data.
                thread::Builder::new()
                    .spawn(move || {
                        let _ = child.wait();
                    })
                    .map_err(io_error)?;
                killed.map_err(io_error)?;
                return Err(PortError::DeadlineExceeded);
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Also cover a failed start or an owner exiting without stop.
        let _ = self.close(0);
    }
}

pub struct RpicamPort {
    source: SourceId,
    stream: Option<Stream>,
    last: Option<CaptureId>,
    #[cfg(test)]
    replay: Option<Command>,
}

impl RpicamPort {
    pub fn new(source: SourceId) -> Self {
        Self {
            source,
            stream: None,
            last: None,
            #[cfg(test)]
            replay: None,
        }
    }
}

impl PortIo for RpicamPort {
    fn start(
        &mut self,
        config: CaptureConfig,
        capture: CaptureId,
        budget: OperationBudget,
    ) -> Result<NegotiatedMode, PortError> {
        if self.stream.is_some()
            || config.source != self.source
            || config.validate().is_err()
            || self
                .last
                .is_some_and(|old| old.worker != capture.worker || old.epoch >= capture.epoch)
        {
            return Err(PortError::InvalidData);
        }
        // The raw pipe supplies no negotiated rate or exposure timestamp.
        if config.interval.is_some() {
            return Err(PortError::Unsupported);
        }
        let budget = OperationBudget {
            deadline: budget.deadline.min(
                budget
                    .started_at
                    .checked_add(crate::FIRST_FRAME_DEADLINE_US)
                    .unwrap_or(budget.started_at),
            ),
            ..budget
        };
        check(budget)?;
        self.last = Some(capture);
        #[cfg(test)]
        let mut command = self.replay.take().unwrap_or_else(|| camera(config));
        #[cfg(not(test))]
        let mut command = camera(config);
        let mut stream = Stream {
            config,
            capture,
            sequence: 0,
            last_frame: 0,
            jpeg: Splitter::new(config.max_frame_bytes),
            chunk: vec![0; 64 * 1024],
            unread: 0..0,
            child: Some(
                command
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(io_error)?,
            ),
        };
        let pipe = stream
            .child
            .as_ref()
            .and_then(|child| child.stdout.as_ref())
            .ok_or(PortError::Disconnected)?;
        let flags = fcntl_getfl(pipe).map_err(|e| io_error(e.into()))?;
        fcntl_setfl(pipe, flags | OFlags::NONBLOCK).map_err(|e| io_error(e.into()))?;
        // Verify the actual SOF before reporting an open. Discard this
        // probe picture; eyes rechecks permission after start returns.
        while !stream.next(budget)? {
            thread::sleep(Duration::from_millis(1));
        }
        stream.jpeg.bytes.clear();
        self.stream = Some(stream);
        Ok(NegotiatedMode {
            source: self.source,
            format: PixelFormat::MJPG,
            width: config.width,
            height: config.height,
            interval: None,
            size_image: config.max_frame_bytes,
            buffers: 2,
        })
    }

    fn try_frame(
        &mut self,
        destination: &mut [u8],
        budget: OperationBudget,
    ) -> Result<Option<PortFrame>, PortError> {
        let stream = self.stream.as_mut().ok_or(PortError::Disconnected)?;
        if !stream.next(budget)? {
            return Ok(None);
        }
        let bytes_used = stream.jpeg.bytes.len();
        let target = destination
            .get_mut(..bytes_used)
            .ok_or(PortError::InvalidData)?;
        target.copy_from_slice(&stream.jpeg.bytes);
        stream.jpeg.bytes.clear();
        check(budget)?;
        Ok(Some(PortFrame {
            capture: stream.capture,
            source: self.source,
            bytes_used,
            driver_sequence: stream.sequence,
            timestamp: None,
        }))
    }

    fn stop(&mut self, budget: OperationBudget) -> Result<(), PortError> {
        if let Some(mut stream) = self.stream.take() {
            stream.close(budget.deadline.as_micros())?;
        }
        check(budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_turn_owner::{BootId, MonoTime};
    use std::{num::NonZeroU64, path::Path};

    fn budget(us: u64) -> OperationBudget {
        let started_at = MonoTime::from_micros(monotonic_us());
        OperationBudget {
            started_at,
            deadline: started_at.checked_add(us).unwrap(),
        }
    }

    fn config() -> CaptureConfig {
        CaptureConfig {
            source: SourceId::new("eyes").unwrap(),
            width: 320,
            height: 240,
            interval: None,
            max_frame_bytes: 128 * 1024,
            buffers: 2,
        }
    }

    fn id(n: u64) -> CaptureId {
        CaptureId {
            worker: BootId::new([1; 16]).unwrap(),
            epoch: NonZeroU64::new(n).unwrap(),
        }
    }

    fn replay(script: &str) -> RpicamPort {
        let mut port = RpicamPort::new(config().source);
        let mut cmd = Command::new("/bin/sh");
        cmd.current_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sdk/python/tests/jpeg"),
        )
        .args(["-c", script]);
        port.replay = Some(cmd);
        port
    }

    #[test]
    fn split_markers_noise_oversize_and_truncated_frames_resynchronize() {
        let mut splitter = Splitter::new(7);
        let mut got = Vec::new();
        for chunk in [
            b"noise\xff".as_slice(),
            b"\xd8abcd\xff\xd9\xff\xd8a\xff",
            b"\xd8b\xff\x00\xff",
            b"\xd9\xff\xd8c\xff\xd9\xff\xd8",
        ] {
            for &byte in chunk {
                if splitter.push(byte) {
                    got.push(splitter.bytes.clone());
                    splitter.bytes.clear();
                }
            }
        }
        assert_eq!(
            got,
            [
                b"\xff\xd8b\xff\x00\xff\xd9".as_slice(),
                b"\xff\xd8c\xff\xd9"
            ]
        );
    }

    #[test]
    fn a_frame_header_without_scan_data_never_establishes_or_renews_a_stream() {
        let header = b"\xff\xd8\xff\xc0\x00\x0b\x08\x02\xd0\x05\x00\x01\x01\x11\x00";
        for bad in [
            b"".as_slice(),
            b"\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00",
            b"\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00\xff\xd0",
            b"\xff\xda\x00\x0a\x01\x01\x00\x00\x3f\x00\x01",
            b"\xff\xe0\xff\xff",
        ] {
            assert_eq!(
                mjpeg_size(&[header.as_slice(), bad, b"\xff\xd9"].concat()),
                None
            );
        }
        // The same SOF-only example at the fixture's own dimensions.
        let mut invalid = header.to_vec();
        invalid[7..11].copy_from_slice(&[0, 240, 1, 64]);
        invalid.extend([0xff, 0xd9]);
        let octal = invalid
            .iter()
            .map(|b| format!("\\{b:03o}"))
            .collect::<String>();
        let junk = format!("printf '{octal}{octal}'");
        let mut port = replay(&junk);
        assert_eq!(
            port.start(config(), id(1), budget(2_000_000)),
            Err(PortError::Disconnected)
        );
        let mut port = replay(&format!(
            "{junk}; cat camera-320x240-420.jpg; {junk}; cat restarts-320x240-420.jpg"
        ));
        port.start(config(), id(1), budget(2_000_000)).unwrap();
        let mut dst = vec![0; config().max_frame_bytes];
        let deadline = budget(2_000_000);
        loop {
            if let Some(frame) = port.try_frame(&mut dst, deadline).unwrap() {
                assert_eq!(frame.driver_sequence, 2);
                assert_eq!(
                    &dst[..frame.bytes_used],
                    include_bytes!("../../../../sdk/python/tests/jpeg/restarts-320x240-420.jpg")
                );
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        port.stop(budget(250_000)).unwrap();
    }

    #[test]
    fn stream_filters_bad_sizes_and_truncation_without_touching_the_previous_frame() {
        // Replay the SDK's synthetic JPEG fixtures through a real OS pipe.
        let mut port = replay(
            "cat camera-320x240-420.jpg tiny-grey-16x16.jpg; head -c 300 camera-320x240-420.jpg; cat restarts-320x240-420.jpg; head -c 300 camera-320x240-420.jpg",
        );
        let mode = port.start(config(), id(1), budget(2_000_000)).unwrap();
        assert_eq!(mode.interval, None);
        let mut dst = vec![0; config().max_frame_bytes];
        let mut count = 0;
        let limit = budget(2_000_000);
        loop {
            match port.try_frame(&mut dst, limit) {
                Ok(None) => thread::sleep(Duration::from_millis(1)),
                Ok(Some(frame)) => {
                    assert_eq!(frame.capture, id(1));
                    assert_eq!(frame.source, config().source);
                    assert_eq!(frame.timestamp, None);
                    assert_eq!(
                        &dst[..frame.bytes_used],
                        include_bytes!(
                            "../../../../sdk/python/tests/jpeg/restarts-320x240-420.jpg"
                        )
                    );
                    count += 1;
                    dst.fill(9);
                }
                Err(PortError::Disconnected) => break,
                Err(e) => panic!("{e:?}"),
            }
        }
        assert_eq!(count, 1);
        assert!(dst.iter().all(|&b| b == 9));
        port.stop(budget(250_000)).unwrap();
        assert_eq!(
            port.start(config(), id(1), budget(2_000_000)),
            Err(PortError::InvalidData)
        );
    }

    #[test]
    fn a_wedged_picture_expires_even_if_the_child_is_alive() {
        let mut port =
            replay("cat camera-320x240-420.jpg; head -c 300 camera-320x240-420.jpg; exec sleep 10");
        port.start(config(), id(1), budget(2_000_000)).unwrap();
        let mut dst = [0; 10];
        assert_eq!(port.try_frame(&mut dst, budget(100_000)), Ok(None));
        port.stream.as_mut().unwrap().last_frame = monotonic_us() - FRAME_SILENCE_DEADLINE_US;
        assert_eq!(
            port.try_frame(&mut dst, budget(100_000)),
            Err(PortError::Disconnected)
        );
        port.stop(budget(250_000)).unwrap();
        assert!(port.stream.is_none());
        assert_eq!(
            port.try_frame(&mut dst, budget(100_000)),
            Err(PortError::Disconnected)
        );
    }

    #[test]
    fn startup_needs_a_complete_matching_frame_before_the_deadline() {
        let mut port = replay("head -c 300 camera-320x240-420.jpg");
        assert_eq!(
            port.start(config(), id(1), budget(2_000_000)),
            Err(PortError::Disconnected)
        );
        let mut port = replay("exec sleep 10");
        assert_eq!(
            port.start(config(), id(1), budget(50_000)),
            Err(PortError::DeadlineExceeded)
        );
        assert!(port.stream.is_none());
    }
}
