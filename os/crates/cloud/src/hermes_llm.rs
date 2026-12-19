//! The lamp's DeepSeek for Hermes on the lamp (#5978, part 2): a forwarder
//! on `127.0.0.1:`[`PORT`] that hands Hermes' chat requests to the
//! Autonomous relay's DeepSeek with the voice's key, which pai-cloud
//! already holds (its unit's `LoadCredential=key`). Hermes is given only a
//! local token ([`TOKEN_FILE`]), so the relay's key is never in a file
//! Hermes, or a command Hermes runs, can read.
//!
//! OpenClaw on the lamp (#6226) chats through the same forwarder, port,
//! token and paths (its provider `lampos`, base
//! `http://127.0.0.1:7741/v1/deepseek`).
//!
//! Served, with the token as the bearer:
//! - `POST /v1/deepseek/chat/completions`: to `<relay>/chat/completions`,
//!   the answer streamed back as it comes (Server-Sent Events included);
//! - `POST /v1/deepseek/responses`: OpenAI's Responses API, for Codex
//!   ([`responses`]): made a chat and sent the chat's way (the relay or the
//!   person's own model), its stream sent back as Responses events;
//! - `GET /v1/deepseek/models`: to `<relay>/models`;
//! - `GET /v1/search/<search token>/search?q=…&format=json`: a web search,
//!   answered in SearXNG's JSON shape ([`search`]), with its own token
//!   ([`SEARCH_TOKEN_FILE`]) in the path, as the engines' SearXNG clients
//!   send no header;
//! - `POST /v1/deepseek/v1/messages` and `…/v1/messages/count_tokens`:
//!   Anthropic's Messages API for Claude Code (its `ANTHROPIC_BASE_URL` the
//!   base above), made a chat and sent as one ([`messages`]); the token in
//!   `x-api-key` too;
//! - `POST /v1/deepseek/v1beta/models/{model}:generateContent`,
//!   `…:streamGenerateContent?alt=sse` and `…:countTokens`: Google's Gemini
//!   API for Gemini CLI (its `GOOGLE_GEMINI_BASE_URL` the base above), made
//!   a chat and sent as one ([`gemini`]), matched by prefix as the model is
//!   in the path; the token in `x-goog-api-key` too.
//!
//! Anything else is 404, a wrong or missing token 401, a chat for any
//! model but [`MODEL`] 400. A body is at most [`MOST_BODY`]; at most
//! [`AT_ONCE`] requests run at once and [`PER_MINUTE`] start in a minute,
//! both taken before a body is read. No body, token or key is ever logged.
//!
//! For the voice's share of the day (#7342, [`Meter`]), each relay
//! answer's day used (`X-Usage-Day-Used`) and each chat answer's `usage` are
//! kept in `day-used.json` in the state folder, for pai-skills' bound on
//! skills' runs (`pai_skills::relay_share`), and each chat answer has one
//! journal line of its numbers. Only read: every request is forwarded as
//! before. Off, nothing is read, kept or said.
//!
//! With `PAI_OWN_KEYS=on` and a person's own model key ([`OwnKeys`],
//! #8735, `docs/own-keys.md`), a chat goes to their model in place of the
//! relay: the one the voice uses, in `pai_msgs::own_model::PRECEDENCE`, and
//! only once its check at `keys.set` saw it make a tool call. The agent
//! still asks for [`MODEL`]; `model` is changed to theirs, the body and the
//! stream pass as they are, `/models` is answered here with [`MODEL`], and
//! the relay's day is not counted. A hearing or voice key alone, no model
//! key, or no tool call: the relay, as before. Their endpoint refusing the
//! key (401, 403) before anything is passed: that request goes to the
//! relay, said once. The route is read and said once, at pai-cloud's
//! start; never a key.
//!
//! The reasoning agents' own model, when the app set one (#10758,
//! `agents.model.set`, credentials `own_agents_<file>`), takes every chat but
//! a think-fast one; a think-fast chat keeps the route above. None set (the
//! default): the agents share it, exactly as before. Said once at the start
//! too; never a key.
//!
//! One engine's own model (#10758 part 2, `pai_msgs::own_model::ENGINES`,
//! credentials `own_engine_<engine>_<file>`) takes that engine's chats but
//! a think-fast one. An engine is known by its own token
//! ([`ENGINE_TOKEN_PREFIX`]`<engine>`, beside [`TOKEN_FILE`]): its chat goes
//! to its own model, else the agents' above, else the fast brain's, else the
//! relay. [`TOKEN_FILE`]'s token, Hermes', takes the agents' route as
//! before; none set, every token routes exactly as before.
//!
//! Think-fast requests carry the local-only `x-lamp-think-fast: 1` header.
//! Only these requests get `thinking:{type:disabled}` on a DeepSeek route
//! (including a relay fallback); own non-DeepSeek bodies stay plain. The
//! marker is never forwarded, and ordinary agent bodies stay unchanged.
use pai_msgs::own_model::{self, Model};
use serde_json::Value;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The forwarder's port, on loopback only. Not used by any other lampOS
/// part (deploy/product), nor by Hermes' own (8642, 8645).
pub const PORT: u16 = 7741;
/// The local token's file, in pai-cloud's state folder
/// (`/var/lib/pai-cloud`, `lampos`'s, 0700): 0600, made once.
pub const TOKEN_FILE: &str = "hermes-token";
/// The web search's own token's file, beside [`TOKEN_FILE`] and made the
/// same way: a token of its own, as it is sent in the search's path, where
/// the chat's token must never be.
pub const SEARCH_TOKEN_FILE: &str = "search-token";
/// Each task engine's own token's file (#10758 part 2), beside
/// [`TOKEN_FILE`] and made the same way: `engine-token-<engine>`, one per
/// `pai_msgs::own_model::ENGINES`, each unlike the chat's, the search's and
/// every other engine's, so the forwarder knows which engine asks.
pub const ENGINE_TOKEN_PREFIX: &str = "engine-token-";
/// The paths served, under Hermes' base `http://127.0.0.1:7741/v1/deepseek`.
pub const CHAT_PATH: &str = "/v1/deepseek/chat/completions";
pub const MODELS_PATH: &str = "/v1/deepseek/models";
/// Codex's (0.165 calls only `<base_url>/responses`), [`responses`].
pub const RESPONSES_PATH: &str = "/v1/deepseek/responses";
/// Claude Code's paths under the same base ([`messages`]).
pub const MESSAGES_PATH: &str = "/v1/deepseek/v1/messages";
pub const COUNT_PATH: &str = "/v1/deepseek/v1/messages/count_tokens";
/// The company relay's DeepSeek, as the voice reaches it from the product
/// `second.json` (`llm_base_url` `…/api/v1/ai`, `second_config.rs`'s
/// `relay_deepseek`).
pub const COMPANY_DEEPSEEK: &str = "https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek";
const COMPANY_RELAY_HOST: &str = "campaign-api.autonomous.ai";

/// The largest request body forwarded.
pub const MOST_BODY: usize = 2 * 1024 * 1024;
/// The largest request head read.
const MOST_HEAD: usize = 16 * 1024;
/// Requests forwarded at the same time.
pub const AT_ONCE: usize = 4;
/// Requests started in any minute.
pub const PER_MINUTE: usize = 60;
/// Connections accepted but not yet read through, so no more than this
/// many bodies of [`MOST_BODY`] are ever held at once.
pub const UNREAD_AT_ONCE: usize = 16;
/// The only model asked: the voice's DeepSeek model, on the voice's key.
pub const MODEL: &str = "deepseek-flash";
/// The head, then the body, must arrive within these.
const HEAD_WITHIN: Duration = Duration::from_secs(10);
const BODY_WITHIN: Duration = Duration::from_secs(30);
/// At a stop (SIGTERM), how long the chats in flight are given to end
/// before pai-cloud exits: well inside systemd's stop timeout (90 s, the
/// default: `pai-cloud.service` sets no `TimeoutStopSec=`).
pub const DRAIN_ON_STOP: Duration = Duration::from_secs(10);
/// A refused request's unread rest is drained at most this long.
const DRAIN_WITHIN: Duration = Duration::from_secs(1);
/// Each write to the caller must be taken within this.
const WRITE_WITHIN: Duration = Duration::from_secs(30);
/// The relay: a connection, each read of its answer, and the whole answer.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);
const READ_WITHIN: Duration = Duration::from_secs(120);
const ANSWER_WITHIN: Duration = Duration::from_secs(600);

