//! The second route's network clients, speaking V1's protocols: a
//! streaming speech-to-text websocket (Deepgram or the Autonomous proxy),
//! a streamed OpenAI-compatible chat completion, and streamed speech from
//! OpenAI or ElevenLabs. Every connect and read is bounded, and no error
//! carries a key, a URL or a server's words.
use std::{fmt, sync::Arc, time::Duration};

mod chat;
mod gemini_tts;
pub mod history;
pub mod key_terms;
mod phonon_tts;
mod public;
pub(crate) mod race;
pub mod routes;
pub mod search;
mod sentences;
mod stt;
mod tts;
mod watch;
pub mod weather;

/// Chat's warm after a kept connection's idle limit, for the speech warm's
/// `LAMP_SECOND_SPEECH_WARM_SOON` (#9658).
pub(crate) use chat::WARM_AFTER_KEPT as CHAT_WARM_AFTER_KEPT;
pub use chat::{
    Chat, ChatEvent, ChatStream, Declare, Force, Forced, GEMINI_REASONING, MOST_CALLS, Message,
    Narrow, ToolCall, cache_counts,
};
pub use gemini_tts::{GeminiSpeech, GeminiTts};
pub use phonon_tts::{
    FIRST_WITHIN as PHONON_FIRST_WITHIN, PhononTts, TURN_LEAST as PHONON_TURN_LEAST,
    Turn as PhononTurn,
};
pub(crate) use public::{DOH_ENVIRONMENT, get_public_json_within};
pub use sentences::Sentences;
pub use stt::{
    Early, PAUSE_CHAT_ENVIRONMENT, QUIET_HELD_ENVIRONMENT, Replies,
    SEARCH_ENVIRONMENT as STT_SEARCH_ENVIRONMENT, SttStream, check as stt_check,
    sent_floor_arguments, take_sent_floor,
};
#[cfg(test)]
pub(crate) use tts::{
    OWN_VOICE_LOST_LINE, SocketShape, own_voice_lost_line, socket_end, socket_opening,
};
pub use tts::{
    OWN_VOICE_REFUSED, OWN_VOICE_REFUSED_GEMINI, PACKET_SAMPLES, TTS_SAMPLE_RATE, Tts, TtsStream,
    Turn, default_model, voice_name, voice_told,
};
pub(crate) use tts::{OwnVoiceLost, own_voice_lost};
/// A piece of speech's request as `Tts` makes it, for `probe-cascade --wire
/// --speech`.
pub(crate) use tts::{
    Request as SpeechRequest, SocketRequest, on_elevenlabs, request as speech_request,
    socket_answer, socket_piece, socket_request,
};
pub use watch::{Opening, OpeningTold, Reach, Watch};

/// To open a connection, TLS included.
pub(crate) const CONNECT: Duration = Duration::from_secs(10);
/// For a streamed response to say anything more. A chat model thinking
/// before its first word is the slowest case seen in V1 (6-19 s).
pub(crate) const STALL: Duration = Duration::from_secs(30);

