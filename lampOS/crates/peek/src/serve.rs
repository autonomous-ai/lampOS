//! The server: the one page and its event stream, and three views, each
//! read-only and asked for with GET, and the token's one form. With a
//! token, every view asks for it: in the `Authorization` header, or once
//! in the form's body and then in a cookie, never in the address (the
//! first builder on #2141, 10:26: an address lands in a browser's history
//! and a proxy's log). Without one, it answers only to this machine's own
//! names in `Host`, so that no other page in the browser can reach it
//! under a name of its own (DNS rebinding; the reviewer on #2150, P3 6).
//! In monitor mode ([`crate::monitor`]) no token is taken: only a peer on
//! the local network, asking as the lamp's own name or address, with a
//! session from a one-time code.
use crate::{
    history,
    monitor::{self, Conn, Monitor, Redeemed},
    page,
    turns::{ReadFailure, Snapshot, Turns},
    units::{self, UnitRow},
    view,
    watch::Seen,
};
use axum::{
    Router,
    body::Bytes,
    extract::{ConnectInfo, Request, State, connect_info::MockConnectInfo},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{
        Html, IntoResponse, Redirect, Response,
        sse::{Event, Sse},
    },
    routing::{get, post},
};
use futures_util::stream::{self, Stream, StreamExt};
use lamp_bus::Bus;
use std::{
    collections::HashMap,
    convert::Infallible,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The cookie that carries the token after the form.
pub const COOKIE: &str = "peek";
/// How long `/status`'s rows are kept before they are read again: a read
/// runs `systemctl` once and `journalctl` for each unit, and reads the
/// newest session's records (the reviewer on #2150, P3 3).
pub const STATUS_KEPT: Duration = Duration::from_secs(30);
/// The names this machine answers to when there is no token.
const LOCAL: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

/// `/status`'s rows and the end-of-speech worker's state, as read.
type Status = (Vec<UnitRow>, Option<(String, u64)>);

/// What the server holds: what the views read, `/status` as last read, and
/// the turns read so far with when they were last read on.
struct Served {
    peek: Arc<Peek>,
    /// Held across a read, so one read runs however many streams ask at
    /// once (the reviewer on #2259, P3).
    status: tokio::sync::Mutex<Option<(Instant, Status)>>,
    turns: Arc<Mutex<Turns>>,
    /// Wait asynchronously for an in-flight read; never hold a blocking
    /// filesystem lock on the server's runtime thread.
    turns_read: Arc<tokio::sync::Mutex<Option<(Instant, Snapshot)>>>,
    /// The sections as last built, built again once they are
    /// [`SECTIONS_KEPT`] old: by one stream, while the others wait for it
    /// and send the same text.
    sections: tokio::sync::Mutex<Option<(Instant, Arc<Sections>)>>,
    /// True once peek is asked to stop: every open stream ends then (#6401).
    stopping: tokio::sync::watch::Receiver<bool>,
}

/// What the views read.
pub struct Peek {
    pub bus: Bus,
    pub seen: Arc<Mutex<Seen>>,
    /// Asked of every request when there is one.
    pub token: Option<String>,
    /// Where the voice keeps its sessions.
    pub sessions: PathBuf,
    /// The units, as `/status` lists them: systemd's on the lamp
    /// ([`units::read`]), a stand-in in the tests.
    pub units: Arc<dyn Fn() -> Vec<UnitRow> + Send + Sync>,
    /// Monitor mode's gate, when `LAMP_PEEK=monitor`; then `token` is none.
    /// Its requests need [`Conn`] (`into_make_service_with_connect_info`).
    pub monitor: Option<Arc<Monitor>>,
    /// The kept turns' file, which `/history` pages: in monitor mode only,
    /// when the unit has a state folder (#9211).
    pub history: Option<PathBuf>,
}

pub fn router(peek: Arc<Peek>) -> Router {
    routed(peek, tokio::sync::watch::channel(false).1)
}

/// How long a stop waits, once every stream is told to end, for the
/// responses still open before it drops them (#6401): the owner's Off ends
/// the page within 2 s, under the unit's `TimeoutStopSec=2s`.
pub const STOP_WITHIN: Duration = Duration::from_secs(1);

/// Serve on `listener` until `asked`: then every open `/events` stream ends
/// at once and what is still open is dropped after [`STOP_WITHIN`], so no
/// watcher holds the page open past a stop (#6401, P1 privacy).
pub async fn serve(
    listener: tokio::net::TcpListener,
    peek: Arc<Peek>,
    asked: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let mut stopped = stopping.clone();
    let service = routed(peek, stopping).into_make_service_with_connect_info::<Conn>();
    let served = axum::serve(listener, service).with_graceful_shutdown(async move {
        asked.await;
        stop.send_replace(true);
    });
    tokio::select! {
        served = served => served,
        _ = async {
            let _ = stopped.wait_for(|stopping| *stopping).await;
            tokio::time::sleep(STOP_WITHIN).await;
        } => Ok(()),
    }
}

fn routed(peek: Arc<Peek>, stopping: tokio::sync::watch::Receiver<bool>) -> Router {
    let served = Arc::new(Served {
        peek,
        status: tokio::sync::Mutex::new(None),
        turns: Arc::default(),
        turns_read: Arc::default(),
        sections: tokio::sync::Mutex::new(None),
        stopping,
    });
    Router::new()
        .route("/", get(index))
        .route("/events", get(events))
        .route("/cam", get(cam))
        .route("/cam.svg", get(cam_svg))
        .route("/bus", get(bus))
        .route("/status", get(status))
        .route("/history", get(kept_turns))
        .route("/token", post(token))
        .route("/in", get(way_in).post(redeem))
        .layer(middleware::from_fn_with_state(Arc::clone(&served), guard))
        .with_state(served)
}

/// Whether `Host` names this machine: `127.0.0.1`, `localhost` or `[::1]`,
/// with or without a port.
fn local_host(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let name = match host.split_once(']') {
        Some((address, _)) => format!("{address}]"),
        None => host.split(':').next().unwrap_or_default().to_owned(),
    };
    LOCAL.contains(&name.to_ascii_lowercase().as_str())
}

/// `a` and `b` the same, taking as long whatever they share.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// The token a request carries in its header or cookie.
fn carried(headers: &HeaderMap) -> Option<String> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if let Some(bearer) = bearer {
        return Some(bearer.to_owned());
    }
    cookie(headers, COOKIE)
}