/// The relay's DeepSeek base from the voice's `second.json` text, as the
/// voice works it out: its `deepseek_base_url`, else the company relay's
/// DeepSeek under its `llm_base_url`. [`COMPANY_DEEPSEEK`] without either,
/// or with no file. Only ever on the company relay's host: a base on any
/// other host is never given the voice's key, whatever the file says.
pub fn relay_base(second_json: Option<&str>) -> String {
    #[derive(serde::Deserialize, Default)]
    struct Second {
        #[serde(default)]
        deepseek_base_url: Option<String>,
        #[serde(default)]
        llm_base_url: String,
    }
    let second: Second = second_json
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    if let Some(base) = second
        .deepseek_base_url
        .map(|base| base.trim().trim_end_matches('/').to_owned())
        .filter(|base| on_company_relay(base))
    {
        return base;
    }
    let llm = second.llm_base_url.trim();
    if on_company_relay(llm) {
        let base = llm.trim_end_matches('/');
        return if base.ends_with("/ai") {
            format!("{base}/v1/deepseek")
        } else {
            format!("{base}/deepseek")
        };
    }
    COMPANY_DEEPSEEK.to_owned()
}

/// HTTPS on exactly [`COMPANY_RELAY_HOST`] (no port, no user part).
fn on_company_relay(base: &str) -> bool {
    base.strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        == Some(COMPANY_RELAY_HOST)
}

