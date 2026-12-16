//! Historical privacy capture. Nothing returned here grants live permission.
//! The normal subscriber policy is unchanged; this module alone enables retention
//! of expired, correctly typed frames, with explicit provenance and a receipt.
use crate::{Bus, Header, Kind, Message, Now, StampClock, Subscriber};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    time::{Duration, Instant},
};

const ROW_SCHEMA: &str = "lamp-privacy-history-row/1";
const RECEIPT_SCHEMA: &str = "lamp-privacy-history-receipt/1";

/// The recorder's clocks, read at validation rather than publisher time.
#[derive(Clone, Debug, Serialize)]
pub struct Received {
    pub monotonic_us: u64,
    pub unix_ms: u64,
    pub clock_id: Option<String>,
}
impl Received {
    fn new(now: &Now<'_>) -> Self {
        Self {
            monotonic_us: now.monotonic_us,
            unix_ms: now.unix_ms,
            clock_id: now.boot_id.map(str::to_owned),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Metadata {
    received: Received,
    origin: &'static str,
    clock_status: &'static str,
    expired: bool,
}
impl Metadata {
    pub(crate) fn new(header: &Header, now: &Now<'_>, sent: bool, expired: bool) -> Self {
        let clock_status = if now.boot_id.is_none() {
            "reader_unknown"
        } else {
            match header.stamp_clock(now) {
                StampClock::Monotonic => "same_boot",
                StampClock::OtherBoot => "other_boot",
                StampClock::Wall => "unclocked",
            }
        };
        Self {
            received: Received::new(now),
            origin: if sent { "datagram" } else { "latest" },
            clock_status,
            expired,
        }
    }
}

#[derive(Default)]
pub(crate) struct CaptureState {
    pub(crate) raw_datagrams: u64,
    pub(crate) admitted_datagrams: u64,
    pub(crate) latest: u64,
    pub(crate) metadata: Option<Metadata>,
}

#[derive(Default, Clone, Serialize)]
struct Counters {
    raw_datagrams: u64,
    admitted_datagrams: u64,
    received: u64,
    expired: u64,
    wrong_type: u64,
    malformed: u64,
    repeated: u64,
    gaps: u64,
    latest: u64,
    invalid_payload: u64,
    unknown_clock: u64,
    restarts: u64,
    write_errors: u64,
    cap_reached: u64,
}
impl Counters {
    fn update(&mut self, subscriber: &Subscriber) {
        let stats = subscriber.statistics();
        let history = subscriber.capture();
        self.raw_datagrams = history.raw_datagrams;
        self.admitted_datagrams = history.admitted_datagrams;
        self.latest = history.latest;
        self.received = stats.received;
        self.expired = stats.expired;
        self.wrong_type = stats.wrong_type;
        self.malformed = subscriber.malformed();
        self.repeated = subscriber.repeated();
        self.gaps = stats.gaps;
    }
    fn clean(&self) -> bool {
        self.wrong_type == 0
            && self.malformed == 0
            && self.repeated == 0
            && self.gaps == 0
            && self.invalid_payload == 0
            && self.unknown_clock == 0
            && self.restarts == 0
            && self.write_errors == 0
            && self.cap_reached == 0
    }
}

#[derive(Clone, Serialize)]
struct Position {
    source: String,
    boot: String,
    seq: u64,
    at_us: u64,
}
impl From<&Header> for Position {
    fn from(h: &Header) -> Self {
        Self {
            source: h.source.clone(),
            boot: h.boot.clone(),
            seq: h.seq,
            at_us: h.at_us,
        }
    }
}

#[derive(Serialize)]
struct Row<'a> {
    schema: &'static str,
    header: &'a Header,
    payload_b64: String,
    received: &'a Received,
    origin: &'static str,
    clock_status: &'static str,
    expired: bool,
    gap: u64,
    publisher_restarted: bool,
}

#[derive(Serialize)]
struct Receipt<'a> {
    schema: &'static str,
    r#final: bool,
    complete: bool,
    stop_reason: &'static str,
    records_sha256: String,
    bytes: u64,
    rows: u64,
    counters: &'a Counters,
    start: &'a Received,
    end: Received,
    subscriber: &'a str,
    executable_sha256: &'a str,
    process_id: u32,
    ready_at: &'a Option<Received>,
    stop_requested_at: &'a Option<Received>,
    first: &'a Option<Position>,
    last: &'a Option<Position>,
}

// A deliberately strict, metadata-only projection of MicrophonePrivacy v1.
// Unknown fields and arbitrary text are refused before any payload is persisted.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Privacy {
    stamp: Stamp,
    session_id: String,
    controller_boot: String,
    microphone_generation: u64,
    observed_us: u64,
    expires_at_us: u64,
    permitted: bool,
    #[serde(deserialize_with = "required_option")]
    physical_muted: Option<bool>,
    #[serde(default)]
    no_slide: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    clock_id: String,
    at_us: u64,
    sequence: u64,
}
fn required_option<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<bool>, D::Error> {
    Option::<bool>::deserialize(deserializer)
}
fn uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn hex(text: &str, size: usize) -> bool {
    text.len() == size && text.bytes().all(|b| b.is_ascii_hexdigit())
}
fn payload(message: &Message) -> Option<Privacy> {
    let h = &message.header;
    if message.payload.len() > 4096
        || h.topic != "voice/privacy"
        || h.source != "voice"
        || h.kind != Kind::Latest
        || h.enc != "json"
        || h.expires_ms != Some(50)
        || h.type_name.as_deref() != Some("lamp_msgs/MicrophonePrivacy")
    {
        return None;
    }
    let p: Privacy = serde_json::from_slice(&message.payload).ok()?;
    if !uuid(&p.stamp.clock_id)
        || h.clock.as_deref().is_some_and(|clock| !uuid(clock))
        || !hex(&p.session_id, 16)
        || !hex(&p.controller_boot, 32)
        || p.controller_boot.bytes().all(|b| b == b'0')
        || p.microphone_generation == 0
        || p.stamp.sequence == 0
        || p.session_id != h.boot
        || p.stamp.sequence != h.seq
        || p.stamp.at_us != h.at_us
        || p.expires_at_us <= p.stamp.at_us
        || p.expires_at_us - p.stamp.at_us > 50_000
        || (p.permitted
            && p.physical_muted != Some(false)
            && !(p.no_slide && p.physical_muted.is_none()))
        || (p.no_slide && p.physical_muted.is_some())
    {
        return None;
    }
    if p.physical_muted.is_some() || p.no_slide {
        if p.observed_us == 0
            || p.observed_us > p.stamp.at_us
            || p.stamp.at_us - p.observed_us >= 50_000
            || p.expires_at_us.saturating_sub(p.observed_us) > 50_000
        {
            return None;
        }
    } else if p.observed_us != 0 {
        return None;
    }
    Some(p)
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = *chunk.get(1).unwrap_or(&0);
        let c = *chunk.get(2).unwrap_or(&0);
        out.push(DIGITS[(a >> 2) as usize] as char);
        out.push(DIGITS[((a & 3) << 4 | b >> 4) as usize] as char);
        out.push(if chunk.len() > 1 {
            DIGITS[((b & 15) << 2 | c >> 6) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            DIGITS[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn fresh_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}
fn read_regular(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(file)
}
fn hash_file(path: &Path, limit: u64) -> io::Result<(String, u64)> {
    let mut file = read_regular(path)?;
    let mut hash = Sha256::new();
    let mut bytes = 0_u64;
    let mut buffer = [0; 65_536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes = bytes
            .checked_add(n as u64)
            .ok_or_else(|| io::Error::other("hash size overflow"))?;
        if bytes > limit {
            return Err(io::Error::other("hash size bound"));
        }
        hash.update(&buffer[..n]);
    }
    Ok((format!("{:x}", hash.finalize()), bytes))
}
fn atomic_json(path: &Path, value: &impl Serialize, durable: bool) -> io::Result<()> {
    // Receipts are bounded metadata. Assemble their bytes before file I/O so
    // checkpoints do not issue a filesystem write for each JSON fragment.
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    let temp = path.with_extension("tmp");
    let mut file = fresh_file(&temp)?;
    file.write_all(&bytes)?;
    if durable {
        file.sync_all()?;
    }
    drop(file);
    fs::rename(temp, path)?;
    if durable {
        File::open(path.parent().expect("output directory"))?.sync_all()?;
    }
    Ok(())
}

struct Output {
    file: Option<File>,
    hash: Sha256,
    bytes: u64,
    rows: u64,
    first: Option<Position>,
    last: Option<Position>,
    executable_sha256: String,
    ready_at: Option<Received>,
    stop_requested_at: Option<Received>,
}
impl Output {
    fn append(&mut self, line: &[u8], cap: u64) -> io::Result<bool> {
        if self.bytes.saturating_add(line.len() as u64) > cap {
            return Ok(false);
        }
        self.file
            .as_mut()
            .expect("open recorder file")
            .write_all(line)?;
        self.hash.update(line);
        self.bytes += line.len() as u64;
        self.rows += 1;
        Ok(true)
    }
    fn receipt<'a>(
        &'a self,
        counters: &'a Counters,
        start: &'a Received,
        end: Received,
        subscriber: &'a str,
        stop_reason: &'static str,
    ) -> Receipt<'a> {
        let final_record = stop_reason != "running";
        Receipt {
            schema: RECEIPT_SCHEMA,
            r#final: final_record,
            complete: final_record
                && matches!(stop_reason, "duration" | "stop")
                && counters.clean()
                && self.rows > 0
                && self.rows == counters.received
                && counters.raw_datagrams + counters.latest == counters.received,
            stop_reason,
            records_sha256: format!("{:x}", self.hash.clone().finalize()),
            bytes: self.bytes,
            rows: self.rows,
            counters,
            start,
            end,
            subscriber,
            executable_sha256: &self.executable_sha256,
            process_id: std::process::id(),
            ready_at: &self.ready_at,
            stop_requested_at: &self.stop_requested_at,
            first: &self.first,
            last: &self.last,
        }
    }
}

/// Capture only voice/privacy into a new directory. `true` means a clean local
/// final receipt, not proof of any arm's coverage or live privacy permission.
/// `STOP` requests orderly termination; TERM/crash leaves no final receipt.
/// Filesystem calls can exceed deadlines; no realtime scheduling is claimed.
pub fn record(bus: &Bus, directory: &Path, seconds: u64, megabytes: u64) -> io::Result<bool> {
    if !(1..=21_600).contains(&seconds) || !(1..=2_048).contains(&megabytes) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "record-privacy seconds must be 1..21600; max-mb 1..2048",
        ));
    }
    let executable = std::env::current_exe()?;
    let executable_sha256 = hash_file(&executable, 128 * 1_048_576)?.0;
    fs::create_dir(directory)?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    let mut subscriber = Subscriber::privacy_history(bus)?;
    let identity = subscriber.socket_name();
    let start = Received::new(&bus.clocks.now());
    let mut output = Output {
        file: Some(fresh_file(&directory.join("records.jsonl"))?),
        hash: Sha256::new(),
        bytes: 0,
        rows: 0,
        first: None,
        last: None,
        executable_sha256,
        ready_at: None,
        stop_requested_at: None,
    };
    let mut counters = Counters::default();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut checkpoint = Instant::now();
    let mut reason = "duration";
    let mut stop_deadline = None;
    while Instant::now() < deadline {
        if stop_deadline.is_none() {
            match read_regular(&directory.join("STOP")) {
                Ok(file) if file.metadata()?.len() == 0 => {
                    output.stop_requested_at = Some(Received::new(&bus.clocks.now()));
                    stop_deadline = Some(Instant::now() + Duration::from_secs(2));
                }
                Ok(_) => {
                    reason = "invalid_stop";
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => {
                    reason = "stop_io";
                    break;
                }
            }
        }
        if stop_deadline.is_some_and(|until| Instant::now() >= until) {
            reason = "stop_timeout";
            break;
        }
        let message = match subscriber.recv_with_deadline(
            Duration::from_millis(100),
            stop_deadline.map_or(deadline, |until| until.min(deadline)),
        ) {
            Ok(message) => message,
            Err(_) => {
                reason = "receive_error";
                break;
            }
        };
        counters.update(&subscriber);
        if let Some(message) = message {
            let metadata = subscriber
                .capture()
                .metadata
                .as_ref()
                .expect("admitted history metadata");
            let Some(privacy) = payload(&message) else {
                counters.invalid_payload += 1;
                reason = "invalid_payload";
                break;
            };
            if metadata.received.clock_id.as_deref() != Some(privacy.stamp.clock_id.as_str())
                || matches!(metadata.clock_status, "other_boot" | "reader_unknown")
                // Exact capture boundaries use the same kernel clock. The live
                // expiry grace is not permission to future-date a publication.
                || message.header.at_us > metadata.received.monotonic_us
                || output
                    .last
                    .as_ref()
                    .is_some_and(|last| message.header.at_us < last.at_us)
            {
                counters.unknown_clock += 1;
            }
            if message.publisher_restarted
                || output.last.as_ref().is_some_and(|last| {
                    last.source != message.header.source || last.boot != message.header.boot
                })
            {
                counters.restarts += 1;
            }
            let row = Row {
                schema: ROW_SCHEMA,
                header: &message.header,
                payload_b64: base64(&message.payload),
                received: &metadata.received,
                origin: metadata.origin,
                clock_status: metadata.clock_status,
                expired: metadata.expired,
                gap: message.gap,
                publisher_restarted: message.publisher_restarted,
            };
            let mut line = serde_json::to_vec(&row)?;
            line.push(b'\n');
            match output.append(&line, megabytes * 1_048_576) {
                Ok(true) => {}
                Ok(false) => {
                    counters.cap_reached += 1;
                    reason = "cap";
                    break;
                }
                Err(_) => {
                    counters.write_errors += 1;
                    reason = "write_error";
                    break;
                }
            }
            output
                .first
                .get_or_insert_with(|| Position::from(&message.header));
            output.last = Some(Position::from(&message.header));
            if counters.clean() && output.ready_at.is_none() {
                output.ready_at = Some(Received::new(&bus.clocks.now()));
                let ready = output.receipt(
                    &counters,
                    &start,
                    Received::new(&bus.clocks.now()),
                    &identity,
                    "running",
                );
                atomic_json(&directory.join("readiness.json"), &ready, false)?;
            }
            if counters.clean()
                && output
                    .stop_requested_at
                    .as_ref()
                    .is_some_and(|stop| message.header.at_us > stop.monotonic_us)
            {
                reason = "stop";
                break;
            }
        }
        if !counters.clean() {
            reason = "integrity";
            break;
        }
        if checkpoint.elapsed() >= Duration::from_secs(1) {
            let receipt = output.receipt(
                &counters,
                &start,
                Received::new(&bus.clocks.now()),
                &identity,
                "running",
            );
            atomic_json(&directory.join("checkpoint.json"), &receipt, false)?;
            checkpoint = Instant::now();
        }
    }
    counters.update(&subscriber);
    output
        .file
        .as_ref()
        .expect("open recorder file")
        .sync_all()?;
    drop(output.file.take());
    drop(subscriber);
    // Verify actual bytes after flush, rather than certifying only attempted writes.
    if output.stop_requested_at.is_some() && reason == "duration" {
        reason = "stop_timeout";
    }
    let (actual_hash, bytes) = hash_file(&directory.join("records.jsonl"), megabytes * 1_048_576)?;
    if bytes != output.bytes || actual_hash != format!("{:x}", output.hash.clone().finalize()) {
        reason = "rehash_mismatch";
    }
    if hash_file(&executable, 128 * 1_048_576)?.0 != output.executable_sha256 {
        reason = "executable_changed";
    }
    let receipt = output.receipt(
        &counters,
        &start,
        Received::new(&bus.clocks.now()),
        &identity,
        reason,
    );
    let complete = receipt.complete;
    atomic_json(&directory.join("receipt.json"), &receipt, true)?;
    Ok(complete)
}

#[cfg(test)]
mod tests;
