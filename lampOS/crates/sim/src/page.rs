//! The virtual lamp's own small page (`lamp-sim run DIR --page`): the browser is the lamp's camera, microphone and speaker, with no Node
//! and no ffmpeg, so the one-command bundle (`tools/native-sim.sh`) has them. lamp-sim serves three embedded files and one websocket on 127.0.0.1
//! only. The microphone goes to the lamp through the same private socket the try-it page uses (`page_audio.rs`), and the real voice's
//! sound comes back from it. With no real voice, the page also speaks the stand-in's lines (the browser's own speech) and plays a
//! program's sound and clips, once the person has turned the page's speaker on; until then, and with no page open, the host plays them as
//! before.
//!
//! The camera is `--camera`'s rule with the browser's in place of the host's: the page opens it only while the lamp wants a picture (a
//! computer's camera mark, or the kit asking), and only after the person turned it on there; the pictures are `DIR/sight.jpg` (0600),
//! removed when it closes, when the page goes, when the lamp ends and at the next start. With lamp-sim's own MuJoCo world the
//! pictures go to the room's front wall instead (`DIR/screen-feed.sock`), in memory only, and the lamp's head camera sees them there.
//!
//! Who may use it: the websocket answers only a page that sends the run's token as its first message. The token is in the link's fragment
//! (never in a request line), the link is shown once on a terminal and kept in `DIR/page.link` (0600) for the run, and every request must
//! name this server in `Host` (and, for the websocket, in `Origin`), so another site's page cannot reach it.
use crate::{
    camera::{self, Warp},
    page_audio::{self, frame},
    stimuli,
};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::{fs::OpenOptionsExt, net::UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, protocol::WebSocketConfig};

/// The port tried first; another free one if it is taken and none was asked for.
pub const PORT: u16 = 8764;
const INDEX: &str = include_str!("page/index.html");
const SCRIPT: &str = include_str!("page/page.js");
/// The try-it page's own sound code, so there is one copy.
const AUDIO: &str = include_str!("../../../sdk/js/examples/twin/audio.js");
/// The largest message a page may send: its microphone comes 100 ms (3200 bytes) at a time.
const MOST_IN: usize = 8 * 1024;
/// What waits for a page that does not read: past it, sound is dropped.
const QUEUED: usize = 64;
/// Connections served at once.
const MOST_OPEN: usize = 16;
/// The largest clip handed to the page.
const MOST_CLIP: u64 = 8 * 1024 * 1024;
const HEAD_WAIT: Duration = Duration::from_secs(5);
const READ_WAIT: Duration = Duration::from_millis(5);

/// The page that is the lamp's speaker now.
struct Speaker {
    page: u64,
    out: mpsc::SyncSender<Message>,
}

static SPEAKER: Mutex<Option<Speaker>> = Mutex::new(None);
/// The newest line or clip a page said it finished.
static DONE: AtomicU64 = AtomicU64::new(0);
static ASKED: AtomicU64 = AtomicU64::new(0);
static PAGES: AtomicU64 = AtomicU64::new(0);

fn locked<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn to_speaker(message: Message) -> bool {
    locked(&SPEAKER)
        .as_ref()
        .is_some_and(|speaker| speaker.out.try_send(message).is_ok())
}

/// Set once by `lamp-sim run --page`: this lamp's speaker page is lamp-sim's own.
static OWN: AtomicBool = AtomicBool::new(false);

pub fn serving_this_lamp() {
    OWN.store(true, Ordering::SeqCst);
}

pub fn is_this_lamps() -> bool {
    OWN.load(Ordering::SeqCst)
}

/// The developer kit's port, when it runs: Mirror, the kit's own page on that port, is then shown on this one. 0 without it.
static MIRROR: AtomicU16 = AtomicU16::new(0);

pub fn shows_mirror(port: u16) {
    MIRROR.store(port, Ordering::SeqCst);
}