/// `bytes` written to the caller within [`WRITE_WITHIN`].
async fn send(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    tokio::time::timeout(WRITE_WITHIN, stream.write_all(bytes))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

fn plain(token: &str) -> bool {
    (32..=128).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The local token in `dir`'s [`TOKEN_FILE`]: the one kept, or a new one
/// (32 random bytes, hex) made and kept 0600 when there is none.
pub fn token(dir: &Path) -> io::Result<String> {
    kept_token(dir, TOKEN_FILE)
}

/// The web search's token in `dir`'s [`SEARCH_TOKEN_FILE`], kept or made as
/// [`token`] is; never the chat's token (one equal to it is made anew).
pub fn search_token(dir: &Path) -> io::Result<String> {
    let chat = token(dir)?;
    kept_apart(dir, SEARCH_TOKEN_FILE, &[chat])
}

/// Each engine's token in `dir`'s [`ENGINE_TOKEN_PREFIX`]`<engine>`, kept
/// or made as [`token`] is (#10758 part 2); never the chat's, the search's
/// or another engine's (one equal is made anew).
pub fn engine_tokens(dir: &Path) -> io::Result<Vec<(&'static str, String)>> {
    let mut taken = vec![token(dir)?, search_token(dir)?];
    let mut tokens = Vec::new();
    for engine in own_model::ENGINES {
        let token = kept_apart(dir, &format!("{ENGINE_TOKEN_PREFIX}{engine}"), &taken)?;
        taken.push(token.clone());
        tokens.push((engine, token));
    }
    Ok(tokens)
}

/// [`kept_token`], made anew once when it equals one of `taken`.
fn kept_apart(dir: &Path, file: &str, taken: &[String]) -> io::Result<String> {
    let token = kept_token(dir, file)?;
    if !taken.contains(&token) {
        return Ok(token);
    }
    std::fs::remove_file(dir.join(file))?;
    kept_token(dir, file)
}

fn kept_token(dir: &Path, file: &str) -> io::Result<String> {
    let path = dir.join(file);
    match std::fs::read_to_string(&path) {
        Ok(kept) if plain(kept.trim()) => return Ok(kept.trim().to_owned()),
        Ok(_) => std::fs::remove_file(&path)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut bytes = [0u8; 32];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| io::Error::other("no random bytes"))?;
    let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    std::io::Write::write_all(&mut file, format!("{token}\n").as_bytes())?;
    file.sync_all()?;
    Ok(token)
}

/// Equal, in a time that doesn't depend on where they differ.
fn same(given: &[u8], token: &[u8]) -> bool {
    if given.len() != token.len() {
        return false;
    }
    given
        .iter()
        .zip(token)
        .fold(0u8, |differ, (a, b)| differ | (a ^ b))
        == 0
}

/// Only a peer on this lamp is answered.
pub fn admits(peer: SocketAddr) -> bool {
    peer.ip().is_loopback()
}

/// Calls started (or waiting for their turn) in the last minute: at most
/// `most` of them, each at least `spaced` after the one before.
struct Started {
    at: Vec<Instant>,
    most: usize,
    spaced: Duration,
}

impl Started {
    /// The chat's: [`PER_MINUTE`], none waiting.
    fn chat() -> Self {
        Self::new(PER_MINUTE, Duration::ZERO)
    }

    fn new(most: usize, spaced: Duration) -> Self {
        Self {
            at: Vec::new(),
            most,
            spaced,
        }
    }

    /// The wait before the next call may start, its start kept; none when
    /// the minute's `most` are used or another call already waits its turn.
    fn take(&mut self, now: Instant) -> Option<Duration> {
        self.at.retain(|at| *at + Duration::from_secs(60) > now);
        if self.at.len() >= self.most {
            return None;
        }
        let next = self
            .at
            .iter()
            .max()
            .map_or(now, |last| (*last + self.spaced).max(now));
        let wait = next - now;
        if wait > self.spaced {
            return None;
        }
        self.at.push(next);
        Some(wait)
    }
}

/// Root's keys helper's folder (`pai_setup::keys::FOLDER`): root's alone,
/// 0700. pai-cloud never reads it; its unit hands in only the model
/// services' files, one credential each.
pub const OWN_FOLDER: &str = "/etc/pai/voice/own";

/// The person's own model key and what goes with it (#8735), as pai-cloud's
/// unit hands them in: each model service's `.key`, `.url`, `.model` and
/// `.checked` from [`OWN_FOLDER`] as the credential `own_<file>`
/// (`LoadCredential=own_<file>:<folder>/<file>`), blank (`SetCredential=`)
/// when there is none, so pai-cloud always starts. No hearing or voice key
/// is handed in. Read once, at pai-cloud's start: systemd copies a
/// credential then, so the keys helper restarts pai-cloud after a model
/// key's change.
#[derive(Debug, Clone)]
pub struct OwnKeys {
    dir: PathBuf,
    /// Whose files: `None` the fast brain's (`own_`), `agents` the
    /// reasoning agents' ([`AGENTS_PREFIX`], #10758), or an engine's
    /// ([`ENGINE_PREFIX`]`<engine>_`, #10758 part 2).
    level: Option<&'static str>,
}

/// The reasoning agents' own model (#10758): the keys helper keeps it in
/// this folder beside [`OWN_FOLDER`] (never in it: the voice loads that one
/// whole), with the same file names, and pai-cloud's unit hands each file
/// in as `own_agents_<file>`.
pub const AGENTS_FOLDER: &str = "/etc/pai/voice/agents";
/// Its credentials' prefix.
pub const AGENTS_PREFIX: &str = "own_agents_";
/// One engine's own model (#10758 part 2): the keys helper keeps it in
/// `<AGENTS_FOLDER>/<engine>`, and pai-cloud's unit hands each file in as
/// `own_engine_<engine>_<file>`.
pub const ENGINE_PREFIX: &str = "own_engine_";

/// The files of each model service pai-cloud's unit hands in, each the
/// credential `own_<file>` ([`OwnKeys`]).
pub fn handed_in() -> Vec<String> {
    own_model::PRECEDENCE
        .into_iter()
        .flat_map(|model| {
            let id = model.id();
            let url = matches!(model, Model::OpenAiCompatible | Model::DeepSeek);
            [
                Some(format!("{id}.key")),
                url.then(|| format!("{id}.url")),
                model.has_model_file().then(|| format!("{id}.model")),
                Some(format!("{id}.checked")),
            ]
        })
        .flatten()
        .collect()
}

impl OwnKeys {
    /// The unit's credentials folder (`$CREDENTIALS_DIRECTORY`).
    pub fn credentials(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            level: None,
        }
    }

    /// A level's own model's files: `agents` (#10758) or an engine's
    /// (#10758 part 2).
    fn level(&self, level: &'static str) -> Self {
        Self {
            dir: self.dir.clone(),
            level: Some(level),
        }
    }

    /// The reasoning agents' own model's files (#10758).
    fn agents(&self) -> Self {
        self.level("agents")
    }

    /// The credentials' prefix.
    fn prefix(&self) -> String {
        match self.level {
            None => "own_".to_owned(),
            Some("agents") => AGENTS_PREFIX.to_owned(),
            Some(engine) => format!("{ENGINE_PREFIX}{engine}_"),
        }
    }

    /// One file's text, trimmed; `None` when there is none, or it is the
    /// unit's blank fallback.
    fn read(&self, name: &str) -> Result<Option<String>, ()> {
        match std::fs::read_to_string(self.dir.join(format!("{}{name}", self.prefix()))) {
            Ok(text) if text.trim().is_empty() => Ok(None),
            Ok(text) => Ok(Some(text.trim().to_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(()),
        }
    }

    /// The person's own model the agent chats with, or why the relay.
    fn route(&self) -> Result<OwnRoute, String> {
        let Some(model) = own_model::PRECEDENCE
            .into_iter()
            .find(|model| !matches!(self.read(&format!("{}.key", model.id())), Ok(None)))
        else {
            return Err("no model key of the person's".into());
        };
        let id = model.id();
        let unread = |what: &str| format!("the person's {id} {what} can't be read");
        let key = self
            .read(&format!("{id}.key"))
            .ok()
            .flatten()
            .ok_or_else(|| unread("key"))?;
        let kept_url = self
            .read(&format!("{id}.url"))
            .map_err(|()| unread("URL"))?;
        let base = match (model.base(), kept_url) {
            (_, Some(url)) if url_taken(&url) => url,
            (_, Some(_)) | (None, None) => return Err(unread("URL")),
            (Some(base), None) => base.to_owned(),
        };
        let name = if model.has_model_file() {
            self.read(&format!("{id}.model"))
                .ok()
                .flatten()
                .filter(|name| own_model::fits_model(name))
                .ok_or_else(|| unread("model"))?
        } else {
            MODEL.to_owned()
        };
        // The agent's tool check at `keys.set` (#8735): the `.checked`
        // record's second line, `tools` when the model made a tool call.
        let checked = self.read(&format!("{id}.checked")).ok().flatten();
        if checked.as_deref().and_then(|text| text.lines().nth(1)) != Some("tools") {
            return Err(format!(
                "the person's {id} model made no tool call at its check"
            ));
        }
        Ok(OwnRoute {
            model,
            chat_base: model.chat_base(&base),
            name,
            key,
            level: self.level,
        })
    }
}

/// An own model's URL as the voice takes one; in this file's tests, their
/// local plain server too.
fn url_taken(url: &str) -> bool {
    own_model::https_url(url) || (cfg!(test) && url.starts_with("http://127.0.0.1:"))
}

/// The person's own model, as the agent's chat is sent to it.
struct OwnRoute {
    model: Model,
    chat_base: String,
    name: String,
    key: String,
    /// Whose: `None` the fast brain's, else the [`OwnKeys`] level's.
    level: Option<&'static str>,
}

impl OwnRoute {
    fn is_deepseek(&self, relay: &str) -> bool {
        self.model == Model::DeepSeek
            || self.name.to_ascii_lowercase().starts_with("deepseek")
            || reqwest::Url::parse(&self.chat_base)
                .ok()
                .is_some_and(|url| url.host_str() == Some("api.deepseek.com"))
            || self.chat_base == relay
    }

    /// Which route it is, in the journal (#10758).
    fn whose(&self) -> String {
        match self.level {
            None => "the shared (the fast brain's)".to_owned(),
            Some("agents") => "the reasoning agents' own".to_owned(),
            Some(engine) => format!("the {engine} agent's own"),
        }
    }

    /// Its journal line: the service, the model and the host, never a key.
    fn told(&self) -> String {
        let host = self
            .chat_base
            .split_once("://")
            .map_or(self.chat_base.as_str(), |(_, rest)| rest)
            .split('/')
            .next()
            .unwrap_or_default();
        format!("own {} {} at {host}", self.model.id(), self.name)
    }
}

/// The forwarder: the relay's DeepSeek, the key, and the local token.
pub struct Forwarder {
    base: String,
    key: String,
    token: String,
    client: reqwest::Client,
    running: Arc<Semaphore>,
    unread: Arc<Semaphore>,
    started: Mutex<Started>,
    meter: Option<Meter>,
    /// The person's own model, read at the start with `PAI_OWN_KEYS=on`
    /// (#8735); `None`: the relay.
    own: Option<OwnRoute>,
    /// The reasoning agents' own model (#10758), read at the start with
    /// `PAI_OWN_KEYS=on`; `None` (none set): they share [`Forwarder::own`]'s
    /// route. Every chat but a think-fast one takes it.
    agents: Option<OwnRoute>,
    /// Each engine's token (#10758 part 2, [`ENGINE_TOKEN_PREFIX`]), taken
    /// as [`Forwarder::token`] is; it names the engine that asks.
    engine_tokens: Vec<(&'static str, String)>,
    /// Each engine's own model, read at the start with `PAI_OWN_KEYS=on`;
    /// an engine with none takes [`Forwarder::agents`]'s route.
    engines: Vec<(&'static str, OwnRoute)>,
    /// The own route's refusal was said.
    said_refused: Mutex<String>,
    /// The chats in flight, by number, and when each began; and set once a
    /// stop has begun, so no new chat is taken.
    flights: Arc<Mutex<Vec<(u64, Instant)>>>,
    next_flight: std::sync::atomic::AtomicU64,
    stopping: std::sync::atomic::AtomicBool,
    search: Option<search::Search>,
}

/// A chat in flight, taken off [`Forwarder::flights`] when it ends.
struct Flight {
    flights: Arc<Mutex<Vec<(u64, Instant)>>>,
    number: u64,
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.flights
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|(number, _)| *number != self.number);
    }
}

/// The relay's day as its answers say it, kept for pai-skills
/// (`pai_skills::relay_share`, #7342).
#[derive(Clone)]
struct Meter {
    dir: PathBuf,
    reading: Arc<Mutex<pai_skills::relay_share::Reading>>,
    /// Held across a write, so the last one written is the newest reading.
    writing: Arc<Mutex<()>>,
}

impl Meter {
    /// An answer's header and, for a chat, its `usage`, kept in memory and
    /// then in the file, off the runtime's threads; a chat's line in the
    /// journal.
    async fn note(&self, success: bool, header: Option<String>, chat: Option<Option<Value>>) {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        let used = {
            let mut reading = self
                .reading
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            reading.heard(now_ms, header.as_deref(), success);
            if let Some(usage) = &chat {
                reading.counted(usage.as_ref());
            }
            reading.used
        };
        if let Some(usage) = &chat {
            eprintln!(
                "pai-cloud: the Hermes forwarder: {}",
                told(usage.as_ref(), used)
            );
        }
        let meter = self.clone();
        let kept = tokio::task::spawn_blocking(move || {
            let _writing = meter
                .writing
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let reading = meter
                .reading
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone();
            pai_skills::relay_share::keep(&meter.dir, &reading)
        })
        .await;
        if !matches!(kept, Ok(Ok(()))) {
            eprintln!("pai-cloud: the Hermes forwarder: the relay's day used can't be kept");
        }
    }
}

/// A chat answer's journal line: its tokens, as its `usage` gives them, and
/// the day used as the relay last said. Numbers only.
fn told(usage: Option<&Value>, used: Option<f64>) -> String {
    let count = |pointer: &str| usage.and_then(|usage| usage.pointer(pointer)?.as_u64());
    let tokens = match (count("/prompt_tokens"), count("/completion_tokens")) {
        (Some(prompt), Some(completion)) => format!(
            "{prompt} prompt tokens ({} from the cache), {completion} completion tokens",
            count("/prompt_cache_hit_tokens")
                .or_else(|| count("/prompt_tokens_details/cached_tokens"))
                .unwrap_or(0)
        ),
        _ => "no usage given".to_owned(),
    };
    let day = used.map_or_else(|| "not limited".to_owned(), |used| format!("{used:.3}"));
    format!("a chat answer: {tokens}; the relay's day used {day}")
}

/// The most of an answer looked through for its `usage`: a Server-Sent
/// Events line, or a whole JSON answer.
const MOST_SCANNED: usize = 1024 * 1024;

/// A chat answer's `usage`, found as its pieces pass: the last one an
/// event carries in a stream, or the JSON answer's own.
#[derive(Default)]
struct Usage {
    stream: bool,
    kept: Vec<u8>,
    /// The line or answer past [`MOST_SCANNED`]: not looked at.
    over: bool,
    found: Option<Value>,
}

impl Usage {
    fn new(kind: &str) -> Self {
        Self {
            stream: kind.contains("text/event-stream"),
            ..Self::default()
        }
    }

    fn feed(&mut self, piece: &[u8]) {
        if !self.stream {
            if self.kept.len() + piece.len() > MOST_SCANNED {
                self.over = true;
                self.kept = Vec::new();
            } else if !self.over {
                self.kept.extend_from_slice(piece);
            }
            return;
        }
        for part in piece.split_inclusive(|byte| *byte == b'\n') {
            if !self.over {
                if self.kept.len() + part.len() > MOST_SCANNED {
                    self.over = true;
                    self.kept = Vec::new();
                } else {
                    self.kept.extend_from_slice(part);
                }
            }
            if part.ends_with(b"\n") {
                let line = std::mem::take(&mut self.kept);
                if !std::mem::take(&mut self.over) {
                    self.line(&line);
                }
            }
        }
    }

    fn line(&mut self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        let Some(data) = line.trim().strip_prefix("data:") else {
            return;
        };
        if let Some(usage) = serde_json::from_str::<Value>(data.trim())
            .ok()
            .and_then(|event| event.get("usage").cloned())
            .filter(Value::is_object)
        {
            self.found = Some(usage);
        }
    }

    fn end(mut self) -> Option<Value> {
        if self.over {
            return self.found;
        }
        let kept = std::mem::take(&mut self.kept);
        if self.stream {
            self.line(&kept);
            return self.found;
        }
        serde_json::from_slice::<Value>(&kept)
            .ok()?
            .get("usage")
            .cloned()
            .filter(Value::is_object)
    }
}

impl std::fmt::Debug for Forwarder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forwarder")
            .field("base", &self.base)
            .field("key", &"<hidden>")
            .field("token", &"<hidden>")
            .finish()
    }
}

/// A request let through: for the relay, a web search, or answered here
/// (Gemini's `countTokens`).
enum Asked {
    Relay(Request),
    Search(search::Ask),
    Here(String),
}

/// A request as read and let through: its method, path (no query) and
/// body, with its place among the [`AT_ONCE`]. The token is checked while
/// the head is read and not kept.
struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
    /// Local-only intent; never forwarded as an upstream HTTP header.
    think_fast: bool,
    /// The engine whose token it came on (#10758 part 2); `None` on
    /// Hermes' shared token.
    engine: Option<&'static str>,
    /// Asked on [`RESPONSES_PATH`]: `body` is already the chat made of it,
    /// and this is whether its answer is a stream, and its model.
    responses: Option<(bool, Value)>,
    /// A Messages request, made a chat: what to answer it with.
    messages: Option<messages::Asked>,
    /// A Gemini request, made a chat: what to answer it with.
    gemini: Option<gemini::Asked>,
    _running: OwnedSemaphorePermit,
}