/// The value of the cookie `name`.
fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            pair.trim()
                .strip_prefix(&format!("{name}="))
                .map(str::to_owned)
        })
}

/// Whether the address names `key`: refused even when it is right.
fn in_address(request: &Request, key: &str) -> bool {
    request.uri().query().is_some_and(|query| {
        query
            .split('&')
            .any(|pair| pair.split('=').next() == Some(key))
    })
}

/// Monitor mode's refusal, if any, before anything else: a peer off the
/// local network, a `Host` not the lamp's, a code in the address.
fn monitor_refuses(monitor: &Monitor, request: &Request) -> Option<Response> {
    // As axum's `ConnectInfo` extractor reads it: the server's, or the
    // tests' `MockConnectInfo`.
    let extensions = request.extensions();
    let conn = extensions
        .get::<ConnectInfo<Conn>>()
        .map(|info| info.0)
        .or_else(|| extensions.get::<MockConnectInfo<Conn>>().map(|info| info.0));
    let answered = conn
        .ok_or_else(|| "peer unknown refused, no connection info".to_owned())
        .and_then(|conn| monitor::peer_refused(&conn).map_or(Ok(conn), Err));
    let conn = match answered {
        Ok(conn) => conn,
        Err(why) => {
            // One journal line per refusal: peer, local address, prefix (#7456).
            eprintln!("lamp-peek: monitor {why}");
            return Some(
                (
                    StatusCode::FORBIDDEN,
                    "The dev monitor answers only on the lamp's own network.",
                )
                    .into_response(),
            );
        }
    };
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !monitor::host_allowed(host, &monitor.names, conn.local.ip()) {
        return Some(
            (
                StatusCode::FORBIDDEN,
                "The dev monitor answers only as the lamp's own name or address.",
            )
                .into_response(),
        );
    }
    in_address(request, "code").then(|| {
        (
            StatusCode::BAD_REQUEST,
            Html(view::way_in_page(
                "A code in the address is refused: open the link from the app.",
                false,
            )),
        )
            .into_response()
    })
}

