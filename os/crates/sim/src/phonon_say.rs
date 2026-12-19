//! Phonon in the stand-in voice (the virtual lamp's own voice when no key runs the real one): a line the
//! stand-in is asked to say is made by `pai-phonon` on its socket (docs/phonon.md, the same wire the real
//! voice uses: one request line, then frames of 24 kHz samples), and its sound is put on `speaker1/play` in
//! 10 ms blocks at the clock's pace, as the real voice writes it. The page's speaker (`page_audio.rs`) plays
//! that topic, so a keyless virtual lamp in a container really talks in the browser.
//!
//! Off unless `PAI_SIM_PHONON_SOCKET` names the socket (the container's start sets it behind
//! no relay key) or pai-sim started its own `pai-phonon` (phonon_run.rs: the native bundle, on by default).
//! `PAI_SIM_SPEAKER=silent` leaves it out: none of its sound goes to this computer or a page.
//!
//! In the container, where the stand-in is not heard, a line asked while Phonon is not up YET (it has never
//! served: the model is still being fetched) is not said and the asker is told so ([`NOT_READY`]), never a silent
//! "spoken". Natively the stand-in is heard, so it speaks until Phonon serves. Phonon given up (the container
//! leaves `phonon.failed` beside the socket), or, once it has served, refusing or failing before its first sound:
//! the stand-in speaks as it always did (the host's engine, else a silent wait as long as the line).
use pai_bus::{Bus, Publisher};
use pai_msgs::{
    Audio,
    phonon::{Head, SAMPLE_RATE, head, request},
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// The socket of `pai-phonon`: set, Phonon is the stand-in's voice when it is up. This and [`VOICE_ENVIRONMENT`]
/// are read through `pai_env`, so their 21233 names still work when the new one is unset.
pub const SOCKET_ENVIRONMENT: &str = "PAI_SIM_PHONON_SOCKET";
/// The voice's name (one of `pai_msgs::phonon::VOICES`); anything else, or none: the first, Freya.
pub const VOICE_ENVIRONMENT: &str = "PAI_SIM_PHONON_VOICE";
/// Why a line is not said while the voice is still on its way.
pub const NOT_READY: &str = "not ready: downloading the voice";
/// Samples in a block: 10 ms at 24 kHz, as the real voice's blocks.
const BLOCK_SAMPLES: usize = SAMPLE_RATE as usize / 100;
/// How far ahead of the clock a block is put on the bus: the real voice's own lead (40 ms).
const LEAD: Duration = Duration::from_millis(40);
/// How long the service has to send its first sound, once it has taken the line.
const FIRST_WITHIN: Duration = Duration::from_secs(5);
/// How long one read of its answer may stall after that.
const STALL: Duration = Duration::from_secs(4);

/// The socket and voice to speak through: the container's, as its environment names them, else the one pai-sim started. None when silent.
fn chosen(
    silent: bool,
    socket: Option<std::ffi::OsString>,
    voice: Option<String>,
    started: Option<(PathBuf, &'static str)>,
) -> Option<(PathBuf, &'static str)> {
    if silent {
        return None;
    }
    let Some(socket) = socket.filter(|value| !value.is_empty()) else {
        return started;
    };
    let voice = voice
        .and_then(|name| pai_msgs::phonon::voice(&name))
        .unwrap_or(pai_msgs::phonon::VOICES[0])
        .name;
    Some((socket.into(), voice))
}

pub struct Phonon {
    socket: PathBuf,
    voice: &'static str,
    out: Mutex<Publisher>,
    sequence: AtomicU64,
    served: AtomicBool,
    /// Whether a line is held back (`NOT_READY`) until Phonon first serves: the container's.
    waits: bool,
}

impl Phonon {
    /// Phonon as the environment asks, with its speaker topic declared; none when it is not asked for.
    pub fn from_environment(bus: &Bus) -> Option<Self> {
        let (socket, voice) = chosen(
            crate::voice::silent(),
            pai_env::var_os(SOCKET_ENVIRONMENT),
            pai_env::var(VOICE_ENVIRONMENT).ok(),
            crate::phonon_run::started(),
        )?;
        let native = crate::phonon_run::started().is_some_and(|(own, _)| own == socket);
        let phonon = Self::at(bus, socket, voice)?;
        Some(if native {
            phonon.heard_stand_in()
        } else {
            phonon
        })
    }

    /// The native bundle's: the stand-in is heard there, so no line is held back for Phonon.
    fn heard_stand_in(mut self) -> Self {
        self.waits = false;
        self
    }

    pub(crate) fn at(bus: &Bus, socket: PathBuf, voice: &'static str) -> Option<Self> {
        match bus.publisher_declared(
            Audio::PLAY_TOPIC,
            &Audio::speaker_declaration(),
            "sim_phonon",
        ) {
            Ok(out) => Some(Self {
                socket,
                voice,
                out: Mutex::new(out),
                sequence: AtomicU64::new(0),
                served: AtomicBool::new(false),
                waits: true,
            }),
            Err(error) => {
                eprintln!(
                    "pai-sim: Phonon cannot publish its sound ({error}); the stand-in speaks as before"
                );
                None
            }
        }
    }

    /// Whether the voice is still on its way: `pai-phonon` has never served, and the container has not given it up.
    pub fn not_ready(&self) -> bool {
        if !self.waits || self.served.load(Ordering::Relaxed) {
            return false;
        }
        if self.socket.exists() {
            self.served.store(true, Ordering::Relaxed);
            return false;
        }
        !self.socket.with_extension("failed").exists()
    }

    /// Says `text`, blocking until its sound has played out or `cancelled`. False when Phonon did not speak
    /// (not up, refused, failed before any sound): the caller speaks as it would without it. True when it
    /// did, and when it was cut off, which is a spoken line stopped, not one for another engine.
    pub fn say(&self, text: &str, cancelled: &AtomicBool) -> bool {
        let Ok(mut connection) = UnixStream::connect(&self.socket) else {
            return false;
        };
        if connection
            .set_write_timeout(Some(STALL))
            .and(connection.set_read_timeout(Some(FIRST_WITHIN)))
            .is_err()
            || connection
                .write_all(request(text, self.voice).as_bytes())
                .is_err()
        {
            return false;
        }
        let mut deadline = Instant::now();
        let mut sounded = false;
        let mut pending: Vec<i16> = Vec::new();
        loop {
            if cancelled.load(Ordering::SeqCst) {
                return true;
            }
            let mut four = [0u8; 4];
            if connection.read_exact(&mut four).is_err() {
                return sounded;
            }
            match head(four) {
                Head::End => break,
                Head::Failed => return sounded,
                Head::Samples(count) => {
                    let mut bytes = vec![0u8; count * 2];
                    if connection.read_exact(&mut bytes).is_err() {
                        return sounded;
                    }
                    if !sounded {
                        sounded = true;
                        let _ = connection.set_read_timeout(Some(STALL));
                    }
                    pending.extend(
                        bytes
                            .chunks_exact(2)
                            .map(|b| i16::from_le_bytes([b[0], b[1]])),
                    );
                    while pending.len() >= BLOCK_SAMPLES {
                        let block: Vec<i16> = pending.drain(..BLOCK_SAMPLES).collect();
                        if !self.put(&block, &mut deadline, cancelled) {
                            return true;
                        }
                    }
                }
            }
        }
        // The end: what is left is played, then the clock reaches the end of the sound.
        if !pending.is_empty() {
            pending.resize(BLOCK_SAMPLES, 0);
            if !self.put(&pending, &mut deadline, cancelled) {
                return true;
            }
        }
        while Instant::now() < deadline && !cancelled.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        sounded
    }

    /// One 10 ms block on the bus when the clock is within [`LEAD`] of its time; false once `cancelled`.
    fn put(&self, block: &[i16], deadline: &mut Instant, cancelled: &AtomicBool) -> bool {
        let now = Instant::now();
        // Behind the clock (the model made it late): start again from now, so a gap is a gap and not a rush.
        if *deadline + Duration::from_millis(100) < now {
            *deadline = now;
        }
        while Instant::now() + LEAD < *deadline {
            if cancelled.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let bytes: Vec<u8> = block
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        if let Ok(payload) = (Audio {
            sample_rate: SAMPLE_RATE,
            channels: 1,
            sample_format: Audio::S16LE.to_owned(),
            sequence,
        })
        .block(&bytes)
        {
            let mut out = self
                .out
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = out.publish_bytes(pai_ipc::monotonic_us(), Audio::ENCODING, &payload);
        }
        *deadline += Duration::from_millis(10);
        !cancelled.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::phonon::{END, FAIL, frame};
    use std::os::unix::net::UnixListener;

    fn scratch(name: &str) -> (PathBuf, Bus) {
        let dir = crate::test_root().join(format!("lsm-phonon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(dir.join("bus")).unwrap();
        (dir, bus)
    }

    #[test]
    fn natively_no_line_waits_for_the_voice() {
        let (dir, bus) = scratch("native");
        let phonon = Phonon::at(&bus, dir.join("phonon.sock"), "Freya").unwrap();
        assert!(phonon.not_ready());
        assert!(!phonon.heard_stand_in().not_ready());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn silent_there_is_no_phonon_to_speak_through() {
        let socket = || Some(std::ffi::OsString::from("/c/phonon.sock"));
        let own = || Some((PathBuf::from("/d/phonon.sock"), "Freya"));
        assert_eq!(chosen(true, socket(), None, own()), None);
        assert_eq!(chosen(true, None, None, own()), None);
        assert_eq!(
            chosen(false, socket(), None, own()).unwrap().0,
            PathBuf::from("/c/phonon.sock")
        );
        assert_eq!(chosen(false, None, None, own()), own());
        assert_eq!(chosen(false, None, None, None), None);
    }

    /// A stand-in for `pai-phonon`: reads the request line, answers `reply`.
    fn serving(socket: &std::path::Path, reply: Vec<u8>) -> std::thread::JoinHandle<String> {
        let listener = UnixListener::bind(socket).unwrap();
        std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let mut line = String::new();
            std::io::BufRead::read_line(&mut std::io::BufReader::new(&connection), &mut line)
                .unwrap();
            let _ = connection.write_all(&reply);
            line
        })
    }

    #[test]
    fn a_line_is_asked_of_phonon_and_its_sound_is_put_on_the_speaker_topic_in_ten_ms_blocks() {
        let (dir, bus) = scratch("say");
        let mut heard = bus
            .subscribe_typed(Audio::PLAY_TOPIC, "test_page", Audio::TYPE)
            .unwrap();
        let phonon = Phonon::at(&bus, dir.join("p.sock"), "Freya").unwrap();
        // Two frames of 480 samples: 20 ms each, four blocks in all.
        let mut reply = frame(&[1_000; 480]);
        reply.extend(frame(&[1_000; 480]));
        reply.extend(END);
        let asked = serving(&dir.join("p.sock"), reply);
        assert!(phonon.say("Hello there", &AtomicBool::new(false)));
        let line = asked.join().unwrap();
        assert!(line.contains("\"say\":\"Hello there\"") && line.contains("\"voice\":\"Freya\""));
        let mut blocks = 0;
        while let Ok(Some(message)) = heard.recv(Duration::from_millis(300)) {
            let (header, bytes) = Audio::split(&message.payload).unwrap();
            assert_eq!(
                (header.sample_rate, header.channels, bytes.len()),
                (24_000, 1, 480)
            );
            blocks += 1;
        }
        assert_eq!(blocks, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_voice_is_not_ready_until_phonon_first_serves_or_is_given_up() {
        let (dir, bus) = scratch("ready");
        let phonon = Phonon::at(&bus, dir.join("p.sock"), "Freya").unwrap();
        assert!(phonon.not_ready(), "no socket yet: still downloading");
        std::fs::write(dir.join("p.failed"), "").unwrap();
        assert!(!phonon.not_ready(), "given up: the stand-in speaks");
        std::fs::remove_file(dir.join("p.failed")).unwrap();
        std::fs::write(dir.join("p.sock"), "").unwrap();
        assert!(!phonon.not_ready(), "it serves");
        std::fs::remove_file(dir.join("p.sock")).unwrap();
        assert!(!phonon.not_ready(), "served once: a restart falls back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phonon_not_up_or_failing_before_its_first_sound_leaves_the_line_to_the_stand_in() {
        let (dir, bus) = scratch("down");
        let phonon = Phonon::at(&bus, dir.join("p.sock"), "Freya").unwrap();
        // No socket: not up.
        assert!(!phonon.say("Hello", &AtomicBool::new(false)));
        // A failure with no sound before it.
        let asked = serving(&dir.join("p.sock"), FAIL.to_vec());
        assert!(!phonon.say("Hello", &AtomicBool::new(false)));
        asked.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_line_stops_at_once_and_counts_as_spoken() {
        let (dir, bus) = scratch("cancel");
        let phonon = Phonon::at(&bus, dir.join("p.sock"), "Freya").unwrap();
        let asked = serving(&dir.join("p.sock"), frame(&[1_000; 24_000]));
        let began = Instant::now();
        let cancelled = AtomicBool::new(true);
        assert!(phonon.say("A long line", &cancelled));
        assert!(began.elapsed() < Duration::from_secs(2));
        let _ = asked.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