/// What `cloud/model_calls` says of one request (#10724 step 5): its
/// route, the status answered, its body's bytes. Never a body, a query, a
/// token or a key.
#[derive(Default)]
struct Said {
    route: &'static str,
    status: u16,
    bytes_in: usize,
}

impl Said {
    /// Tried on the receipts' queue, never waited on ([`receipts_on`]).
    fn tell(&self, took: Duration) {
        if let Some(receipts) = RECEIPTS.get() {
            receipts.tell(pai_msgs::ModelCall {
                route: if self.route.is_empty() {
                    "other"
                } else {
                    self.route
                }
                .into(),
                status: self.status,
                bytes_in: self.bytes_in as u64,
                ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
                at_unix_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |at| u64::try_from(at.as_millis()).unwrap_or(u64::MAX)),
            });
        }
    }
}

/// A served path's route code; a search path holds its token and is named
/// only `search`; Gemini CLI's paths (generate, stream, count) are `gemini`.
fn route_of(path: &str) -> &'static str {
    match path {
        CHAT_PATH => "chat",
        RESPONSES_PATH => "responses",
        MESSAGES_PATH => "messages",
        COUNT_PATH => "count_tokens",
        MODELS_PATH => "models",
        _ if path.starts_with(search::PREFIX) => "search",
        _ if path.starts_with(gemini::PREFIX) => "gemini",
        _ => "other",
    }
}

static RECEIPTS: std::sync::OnceLock<pai_ipc::receipts::Receipts<pai_msgs::ModelCall>> =
    std::sync::OnceLock::new();

/// Each request the forwarder answers said on `cloud/model_calls`
/// (#10724 step 5) from a bounded queue off the request's path, from now
/// on (pai-cloud's start). An error leaves the receipts off; the
/// forwarder serves as ever.
pub fn receipts_on(bus: &pai_bus::Bus) -> io::Result<()> {
    let publisher = bus.publisher_declared(
        pai_msgs::ModelCall::TOPIC,
        &pai_msgs::ModelCall::declaration(),
        "cloud",
    )?;
    let receipts = pai_ipc::receipts::Receipts::start("model-calls", publisher, |call| {
        pai_msgs::ModelCall::check(call).is_ok()
    })?;
    let _ = RECEIPTS.set(receipts);
    Ok(())
}

/// Why a request is answered here, not by the relay.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Bad,
    Unauthorized,
    NotFound,
    NotAllowed,
    TooLarge,
    LengthRequired,
    TooMany,
    Unreachable,
    OwnUnreachable,
    NotThisModel,
    Stopping,
    NoQuery,
    NotJson,
}

impl Refusal {
    fn status(&self) -> (u16, &'static str, &'static str) {
        match self {
            Self::Bad => (400, "Bad Request", "the request can't be read"),
            Self::Unauthorized => (401, "Unauthorized", "the lamp's local token is needed"),
            Self::NotFound => (
                404,
                "Not Found",
                "only DeepSeek's chat, responses, models and search",
            ),
            Self::NotAllowed => (405, "Method Not Allowed", "not with this method"),
            Self::TooLarge => (413, "Payload Too Large", "the request is too large"),
            Self::LengthRequired => (411, "Length Required", "a Content-Length is needed"),
            Self::TooMany => (429, "Too Many Requests", "too many requests now"),
            Self::Unreachable => (502, "Bad Gateway", "the relay can't be reached now"),
            Self::OwnUnreachable => (
                502,
                "Bad Gateway",
                "the person's model can't be reached now",
            ),
            Self::NotThisModel => (400, "Bad Request", "only the model deepseek-flash"),
            Self::Stopping => (503, "Service Unavailable", "the lamp's link is restarting"),
            Self::NoQuery => (400, "Bad Request", "a query q is needed"),
            Self::NotJson => (400, "Bad Request", "only format=json"),
        }
    }
}