/// Every request: no token in the address, and the token when there is
/// one; and nothing a page answers is kept by the browser or passed on.
async fn guard(State(served): State<Arc<Served>>, request: Request, next: Next) -> Response {
    let peek = &served.peek;
    if let Some(monitor) = &peek.monitor {
        let mut response = match monitor_refuses(monitor, &request) {
            Some(refused) => refused,
            None if request.uri().path() == "/in"
                || cookie(request.headers(), monitor::SESSION_COOKIE)
                    .is_some_and(|session| monitor.gate().admits(&session, Instant::now())) =>
            {
                next.run(request).await
            }
            None => (
                StatusCode::UNAUTHORIZED,
                Html(view::way_in_page(
                    "Open the dev monitor from its link in the app.",
                    false,
                )),
            )
                .into_response(),
        };
        kept_by_nobody(response.headers_mut());
        return response;
    }
    if peek.token.is_none() && !local_host(request.headers()) {
        return (
            StatusCode::FORBIDDEN,
            "This page answers only as 127.0.0.1, localhost or [::1].",
        )
            .into_response();
    }
    if in_address(&request, "token") {
        return (
            StatusCode::BAD_REQUEST,
            Html(view::token_page(
                "A token in the address is refused: use the form.",
            )),
        )
            .into_response();
    }
    let open = request.uri().path() == "/token"
        || peek.token.as_deref().is_none_or(|token| {
            carried(request.headers()).is_some_and(|carried| same(&carried, token))
        });
    let mut response = if open {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Html(view::token_page("This page needs its token.")),
        )
            .into_response()
    };
    kept_by_nobody(response.headers_mut());
    response
}

/// Nothing a page answers is kept by the browser or passed on.
fn kept_by_nobody(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
}

/// `/in`: the page whose few lines of script post the link's fragment once.
async fn way_in(State(served): State<Arc<Served>>) -> Response {
    if served.peek.monitor.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    Html(view::way_in_page("Opening the dev monitor…", true)).into_response()
}