/// The page and what it may frame: Mirror on this computer's `kit` port, or nothing.
fn index(kit: u16) -> (String, String) {
    match kit {
        0 => (INDEX.to_owned(), String::new()),
        kit => {
            let mirror = format!("http://127.0.0.1:{kit}");
            (
                INDEX.replace(
                    "<!--mirror-->",
                    &format!(r#"<iframe id="mirror" src="{mirror}/" title="Mirror"></iframe>"#),
                ),
                format!("; frame-src {mirror}"),
            )
        }
    }
}

/// Waits until something answers on `port`, at most `most`: the page can be asked for before the kit's door is open, and a frame that
/// found nothing there stays an error page.
fn open_by(port: u16, most: Duration) {
    let until = Instant::now() + most;
    while TcpStream::connect(("127.0.0.1", port)).is_err() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether a page is the lamp's speaker now.
pub fn has_speaker() -> bool {
    locked(&SPEAKER).is_some()
}

/// A program's sound (24 kHz mono S16LE) to the page; none on a silent lamp (`voice::silent`).
pub fn sound(pcm: &[u8]) {
    if crate::voice::silent() {
        return;
    }
    let mut message = Vec::with_capacity(1 + pcm.len());
    message.push(page_audio::SPEAKER);
    message.extend_from_slice(pcm);
    to_speaker(Message::Binary(message.into()));
}

/// The lamp's side of the page's camera.
struct Eyes {
    /// Where the picture goes, and how the head turns it; None before the lamp set it.
    sight: Option<(PathBuf, Option<Warp>)>,
    /// With a MuJoCo world, the pictures go to its room's front wall instead, and the lamp's head camera sees them there.
    wall: Option<Wall>,
    asked: Option<Instant>,
    wanted: bool,
    page: Option<(u64, mpsc::SyncSender<Message>)>,
    /// The newest picture, as the page gave it, for the kit's own file.
    newest: Option<(Vec<u8>, Instant)>,
    /// When the page's camera last gave a picture, to the wall or to `sight.jpg`.
    seen: Option<Instant>,
}

static EYES: Mutex<Eyes> = Mutex::new(Eyes {
    sight: None,
    wall: None,
    asked: None,
    wanted: false,
    page: None,
    newest: None,
    seen: None,
});
/// The largest picture a page may send.
const MOST_PICTURE: usize = 512 * 1024;
/// A picture older than this is not shown to the kit as the lamp's.
const PICTURE_FRESH: Duration = Duration::from_secs(2);

fn wanted_line(wanted: bool) -> Message {
    Message::text(json!({"type": "camera", "wanted": wanted}).to_string())
}

/// The wall's socket (`tools/mujoco/world/mujoco_body.py`, `Feed`): [4-byte big-endian length][JPEG], and a length of 0 for a plain wall.
struct Wall {
    socket: PathBuf,
    link: Option<UnixStream>,
}
/// The largest picture the wall takes.
const MOST_WALL: usize = 400_000;
/// How long one picture may take to reach the world: it holds the page's camera meanwhile.
const WALL_WAIT: Duration = Duration::from_millis(100);

impl Wall {
    /// A picture, or `&[]` for a plain wall. A write that fails drops the link (part of a picture may be in it), and the next one
    /// connects again.
    fn send(&mut self, jpeg: &[u8]) {
        if jpeg.len() > MOST_WALL {
            return;
        }
        if self.link.is_none() && !jpeg.is_empty() {
            self.link = UnixStream::connect(&self.socket)
                .and_then(|link| link.set_write_timeout(Some(WALL_WAIT)).map(|()| link))
                .ok();
        }
        let Some(link) = &mut self.link else { return };
        let sent = link
            .write_all(&(jpeg.len() as u32).to_be_bytes())
            .and_then(|()| link.write_all(jpeg));
        if sent.is_err() {
            self.link = None;
        }
    }
}

impl Eyes {
    fn forget(&mut self) {
        self.seen = None;
        self.newest = None;
        if let Some(wall) = &mut self.wall {
            wall.send(&[]);
        }
        if let Some((sight, _)) = &self.sight {
            let _ = std::fs::remove_file(sight.with_extension("jpg.tmp"));
            let _ = std::fs::remove_file(sight);
        }
    }

    fn step(&mut self, marked: bool, now: Instant) {
        if marked {
            self.asked = Some(now);
        }
        let wanted = self
            .asked
            .is_some_and(|at| now.duration_since(at) < camera::KEEP_OPEN);
        if wanted != self.wanted {
            self.wanted = wanted;
            if let Some((_, out)) = &self.page {
                let _ = out.try_send(wanted_line(wanted));
            }
            if !wanted {
                self.forget();
            }
        }
    }

    fn picture(&mut self, page: u64, jpeg: &[u8], now: Instant) {
        // Only the newest page's, and only while the lamp is looking.
        if !self.wanted || self.page.as_ref().is_none_or(|(held, _)| *held != page) {
            return;
        }
        self.seen = Some(now);
        if let Some(wall) = &mut self.wall {
            wall.send(jpeg);
        } else if let Some((sight, warp)) = &self.sight {
            camera::sight_from(jpeg, sight, warp.as_ref());
            self.newest = Some((jpeg.to_vec(), now));
        }
    }

    fn gone(&mut self, page: u64) {
        if self.page.as_ref().is_some_and(|(held, _)| *held == page) {
            self.page = None;
            self.forget();
        }
    }
}

/// The lamp's picture goes to `sight`; one left by an earlier run is removed.
pub fn sight_at(sight: &Path, warp: Option<Warp>) {
    // The kit's copy too, if a lamp that could not clean up left one.
    if let Some(dir) = sight.parent() {
        crate::kit_stand_ins::forget_kit_picture(&dir.join("kit-run").join("lampos-eyes"));
    }
    let mut eyes = locked(&EYES);
    eyes.sight = Some((sight.to_owned(), warp));
    eyes.forget();
}

/// With a MuJoCo world: the pictures go to the wall behind `socket`. `sight.jpg` and the kit's picture are the world's own then.
pub fn wall_at(socket: &Path) {
    locked(&EYES).wall = Some(Wall {
        socket: socket.to_owned(),
        link: None,
    });
}

/// Called on every tick, as the host camera's `step` is: `marked` while the lamp wants a picture now.
pub fn camera_step(marked: bool) {
    locked(&EYES).step(marked, Instant::now());
}

/// Whether a page is open: only then is there a camera to look through.
pub fn connected() -> bool {
    locked(&EYES).page.is_some()
}

/// Whether the page's camera is giving pictures now: the real eyes (`--faces`, `--full`) decide who is in view only then.
pub fn camera_live() -> bool {
    locked(&EYES).camera_live(Instant::now())
}

/// What the developer kit's programs see with `--page`.
#[derive(Debug, PartialEq)]
pub enum KitSees {
    /// No page holds a camera: the stand-in's test picture.
    TestPicture,
    /// A page does, and has not sent a picture yet: nothing, so a program's first frame is the person's camera, not the test picture.
    Nothing,
    Picture(Vec<u8>),
}

impl Eyes {
    fn camera_live(&self, now: Instant) -> bool {
        self.wanted
            && self.page.is_some()
            && self
                .seen
                .is_some_and(|at| now.duration_since(at) < PICTURE_FRESH)
    }

    fn kit_sees(&self, now: Instant) -> KitSees {
        match (&self.page, &self.newest) {
            (None, _) => KitSees::TestPicture,
            (Some(_), Some((jpeg, at))) if now.duration_since(*at) < PICTURE_FRESH => {
                KitSees::Picture(jpeg.clone())
            }
            (Some(_), _) => KitSees::Nothing,
        }
    }
}

pub fn kit_sees() -> KitSees {
    locked(&EYES).kit_sees(Instant::now())
}

/// Waits until the page says it finished `id`, its asker stops it (the page is told), the page goes, or `most` passes.
fn finished(id: u64, cancelled: &AtomicBool, most: Duration) {
    let until = Instant::now() + most;
    while DONE.load(Ordering::SeqCst) < id && Instant::now() < until && has_speaker() {
        if cancelled.load(Ordering::SeqCst) {
            to_speaker(Message::text(json!({"type": "stop"}).to_string()));
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// The page says `text`. False with no page speaking for the lamp, or a silent one: the host's side goes on then, as before.
pub fn say(text: &str, cancelled: &AtomicBool, about: Duration) -> bool {
    let id = ASKED.fetch_add(1, Ordering::SeqCst) + 1;
    let line = json!({"type": "say", "id": id, "text": text}).to_string();
    if crate::voice::silent() || !to_speaker(Message::text(line)) {
        return false;
    }
    // A browser with no voice answers at once; one that never answers is not waited for past three times a lamp's own time.
    finished(id, cancelled, about * 3);
    true
}

/// The page plays the sound file at `path`. False with no page speaking for the lamp, or a file it cannot be handed.
pub fn clip(path: &str, cancelled: &AtomicBool) -> bool {
    if crate::voice::silent()
        || !has_speaker()
        || std::fs::metadata(path).is_ok_and(|file| file.len() > MOST_CLIP)
    {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let id = ASKED.fetch_add(1, Ordering::SeqCst) + 1;
    let mut message = Vec::with_capacity(9 + bytes.len());
    message.push(CLIP);
    message.extend_from_slice(&id.to_le_bytes());
    message.extend_from_slice(&bytes);
    if !to_speaker(Message::Binary(message.into())) {
        return false;
    }
    finished(id, cancelled, Duration::from_secs(60));
    true
}

/// A binary message to the page that is a whole sound file: this kind, the id, the bytes.
const CLIP: u8 = 3;

/// The run's page: where it listens, and its token.
pub struct Page {
    listener: TcpListener,
    port: u16,
    token: String,
    link_file: PathBuf,
}

/// `--page` or `--page=PORT`; `Err` for a port that is not one.
pub fn wanted(args: &[String]) -> Result<Option<Option<u16>>, String> {
    for arg in args {
        if arg == "--page" {
            return Ok(Some(None));
        }
        if let Some(port) = arg.strip_prefix("--page=") {
            return match port.parse() {
                Ok(port) if port > 0 => Ok(Some(Some(port))),
                _ => Err(format!("--page={port}: not a port")),
            };
        }
    }
    Ok(None)
}

fn token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Page {
    /// Binds the page for the lamp in `dir`: on `port`, or on [`PORT`] or any free one.
    pub fn bind(dir: &Path, port: Option<u16>) -> io::Result<Page> {
        let listener = match port {
            Some(port) => TcpListener::bind(("127.0.0.1", port))?,
            None => TcpListener::bind(("127.0.0.1", PORT))
                .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?,
        };
        let port = listener.local_addr()?.port();
        let token = token()?;
        let link_file = dir.join("page.link");
        let _ = std::fs::remove_file(&link_file);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&link_file)?
            .write_all(format!("http://127.0.0.1:{port}/#{token}\n").as_bytes())?;
        Ok(Page {
            listener,
            port,
            token,
            link_file,
        })
    }

    /// The one time the link is shown: on a terminal; into a log, only where it is kept.
    pub fn announce(&self) {
        if io::stderr().is_terminal() {
            eprintln!(
                "lamp-sim: for the lamp's camera, microphone and speaker, open this in your browser:\n    http://127.0.0.1:{}/#{}",
                self.port, self.token
            );
        } else {
            eprintln!(
                "lamp-sim: the page for the lamp's camera, microphone and speaker: the link is in {}",
                self.link_file.display()
            );
        }
    }

    /// What serves the page's requests, for a thread of its own.
    pub fn server(&self) -> io::Result<Server> {
        Ok(Server {
            listener: self.listener.try_clone()?,
            token: self.token.clone(),
            port: self.port,
        })
    }

    pub fn link_file(&self) -> &Path {
        &self.link_file
    }
}

pub struct Server {
    listener: TcpListener,
    token: String,
    port: u16,
}

impl Server {
    /// Serves until the process ends; `audio` is `page_audio`'s socket.
    pub fn serve(&self, audio: &Path) {
        let open = Arc::new(AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else { continue };
            if open.load(Ordering::SeqCst) >= MOST_OPEN {
                continue;
            }
            open.fetch_add(1, Ordering::SeqCst);
            let (open, token, audio, port) = (
                Arc::clone(&open),
                self.token.clone(),
                audio.to_owned(),
                self.port,
            );
            thread::spawn(move || {
                let _ = handle(stream, port, &token, &audio);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

/// Removes the link's file and the last picture when the lamp ends.
pub struct LinkGuard(pub PathBuf);

impl Drop for LinkGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        locked(&EYES).forget();
    }
}

/// The request's head, looked at and left in the socket for whoever answers it.
fn head_of(stream: &TcpStream) -> io::Result<String> {
    let mut bytes = [0u8; 4096];
    let until = Instant::now() + HEAD_WAIT;
    stream.set_read_timeout(Some(HEAD_WAIT))?;
    loop {
        let seen = stream.peek(&mut bytes)?;
        if let Some(end) = bytes[..seen]
            .windows(4)
            .position(|four| four == b"\r\n\r\n")
        {
            return Ok(String::from_utf8_lossy(&bytes[..end + 4]).into_owned());
        }
        if seen == 0 || seen == bytes.len() || Instant::now() > until {
            return Err(io::Error::other("not a request"));
        }
        thread::sleep(READ_WAIT);
    }
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// This server's own names: nothing else in `Host` (a rebound name) or `Origin` (another site's page).
fn ours(name: &str, port: u16) -> bool {
    name == format!("127.0.0.1:{port}") || name == format!("localhost:{port}")
}

fn answer(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &str,
    frames: &str,
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; script-src 'self' blob:; style-src 'unsafe-inline'; frame-ancestors 'none'{frames}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn handle(mut stream: TcpStream, port: u16, token: &str, audio: &Path) -> io::Result<()> {
    let head = head_of(&stream)?;
    let mut first = head.lines().next().unwrap_or("").split_whitespace();
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let host_ours = header(&head, "host").is_some_and(|host| ours(host, port));
    if method == "GET" && matches!(target, "/live" | "/see") && header(&head, "upgrade").is_some() {
        let origin_ours = header(&head, "origin")
            .and_then(|origin| origin.strip_prefix("http://"))
            .is_some_and(|origin| ours(origin, port));
        if host_ours && origin_ours {
            return match target {
                "/see" => see(stream, token),
                _ => live(stream, token, audio),
            };
        }
    }
    // The head was only looked at: it is read before the answer, so closing does not reset the connection under it.
    stream.read_exact(&mut vec![0u8; head.len()])?;
    let kit = MIRROR.load(Ordering::SeqCst);
    if kit != 0 && target == "/" && host_ours {
        open_by(kit, Duration::from_secs(10));
    }
    let (page, frames) = index(kit);
    let file = match target {
        "/" => Some(("text/html; charset=utf-8", page.as_str())),
        "/page.js" => Some(("text/javascript; charset=utf-8", SCRIPT)),
        "/audio.js" => Some(("text/javascript; charset=utf-8", AUDIO)),
        _ => None,
    };
    match file {
        _ if !host_ours => answer(&mut stream, "403 Forbidden", "text/plain", "no", ""),
        Some((kind, body)) if method == "GET" => answer(&mut stream, "200 OK", kind, body, &frames),
        // The browser asks for one by itself: there is none.
        _ if target == "/favicon.ico" => {
            answer(&mut stream, "204 No Content", "text/plain", "", "")
        }
        _ => answer(&mut stream, "404 Not Found", "text/plain", "no", ""),
    }
}

fn waiting(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(io) if matches!(io.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

/// The same bytes, in a time that does not say how many matched.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// A websocket for a page that sends the token first, taking messages of at most `most` bytes; None for any other.
fn admitted(
    stream: TcpStream,
    token: &str,
    most: usize,
) -> io::Result<Option<tungstenite::WebSocket<TcpStream>>> {
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(most))
        .max_frame_size(Some(most));
    let mut socket = tungstenite::accept_with_config(stream, Some(config))
        .map_err(|error| io::Error::other(error.to_string()))?;
    // The first message is the token: nothing is opened for a page without it.
    let known = matches!(
        socket.read(),
        Ok(Message::Text(text)) if serde_json::from_str::<Value>(&text)
            .is_ok_and(|said| said["t"].as_str().is_some_and(|given| same(given, token)))
    );
    if !known {
        let _ = socket.close(None);
        let _ = socket.flush();
        return Ok(None);
    }
    Ok(Some(socket))
}

/// The page's camera: the lamp says when it wants a picture, the page sends JPEGs while it does.
fn see(stream: TcpStream, token: &str) -> io::Result<()> {
    let Some(mut socket) = admitted(stream, token, MOST_PICTURE)? else {
        return Ok(());
    };
    let page = PAGES.fetch_add(1, Ordering::SeqCst) + 1;
    let (out, queued) = mpsc::sync_channel::<Message>(QUEUED);
    {
        let mut eyes = locked(&EYES);
        let _ = out.try_send(wanted_line(eyes.wanted));
        eyes.forget();
        // A newer page takes the camera: the older one's queue closes and its socket ends.
        eyes.page = Some((page, out));
    }
    socket.get_ref().set_read_timeout(Some(READ_WAIT))?;
    loop {
        match socket.read() {
            Ok(Message::Binary(jpeg)) => locked(&EYES).picture(page, &jpeg, Instant::now()),
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(error) if waiting(&error) => {}
            Err(_) => break,
        }
        match queued.try_recv() {
            Ok(message) => {
                if socket.send(message).is_err() {
                    break;
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
    locked(&EYES).gone(page);
    let _ = socket.close(None);
    let _ = socket.flush();
    Ok(())
}

fn live(stream: TcpStream, token: &str, audio: &Path) -> io::Result<()> {
    let Some(mut socket) = admitted(stream, token, MOST_IN)? else {
        return Ok(());
    };
    let lamp = UnixStream::connect(audio)?;
    let (out, queued) = mpsc::sync_channel::<Message>(QUEUED);
    let page = PAGES.fetch_add(1, Ordering::SeqCst) + 1;
    // The lamp's end of the socket: the real voice's sound to this page, and its end when a newer page takes the lamp.
    let taken = Arc::new(AtomicBool::new(false));
    {
        let (mut reader, out, taken) = (lamp.try_clone()?, out.clone(), Arc::clone(&taken));
        thread::spawn(move || {
            while let Ok(Some((kind, payload))) = page_audio::read_frame(&mut reader) {
                if kind == page_audio::SPEAKER && !crate::voice::silent() {
                    let mut message = vec![page_audio::SPEAKER];
                    message.extend_from_slice(&payload);
                    let _ = out.try_send(Message::Binary(message.into()));
                }
            }
            taken.store(true, Ordering::SeqCst);
        });
    }
    let mut writer = lamp.try_clone()?;
    socket.get_ref().set_read_timeout(Some(READ_WAIT))?;
    let ended = (|| -> Result<(), tungstenite::Error> {
        socket.send(Message::text(json!({"type": "ready"}).to_string()))?;
        while !taken.load(Ordering::SeqCst) {
            match socket.read() {
                Ok(Message::Binary(samples)) => {
                    writer.write_all(&frame(page_audio::MIC, &samples))?;
                }
                Ok(Message::Text(text)) => {
                    let said = serde_json::from_str::<Value>(&text).unwrap_or_default();
                    if let Some(on) = said["speaker"].as_bool() {
                        let mut speaker = locked(&SPEAKER);
                        if on {
                            *speaker = Some(Speaker {
                                page,
                                out: out.clone(),
                            });
                        } else if speaker.as_ref().is_some_and(|held| held.page == page) {
                            *speaker = None;
                        }
                    }
                    // A button of the page: the words of `lamp-sim`'s own command (`["people","1"]`).
                    if let Some(words) = said["sim"].as_array()
                        && let Some(dir) = audio.parent()
                    {
                        let words: Vec<&str> = words.iter().filter_map(Value::as_str).collect();
                        if let Some(Err(error)) = stimuli::do_word(dir, &words) {
                            eprintln!("lamp-sim: the page's {}: {error}", words.join(" "));
                        }
                    }
                    if let Some(done) = said["done"].as_u64() {
                        DONE.fetch_max(done, Ordering::SeqCst);
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(error) if waiting(&error) => {}
                Err(error) => return Err(error),
            }
            while let Ok(message) = queued.try_recv() {
                socket.send(message)?;
            }
        }
        Ok(())
    })();
    {
        let mut speaker = locked(&SPEAKER);
        if speaker.as_ref().is_some_and(|held| held.page == page) {
            *speaker = None;
        }
    }
    let _ = lamp.shutdown(std::net::Shutdown::Both);
    let _ = socket.close(None);
    let _ = socket.flush();
    ended.map_err(|error| io::Error::other(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use tungstenite::client::IntoClientRequest;

    struct Lamp {
        dir: PathBuf,
        port: u16,
        token: String,
        audio: UnixListener,
    }

    fn lamp(name: &str) -> Lamp {
        let dir = std::env::temp_dir().join(format!("sim-page-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("a.sock");
        let audio = UnixListener::bind(&socket).unwrap();
        let page = Page::bind(&dir, None).unwrap();
        let link = std::fs::read_to_string(page.link_file()).unwrap();
        let (port, token) = (page.port, page.token.clone());
        assert_eq!(link, format!("http://127.0.0.1:{port}/#{token}\n"));
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(page.link_file()).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o600);
        let server = page.server().unwrap();
        thread::spawn(move || server.serve(&socket));
        Lamp {
            dir,
            port,
            token,
            audio,
        }
    }

    fn get(port: u16, path: &str, host: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    type Client = tungstenite::WebSocket<TcpStream>;

    fn open(port: u16, origin: &str) -> Option<Client> {
        let mut request = format!("ws://127.0.0.1:{port}/live")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("Origin", origin.parse().unwrap());
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        tungstenite::client(request, stream).ok().map(|(ws, _)| ws)
    }

    #[test]
    fn mirror_is_on_the_page_only_with_the_kit_and_only_its_port_may_be_framed() {
        let (page, frames) = index(0);
        assert!(!page.contains("<iframe") && frames.is_empty());
        let (page, frames) = index(9001);
        assert!(page.contains(r#"<iframe id="mirror" src="http://127.0.0.1:9001/""#));
        assert_eq!(frames, "; frame-src http://127.0.0.1:9001");
    }

    #[test]
    fn the_files_are_served_to_this_servers_own_name_only() {
        let lamp = lamp("files");
        let own = format!("127.0.0.1:{}", lamp.port);
        for path in ["/", "/page.js", "/audio.js"] {
            assert!(
                get(lamp.port, path, &own).starts_with("HTTP/1.1 200"),
                "{path}"
            );
            assert!(get(lamp.port, path, "evil.example").starts_with("HTTP/1.1 403"));
        }
        assert!(get(lamp.port, "/page.link", &own).starts_with("HTTP/1.1 404"));
        assert!(!get(lamp.port, "/", &own).contains(&lamp.token));
        let _ = std::fs::remove_dir_all(&lamp.dir);
    }

    #[test]
    fn another_sites_page_and_a_wrong_token_reach_nothing() {
        let lamp = lamp("refused");
        assert!(open(lamp.port, "http://evil.example").is_none());
        let mut page = open(lamp.port, &format!("http://127.0.0.1:{}", lamp.port)).unwrap();
        page.send(Message::text(json!({"t": "0".repeat(32)}).to_string()))
            .unwrap();
        assert!(matches!(page.read(), Ok(Message::Close(_)) | Err(_)));
        lamp.audio.set_nonblocking(true).unwrap();
        assert!(lamp.audio.accept().is_err(), "the lamp was not opened");
        let _ = std::fs::remove_dir_all(&lamp.dir);
    }

    /// Run on its own, with and without `LAMP_SIM_SPEAKER=silent`: it holds the process's one speaker.
    #[test]
    #[ignore = "run by a_silent_lamp_sends_the_pages_speaker_nothing"]
    fn what_the_pages_speaker_is_sent() {
        let heard = !crate::voice::silent();
        let (out, queued) = mpsc::sync_channel(8);
        *locked(&SPEAKER) = Some(Speaker { page: 1, out });
        let clip_file = std::env::temp_dir().join(format!("sim-page-clip-{}", std::process::id()));
        std::fs::write(&clip_file, b"RIFF").unwrap();
        // Already stopped by its asker, so nothing waits for a page that never answers.
        let stopped = AtomicBool::new(true);
        sound(&[1, 2]);
        assert_eq!(queued.try_iter().count() > 0, heard, "a program's sound");
        assert_eq!(say("Hello", &stopped, Duration::from_secs(1)), heard);
        assert_eq!(queued.try_iter().count() > 0, heard, "a spoken line");
        assert_eq!(clip(clip_file.to_str().unwrap(), &stopped), heard);
        assert_eq!(queued.try_iter().count() > 0, heard, "a clip");
        let _ = std::fs::remove_file(&clip_file);
    }

    /// Runs the ignored test `name` in a process of its own. A test that makes a page the lamp's speaker must: the speaker is the
    /// process's one, so beside the other tests their sound would reach its page, and their lines wait for it.
    fn alone(name: &str, speaker: &str) {
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("page::tests::{name}")])
            .args(["--ignored", "--test-threads=1"])
            .env("LAMP_SIM_SPEAKER", speaker)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{speaker}: {said}");
        assert!(said.contains("1 passed"), "{speaker}: {said}");
    }

    #[test]
    fn a_silent_lamp_sends_the_pages_speaker_nothing() {
        for speaker in ["silent", "on"] {
            alone("what_the_pages_speaker_is_sent", speaker);
        }
    }

    #[test]
    fn a_page_with_the_token_is_the_microphone_and_once_on_the_speaker() {
        alone("the_admitted_pages_part", "on");
    }

    #[test]
    #[ignore = "run by a_page_with_the_token_is_the_microphone_and_once_on_the_speaker"]
    fn the_admitted_pages_part() {
        let lamp = lamp("admitted");
        let mut page = open(lamp.port, &format!("http://localhost:{}", lamp.port)).unwrap();
        page.send(Message::text(json!({"t": lamp.token}).to_string()))
            .unwrap();
        let (mut lamps_end, _) = lamp.audio.accept().unwrap();
        assert!(page.read().unwrap().to_text().unwrap().contains("ready"));

        page.send(Message::Binary(vec![7u8; 3200].into())).unwrap();
        let (kind, samples) = page_audio::read_frame(&mut lamps_end).unwrap().unwrap();
        assert_eq!((kind, samples), (page_audio::MIC, vec![7u8; 3200]));

        // A button does what the command does.
        page.send(Message::text(json!({"sim": ["people", "1"]}).to_string()))
            .unwrap();
        page.send(Message::text(json!({"sim": ["rm", "-rf"]}).to_string()))
            .unwrap();
        let people = lamp.dir.join("people");
        for _ in 0..400 {
            if people.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(&people).unwrap(), "1");

        // The real voice's sound comes back to the page.
        lamps_end
            .write_all(&frame(page_audio::SPEAKER, &[1, 2, 3, 4]))
            .unwrap();
        assert_eq!(
            page.read().unwrap().into_data().to_vec(),
            [page_audio::SPEAKER, 1, 2, 3, 4]
        );

        // Until its speaker is on, the host says the stand-in's lines.
        let going = AtomicBool::new(false);
        assert!(!say("early", &going, Duration::from_secs(1)));
        page.send(Message::text(json!({"speaker": true}).to_string()))
            .unwrap();
        while !has_speaker() {
            thread::sleep(Duration::from_millis(5));
        }
        let said =
            thread::spawn(move || say("Hello", &AtomicBool::new(false), Duration::from_secs(5)));
        let line: Value = serde_json::from_str(page.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(line["text"], "Hello");
        page.send(Message::text(json!({"done": line["id"]}).to_string()))
            .unwrap();
        assert!(said.join().unwrap());

        // A closed page takes the speaker with it.
        page.close(None).unwrap();
        let _ = page.flush();
        for _ in 0..400 {
            if !has_speaker() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!has_speaker());
        let _ = std::fs::remove_dir_all(&lamp.dir);
    }

    #[test]
    fn with_a_world_the_pictures_go_to_its_wall_and_its_own_view_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("sim-page-wall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("w.sock");
        let world = UnixListener::bind(&socket).unwrap();
        let mut eyes = Eyes {
            sight: None,
            wall: Some(Wall {
                socket: socket.clone(),
                link: None,
            }),
            asked: None,
            wanted: false,
            page: None,
            newest: None,
            seen: None,
        };
        let sight = dir.join("sight.jpg");
        std::fs::write(&sight, b"the world's own view").unwrap();
        let now = Instant::now();
        let (out, _told) = mpsc::sync_channel(8);
        eyes.page = Some((1, out));
        let jpeg = [0xff, 0xd8, 1, 2, 3, 0xff, 0xd9];
        eyes.step(true, now);
        eyes.picture(1, &jpeg, now);
        let (mut heard, _) = world.accept().unwrap();
        let mut got = [0u8; 11];
        heard.read_exact(&mut got).unwrap();
        assert_eq!(got[..4], 7u32.to_be_bytes());
        assert_eq!(got[4..], jpeg);
        // The page going leaves the wall plain, and the world's view where it is.
        eyes.gone(1);
        let mut plain = [1u8; 4];
        heard.read_exact(&mut plain).unwrap();
        assert_eq!(plain, [0; 4]);
        assert_eq!(std::fs::read(&sight).unwrap(), b"the world's own view");
        assert_eq!(eyes.newest, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_is_kept_only_while_the_lamp_looks_and_is_removed_after() {
        let dir = std::env::temp_dir().join(format!("sim-page-eyes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sight = dir.join("sight.jpg");
        std::fs::write(&sight, b"left by an earlier run").unwrap();
        let mut eyes = Eyes {
            sight: Some((sight.clone(), None)),
            wall: None,
            asked: None,
            wanted: false,
            page: None,
            newest: None,
            seen: None,
        };
        eyes.forget();
        assert!(!sight.exists());
        let jpeg = [0xff, 0xd8, 1, 2, 3, 0xff, 0xd9];
        let now = Instant::now();
        let (out, told) = mpsc::sync_channel(8);
        eyes.page = Some((1, out));
        eyes.picture(1, &jpeg, now);
        assert!(!sight.exists(), "nothing asked for a picture");

        eyes.step(true, now);
        assert!(told.try_recv().unwrap().to_text().unwrap().contains("true"));
        eyes.picture(2, &jpeg, now);
        assert!(!sight.exists(), "not the page that holds the camera");
        eyes.picture(1, b"not a picture", now);
        assert!(!sight.exists());
        eyes.picture(1, &jpeg, now);
        assert_eq!(std::fs::read(&sight).unwrap(), jpeg);
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&sight).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o600);

        // The mark is over: kept open for a moment, then closed and the picture gone.
        eyes.step(false, now + camera::KEEP_OPEN / 2);
        assert!(sight.exists());
        eyes.step(false, now + camera::KEEP_OPEN);
        assert!(!sight.exists());
        assert!(
            told.try_recv()
                .unwrap()
                .to_text()
                .unwrap()
                .contains("false")
        );

        // A page that goes takes its picture with it.
        eyes.step(true, now);
        assert_eq!(eyes.kit_sees(now), KitSees::Nothing);
        assert!(!eyes.camera_live(now), "no picture from this page yet");
        eyes.picture(1, &jpeg, now);
        assert_eq!(eyes.kit_sees(now), KitSees::Picture(jpeg.to_vec()));
        assert!(eyes.camera_live(now));
        assert!(!eyes.camera_live(now + PICTURE_FRESH));
        eyes.gone(1);
        assert!(!eyes.camera_live(now), "the page went");
        assert_eq!(eyes.kit_sees(now), KitSees::TestPicture);
        assert!(!sight.exists() && eyes.newest.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_port_is_read_from_the_flag() {
        let args = |a: &str| vec!["run".to_owned(), a.to_owned()];
        assert_eq!(wanted(&args("--page")), Ok(Some(None)));
        assert_eq!(wanted(&args("--page=9000")), Ok(Some(Some(9000))));
        assert_eq!(wanted(&args("--page-audio")), Ok(None));
        assert!(wanted(&args("--page=no")).is_err());
    }
}