/// A request as a refusal's journal line names it: its method and path
/// only when they are the forwarder's own, never its query, headers or
/// body. A search path holds the search token and any other path is the
/// caller's own words, so neither is written out.
fn asked_name(method: &str, path: &str) -> String {
    let method = match method {
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" => method,
        _ => "another method",
    };
    let path = match path {
        CHAT_PATH | RESPONSES_PATH | MODELS_PATH | MESSAGES_PATH | COUNT_PATH => path,
        _ if path.starts_with(search::PREFIX) => "/v1/search/…",
        _ if path.starts_with(gemini::PREFIX) => "/v1/deepseek/v1beta/models/…",
        _ => "another path",
    };
    format!("{method} {path}")
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

impl Forwarder {
    /// The relay's DeepSeek at `base` (HTTPS, but for the tests' own local
    /// server), asked with `key`; requests must carry `token`.
    pub fn new(base: &str, key: &str, token: &str) -> Result<Self, String> {
        if key.trim().is_empty() || !plain(token) {
            return Err("the Hermes forwarder needs the lamp's key and a local token".into());
        }
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(crate::beat::tls()?)
            .https_only(!cfg!(test))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_WITHIN)
            .read_timeout(READ_WITHIN)
            .timeout(ANSWER_WITHIN)
            .build()
            .map_err(|_| "the Hermes forwarder's HTTPS client".to_owned())?;
        Ok(Self {
            base: base.trim().trim_end_matches('/').to_owned(),
            key: key.trim().to_owned(),
            token: token.to_owned(),
            client,
            running: Arc::new(Semaphore::new(AT_ONCE)),
            unread: Arc::new(Semaphore::new(UNREAD_AT_ONCE)),
            started: Mutex::new(Started::chat()),
            meter: None,
            own: None,
            agents: None,
            engine_tokens: Vec::new(),
            engines: Vec::new(),
            said_refused: Mutex::default(),
            flights: Arc::default(),
            next_flight: Default::default(),
            stopping: Default::default(),
            search: None,
        })
    }

    /// The web search served too, on `token` (the [`SEARCH_TOKEN_FILE`]'s,
    /// never the chat's): DeepSeek's search on the relay, then `fallback`
    /// ([`search::DUCKDUCKGO`] in the product). The tests' way in.
    #[cfg(test)]
    fn with_search_to(mut self, token: &str, fallback: &str) -> Result<Self, String> {
        self.search = Some(self.search_on(token, fallback)?);
        Ok(self)
    }

    fn search_on(&self, token: &str, fallback: &str) -> Result<search::Search, String> {
        if !plain(token) || same(token.as_bytes(), self.token.as_bytes()) {
            return Err("the web search needs a token of its own".into());
        }
        search::Search::new(&self.base, &self.key, token, fallback)
    }

    /// The person's own model from `own` (#8735), read once, the route said
    /// in the journal once.
    pub fn with_own(mut self, own: &OwnKeys) -> Self {
        let route = own.route();
        let line = match &route {
            Ok(route) => route.told(),
            Err(why) => format!("relay ({why})"),
        };
        eprintln!("pai-cloud: the Hermes forwarder: the agent's model: {line}");
        self.own = route.ok();
        // The reasoning agents' own (#10758): said once too, never a key.
        let route = own.agents().route();
        let line = match &route {
            Ok(route) => route.told(),
            Err(why) => format!("shared ({why})"),
        };
        eprintln!("pai-cloud: the Hermes forwarder: the reasoning agents' model: {line}");
        self.agents = route.ok();
        // Each engine's own (#10758 part 2): those set, said in one line.
        self.engines = own_model::ENGINES
            .into_iter()
            .filter_map(|engine| Some((engine, own.level(engine).route().ok()?)))
            .collect();
        if !self.engines.is_empty() {
            let told: Vec<String> = self
                .engines
                .iter()
                .map(|(engine, route)| format!("{engine} {}", route.told()))
                .collect();
            eprintln!(
                "pai-cloud: the Hermes forwarder: the engines' own models: {}",
                told.join("; ")
            );
        }
        self
    }

    /// Each engine's token taken too (#10758 part 2): a chat on one is that
    /// engine's.
    pub fn with_engine_tokens(mut self, tokens: Vec<(&'static str, String)>) -> Self {
        self.engine_tokens = tokens
            .into_iter()
            .filter(|(_, token)| plain(token))
            .collect();
        self
    }

    /// The route a chat takes: a think-fast one (`x-lamp-think-fast: 1`,
    /// the lamp's own quick judge, never an agent) the fast brain's,
    /// [`Forwarder::own`]; every other, an agent's: on an `engine`'s token
    /// that engine's own model when one is set (#10758 part 2), else the
    /// reasoning agents' own model when one is set, else the same (#10758).
    fn route(&self, think_fast: bool, engine: Option<&str>) -> Option<&OwnRoute> {
        if think_fast {
            return self.own.as_ref();
        }
        self.engines
            .iter()
            .find(|(named, _)| Some(*named) == engine)
            .map(|(_, route)| route)
            .or(self.agents.as_ref())
            .or(self.own.as_ref())
    }

    /// A chat sent to the person's own model, `model` made theirs. `None`
    /// when it refused their key (401, 403) before any of it was passed:
    /// the caller sends it to the relay, said once for this route.
    async fn ask_own(
        &self,
        route: &OwnRoute,
        body: &[u8],
        think_fast: bool,
    ) -> Result<Option<reqwest::Response>, Refusal> {
        let mut asked: Value = serde_json::from_slice(body).map_err(|_| Refusal::Bad)?;
        asked["model"] = Value::String(route.name.clone());
        if think_fast && route.is_deepseek(&self.base) {
            asked["thinking"] = serde_json::json!({"type":"disabled"});
        }
        let answer = self
            .client
            .post(format!("{}/chat/completions", route.chat_base))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(asked.to_string())
            .bearer_auth(&route.key)
            .send()
            .await
            .map_err(|_| Refusal::OwnUnreachable)?;
        let status = answer.status().as_u16();
        if !matches!(status, 401 | 403) {
            return Ok(Some(answer));
        }
        let told = format!("{} {}", route.whose(), route.told());
        let mut said = self
            .said_refused
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if *said != told {
            eprintln!(
                "pai-cloud: the Hermes forwarder: {} model: relay for this chat, \
                 the person's {} key was refused ({status})",
                route.whose(),
                route.model.id()
            );
            *said = told;
        }
        Ok(None)
    }

    /// `/models` on the person's own model: [`MODEL`] alone, answered here.
    async fn models_here(stream: &mut TcpStream) -> io::Result<()> {
        let body = serde_json::json!({
            "object": "list",
            "data": [{"id": MODEL, "object": "model", "owned_by": "lampos"}]
        })
        .to_string();
        Self::json_here(stream, &body).await
    }

    /// A 200 JSON `body` answered here.
    async fn json_here(stream: &mut TcpStream, body: &str) -> io::Result<()> {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        send(stream, head.as_bytes()).await?;
        send(stream, body.as_bytes()).await?;
        stream.shutdown().await
    }

    /// The relay's day used and the chats' tokens kept in `dir`'s
    /// `pai_skills::relay_share::FILE` (#7342): today's, if it holds them,
    /// counted on from there.
    pub fn with_meter(mut self, dir: &Path) -> Self {
        let reading = pai_skills::relay_share::read(dir).unwrap_or_default();
        self.meter = Some(Meter {
            dir: dir.to_path_buf(),
            reading: Arc::new(Mutex::new(reading)),
            writing: Arc::new(Mutex::new(())),
        });
        self
    }

    /// The listener on `127.0.0.1:port` ([`PORT`] in the product).
    pub async fn bind(port: u16) -> io::Result<TcpListener> {
        TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)).await
    }

    /// Every connection on `listener` answered, one request each, until
    /// the task is dropped.
    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if !admits(peer) {
                continue;
            }
            // Past the most connections being read, a new one is closed.
            let Ok(unread) = self.unread.clone().try_acquire_owned() else {
                continue;
            };
            let forwarder = self.clone();
            tokio::spawn(async move {
                let began = Instant::now();
                let mut said = Said::default();
                let _ = forwarder.answer(stream, unread, &mut said).await;
                said.tell(began.elapsed());
            });
        }
    }

    /// [`Self::serve`] until `stop` ends (SIGTERM, #8735), then no new
    /// connection or chat is taken and the chats in flight are given
    /// `within` to end. Returns the journal's lines: how many ended and how
    /// many were cut, then one for each one cut.
    pub async fn serve_until(
        self: Arc<Self>,
        listener: TcpListener,
        stop: impl std::future::Future<Output = ()>,
        within: Duration,
    ) -> Vec<String> {
        tokio::select! {
            () = self.clone().serve(listener) => {}
            () = stop => {}
        }
        self.stopping
            .store(true, std::sync::atomic::Ordering::Release);
        let until = Instant::now() + within;
        let flying = || {
            self.flights
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        };
        let at_stop = flying().len();
        while !flying().is_empty() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let cut: Vec<String> = flying()
            .into_iter()
            .map(|(_, began)| {
                format!(
                    "the Hermes forwarder: a chat in flight was cut by a stop ({} ms in)",
                    began.elapsed().as_millis()
                )
            })
            .collect();
        // Until pai-cloud listens again, the port is closed: the agent's
        // next chats are refused by the system, which no part counts.
        let mut lines = vec![format!(
            "the Hermes forwarder: stopped, {} chats in flight ended, {} cut; \
             a chat sent before pai-cloud is back is refused",
            at_stop - cut.len(),
            cut.len()
        )];
        lines.extend(cut);
        lines
    }

    /// A chat taken in flight, or `None` once a stop has begun.
    fn take_off(&self) -> Option<Flight> {
        if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
            return None;
        }
        let number = self
            .next_flight
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.flights
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((number, Instant::now()));
        Some(Flight {
            flights: self.flights.clone(),
            number,
        })
    }

    /// `named`: the request as a refusal's journal line names it
    /// ([`asked_name`]), set once its first line is read.
    async fn read(&self, stream: &mut TcpStream, named: &mut String) -> Result<Asked, Refusal> {
        let mut bytes = Vec::with_capacity(4096);
        let mut chunk = [0u8; 4096];
        let head_end = tokio::time::timeout(HEAD_WITHIN, async {
            loop {
                if let Some(end) = find_head_end(&bytes) {
                    return Ok(end);
                }
                if bytes.len() > MOST_HEAD {
                    return Err(Refusal::Bad);
                }
                match stream.read(&mut chunk).await {
                    Ok(0) | Err(_) => return Err(Refusal::Bad),
                    Ok(read) => bytes.extend_from_slice(&chunk[..read]),
                }
            }
        })
        .await
        .map_err(|_| Refusal::Bad)??;
        let head = std::str::from_utf8(&bytes[..head_end]).map_err(|_| Refusal::Bad)?;
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(target), Some(version)) =
            (first.next(), first.next(), first.next())
        else {
            return Err(Refusal::Bad);
        };
        if !version.starts_with("HTTP/1.") {
            return Err(Refusal::Bad);
        }
        let path = target.split('?').next().unwrap_or_default().to_owned();
        *named = asked_name(method, &path);
        let (mut length, mut bearer, mut chunked, mut expects) = (None, None, false, false);
        let mut api_keys: Vec<String> = vec![];
        let mut think_fast = None;
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                return Err(Refusal::Bad);
            };
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    let parsed: usize = value.parse().map_err(|_| Refusal::Bad)?;
                    if length.is_some_and(|before| before != parsed) {
                        return Err(Refusal::Bad);
                    }
                    length = Some(parsed);
                }
                "transfer-encoding" => chunked = true,
                "authorization" => {
                    bearer = value
                        .strip_prefix("Bearer ")
                        .or_else(|| value.strip_prefix("bearer "))
                        .map(|token| token.trim().to_owned());
                }
                // Claude Code's `ANTHROPIC_API_KEY` (its auth token is the
                // bearer), Gemini CLI's `GEMINI_API_KEY`; any one holding
                // the token is enough.
                "x-api-key" | "x-goog-api-key" => api_keys.push(value.to_owned()),
                "x-lamp-think-fast" => {
                    if value != "1" || think_fast.replace(true).is_some() {
                        return Err(Refusal::Bad);
                    }
                }
                "expect" => expects = value.eq_ignore_ascii_case("100-continue"),
                _ => {}
            }
        }
        // The web search: its own token, in the path or as the bearer.
        if let Some(rest) = path.strip_prefix(search::PREFIX) {
            let search = self.search.as_ref().ok_or(Refusal::NotFound)?;
            return search
                .ask(method, target, rest, bearer.as_deref())
                .map(Asked::Search);
        }
        // Hermes' token, or an engine's, which names the engine (#10758
        // part 2); every token is compared, so the time says none of them.
        let given: Vec<&String> = bearer.iter().chain(&api_keys).collect();
        let holds = |token: &str| {
            given.iter().fold(false, |held, given| {
                same(given.as_bytes(), token.as_bytes()) | held
            })
        };
        let shared = holds(&self.token);
        let engine =
            self.engine_tokens.iter().fold(
                None,
                |found, (engine, token)| {
                    if holds(token) { Some(*engine) } else { found }
                },
            );
        if !shared && engine.is_none() {
            return Err(Refusal::Unauthorized);
        }
        match (method, path.as_str(), gemini::asked_path(&path)) {
            ("POST", CHAT_PATH | RESPONSES_PATH | MESSAGES_PATH | COUNT_PATH, _)
            | ("GET", MODELS_PATH, _)
            | ("POST", _, Some(_)) => {}
            (_, CHAT_PATH | RESPONSES_PATH | MODELS_PATH | MESSAGES_PATH | COUNT_PATH, _)
            | (_, _, Some(_)) => {
                return Err(Refusal::NotAllowed);
            }
            _ => return Err(Refusal::NotFound),
        }
        let running = self.take_a_place()?;
        if chunked {
            return Err(Refusal::LengthRequired);
        }
        let length = match (method, length) {
            ("POST", None) => return Err(Refusal::LengthRequired),
            (_, length) => length.unwrap_or(0),
        };
        if length > MOST_BODY {
            return Err(Refusal::TooLarge);
        }
        if expects {
            let _ = send(stream, b"HTTP/1.1 100 Continue\r\n\r\n").await;
        }
        let mut body = bytes[head_end + 4..].to_vec();
        if body.len() > length {
            return Err(Refusal::Bad);
        }
        tokio::time::timeout(BODY_WITHIN, async {
            while body.len() < length {
                match stream.read(&mut chunk).await {
                    Ok(0) | Err(_) => return Err(Refusal::Bad),
                    Ok(read) if body.len() + read > length => return Err(Refusal::Bad),
                    Ok(read) => body.extend_from_slice(&chunk[..read]),
                }
            }
            Ok(())
        })
        .await
        .map_err(|_| Refusal::Bad)??;
        let (mut path, mut responses, mut asked_messages) = (path, None, None);
        if path == MESSAGES_PATH {
            let (chat, asked) = messages::chat_request(&body, MODEL).ok_or(Refusal::Bad)?;
            (body, path, asked_messages) = (chat, CHAT_PATH.to_owned(), Some(asked));
        }
        let mut asked_gemini = None;
        if let Some((model, method)) = gemini::asked_path(&path) {
            if method == gemini::Method::Count {
                return gemini::count_tokens(&body)
                    .map(Asked::Here)
                    .ok_or(Refusal::Bad);
            }
            let asked = gemini::Asked {
                model: model.to_owned(),
                stream: method == gemini::Method::Stream,
            };
            let (chat, asked) = gemini::chat_request(&body, asked, MODEL).ok_or(Refusal::Bad)?;
            (body, path, asked_gemini) = (chat, CHAT_PATH.to_owned(), Some(asked));
        }
        if path == CHAT_PATH || path == RESPONSES_PATH {
            // Only the voice's model, so nothing dearer goes on its key.
            let asked: serde_json::Value =
                serde_json::from_slice(&body).map_err(|_| Refusal::Bad)?;
            if asked.get("model").and_then(|model| model.as_str()) != Some(MODEL) {
                return Err(Refusal::NotThisModel);
            }
            if path == RESPONSES_PATH {
                let (chat, stream) = responses::chat_body(&asked).ok_or(Refusal::Bad)?;
                body = chat.to_string().into_bytes();
                responses = Some((stream, asked["model"].clone()));
            }
        }
        Ok(Asked::Relay(Request {
            method: method.to_owned(),
            path,
            body,
            think_fast: think_fast.unwrap_or(false),
            engine,
            responses,
            messages: asked_messages,
            gemini: asked_gemini,
            _running: running,
        }))
    }

    /// A place among the [`AT_ONCE`], then one of the minute's
    /// [`PER_MINUTE`]: a request refused for want of a place uses up no
    /// minute's start.
    fn take_a_place(&self) -> Result<OwnedSemaphorePermit, Refusal> {
        let permit = self
            .running
            .clone()
            .try_acquire_owned()
            .map_err(|_| Refusal::TooMany)?;
        let started = self
            .started
            .lock()
            .is_ok_and(|mut started| started.take(Instant::now()).is_some());
        started.then_some(permit).ok_or(Refusal::TooMany)
    }

    /// The refusal answered, and journaled in one line: the request as
    /// `named` ([`asked_name`]), the status and its short words.
    async fn refuse(
        stream: &mut TcpStream,
        refusal: &Refusal,
        named: &str,
        said: &mut Said,
    ) -> io::Result<()> {
        let (code, reason, message) = refusal.status();
        said.status = code;
        eprintln!("pai-cloud: the Hermes forwarder: refused {named}: {code} {message}");
        let body = serde_json::json!({
            "error": { "message": message, "type": "lamp_forwarder", "code": code }
        })
        .to_string();
        let head = format!(
            "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        send(stream, head.as_bytes()).await?;
        send(stream, body.as_bytes()).await?;
        finish(stream).await
    }

    /// One request answered; `said` is what `cloud/model_calls` says of it.
    async fn answer(
        &self,
        mut stream: TcpStream,
        unread: OwnedSemaphorePermit,
        said: &mut Said,
    ) -> io::Result<()> {
        let mut named = String::from("an unread request");
        let read = self.read(&mut stream, &mut named).await;
        drop(unread);
        said.route = route_of(named.split(' ').nth(1).unwrap_or_default());
        let request = match read {
            Ok(Asked::Relay(request)) => {
                said.bytes_in = request.body.len();
                request
            }
            Ok(Asked::Here(answer)) => {
                said.status = 200;
                return Self::json_here(&mut stream, &answer).await;
            }
            Ok(Asked::Search(ask)) => {
                said.route = "search";
                let search = self.search.as_ref().expect("asked only when served");
                let answered = search.answer(&mut stream, ask).await;
                said.status = answered.as_ref().map_or(0, |code| *code);
                return answered.map(|_| ());
            }
            Err(refusal) => return Self::refuse(&mut stream, &refusal, &named, said).await,
        };
        if request.path == COUNT_PATH {
            return match messages::count_tokens(&request.body) {
                Some(count) => {
                    said.status = 200;
                    Self::json_here(&mut stream, &count).await
                }
                None => Self::refuse(&mut stream, &Refusal::Bad, &named, said).await,
            };
        }
        // A Responses request is a chat from here on, its answer translated.
        let chat = request.path != MODELS_PATH;
        // Held to the answer's end, so a stop drains it (#8735).
        let _flight = match chat.then(|| self.take_off()) {
            Some(None) => return Self::refuse(&mut stream, &Refusal::Stopping, &named, said).await,
            flight => flight.flatten(),
        };
        // The person's own model (#8735): no relay, so no meter.
        if let Some(route) = self.route(request.think_fast, request.engine) {
            if !chat {
                said.status = 200;
                return Self::models_here(&mut stream).await;
            }
            match self.ask_own(route, &request.body, request.think_fast).await {
                Ok(Some(mut answer)) => {
                    said.status = answer.status().as_u16();
                    let mut translate = Self::translate(
                        &answer,
                        &request.responses,
                        &request.messages,
                        &request.gemini,
                    );
                    let head = Self::head(&answer, translate.as_ref()).1;
                    let passed =
                        Self::pass(&mut stream, &mut answer, head, None, translate.as_mut()).await;
                    return match passed {
                        Ok(true) => stream.shutdown().await,
                        Ok(false) => Ok(()),
                        Err(error) => Err(error),
                    };
                }
                Ok(None) => {}
                Err(refusal) => return Self::refuse(&mut stream, &refusal, &named, said).await,
            }
        }
        // Rebuild from the original request after an own-key auth refusal:
        // that non-DeepSeek request must stay plain, while the relay fallback
        // is DeepSeek and must disable thinking for this fast call.
        let body = if chat && request.think_fast {
            let mut asked: Value = serde_json::from_slice(&request.body)
                .expect("chat body was validated before admission");
            asked["thinking"] = serde_json::json!({"type":"disabled"});
            asked.to_string().into_bytes()
        } else {
            request.body
        };
        let upstream = match request.method.as_str() {
            "POST" => self
                .client
                .post(format!("{}/chat/completions", self.base))
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body),
            _ => self.client.get(format!("{}/models", self.base)),
        };
        let mut answer = match upstream.bearer_auth(&self.key).send().await {
            Ok(answer) => answer,
            Err(_) => return Self::refuse(&mut stream, &Refusal::Unreachable, &named, said).await,
        };
        let status = answer.status();
        said.status = status.as_u16();
        let mut translate = Self::translate(
            &answer,
            &request.responses,
            &request.messages,
            &request.gemini,
        );
        let (kind, head) = Self::head(&answer, translate.as_ref());
        // The relay's day used, read only with the switch set (#7342).
        let header = self.meter.as_ref().and_then(|_| {
            answer
                .headers()
                .get(pai_skills::relay_share::HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        });
        let mut usage = (self.meter.is_some() && chat).then(|| Usage::new(&kind));
        let passed = Self::pass(
            &mut stream,
            &mut answer,
            head,
            usage.as_mut(),
            translate.as_mut(),
        )
        .await;
        if let Some(meter) = &self.meter {
            meter
                .note(status.is_success(), header, usage.map(Usage::end))
                .await;
        }
        match passed {
            Ok(true) => stream.shutdown().await,
            Ok(false) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// A Responses request's answer made Responses events; `None` for a
    /// chat, and for an upstream refusal, whose error JSON passes as it is
    /// (the Responses API's errors have the chat's shape).
    /// A Messages request's answer is made Anthropic's whatever its status
    /// (its errors have Anthropic's shape).
    fn translate(
        answer: &reqwest::Response,
        responses: &Option<(bool, Value)>,
        messages: &Option<messages::Asked>,
        gemini: &Option<gemini::Asked>,
    ) -> Option<Translate> {
        if let Some(asked) = gemini {
            let mut reply = gemini::Reply::new(asked.clone());
            let kind = reply.begin(answer.status().as_u16(), &Self::kind(answer));
            return Some(Translate::Gemini { reply, kind });
        }
        if let Some(asked) = messages {
            let mut reply = messages::Reply::new(asked.clone());
            let (kind, first) = reply.begin(answer.status().as_u16(), &Self::kind(answer));
            return Some(Translate::Messages { reply, kind, first });
        }
        let (stream, model) = responses.as_ref()?;
        answer
            .status()
            .is_success()
            .then(|| Translate::Responses(responses::Translate::new(*stream, model.clone())))
    }

    /// An upstream answer's `Content-Type`.
    fn kind(answer: &reqwest::Response) -> String {
        answer
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .filter(|kind| !kind.contains(['\r', '\n']))
            .unwrap_or("application/json")
            .to_owned()
    }

    /// An upstream answer's `Content-Type` and the head passed on for it
    /// (the translation's own type when it is translated).
    fn head(answer: &reqwest::Response, translate: Option<&Translate>) -> (String, String) {
        let status = answer.status();
        let kind = Self::kind(answer);
        let said = translate.map_or(kind.as_str(), |translate| translate.kind());
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {said}\r\nCache-Control: no-cache\r\n\
             Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            status.as_u16(),
            status.canonical_reason().unwrap_or("Answer"),
        );
        (kind, head)
    }

    /// The answer's `head`, then each piece as it comes, so an SSE stream
    /// reaches Hermes as the relay sends it, each seen by `usage` too; then
    /// the closing chunk (`true`). A cut answer ends without the closing
    /// chunk (`false`), so Hermes sees it cut. With `translate`, each piece
    /// is sent as its Responses or Messages events, and a cut one ends with
    /// what [`Translate::cut`] says.
    async fn pass(
        stream: &mut TcpStream,
        answer: &mut reqwest::Response,
        head: String,
        mut usage: Option<&mut Usage>,
        mut translate: Option<&mut Translate>,
    ) -> io::Result<bool> {
        send(stream, head.as_bytes()).await?;
        if let Some(translate) = translate.as_deref_mut() {
            send_chunk(stream, &translate.start()).await?;
        }
        loop {
            match answer.chunk().await {
                Ok(Some(piece)) if piece.is_empty() => continue,
                Ok(Some(piece)) => {
                    if let Some(usage) = usage.as_deref_mut() {
                        usage.feed(&piece);
                    }
                    match translate.as_deref_mut() {
                        Some(translate) => send_chunk(stream, &translate.feed(&piece)).await?,
                        None => send_chunk(stream, &piece).await?,
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    let Some(translate) = translate else {
                        return Ok(false);
                    };
                    let (said, closed) = translate.cut();
                    send_chunk(stream, &said).await?;
                    if closed {
                        send(stream, b"0\r\n\r\n").await?;
                    }
                    return Ok(closed);
                }
            }
        }
        if let Some(translate) = translate {
            send_chunk(stream, &translate.end()).await?;
        }
        send(stream, b"0\r\n\r\n").await?;
        Ok(true)
    }
}

/// A chat answer sent on as another API's: Codex's Responses, Claude
/// Code's Messages or Gemini CLI's `GenerateContentResponse`s.
enum Translate {
    Responses(responses::Translate),
    Messages {
        reply: messages::Reply,
        kind: &'static str,
        /// The events sent before any piece (`message_start`).
        first: Vec<u8>,
    },
    Gemini {
        reply: gemini::Reply,
        kind: &'static str,
    },
}

impl Translate {
    fn kind(&self) -> &'static str {
        match self {
            Self::Responses(translate) => translate.kind(),
            Self::Messages { kind, .. } | Self::Gemini { kind, .. } => kind,
        }
    }

    fn start(&mut self) -> Vec<u8> {
        match self {
            Self::Responses(_) | Self::Gemini { .. } => Vec::new(),
            Self::Messages { first, .. } => std::mem::take(first),
        }
    }

    fn feed(&mut self, piece: &[u8]) -> Vec<u8> {
        match self {
            Self::Responses(translate) => translate.feed(piece),
            Self::Messages { reply, .. } => reply.feed(piece),
            Self::Gemini { reply, .. } => reply.feed(piece),
        }
    }

    fn end(&mut self) -> Vec<u8> {
        match self {
            Self::Responses(translate) => translate.end(),
            Self::Messages { reply, .. } => reply.end(),
            Self::Gemini { reply, .. } => reply.end(),
        }
    }

    /// What is sent for an answer cut on the way, and whether the answer is
    /// then closed (else it ends cut).
    fn cut(&mut self) -> (Vec<u8>, bool) {
        match self {
            Self::Responses(translate) => (translate.fail("the model's answer was cut"), false),
            // An error event and a closed answer: never a finished turn.
            Self::Messages { reply, .. } => (reply.cut(), true),
            Self::Gemini { reply, .. } => (reply.cut(), true),
        }
    }
}

/// `bytes` sent as one chunk; none sent when empty (an empty chunk is the
/// answer's end).
async fn send_chunk(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    send(stream, format!("{:x}\r\n", bytes.len()).as_bytes()).await?;
    send(stream, bytes).await?;
    send(stream, b"\r\n").await
}

/// The answer's end: the stream shut, then what the caller still sends
/// read and dropped, briefly, so the close is not a reset that loses the
/// answer before it is read.
async fn finish(stream: &mut TcpStream) -> io::Result<()> {
    stream.shutdown().await?;
    let mut sink = [0u8; 4096];
    let _ = tokio::time::timeout(DRAIN_WITHIN, async {
        while matches!(stream.read(&mut sink).await, Ok(read) if read > 0) {}
    })
    .await;
    Ok(())
}

/// Runs the forwarder for Hermes and OpenClaw on the lamp: the token kept in
/// `state` (pai-cloud's state folder), the relay from `second_json` (the
/// voice's `second.json`, when handed in) and the voice's `key`, and the
/// person's `own` keys with `PAI_OWN_KEYS=on` (#8735). Returns only once
/// `stop` ends (SIGTERM), after the chats in flight are drained, each one
/// cut said; when it can't start, it says why once
/// and waits for `stop`, so the rest of pai-cloud goes on.
pub async fn run(
    state: Option<&Path>,
    second_json: Option<&str>,
    key: &str,
    own: Option<OwnKeys>,
    stop: impl std::future::Future<Output = ()>,
    say: &mut dyn FnMut(&str),
) {
    serve_when(PORT, state, second_json, key, own, stop, say).await
}

/// [`run`] with the port given, so a test can listen on any free one.
pub async fn serve_when(
    port: u16,
    state: Option<&Path>,
    second_json: Option<&str>,
    key: &str,
    own: Option<OwnKeys>,
    stop: impl std::future::Future<Output = ()>,
    say: &mut dyn FnMut(&str),
) {
    serve_at(None, port, state, second_json, key, own, stop, say).await
}

/// [`serve_when`] with the relay's DeepSeek base given by the caller (`base`, an `https://` address) instead of worked out from
/// `second.json`, which only ever names the company relay. For the desk forwarder example (the virtual lamp's agent on a
/// developer's own relay address, `relay.url`): the lamp's own caller never gives one, so the key still goes only to the company relay.
#[allow(clippy::too_many_arguments)]
pub async fn serve_at(
    base: Option<&str>,
    port: u16,
    state: Option<&Path>,
    second_json: Option<&str>,
    key: &str,
    own: Option<OwnKeys>,
    stop: impl std::future::Future<Output = ()>,
    say: &mut dyn FnMut(&str),
) {
    let started = async {
        let state = state.ok_or("no state folder for the local token")?;
        let token = token(state).map_err(|_| "the local token can't be kept")?;
        let base = base.map_or_else(
            || relay_base(second_json),
            |base| base.trim_end_matches('/').to_owned(),
        );
        let mut forwarder = Forwarder::new(&base, key, &token)?;
        forwarder = forwarder.with_meter(state);
        // Each engine's own token (#10758 part 2), for its wrapper to send;
        // without them, every engine shares Hermes' token as before.
        match engine_tokens(state) {
            Ok(tokens) => forwarder = forwarder.with_engine_tokens(tokens),
            Err(_) => {
                eprintln!("pai-cloud: the Hermes forwarder: the engines' tokens can't be kept")
            }
        }
        if let Some(own) = &own {
            forwarder = forwarder.with_own(own);
        }
        // The web search with its own token; without one, chat goes on.
        let searching = search_token(state)
            .map_err(|_| "its token can't be kept".to_owned())
            .and_then(|search| forwarder.search_on(&search, search::DUCKDUCKGO));
        if let Err(why) = &searching {
            eprintln!("pai-cloud: the Hermes forwarder: no web search: {why}");
        }
        if let Ok(search) = searching {
            forwarder.search = Some(search);
        }
        let listener = Forwarder::bind(port)
            .await
            .map_err(|_| format!("127.0.0.1:{port} can't be listened on"))?;
        Ok::<_, String>((Arc::new(forwarder), listener))
    };
    match started.await {
        Ok((forwarder, listener)) => {
            let at = listener
                .local_addr()
                .map_or_else(|_| format!("127.0.0.1:{port}"), |at| at.to_string());
            say(&format!("the Hermes forwarder listens on {at}"));
            if forwarder.meter.is_some() {
                say(&format!(
                    "the Hermes forwarder keeps the relay's day used in {}",
                    pai_skills::relay_share::FILE
                ));
            }
            for cut in forwarder.serve_until(listener, stop, DRAIN_ON_STOP).await {
                say(&cut);
            }
        }
        Err(why) => {
            say(&format!("no Hermes forwarder: {why}"));
            stop.await
        }
    }
}

mod gemini;
mod messages;
mod responses;
mod search;

#[cfg(test)]
mod tests;