/// A code (`code=...`, form-encoded) to a session cookie, once.
async fn redeem(State(served): State<Arc<Served>>, body: Bytes) -> Response {
    let Some(monitor) = served.peek.monitor.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let given = String::from_utf8_lossy(&body)
        .split('&')
        .find_map(|pair| pair.strip_prefix("code=").map(form_decoded))
        .unwrap_or_default();
    let redeemed = monitor.gate().redeem(&given, Instant::now());
    match redeemed {
        Ok(Redeemed::Session(session)) => {
            let mut response = StatusCode::NO_CONTENT.into_response();
            if let Ok(cookie) = HeaderValue::from_str(&format!(
                "{}={session}; HttpOnly; SameSite=Strict; Path=/",
                monitor::SESSION_COOKIE
            )) {
                response.headers_mut().insert(header::SET_COOKIE, cookie);
            }
            response
        }
        Ok(Redeemed::Refused) => (
            StatusCode::UNAUTHORIZED,
            "This link was used or is out of date: get a new one in the app.",
        )
            .into_response(),
        Ok(Redeemed::Full) => (
            StatusCode::TOO_MANY_REQUESTS,
            "The dev monitor is open in four browsers already, the most it takes.",
        )
            .into_response(),
        Err(error) => {
            eprintln!("lamp-peek: no session made: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// The form's token (`token=...`, form-encoded) to a cookie.
async fn token(State(served): State<Arc<Served>>, body: Bytes) -> Response {
    let Some(token) = served.peek.token.as_deref() else {
        return Redirect::to("/").into_response();
    };
    let given = String::from_utf8_lossy(&body)
        .split('&')
        .find_map(|pair| pair.strip_prefix("token=").map(form_decoded));
    match given {
        Some(given) if same(&given, token) => {
            let mut response = Redirect::to("/").into_response();
            if let Ok(cookie) = HeaderValue::from_str(&format!(
                "{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/"
            )) {
                response.headers_mut().insert(header::SET_COOKIE, cookie);
            }
            response
        }
        _ => (
            StatusCode::UNAUTHORIZED,
            Html(view::token_page("That is not this page's token.")),
        )
            .into_response(),
    }
}

/// A form value as it was typed: `+` a space, `%XX` a byte.
fn form_decoded(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' if at + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).ok();
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        at += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The one page, with the lamp's name and this binary's build (its
/// release folder, as `/status` reads a unit's) in its top bar.
async fn index(State(served): State<Arc<Served>>) -> Html<String> {
    let build = std::env::current_exe()
        .ok()
        .and_then(|program| units::build_of(&program))
        .unwrap_or_else(|| "unreleased".to_owned());
    Html(page::main_page(
        served.peek.monitor.is_some(),
        &monitor::host_name(),
        &build,
    ))
}

async fn cam() -> Html<String> {
    Html(view::cam_page())
}

async fn cam_svg(State(served): State<Arc<Served>>) -> Response {
    (
        [(header::CONTENT_TYPE, "image/svg+xml")],
        frame(&served.peek),
    )
        .into_response()
}

async fn bus(State(served): State<Arc<Served>>, request: Request) -> Html<String> {
    let peek = &served.peek;
    let filter = request.uri().query().and_then(|query| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("topic=").map(form_decoded))
            .filter(|filter| !filter.is_empty())
    });
    let latest: Vec<_> = view::LATEST
        .iter()
        .map(|topic| (*topic, peek.bus.latest(topic).ok().flatten()))
        .collect();
    let now_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    let seen = peek.seen.lock().unwrap_or_else(PoisonError::into_inner);
    Html(view::bus_page(
        &latest,
        &seen,
        filter.as_deref(),
        now_unix_ms,
    ))
}

/// `/history?page=N` (#9211): the kept turns, newest first,
/// [`history::PAGE`] a page, page 0 the newest, as the Timeline's cards,
/// read from the file on a blocking thread. Without a file (not monitor
/// mode), or one that can't be read, it says so in a fixed sentence.
async fn kept_turns(State(served): State<Arc<Served>>, request: Request) -> Html<String> {
    // Owned: nothing of the request is held across the read's await.
    let query = request.uri().query().unwrap_or_default().to_owned();
    let asked = |key: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(key))
            .map(str::to_owned)
    };
    let at = asked("page=")
        .and_then(|at| at.parse::<usize>().ok())
        .unwrap_or(0);
    // A day as `YYYY-MM-DD` and a kind by name, or none: nothing else of
    // the address reaches the page.
    let filter = history::Filter {
        day: asked("day=").filter(|day| {
            day.len() == 10
                && day.bytes().enumerate().all(|(at, byte)| {
                    if at == 4 || at == 7 {
                        byte == b'-'
                    } else {
                        byte.is_ascii_digit()
                    }
                })
        }),
        kind: asked("kind=").and_then(|kind| history::Kind::named(&kind)),
    };
    let words = served
        .peek
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .timeline
        .words();
    let Some(path) = served.peek.history.clone() else {
        return Html(page::history_page(
            Err(page::HISTORY_NOT_KEPT),
            words,
            at,
            &filter,
        ));
    };
    let now = now_unix_ms();
    let asked = filter.clone();
    let read =
        tokio::task::spawn_blocking(move || history::page_where(&path, at, now, &asked)).await;
    match read {
        Ok(Ok((entries, more))) => Html(page::history_page(
            Ok((entries.as_slice(), more)),
            words,
            at,
            &filter,
        )),
        Ok(Err(error)) => {
            eprintln!("lamp-peek: the kept turns can't be read: {error}");
            Html(page::history_page(
                Err(page::HISTORY_UNREADABLE),
                words,
                at,
                &filter,
            ))
        }
        Err(_) => Html(page::history_page(
            Err(page::HISTORY_UNREADABLE),
            words,
            at,
            &filter,
        )),
    }
}

async fn status(State(served): State<Arc<Served>>) -> Html<String> {
    let (at, (rows, endpoint)) = status_now(&served).await;
    Html(view::status_page(&rows, endpoint.as_ref(), at.elapsed()))
}

/// How often the stream pushes the camera's frame; the other sections go
/// with every [`SECTIONS_EVERY`]th push, once a second.
pub const PUSH_EVERY: Duration = Duration::from_millis(250);
pub const SECTIONS_EVERY: u32 = 4;

/// The units as last read, read again once they are [`STATUS_KEPT`] old:
/// by one asker, while the others wait for what it reads.
async fn status_now(served: &Arc<Served>) -> (Instant, Status) {
    let mut status = served.status.lock().await;
    if let Some(kept) = status.as_ref().filter(|(at, _)| at.elapsed() < STATUS_KEPT) {
        return kept.clone();
    }
    let (units, sessions) = (Arc::clone(&served.peek.units), served.peek.sessions.clone());
    let read = tokio::task::spawn_blocking(move || (units(), units::endpoint_worker(&sessions)))
        .await
        .unwrap_or_default();
    let at = Instant::now();
    *status = Some((at, read.clone()));
    (at, read)
}

/// The turns, read on in the newest session first, at most once a second
/// whoever asks.
async fn turns_now(served: &Arc<Served>) -> Snapshot {
    let mut kept = Arc::clone(&served.turns_read).lock_owned().await;
    if let Some((at, snapshot)) = kept.as_ref()
        && at.elapsed() < Duration::from_secs(1)
    {
        return snapshot.clone();
    }
    let (turns, sessions) = (Arc::clone(&served.turns), served.peek.sessions.clone());
    let read = tokio::task::spawn_blocking(move || {
        let mut turns = turns.lock().unwrap_or_else(PoisonError::into_inner);
        turns.read_on(&sessions);
        let snapshot = turns.snapshot();
        // The read owns this guard even if its requesting stream closes.
        // Another request waits for the same read, then uses its cache.
        *kept = Some((Instant::now(), snapshot.clone()));
        snapshot
    })
    .await;
    match read {
        Ok(snapshot) => snapshot,
        Err(_) => {
            let mut kept = served.turns_read.lock().await;
            let snapshot = kept
                .as_ref()
                .map(|(_, snapshot)| snapshot.clone())
                .unwrap_or_default()
                .failed(ReadFailure::Other);
            *kept = Some((Instant::now(), snapshot.clone()));
            snapshot
        }
    }
}

/// The camera's frame now, as `/cam.svg` draws it.
fn frame(peek: &Peek) -> String {
    let camera = {
        let seen = peek.seen.lock().unwrap_or_else(PoisonError::into_inner);
        view::camera(seen.camera.as_ref(), Instant::now())
    };
    let read = |topic| peek.bus.latest(topic).ok().flatten();
    match camera {
        Ok(()) => view::cam_svg(
            Ok(()),
            read(lamp_msgs::Faces::TOPIC).as_ref(),
            read(lamp_msgs::ExpressionBody::TOPIC).as_ref(),
            read(lamp_msgs::RoomPresence::TOPIC).as_ref(),
        ),
        // With the camera not open, nothing of what it saw is read.
        Err(why) => view::cam_svg(Err(why), None, None, None),
    }
}

/// One push of the stream: the camera's frame, and with every
/// [`SECTIONS_EVERY`]th the other sections, each only when its text is not
/// the one this stream sent last (`sent`), so an idle page sends nothing.
async fn push(served: &Arc<Served>, count: u32, sent: &mut Sent) -> Vec<Event> {
    let mut events = Vec::new();
    let mut send = |name: &'static str, data: &str| {
        if changed(sent, name, data) {
            events.push(Event::default().event(name).data(data));
        }
    };
    send("camera", &page::camera(&frame(&served.peek)));
    if count.is_multiple_of(SECTIONS_EVERY) {
        for (name, data) in sections_now(served).await.iter() {
            send(name, data);
        }
    }
    if events.is_empty() && count.is_multiple_of(ALIVE_EVERY) {
        events.push(Event::default().event(ALIVE).data(""));
    }
    events
}

/// The event a push with nothing changed sends every [`ALIVE_EVERY`]th
/// push (2 s), so the page's live dot stays green while the stream is
/// open on a quiet lamp; it carries no text.
pub const ALIVE: &str = "alive";
const ALIVE_EVERY: u32 = 2 * SECTIONS_EVERY;

/// Whether `data` is not the text this stream sent last for `name`, and
/// records it as sent: only the last text counts, so a section that
/// changes back to an earlier text is sent again.
fn changed(sent: &mut Sent, name: &'static str, data: &str) -> bool {
    let hash = text_hash(data);
    sent.insert(name, hash) != Some(hash)
}

/// What one stream sent last, by section: a hash of its text.
type Sent = HashMap<&'static str, u64>;

/// The sections but the camera, by event name, as one push sends them.
type Sections = Vec<(&'static str, String)>;

/// How long the sections, once built, serve every stream: under one
/// sections push, so each stream's next one finds them built again.
const SECTIONS_KEPT: Duration = Duration::from_millis(900);

fn text_hash(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The sections as last built, built again once they are [`SECTIONS_KEPT`]
/// old: once a second however many pages are open.
async fn sections_now(served: &Arc<Served>) -> Arc<Sections> {
    let mut kept = served.sections.lock().await;
    if let Some((at, sections)) = kept.as_ref()
        && at.elapsed() < SECTIONS_KEPT
    {
        return Arc::clone(sections);
    }
    let sections = Arc::new(build_sections(served).await);
    *kept = Some((Instant::now(), Arc::clone(&sections)));
    sections
}

/// Every section but the camera, read and rendered once.
async fn build_sections(served: &Arc<Served>) -> Sections {
    let peek = &served.peek;
    let turns = turns_now(served).await;
    let (_, (units, _)) = status_now(served).await;
    let read = |topic| peek.bus.latest(topic).ok().flatten();
    let camera = {
        let seen = peek.seen.lock().unwrap_or_else(PoisonError::into_inner);
        view::camera(seen.camera.as_ref(), Instant::now())
    };
    // With the camera not open, nothing of what it saw is read.
    let (faces, body, presence) = match camera {
        Ok(()) => (
            read(lamp_msgs::Faces::TOPIC),
            read(lamp_msgs::ExpressionBody::TOPIC),
            read(lamp_msgs::RoomPresence::TOPIC),
        ),
        Err(_) => (None, None, None),
    };
    let (voice, health, joints) = (
        read(lamp_msgs::VoiceState::TOPIC),
        read(lamp_msgs::Health::TOPIC),
        read(lamp_msgs::JointState::TOPIC),
    );
    let (report, entries, words, skill_runs, kept) = {
        let seen = peek.seen.lock().unwrap_or_else(PoisonError::into_inner);
        (
            seen.body.clone(),
            seen.timeline.newest(),
            seen.timeline.words(),
            seen.timeline.skill_runs(),
            seen.timeline.kept_counts(),
        )
    };
    let light = read(lamp_msgs::Light::TOPICS[1]);
    // A kept value: read as the others, no subscriber needed. One that
    // does not read as a `TaskStatus` is said to be unreadable.
    let tasks_kept = read(lamp_msgs::TaskStatus::TOPIC);
    let tasks = tasks_kept
        .as_ref()
        .and_then(|message| message.parse::<lamp_msgs::TaskStatus>().ok());
    let overview = page::overview(&page::Glance {
        voice: voice.as_ref(),
        light: light.as_ref(),
        faces: faces.as_ref(),
        body: body.as_ref(),
        presence: presence.as_ref(),
        camera: &camera,
        health: health.as_ref(),
        turns: &turns,
        units: &units,
        tasks: tasks.as_ref(),
    });
    let mut sections = vec![
        ("overview", overview),
        (
            "timeline",
            page::timeline_at(&entries, &turns, words, Some(now_unix_ms())),
        ),
        // With a kept history (monitor mode, #9211), Turns is it, by day
        // and kind; else the voice's own records, where they can be read.
        (
            "turns",
            kept.map_or_else(|| page::turns(&turns), |kept| page::kept_turns(&kept)),
        ),
    ];
    let tasks_html = match (&tasks_kept, &tasks) {
        (Some(_), None) => "<p class=\"warn\">The tasks' progress can't be read.</p>".to_owned(),
        _ => page::tasks_in(tasks.as_ref(), &skill_runs, &entries, words, now_unix_ms()),
    };
    sections.push(("tasks", tasks_html));
    sections.push((
        "body",
        page::body(joints.as_ref(), report.as_ref(), now_unix_ms()),
    ));
    sections.push(("health", page::health(health.as_ref(), &units)));
    sections
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The one page's stream: a push now, then every [`PUSH_EVERY`], for as
/// long as the page is open; in monitor mode, only while the session that
/// opened it lasts, read before each push as the guard reads it. A push
/// still reading when the session ends is dropped there, and what a push
/// read is sent only if the session lasts once it is read.
async fn events(
    State(served): State<Arc<Served>>,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let session = cookie(&headers, monitor::SESSION_COOKIE).unwrap_or_default();
    let mut stopping = served.stopping.clone();
    // Ends at the stop; never without one (a router with no stop has none).
    let stop = async move {
        if stopping.wait_for(|stopping| *stopping).await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    let pushes = stream::unfold(
        (served, session, 0u32, Sent::new()),
        |(served, session, count, mut sent)| async move {
            if count > 0 {
                tokio::time::sleep(PUSH_EVERY).await;
            }
            let events = match &served.peek.monitor {
                None => push(&served, count, &mut sent).await,
                Some(monitor) => {
                    let until = monitor.gate().lasts_until(&session, Instant::now())?;
                    // Dropping the push is what closing the page does: the
                    // reads it waits on keep their cache as they do then.
                    let events =
                        tokio::time::timeout_at(until.into(), push(&served, count, &mut sent))
                            .await
                            .ok()?;
                    if !monitor.gate().admits(&session, Instant::now()) {
                        return None;
                    }
                    events
                }
            };
            Some((
                stream::iter(events.into_iter().map(Ok)),
                (served, session, count.wrapping_add(1), sent),
            ))
        },
    );
    Sse::new(pushes.flatten().take_until(stop))
}

#[cfg(test)]
mod tests {
    /// Only the last text sent counts: A, A, B, A sends A, B and A again,
    /// and each section is kept apart.
    #[test]
    fn a_section_that_changes_back_is_sent_again() {
        let mut sent = super::Sent::new();
        assert!(super::changed(&mut sent, "health", "alpha"));
        assert!(!super::changed(&mut sent, "health", "alpha"));
        assert!(super::changed(&mut sent, "health", "beta"));
        assert!(super::changed(&mut sent, "health", "alpha"));
        assert!(super::changed(&mut sent, "tasks", "alpha"));
        assert!(!super::changed(&mut sent, "health", "alpha"));
    }

    use super::*;

    #[test]
    fn a_cancelled_turn_read_keeps_its_cache_lock_without_blocking_the_runtime() {
        let root = std::env::temp_dir().join(format!("lamp-peek-read-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let served = Arc::new(Served {
            peek: Arc::new(Peek {
                bus: Bus::new(&root).unwrap(),
                seen: Arc::default(),
                token: None,
                sessions: root.join("sessions"),
                units: Arc::new(Vec::new),
                monitor: None,
                history: None,
            }),
            status: tokio::sync::Mutex::new(None),
            turns: Arc::default(),
            turns_read: Arc::default(),
            sections: tokio::sync::Mutex::new(None),
            stopping: tokio::sync::watch::channel(false).1,
        });
        let (held, locked) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let holder = std::thread::spawn({
            let turns = Arc::clone(&served.turns);
            move || {
                let _guard = turns.lock().unwrap();
                held.send(()).unwrap();
                // A broken runtime lock cannot hang the test forever.
                wait.recv_timeout(Duration::from_secs(3)).is_ok()
            }
        });
        locked.recv().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (responsive, serialized, pending) = runtime.block_on(async {
            let started = Instant::now();
            let first = tokio::spawn({
                let served = Arc::clone(&served);
                async move { turns_now(&served).await }
            });
            tokio::time::timeout(Duration::from_secs(1), async {
                while served.turns_read.try_lock().is_ok() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("the first read never acquired its cache guard");
            first.abort();
            assert!(first.await.unwrap_err().is_cancelled());
            let serialized = served.turns_read.try_lock().is_err();
            // Poll the second request once, rather than assuming a
            // spawned task ran. It must yield on the held async guard.
            let mut second = std::pin::pin!(turns_now(&served));
            let polled = std::future::poll_fn(|context| {
                std::task::Poll::Ready(std::future::Future::poll(second.as_mut(), context))
            })
            .await;
            let pending = polled.is_pending();
            let responsive = started.elapsed();
            let _ = release.send(());
            let snapshot = match polled {
                std::task::Poll::Pending => second.await,
                std::task::Poll::Ready(snapshot) => snapshot,
            };
            assert_eq!(
                snapshot.status,
                crate::turns::ReadStatus::Unavailable(ReadFailure::Missing)
            );
            (responsive, serialized, pending)
        });
        let released = holder.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(released, "the runtime could not release the held read");
        assert!(responsive < Duration::from_secs(1), "{responsive:?}");
        assert!(serialized, "cancellation released the in-flight read lock");
        assert!(pending, "another request bypassed the in-flight read");
    }

    #[test]
    fn a_form_value_is_read_as_typed() {
        assert_eq!(form_decoded("a+b%21c"), "a b!c");
        assert_eq!(form_decoded("100%"), "100%");
        assert_eq!(form_decoded("%zz"), "%zz");
        assert_eq!(form_decoded("%4"), "%4");
        assert_eq!(form_decoded("%é1"), "%é1");
    }

    #[test]
    fn tokens_compare_whole() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "abcd"));
    }
}