/// `LAMP_SECOND_CHAT_KEPT=on` (#2602, the first builder's 02:14 on 23 Oct):
/// the chat client keeps an idle connection in its pool at most
/// [`CHAT_POOL_IDLE`], not reqwest's 90 s. TCP keepalive is reqwest's own
/// either way (15 s, then 3 probes 15 s apart, and a 30 s TCP user timeout on
/// Linux), so this changes only how long a connection is reused. On
/// lamp-4ace on 22 Oct three chat requests never reached the relay (Backend's
/// 02:09), which fits a request written onto a pooled connection the path had
/// already dropped (a home router or the relay's front may drop an idle one
/// sooner than 90 s); that cause isn't shown yet.
/// `on`, and nothing else; the other clients are unchanged.
pub const CHAT_KEPT_ENVIRONMENT: &str = "LAMP_SECOND_CHAT_KEPT";
/// How long an idle chat connection is kept with [`CHAT_KEPT_ENVIRONMENT`],
/// counted from when it went back to the pool.
pub const CHAT_POOL_IDLE: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A configured URL that cannot be used.
    Url,
    /// No connection, or it broke; which step.
    Transport(&'static str),
    /// A step took longer than its bound.
    Timeout(&'static str),
    /// The service answered with this HTTP status.
    Status(u16),
    /// The service answered 429 and named it its usage limit in its own
    /// word (`error.code` `usage_limit`, #7346), with when it comes back
    /// (seconds since 1970 UTC: its `reset_at`, else `retry-after` from
    /// now), if it said.
    UsageLimit(Option<i64>),
    /// Gemini answered HTTP 400 for the key itself, by its body (#8420):
    /// said only for a chat that reads it so, the person's own Gemini.
    KeyInvalid,
    /// The service said something this client does not read.
    Protocol(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Url => f.write_str("unusable service URL"),
            Error::Transport(step) => write!(f, "{step} failed"),
            Error::Timeout(step) => write!(f, "{step} timed out"),
            Error::Status(code) => write!(f, "service answered HTTP {code}"),
            Error::UsageLimit(_) => f.write_str("service answered HTTP 429 (usage limit)"),
            Error::KeyInvalid => f.write_str("service answered HTTP 400 (the key invalid)"),
            Error::Protocol(what) => write!(f, "unexpected {what}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// V1's `_ensure_openai_v1`: the Autonomous proxy's base URL ending in
/// `/ai` is given `/v1`; any other is used as it is, less a trailing `/`.
pub(crate) fn openai_base(url: &str) -> String {
    let base = url.trim_end_matches('/');
    if base.contains("campaign-api.autonomous.ai") && base.ends_with("/ai") {
        format!("{base}/v1")
    } else {
        base.to_owned()
    }
}

/// TLS 1.2 and 1.3 with the `ring` provider and the webpki roots, as the
/// other lampOS clients have it.
pub(crate) fn tls() -> Result<rustls::ClientConfig> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| Error::Transport("TLS setup"))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

/// HTTPS only, except to the tests' plain local server.
fn http_client() -> Result<reqwest::Client> {
    client_kept(None)
}

/// Whether `base_url` is a plain local address of a speech service that
/// `LAMP_VOICE_LOOPBACK_SERVICES=on` lets the real voice reach: its parsed host
/// the literal `127.0.0.1` or `::1`, and the switch on (off in every product
/// unit). Spoken chat can use the same gate for the test adapter.
pub(crate) fn plain_local_allowed(base_url: &str) -> bool {
    crate::second_config::loopback_services_on()
        && crate::second_config::is_loopback_literal(base_url)
}

/// [`http_client`] for a speech service at `base_url`: HTTPS only, unless
/// [`plain_local_allowed`].
fn http_client_to(base_url: &str) -> Result<reqwest::Client> {
    kept_builder(None)?
        .https_only(!cfg!(test) && !plain_local_allowed(base_url))
        .build()
        .map_err(|_| Error::Transport("HTTPS client setup"))
}

/// A client keeping no idle connection, so each request opens its own: a
/// speech piece asked again after it failed to start is never sent on the
/// connection that may have held it (#4338, lamp-3e83 on 29 Oct). For a
/// speech service at `base_url`, HTTPS only as [`http_client_to`] is.
pub(crate) fn fresh_client_to(base_url: &str) -> Result<reqwest::Client> {
    fresh_builder()?
        .https_only(!cfg!(test) && !plain_local_allowed(base_url))
        .build()
        .map_err(|_| Error::Transport("HTTPS client setup"))
}

/// The chat's client: [`http_client`], or with [`CHAT_KEPT_ENVIRONMENT`] on,
/// idle connections kept at most [`CHAT_POOL_IDLE`], its connector watched by
/// `opens`; and whether it is kept so.
fn chat_client(opens: &watch::Opens, url: &str) -> Result<(reqwest::Client, bool)> {
    let kept = chat_kept(std::env::var(CHAT_KEPT_ENVIRONMENT).ok().as_deref());
    let builder = kept_builder(kept.then_some(CHAT_POOL_IDLE))?;
    let client = chat_transport(builder, url)
        .connector_layer(opens.clone())
        .build()
        .map_err(|_| Error::Transport("HTTPS client setup"))?;
    Ok((client, kept))
}

/// Whether [`CHAT_KEPT_ENVIRONMENT`]'s value keeps the chat's connections
/// briefly: `on`, and nothing else.
fn chat_kept(value: Option<&str>) -> bool {
    value == Some("on")
}

/// [`http_client`] keeping no idle connection, so each request opens its
/// own: a speech piece asked again after it failed to start is never sent on
/// the connection that may have held it (#4338, lamp-3e83 on 29 Oct).
fn fresh_builder() -> Result<reqwest::ClientBuilder> {
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(tls()?)
        .https_only(!cfg!(test))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .read_timeout(STALL)
        .dns_resolver(race::Resolver(race::Race::lamps()))
        .pool_max_idle_per_host(0))
}

/// [`fresh_client`], its connector watched by `opens`.
fn fresh_client_watched(opens: &watch::Opens, url: &str) -> Result<reqwest::Client> {
    chat_transport(fresh_builder()?, url)
        .connector_layer(opens.clone())
        .build()
        .map_err(|_| Error::Transport("HTTPS client setup"))
}

fn chat_transport(builder: reqwest::ClientBuilder, url: &str) -> reqwest::ClientBuilder {
    if plain_local_allowed(url) {
        builder.no_proxy().https_only(false)
    } else {
        builder
    }
}

/// [`http_client`], with `idle` as its pool's idle limit when given, and then
/// at most one idle connection per host, so a warm still running when a chat
/// goes can't leave two pooled (El's P3 on #3115).
fn client_kept(idle: Option<Duration>) -> Result<reqwest::Client> {
    kept_builder(idle)?
        .build()
        .map_err(|_| Error::Transport("HTTPS client setup"))
}

fn kept_builder(idle: Option<Duration>) -> Result<reqwest::ClientBuilder> {
    let builder = reqwest::Client::builder()
        .tls_backend_preconfigured(tls()?)
        .https_only(!cfg!(test))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .read_timeout(STALL)
        // A name's addresses raced, its first to open kept first (#9658).
        .dns_resolver(race::Resolver(race::Race::lamps()));
    Ok(match idle {
        Some(idle) => builder.pool_idle_timeout(idle).pool_max_idle_per_host(1),
        None => builder,
    })
}

/// Send a JSON POST and check the status. The body is a string so that no
/// new `reqwest` feature (and lock entry) is needed.
async fn post(
    client: &reqwest::Client,
    url: &str,
    auth: (&'static str, &str),
    body: &serde_json::Value,
) -> Result<reqwest::Response> {
    post_reading_the_key(client, url, auth, body, false).await
}

/// [`post`], with Gemini's 400 for a bad key as [`Error::KeyInvalid`] when
/// `key_400` (#8420).
pub(crate) async fn post_reading_the_key(
    client: &reqwest::Client,
    url: &str,
    auth: (&'static str, &str),
    body: &serde_json::Value,
    key_400: bool,
) -> Result<reqwest::Response> {
    post_chat(client, url, auth, body, key_400, None).await
}

/// `LAMP_SECOND_CHAT_GZIP=on` (#9658, off unless set): a chat request to the
/// company relay goes with its JSON body gzip-compressed
/// (`content-encoding: gzip`); a person's own-key service never does. A spoken
/// turn's request is 23 to 35 KB, over the 10 segments (about 14.5 KB) a new or
/// idle TCP connection may send before its first acknowledgement, so it waits a
/// round trip more; compressed it fits the first flight. A compressed request
/// answered 400 or 415 is asked again plain at once; only when that plain one
/// is answered (2xx) is compression taken as refused, and that client's every
/// request after goes plain for the rest of the run. Any other answer, a 5xx
/// among them, is the request's own, as for a plain one.
pub const CHAT_GZIP_ENVIRONMENT: &str = "LAMP_SECOND_CHAT_GZIP";

/// Whether chat requests go compressed ([`CHAT_GZIP_ENVIRONMENT`]).
pub(crate) fn chat_gzip_on() -> bool {
    std::env::var(CHAT_GZIP_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// `body` gzip-compressed at the fastest level: the request's time is what
/// is saved, not its bytes alone.
pub(crate) fn gzipped(body: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(body)
        .expect("writing to a Vec cannot fail");
    encoder.finish().expect("finishing a Vec cannot fail")
}

async fn send_post(
    client: &reqwest::Client,
    url: &str,
    auth: (&'static str, &str),
    text: &str,
    gzip: bool,
) -> Result<reqwest::Response> {
    let request = client
        .post(url)
        .header(auth.0, auth.1)
        .header("content-type", "application/json");
    let request = if gzip {
        request
            .header("content-encoding", "gzip")
            .body(gzipped(text.as_bytes()))
    } else {
        request.body(text.to_owned())
    };
    tokio::time::timeout(CONNECT + STALL, request.send())
        .await
        .map_err(|_| Error::Timeout("request"))?
        .map_err(|error| {
            if error.is_timeout() {
                Error::Timeout("request")
            } else {
                Error::Transport("request")
            }
        })
}

/// [`post_reading_the_key`], with the body gzip-compressed when `gzip` is
/// the client's refusal latch ([`CHAT_GZIP_ENVIRONMENT`]) and it is not set.
pub(crate) async fn post_chat(
    client: &reqwest::Client,
    url: &str,
    auth: (&'static str, &str),
    body: &serde_json::Value,
    key_400: bool,
    gzip: Option<&std::sync::atomic::AtomicBool>,
) -> Result<reqwest::Response> {
    let text = body.to_string();
    let compress = gzip.is_some_and(|refused| !refused.load(std::sync::atomic::Ordering::Relaxed));
    let mut response = send_post(client, url, auth, &text, compress).await?;
    let first = response.status().as_u16();
    // Any answer but a 2xx or a 429 to a compressed request is asked again
    // plain, once: a service that can't read the body may say 400 or 415, or
    // 422 or a 5xx (Reviewer 1's HOLD on #10289). A 429 is its limit, not the
    // body's.
    if compress && !response.status().is_success() && first != 429 {
        // The refused answer is let go before the same request goes plain.
        drop(response);
        response = send_post(client, url, auth, &text, false).await?;
        if response.status().is_success()
            && let Some(refused) = gzip
        {
            refused.store(true, std::sync::atomic::Ordering::Relaxed);
            eprintln!(
                "lamp-voice second: the chat service refused a compressed request (HTTP {first}) and took it plain, so every one after goes plain ({CHAT_GZIP_ENVIRONMENT})"
            );
        }
    }
    // The share of the lamp's day used, on every answer, with
    // `LAMP_VOICE_DAY_SHED` (#7664): absent on a 2xx answer, not limited.
    crate::day_shed::heard(
        response
            .headers()
            .get(crate::day_shed::HEADER)
            .and_then(|value| value.to_str().ok()),
        response.status().is_success(),
    );
    if !response.status().is_success() {
        let status = response.status().as_u16();
        // Why it refused, as the service's codes alone (#1712: Gemini's chat
        // answered HTTP 400 ten times out of ten on 21 Oct, and nothing said
        // whether for the key, the model or the request).
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let head = refusal_head(response).await;
        let codes = refusal_codes(&head);
        if codes.is_empty() {
            eprintln!("lamp-voice second: a service answered HTTP {status}, naming no code");
        } else {
            eprintln!(
                "lamp-voice second: a service answered HTTP {status} ({})",
                codes.join(", ")
            );
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        if let Some(reset) = usage_limit(status, &head, retry_after, now) {
            match reset {
                Some(reset) => eprintln!(
                    "lamp-voice second: the service's usage limit (HTTP {status}, usage_limit) resets at {reset} (in {} s)",
                    reset - now
                ),
                None => eprintln!(
                    "lamp-voice second: the service's usage limit (HTTP {status}, usage_limit), no reset said"
                ),
            }
            return Err(Error::UsageLimit(reset));
        }
        if key_400 && status == 400 && gemini_key_invalid(&head) {
            return Err(Error::KeyInvalid);
        }
        return Err(Error::Status(status));
    }
    Ok(response)
}

/// An RFC 3339 time (`2026-11-17T00:00:00Z`, `…+07:00`, with or without
/// fractions of a second) as seconds since 1970 UTC; nothing for anything
/// else.
pub(crate) fn unix_of(text: &str) -> Option<i64> {
    let days = crate::local_time::day_of(text.get(..10)?)?;
    let rest = text.get(10..)?.strip_prefix(['T', 't'])?;
    let bytes = rest.as_bytes();
    if bytes.len() < 9 || bytes[2] != b':' || bytes[5] != b':' {
        return None;
    }
    let part = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = rest.get(range)?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (hour, minute, second) = (part(0..2)?, part(3..5)?, part(6..8)?);
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut zone = &rest[8..];
    if let Some(fraction) = zone.strip_prefix('.') {
        zone = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let east = match zone {
        "Z" | "z" => 0,
        _ => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let zone_part = |range: std::ops::Range<usize>| -> Option<i64> {
                let digits = zone.get(range)?;
                digits
                    .bytes()
                    .all(|byte| byte.is_ascii_digit())
                    .then(|| digits.parse().ok())?
            };
            if zone.len() != 6 || zone.as_bytes()[3] != b':' {
                return None;
            }
            sign * (zone_part(1..3)? * 3_600 + zone_part(4..6)? * 60)
        }
    };
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - east)
}

/// Whether Gemini's 400 refuses the key (#8420): its OpenAI-compatible
/// endpoint says "Please pass a valid API key" (seen live on 24 Nov, as an
/// object or a one-item array), its native API `API_KEY_INVALID`. Any other
/// 400 is the request's own.
fn gemini_key_invalid(head: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(head) else {
        return false;
    };
    let error = match &value {
        serde_json::Value::Array(items) => {
            &items.first().unwrap_or(&serde_json::Value::Null)["error"]
        }
        _ => &value["error"],
    };
    error["message"]
        .as_str()
        .is_some_and(|message| message.contains("valid API key"))
        || error["details"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|detail| detail["reason"] == "API_KEY_INVALID")
}

/// The longest `retry-after` taken as a reset: past it, no time is said.
const MOST_RETRY_AFTER: u64 = 30 * 86_400;

/// Whether a refusal is the relay's usage limit (#7346): a 429 whose body
/// names `usage_limit`, and when it comes back (`reset_at`, else
/// `retry_after` seconds from `now`), if it said. `None` for any other.
/// The body is [`refusal_head`]'s, at most [`REFUSAL_BYTES`]; one cut
/// there, or not the relay's, is no usage limit by its word.
fn usage_limit(
    status: u16,
    head: &[u8],
    retry_after: Option<u64>,
    now: i64,
) -> Option<Option<i64>> {
    if status != 429 {
        return None;
    }
    let value = serde_json::from_slice::<serde_json::Value>(head).ok()?;
    let error = match &value {
        serde_json::Value::Array(items) => &items.first()?["error"],
        _ => &value["error"],
    };
    if error["code"].as_str() != Some("usage_limit") {
        return None;
    }
    let reset = error["reset_at"].as_str().and_then(unix_of).or_else(|| {
        retry_after
            .filter(|seconds| *seconds <= MOST_RETRY_AFTER)
            .map(|seconds| now + seconds as i64)
    });
    Some(reset)
}

/// The most of a refusal's body [`refusal_head`] reads, and how long it waits.
const REFUSAL_BYTES: usize = 4 << 10;
const REFUSAL_WAIT: Duration = Duration::from_secs(1);
/// The most codes, and the longest, [`refusal_codes`] keeps.
const MOST_CODES: usize = 4;
const CODE_CHARS: usize = 40;
/// More digits than this and it's taken for a key, not a code: DeepSeek's
/// and Deepgram's keys are hex in one case, and no service's code has more
/// than a few (the reviewer on #2397).
const CODE_DIGITS: usize = 4;

/// A refusal's body, up to [`REFUSAL_BYTES`] or [`REFUSAL_WAIT`], whichever
/// comes first; empty if it breaks.
async fn refusal_head(mut response: reqwest::Response) -> Vec<u8> {
    let mut head = Vec::new();
    let _ = tokio::time::timeout(REFUSAL_WAIT, async {
        while head.len() < REFUSAL_BYTES {
            match response.chunk().await {
                Ok(Some(piece)) => head.extend_from_slice(&piece),
                _ => break,
            }
        }
    })
    .await;
    head.truncate(REFUSAL_BYTES);
    head
}

/// The codes a refusal names: Google's `error.status` and each
/// `error.details[].reason`, OpenAI's `error.code` and `error.type`. A
/// value is kept only when it reads as a code, in one case, of letters,
/// digits and `_`, `.` or `-`, at most [`CODE_CHARS`] and at most
/// [`CODE_DIGITS`] digits, so that no server's words reach the journal, nor
/// a string shaped like a key (mixed case, or many digits); at most
/// [`MOST_CODES`].
fn refusal_codes(body: &[u8]) -> Vec<String> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    // Google's OpenAI-compatible endpoint answers a refusal as a one-item
    // array, `[{"error": …}]` (the backend on #2133, 21 Oct).
    let error = match &value {
        serde_json::Value::Array(items) => {
            &items.first().unwrap_or(&serde_json::Value::Null)["error"]
        }
        _ => &value["error"],
    };
    let reasons = error["details"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|detail| &detail["reason"]);
    let mut codes = Vec::new();
    for candidate in [&error["status"], &error["code"], &error["type"]]
        .into_iter()
        .chain(reasons)
    {
        let Some(code) = candidate.as_str() else {
            continue;
        };
        let one_case = !code.chars().any(|c| c.is_ascii_lowercase())
            || !code.chars().any(|c| c.is_ascii_uppercase());
        let a_code = (1..=CODE_CHARS).contains(&code.len())
            && code.chars().any(|c| c.is_ascii_alphabetic())
            && code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            && one_case
            && code.chars().filter(|c| c.is_ascii_digit()).count() <= CODE_DIGITS;
        if a_code && !codes.iter().any(|kept| kept == code) && codes.len() < MOST_CODES {
            codes.push(code.to_owned());
        }
    }
    codes
}

/// A JSON `GET` with the key in `authorization` (a service's model list),
/// bounded as a request and at 1 MiB.
pub async fn get_json(url: &str, authorization: &str) -> Result<serde_json::Value> {
    fetch_json(url, Some(authorization)).await
}

/// The step a connection that didn't open names.
const OPENING: &str = "connection";

async fn fetch_json(url: &str, authorization: Option<&str>) -> Result<serde_json::Value> {
    fetch_json_on(&http_client()?, url, authorization).await
}

async fn fetch_json_on(
    client: &reqwest::Client,
    url: &str,
    authorization: Option<&str>,
) -> Result<serde_json::Value> {
    let mut request = client.get(url);
    if let Some(authorization) = authorization {
        request = request.header("authorization", authorization);
    }
    let mut response = tokio::time::timeout(CONNECT + STALL, request.send())
        .await
        .map_err(|_| Error::Timeout("request"))?
        .map_err(|error| {
            if error.is_connect() {
                Error::Transport(OPENING)
            } else {
                Error::Transport("request")
            }
        })?;
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    while let Some(piece) = chunk(&mut response).await? {
        bytes.extend(piece);
        if bytes.len() > 1 << 20 {
            return Err(Error::Protocol("answer length"));
        }
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Protocol("answer"))
}

/// The local socket a response came on: the same one again means the
/// connection was reused from the client's pool. HTTP/1.1 only here (no
/// `http2` feature), so one connection carries one request at a time.
pub(crate) fn local_socket(response: &reqwest::Response) -> Option<std::net::SocketAddr> {
    response
        .extensions()
        .get::<hyper_util::client::legacy::connect::HttpInfo>()
        .map(hyper_util::client::legacy::connect::HttpInfo::local_addr)
}

/// How many `GET`s the chat's warm sends at once ([`warm_get_raced`], #9658).
/// Slowness on the relay is per connection, not per address (Backend3,
/// c7648300163: on lamp-dbda's line one normal-route address opened fast on
/// 7 connects of 20, the other on 3), so one connection opened ahead is often
/// a slow one, and a kept connection stays as it was opened. Three at once,
/// the first whose answer is read to its end kept and the rest dropped, keep
/// a fast one far more often.
pub(crate) const WARM_RACE: usize = 3;

/// A connection opened ahead with a `GET` of `url` (#1712), unless `used`
/// says one went within `after`: at most `max` bytes of the answer are read,
/// so the connection goes back to the pool. The status, how long it took,
/// the connection's local socket, whether its answer was read to its end and
/// whether it keeps its connection ([`keeps_its_connection`]; only with both
/// is the connection kept); `None` when not due, or when it failed.
pub(crate) async fn warm_get(
    client: &reqwest::Client,
    used: &std::sync::Mutex<Option<std::time::Instant>>,
    after: Duration,
    url: &str,
    headers: &[(&'static str, &str)],
    max: usize,
) -> Option<(u16, Duration, Option<std::net::SocketAddr>, bool, bool)> {
    warm_gets(std::slice::from_ref(client), used, after, url, headers, max)
        .await
        .map(|(_, warmed)| warmed)
}

/// [`warm_get`] raced over `clients`, one `GET` on each at once (the chat's:
/// its own client and [`WARM_RACE`] − 1 more, made alike). Each client has a
/// pool of its own, so no `GET` waits on another's connection (the
/// Reviewer-lead's HOLD on #10371: three `GET`s on one pool handed the
/// winner's connection to a loser still opening, and dropping the loser
/// closed it). The first whose answer is read to its end on a connection
/// that stays (not told to close) is given back with its index; its client
/// keeps that connection, and the caller keeps that client and drops the
/// rest with theirs. One read whole but closing is given back only when none
/// stays. `None` when not due, or when every one failed.
pub(crate) async fn warm_get_raced(
    clients: &[reqwest::Client],
    used: &std::sync::Mutex<Option<std::time::Instant>>,
    after: Duration,
    url: &str,
    headers: &[(&'static str, &str)],
    max: usize,
) -> Option<(
    usize,
    (u16, Duration, Option<std::net::SocketAddr>, bool, bool),
)> {
    warm_gets(clients, used, after, url, headers, max).await
}

async fn warm_gets(
    clients: &[reqwest::Client],
    used: &std::sync::Mutex<Option<std::time::Instant>>,
    after: Duration,
    url: &str,
    headers: &[(&'static str, &str)],
    max: usize,
) -> Option<(
    usize,
    (u16, Duration, Option<std::net::SocketAddr>, bool, bool),
)> {
    let began = std::time::Instant::now();
    {
        let mut used = used.lock().ok()?;
        if used.is_some_and(|at| began.duration_since(at) < after) {
            return None;
        }
        *used = Some(began);
    }
    let mut gets: futures_util::stream::FuturesUnordered<_> =
        clients
            .iter()
            .enumerate()
            .map(|(at, client)| async move {
                (at, one_warm_get(client, url, headers, max, began).await)
            })
            .collect();
    let mut first = None;
    while let Some((at, warmed)) = futures_util::StreamExt::next(&mut gets).await {
        match warmed {
            // Read to its end on a connection that stays: it's back in its
            // client's pool. The rest are dropped here, closing theirs.
            Some(warmed) if warmed.3 && warmed.4 => return Some((at, warmed)),
            // Read whole but told to close, or not read whole: given back
            // only if none stays (the Reviewer-lead's P2 on #10371).
            Some(warmed) => {
                first.get_or_insert((at, warmed));
            }
            None => {}
        }
    }
    first
}

/// One of [`warm_get`]'s `GET`s, timed from `began`.
async fn one_warm_get(
    client: &reqwest::Client,
    url: &str,
    headers: &[(&'static str, &str)],
    max: usize,
    began: std::time::Instant,
) -> Option<(u16, Duration, Option<std::net::SocketAddr>, bool, bool)> {
    let request = headers
        .iter()
        .fold(client.get(url), |request, (name, value)| {
            request.header(*name, *value)
        });
    let mut response = tokio::time::timeout(CONNECT + STALL, request.send())
        .await
        .ok()?
        .ok()?;
    let status = response.status().as_u16();
    let socket = local_socket(&response);
    let keeps = keeps_its_connection(&response);
    let mut read = 0;
    let mut ended = false;
    while read <= max {
        match tokio::time::timeout(STALL, response.chunk()).await {
            Ok(Ok(Some(bytes))) => read += bytes.len(),
            Ok(Ok(None)) => {
                ended = true;
                break;
            }
            _ => break,
        }
    }
    Some((status, began.elapsed(), socket, ended, keeps))
}

/// Whether `response` leaves its connection for another request: not with
/// `connection: close`.
pub(crate) fn keeps_its_connection(response: &reqwest::Response) -> bool {
    !response
        .headers()
        .get(reqwest::header::CONNECTION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("close"))
}

/// The next piece of a streamed body; `None` at its end.
async fn chunk(response: &mut reqwest::Response) -> Result<Option<Vec<u8>>> {
    let next = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            Error::Timeout("response")
        } else {
            Error::Transport("response")
        }
    })?;
    Ok(next.map(|bytes| bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A local service whose first connection answers each request
    /// `slow_first` late and the rest at once, keeping every connection; it
    /// says which connection (by accept order, from 0) answered each request.
    async fn first_slow(slow_first: Duration) -> (String, Arc<std::sync::Mutex<Vec<usize>>>) {
        answering(slow_first, false, Duration::ZERO).await
    }

    /// A local service whose first connection answers `first` late, saying
    /// `connection: close` with `first_closes`, and the rest `rest` late,
    /// keeping theirs; it says which connection answered each request.
    async fn answering(
        first: Duration,
        first_closes: bool,
        rest: Duration,
    ) -> (String, Arc<std::sync::Mutex<Vec<usize>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/models", listener.local_addr().unwrap());
        let served = Arc::new(std::sync::Mutex::new(Vec::new()));
        let told = served.clone();
        tokio::spawn(async move {
            for index in 0.. {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let told = told.clone();
                tokio::spawn(async move {
                    let mut buffer = vec![0_u8; 4096];
                    loop {
                        let mut asked = Vec::new();
                        while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
                            match socket.read(&mut buffer).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => asked.extend_from_slice(&buffer[..n]),
                            }
                        }
                        tokio::time::sleep(if index == 0 { first } else { rest }).await;
                        told.lock().unwrap().push(index);
                        let closes = index == 0 && first_closes;
                        let answer: &[u8] = if closes {
                            b"HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{}"
                        } else {
                            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}"
                        };
                        if socket.write_all(answer).await.is_err() || closes {
                            return;
                        }
                    }
                });
            }
        });
        (url, served)
    }

    /// Three clients alike, each with a pool of its own, as the chat races.
    fn three(make: impl Fn() -> reqwest::Client) -> Vec<reqwest::Client> {
        (0..WARM_RACE).map(|_| make()).collect()
    }

    /// #9658 (Backend3, c7648300163: slowness is per connection): the chat's
    /// raced warm comes back with the first connection read whole, and the
    /// winner's client sends the next request on that fast connection.
    #[tokio::test]
    async fn the_chats_raced_warm_keeps_a_fast_connection_for_the_next_request() {
        let slow = Duration::from_millis(400);
        let (url, served) = first_slow(slow).await;
        let clients = three(|| client_kept(Some(CHAT_POOL_IDLE)).unwrap());
        let used = std::sync::Mutex::new(None);
        let (winner, (status, took, _, ended, _)) =
            warm_get_raced(&clients, &used, Duration::ZERO, &url, &[], 1024)
                .await
                .expect("warmed");
        assert_eq!((status, ended), (200, true));
        assert!(
            took < slow,
            "the first read whole, not the slow one: {took:?}"
        );
        let next = clients[winner].get(&url).send().await.unwrap();
        assert_eq!(next.status(), 200);
        drop(next.bytes().await);
        let served = served.lock().unwrap().clone();
        assert_ne!(
            served.last(),
            Some(&0),
            "the next request on a fast connection: {served:?}"
        );
    }

    /// The Reviewer-lead's P2 on #10371: a first answer read whole but told to
    /// close loses to a later one whose connection stays, so the warm keeps a
    /// connection and the next request goes on it.
    #[tokio::test]
    async fn a_raced_warm_prefers_a_connection_that_stays_to_a_faster_closing_one() {
        let (url, served) = answering(Duration::ZERO, true, Duration::from_millis(60)).await;
        let clients = three(|| client_kept(Some(CHAT_POOL_IDLE)).unwrap());
        let used = std::sync::Mutex::new(None);
        let (winner, (status, _, _, ended, keeps)) =
            warm_get_raced(&clients, &used, Duration::ZERO, &url, &[], 1024)
                .await
                .expect("warmed");
        assert_eq!((status, ended, keeps), (200, true, true));
        let next = clients[winner].get(&url).send().await.unwrap();
        drop(next.bytes().await);
        let served = served.lock().unwrap().clone();
        assert_ne!(
            served.last(),
            Some(&0),
            "on a connection that stayed: {served:?}"
        );
    }

    /// A connector that opens its first connection at once and starts every
    /// later one `late` after it was asked, across all the clients it's given
    /// to: a slow open, as Backend3 measured it.
    #[derive(Clone)]
    struct Late {
        late: Duration,
        asked: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl<S> tower_layer::Layer<S> for Late {
        type Service = LateService<S>;
        fn layer(&self, inner: S) -> LateService<S> {
            LateService {
                inner,
                late: self.clone(),
            }
        }
    }

    #[derive(Clone)]
    struct LateService<S> {
        inner: S,
        late: Late,
    }

    impl<S, R> tower_service::Service<R> for LateService<S>
    where
        S: tower_service::Service<R>,
        S::Future: Send + 'static,
    {
        type Response = S::Response;
        type Error = S::Error;
        type Future = std::pin::Pin<
            Box<
                dyn std::future::Future<Output = std::result::Result<S::Response, S::Error>> + Send,
            >,
        >;

        fn poll_ready(
            &mut self,
            context: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::result::Result<(), S::Error>> {
            self.inner.poll_ready(context)
        }

        fn call(&mut self, request: R) -> Self::Future {
            let nth = self
                .late
                .asked
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let late = self.late.late;
            let opening = self.inner.call(request);
            Box::pin(async move {
                if nth > 0 {
                    tokio::time::sleep(late).await;
                }
                opening.await
            })
        }
    }

    /// A local service answering each connection's first request at once and
    /// its later ones `later` late, as a relay's round trip on a slow path
    /// would; it says which connection answered each request.
    async fn first_at_once(later: Duration) -> (String, Arc<std::sync::Mutex<Vec<usize>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/models", listener.local_addr().unwrap());
        let served = Arc::new(std::sync::Mutex::new(Vec::new()));
        let told = served.clone();
        tokio::spawn(async move {
            for index in 0.. {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let told = told.clone();
                tokio::spawn(async move {
                    let mut buffer = vec![0_u8; 4096];
                    for nth in 0.. {
                        let mut asked = Vec::new();
                        while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
                            match socket.read(&mut buffer).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => asked.extend_from_slice(&buffer[..n]),
                            }
                        }
                        if nth > 0 {
                            tokio::time::sleep(later).await;
                        }
                        told.lock().unwrap().push(index);
                        let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}";
                        if socket.write_all(answer).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (url, served)
    }

    /// The Reviewer-lead's HOLD on #10371: with the losers still opening when
    /// the winner's answer is read, three `GET`s on one pool handed the
    /// winner's connection to a loser and closed it. Racing three clients, the
    /// winner's client keeps its own connection, and the next request goes on
    /// it.
    #[tokio::test]
    async fn the_winners_connection_stays_when_the_losers_are_still_opening() {
        let (url, served) = first_at_once(Duration::from_millis(150)).await;
        let late = Late {
            late: Duration::from_millis(300),
            asked: Arc::default(),
        };
        let clients = three(|| {
            kept_builder(Some(CHAT_POOL_IDLE))
                .unwrap()
                .connector_layer(late.clone())
                .build()
                .unwrap()
        });
        let used = std::sync::Mutex::new(None);
        let (winner, (status, _, _, ended, keeps)) =
            warm_get_raced(&clients, &used, Duration::ZERO, &url, &[], 1024)
                .await
                .expect("warmed");
        assert_eq!((status, ended, keeps), (200, true, true));
        let kept = clients[winner].clone();
        drop(clients);
        tokio::time::sleep(Duration::from_millis(800)).await;
        let next = kept.get(&url).send().await.unwrap();
        drop(next.bytes().await);
        assert_eq!(
            *served.lock().unwrap(),
            vec![0, 0],
            "the warm and the next request on the first connection"
        );
    }

    /// The same service with one `GET` ahead (speech's, Gemini's): the slow
    /// first connection is the one kept, which the race is for.
    #[tokio::test]
    async fn a_single_warm_keeps_whatever_its_one_connection_was() {
        let slow = Duration::from_millis(400);
        let (url, served) = first_slow(slow).await;
        let client = client_kept(Some(CHAT_POOL_IDLE)).unwrap();
        let used = std::sync::Mutex::new(None);
        let (_, took, ..) = warm_get(&client, &used, Duration::ZERO, &url, &[], 1024)
            .await
            .expect("warmed");
        assert!(took >= slow, "{took:?}");
        let next = client.get(&url).send().await.unwrap();
        drop(next.bytes().await);
        assert_eq!(
            *served.lock().unwrap(),
            vec![0, 0],
            "both on the slow first connection"
        );
    }

    #[test]
    fn the_proxy_url_ending_in_ai_gets_v1() {
        assert_eq!(
            openai_base("https://campaign-api.autonomous.ai/api/v1/ai/"),
            "https://campaign-api.autonomous.ai/api/v1/ai/v1"
        );
        assert_eq!(
            openai_base("https://campaign-api.autonomous.ai/api/v1/ai/v1"),
            "https://campaign-api.autonomous.ai/api/v1/ai/v1"
        );
        assert_eq!(
            openai_base("https://api.openai.com/v1/"),
            "https://api.openai.com/v1"
        );
        assert_eq!(
            openai_base("https://example.com/ai"),
            "https://example.com/ai"
        );
    }

    #[test]
    fn a_refusal_names_its_codes_and_none_of_its_words() {
        // Google's answer to a key it doesn't know.
        let google = br#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#;
        assert_eq!(
            refusal_codes(google),
            ["INVALID_ARGUMENT", "API_KEY_INVALID"]
        );
        // OpenAI's form, as DeepSeek and OpenRouter answer.
        let openai = br#"{"error":{"message":"The model `x` does not exist","type":"invalid_request_error","code":"model_not_found"}}"#;
        assert_eq!(
            refusal_codes(openai),
            ["model_not_found", "invalid_request_error"]
        );
        // Words, a mixed-case string like a key, a long one, a number:
        // none is a code.
        let words = br#"{"error":{"status":"the key sk-ab12 was refused","code":"sk3XyZ9qLm2PwR8tVb7N","type":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","details":[{"reason":42}]}}"#;
        assert!(refusal_codes(words).is_empty());
        // Keys in one case, as DeepSeek's and Deepgram's are: too many digits.
        let deepseek_like = br#"{"error":{"code":"sk-0123456789abcdef0123456789abcdef"}}"#;
        assert!(refusal_codes(deepseek_like).is_empty());
        let hex_40 = br#"{"error":{"status":"0123456789abcdef0123456789abcdef01234567"}}"#;
        assert!(refusal_codes(hex_40).is_empty());
        // Google's OpenAI-compatible endpoint, as an array of one.
        let array = br#"[{"error":{"code":400,"message":"Missing or invalid Authorization header.","status":"INVALID_ARGUMENT"}}]"#;
        assert_eq!(refusal_codes(array), ["INVALID_ARGUMENT"]);
        assert!(refusal_codes(b"[]").is_empty());
        // Not JSON, or JSON without an error.
        assert!(refusal_codes(b"<html>Bad Gateway</html>").is_empty());
        assert!(refusal_codes(br#"{"status":0,"message":"no"}"#).is_empty());
    }

    /// #7346: the relay's usage-limit 429 (Backend, #1711), its reset read
    /// from `reset_at`, else `retry-after` from now; any other refusal,
    /// or a body that isn't the relay's, is no usage limit.
    #[test]
    fn a_429_naming_usage_limit_is_a_usage_limit_with_its_reset() {
        let relay = br#"{"error":{"code":"usage_limit","message":"Usage limit reached.","reset_at":"2026-11-17T00:00:00Z","type":"service_error"}}"#;
        let now = 1_794_800_000;
        assert_eq!(
            usage_limit(429, relay, None, now),
            Some(Some(1_794_873_600))
        );
        assert_eq!(
            usage_limit(429, relay, Some(60), now),
            Some(Some(1_794_873_600)),
            "reset_at first"
        );
        let no_reset = br#"{"error":{"code":"usage_limit","type":"service_error"}}"#;
        assert_eq!(
            usage_limit(429, no_reset, Some(3_600), now),
            Some(Some(now + 3_600))
        );
        assert_eq!(usage_limit(429, no_reset, None, now), Some(None));
        let bad_reset = br#"{"error":{"code":"usage_limit","reset_at":"tomorrow"}}"#;
        assert_eq!(usage_limit(429, bad_reset, None, now), Some(None));
        assert_eq!(usage_limit(503, relay, None, now), None);
        assert_eq!(usage_limit(429, b"", Some(60), now), None);
        assert_eq!(usage_limit(429, b"<html>Too Many</html>", None, now), None);
        let burst = br#"{"error":{"code":"rate_limit_exceeded"}}"#;
        assert_eq!(usage_limit(429, burst, Some(1), now), None);
    }

    #[test]
    fn rfc_3339_times_are_read_and_anything_else_is_not() {
        for text in [
            "2026-11-17T00:00:00Z",
            "2026-11-17T00:00:00.123Z",
            "2026-11-17T07:00:00+07:00",
            "2026-11-16T19:00:00-05:00",
        ] {
            assert_eq!(unix_of(text), Some(1_794_873_600), "{text}");
        }
        for text in [
            "",
            "tomorrow",
            "2026-11-17",
            "2026-11-17T25:00:00Z",
            "2026-11-17T00:00:00",
        ] {
            assert_eq!(unix_of(text), None, "{text}");
        }
    }

    #[test]
    fn errors_say_the_step_and_nothing_else() {
        assert_eq!(Error::Status(401).to_string(), "service answered HTTP 401");
        assert_eq!(Error::Timeout("connect").to_string(), "connect timed out");
    }
}
