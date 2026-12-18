//! The second voice route's private configuration: an LLM, a speech-to-text
//! and a text-to-speech service, with V1's field names. Off unless
//! `LAMP_VOICE_SECOND_CONFIG` names the file. Keys are never written in it:
//! each is a private credential file read like `provider.json`'s.
use crate::config::{Unread, read_credential, read_private, unread_fields, unreadable};
use serde::Deserialize;
use std::{ffi::OsString, fmt, io, path::Path};

pub const SECOND_CONFIG_ENV: &str = "LAMP_VOICE_SECOND_CONFIG";

/// Not `deny_unknown_fields`: a field a newer build writes is read past and
/// named once at start, as `provider.json`'s are (#1505, #1680).
#[derive(Deserialize)]
struct Raw {
    llm_base_url: String,
    llm_model: String,
    llm_credential_file: String,
    #[serde(default)]
    stt_base_url: Option<String>,
    #[serde(default)]
    stt_credential_file: Option<String>,
    #[serde(default)]
    stt_language: Option<String>,
    #[serde(default)]
    deepgram_credential_file: Option<String>,
    #[serde(default)]
    tts_base_url: Option<String>,
    #[serde(default)]
    tts_credential_file: Option<String>,
    #[serde(default)]
    tts_provider: Option<String>,
    #[serde(default)]
    tts_voice: Option<String>,
    #[serde(default)]
    tts_model: Option<String>,
    /// Fields the configured chat request also carries, for an
    /// OpenAI-compatible endpoint that needs its own (a model's reasoning
    /// setting, say). The request's own fields cannot be replaced.
    #[serde(default)]
    llm_extra: Option<serde_json::Map<String, serde_json::Value>>,
    /// Google's Gemini API, for `LAMP_SECOND_CHAT=gemini` and
    /// `LAMP_SECOND_SPEECH=gemini`: its base URL (absent: Google's own)
    /// and the models (absent: [`GEMINI_CHAT_MODEL`],
    /// [`GEMINI_SPEECH_MODEL`]). Its key is the voice unit's credential
    /// [`GEMINI_CREDENTIAL`], never a field here.
    #[serde(default)]
    gemini_base_url: Option<String>,
    #[serde(default)]
    gemini_chat_model: Option<String>,
    #[serde(default)]
    gemini_speech_model: Option<String>,
    /// A web search the model may call (`web_search`): its URL and key file
    /// together, and fields of its own for the request. Absent: no search.
    #[serde(default)]
    search_url: Option<String>,
    #[serde(default)]
    search_credential_file: Option<String>,
    #[serde(default)]
    search_extra: Option<serde_json::Map<String, serde_json::Value>>,
    /// The model `LAMP_SECOND_CHAT=openrouter` asks through OpenRouter, a
    /// slug from its public model list; absent: [`OPENROUTER_MODEL`].
    #[serde(default)]
    openrouter_model: Option<String>,
    /// OpenRouter's `reasoning.effort` for it; absent: `minimal` for a
    /// Google model (Gemini 3 cannot think less), `none` for any other.
    #[serde(default)]
    openrouter_reasoning_effort: Option<String>,
    /// The model `LAMP_SECOND_CHAT=deepseek` asks of DeepSeek's own API;
    /// absent: [`DEEPSEEK_MODEL`].
    #[serde(default)]
    deepseek_model: Option<String>,
    /// Where `LAMP_SECOND_CHAT=deepseek` and `LAMP_SECOND_SEARCH=deepseek`
    /// go instead of DeepSeek's own API: the Autonomous relay (#1934), with
    /// the relay's credential (`llm_credential_file`) in place of the unit's
    /// `deepseek.key`. Absent: DeepSeek's own, as before.
    #[serde(default)]
    deepseek_base_url: Option<String>,
    #[serde(flatten)]
    unread: Unread,
}

/// OpenRouter's OpenAI-compatible API.
pub const OPENROUTER_BASE_URL: &str = lamp_msgs::own_model::OPENROUTER_API;
/// The owner's pick (19 Oct): DeepSeek V4.1 Flash, its dated 17 October
/// snapshot, pinned by OpenRouter's own slug for it, read from
/// `GET https://openrouter.ai/api/v1/models` on 19 Oct (text and image in,
/// tools); never the moving alias `~deepseek/deepseek-flash-latest`.
pub const OPENROUTER_MODEL: &str = "deepseek/deepseek-v4.1-flash-1017";
/// The second candidate through OpenRouter (`openrouter_model`), from the
/// same list.
pub const OPENROUTER_SECOND_MODEL: &str = "google/gemini-3.6-flash";
/// DeepSeek's own OpenAI-compatible API (`/chat/completions`, `/models`,
/// `/v1/tools/search`, `/v1/tools/fetch`). Its peak hours, 01:00 to 04:00
/// and 06:00 to 10:00 UTC on weekdays, cost double (DeepSeek's pricing page,
/// 19 Oct); there is no switch for them.
pub const DEEPSEEK_BASE_URL: &str = lamp_msgs::own_model::DEEPSEEK_API;
/// The company relay's host: a route whose `llm_base_url` is on it reaches
/// DeepSeek through it too, with no `deepseek_base_url` ([`relay_deepseek`]).
pub(crate) const COMPANY_RELAY_HOST: &str = "campaign-api.autonomous.ai";

/// Whether `url` is the company relay's (`https` on [`COMPANY_RELAY_HOST`]):
/// only such a chat may go compressed (#9658), never
/// a developer's own key set as `llm_base_url` (lamp-sim's own-keys mode).
pub(crate) fn on_company_relay(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| host == COMPANY_RELAY_HOST)
}

/// DeepSeek through the relay `llm_base_url` names, when it is the
/// company's: `…/api/v1/ai` gives `…/api/v1/ai/v1/deepseek`, as `/v1` is
/// added to its other services (`net::openai_base`). Lamps carry no provider
/// keys (the lead, #1711), so such a route with no `deepseek_base_url` and
/// no `LAMP_SECOND_DEEPSEEK_BASE_URL` reaches DeepSeek there, not DeepSeek's
/// own API with a `deepseek.key` it doesn't have. That keeps a `second.json`
/// an update round kept from before the product unit dropped the variable
/// working (El's P1 on #2978). None for any other host.
fn relay_deepseek(llm_base_url: &str) -> Option<String> {
    let host = llm_base_url.strip_prefix("https://")?.split('/').next()?;
    if host != COMPANY_RELAY_HOST {
        return None;
    }
    let base = llm_base_url.trim_end_matches('/');
    Some(if base.ends_with("/ai") {
        format!("{base}/v1/deepseek")
    } else {
        format!("{base}/deepseek")
    })
}
/// DeepSeek's name for DeepSeek-V4.1-Flash-1017 (images and tools in;
/// DeepSeek's docs, 19 Oct: the dated name is not given as a model name).
/// Asked with thinking off.
pub const DEEPSEEK_MODEL: &str = "deepseek-flash";
/// DeepSeek's models that take no picture: a look never goes to one.
pub const DEEPSEEK_TEXT_ONLY: [&str; 1] = ["deepseek-v4-pro"];

/// The OpenRouter and DeepSeek chats as `second.json` sets them, the
/// defaults applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosted {
    pub openrouter_model: String,
    pub openrouter_effort: String,
    pub deepseek_model: String,
    /// The relay DeepSeek's chat and search go through, if not DeepSeek's
    /// own API ([`DEEPSEEK_BASE_URL_ENV`] over `deepseek_base_url`).
    pub deepseek_base_url: Option<String>,
    /// The person's own DeepSeek key ([`OWN_KEYS_ENV`], #2094): over the
    /// relay's and the unit's `deepseek.key`, at `deepseek_base_url`.
    pub own_deepseek: Option<Key>,
    /// The relay the person's key went over, if there was one: a request
    /// their endpoint refuses (401, 403) goes there, with the relay's key.
    pub relay_deepseek_base_url: Option<String>,
    /// The lamp's own voice, kept when the person's own ElevenLabs key and
    /// voice speak in its place ([`OWN_KEYS_ENV`], #8367): a piece
    /// ElevenLabs refuses for theirs is said in this one.
    pub lamps_voice: Option<LampsVoice>,
    /// With the person's own OpenAI-compatible model (#8362): the chats as
    /// they were before it, the lamp's own, which the search, the memory's
    /// passes and a refused or failed request keep using.
    pub lamps_own: Option<Box<Hosted>>,
    /// Which chat the person's own model is asked as, with [`Self::lamps_own`].
    pub own_chat: Option<OwnChat>,
    /// The person's own Gemini voice ([`OWN_KEYS_ENV`], #8754): their key
    /// and voice name, spoken at Google's own API ([`GEMINI_BASE_URL`]) in
    /// [`GEMINI_SPEECH_MODEL`]. The configured voice (`tts_*`) is left as it
    /// is: the lamp's own, which a piece their voice can't say is said in.
    pub own_gemini_voice: Option<OwnGeminiVoice>,
    /// The person's own Gradium or HeyGen voice ([`OWN_KEYS_ENV`]): their
    /// key and voice ID, spoken straight at that service's own API
    /// ([`PcmProvider::base_url`]) as raw 24 kHz audio. Left `None` where
    /// the lamp speaks a language the service lacks
    /// ([`SecondConfig::with_own_keys_in`]). The configured voice (`tts_*`)
    /// is left as it is, the lamp's own, which a piece their voice can't say
    /// is said in.
    pub own_pcm_voice: Option<OwnPcmVoice>,
}

/// A voice service that answers a speech request with raw 24 kHz PCM: the
/// person's own key and voice at it (#8754's pattern, `docs/own-keys.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcmProvider {
    Gradium,
    HeyGen,
}

impl PcmProvider {
    /// Its name in the journal and in the one line the lamp says when it
    /// gives way to its own voice.
    pub fn name(self) -> &'static str {
        match self {
            Self::Gradium => "Gradium",
            Self::HeyGen => "HeyGen",
        }
    }

    /// The `keys.set` service id (`lamp_msgs::own_voice`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Gradium => lamp_msgs::own_voice::GRADIUM_SERVICE,
            Self::HeyGen => lamp_msgs::own_voice::HEYGEN_SERVICE,
        }
    }

    /// Its own API, the only address their key is sent to.
    pub fn base_url(self) -> &'static str {
        match self {
            Self::Gradium => lamp_msgs::own_voice::GRADIUM_API,
            Self::HeyGen => lamp_msgs::own_voice::HEYGEN_API,
        }
    }

    /// The key's file in the unit's credentials, the helper's `<id>.key`
    /// with the unit's `own_` before it; the voice's is `.voice`.
    fn credentials(self) -> (&'static str, &'static str) {
        match self {
            Self::Gradium => (OWN_GRADIUM_KEY, OWN_GRADIUM_VOICE),
            Self::HeyGen => (OWN_HEYGEN_KEY, OWN_HEYGEN_VOICE),
        }
    }

    /// Whether the service speaks the lamp's `language` (`None` is English).
    pub fn speaks(self, language: Option<crate::language::Language>) -> bool {
        lamp_msgs::own_voice::speaks(self.id(), language.map(crate::language::Language::code))
    }
}

/// The person's own Gradium or HeyGen voice: never the relay's key or address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPcmVoice {
    pub provider: PcmProvider,
    pub key: Key,
    /// The service's voice ID, letters and digits (and for Gradium `-` and
    /// `_`).
    pub voice: String,
}

/// The person's own Gemini voice (#8754): never the relay's key or address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnGeminiVoice {
    pub key: Key,
    /// A Gemini voice name, letters and digits.
    pub voice: String,
}

/// The chat a person's own model is asked as (#8362, #8420).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnChat {
    /// Plain OpenAI chat completions at the person's endpoint.
    OpenAiCompatible,
    /// OpenRouter's, at [`OPENROUTER_BASE_URL`], never searching.
    OpenRouter,
    /// Gemini's, at [`GEMINI_BASE_URL`] (#8420).
    Gemini,
    /// Anthropic's OpenAI-compatible chat, at [`ANTHROPIC_BASE_URL`] (#8420).
    Anthropic,
}

impl OwnChat {
    /// Its name in the journal.
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::OpenRouter => "OpenRouter",
            Self::Gemini => "Gemini",
            Self::Anthropic => "Anthropic",
        }
    }
}

/// The lamp's own speech, as the route had it before the person's voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LampsVoice {
    pub base_url: String,
    pub key: Key,
    pub voice: Option<String>,
}

/// A web search service the model may call, as `second.json` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchService {
    pub url: String,
    pub key: Key,
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Google's Gemini API, called directly.
pub const GEMINI_BASE_URL: &str = lamp_msgs::own_model::GEMINI_API;
/// The text model `LAMP_SECOND_CHAT=gemini` asks, with thinking at its
/// floor (the research of 19 Oct: the fastest first token among the
/// sub-second models with the higher score).
pub const GEMINI_CHAT_MODEL: &str = "gemini-3.6-flash";
/// The voice `LAMP_SECOND_SPEECH=gemini` asks: half ElevenLabs Flash's
/// price a minute of speech, rated above it (the research of 19 Oct).
pub const GEMINI_SPEECH_MODEL: &str = lamp_msgs::own_voice::GEMINI_SPEECH_MODEL;
/// The agent adapter is local to this lamp, independent of the cloud relay.
pub const AGENT_URL_ENV: &str = "LAMP_SECOND_AGENT_URL";

/// Check the literal address before parsing so aliases, credentials and
/// URL normalization cannot change the destination of spoken words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentUrl(reqwest::Url);

impl AgentUrl {
    fn parse(value: &str) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected http://127.0.0.1:<port>/v1 or http://[::1]:<port>/v1",
            )
        };
        let base = value.strip_suffix('/').unwrap_or(value);
        let port = base
            .strip_prefix("http://127.0.0.1:")
            .or_else(|| base.strip_prefix("http://[::1]:"))
            .and_then(|path| path.strip_suffix("/v1"))
            .ok_or_else(invalid)?;
        if !port.bytes().all(|b| b.is_ascii_digit()) || port.parse::<u16>().unwrap_or(0) == 0 {
            return Err(invalid());
        }
        reqwest::Url::parse(&format!("{base}/chat/completions"))
            .map(Self)
            .map_err(|_| invalid())
    }

    pub(crate) fn completions(&self) -> reqwest::Url {
        self.0.clone()
    }
}

/// The same for text to speech (#2882): over `second.json`'s `tts_base_url`
/// (or `llm_base_url`), so a lamp can speak through a near relay.
pub const SPEECH_BASE_URL_ENV: &str = "LAMP_SECOND_SPEECH_BASE_URL";
/// The same for speech to text through the relay (#2882): over
/// `stt_base_url` (or `llm_base_url`). Deepgram's own address, with its own
/// key, is not the relay's and stays.
pub const LISTENING_BASE_URL_ENV: &str = "LAMP_SECOND_LISTENING_BASE_URL";
pub const SPEECH_MODEL_ENV: &str = "LAMP_SECOND_SPEECH_MODEL";
/// At most this many, each at most [`KEY_TERM_BYTES`].
pub const MOST_KEY_TERMS: usize = 20;
pub const KEY_TERM_BYTES: usize = 40;
/// Fields of the chat request that `llm_extra` may not replace.
const OWN_FIELDS: [&str; 5] = ["model", "messages", "stream", "tools", "tool_choice"];

/// A key read from a credential file. Never shown by Debug.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);
impl Key {
    pub fn expose(&self) -> &str {
        &self.0
    }
    #[cfg(test)]
    pub(crate) fn for_test(key: &str) -> Self {
        Self(key.to_owned())
    }
}
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key([REDACTED])")
    }
}

/// Which speech-to-text service the route uses: Deepgram when its
/// credential file is given, as in V1, otherwise the Autonomous one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stt {
    Deepgram { key: Key },
    Autonomous { base_url: String, key: Key },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsProvider {
    OpenAi,
    ElevenLabs,
}

impl TtsProvider {
    /// The voice's name in a journal line.
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI's voice",
            Self::ElevenLabs => "ElevenLabs",
        }
    }
}

/// The route with V1's fallbacks applied: an empty or absent STT or TTS
/// URL or credential file is the LLM's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecondConfig {
    pub(crate) agent_url: Option<AgentUrl>,
    pub llm_base_url: String,
    pub llm_model: String,
    pub llm_key: Key,
    pub stt: Stt,
    pub stt_language: Option<String>,
    /// Words speech to text is told to expect beside the lamp's name
    /// from the configuration file.
    pub stt_key_terms: Vec<String>,
    pub tts_base_url: String,
    pub tts_key: Key,
    pub tts_provider: TtsProvider,
    pub tts_voice: Option<String>,
    /// The configured voice's model (`tts_model`, or [`SPEECH_MODEL_ENV`]);
    /// absent, the provider's own default (`net::tts::default_model`).
    pub tts_model: Option<String>,
    /// `llm_extra`; empty when absent.
    pub llm_extra: serde_json::Map<String, serde_json::Value>,
    pub gemini: Gemini,
    /// `search_url` with `search_credential_file`; `None`: no web search.
    pub search: Option<SearchService>,
    pub hosted: Hosted,
    /// Which services' addresses the voice unit's environment gave: the
    /// relay's near addresses never go over them (#2882).
    pub pinned: Pinned,
}

/// Which of [`GEMINI_BASE_URL_ENV`], [`DEEPSEEK_BASE_URL_ENV`],
/// [`SPEECH_BASE_URL_ENV`] and [`LISTENING_BASE_URL_ENV`] were given ([`SecondConfig::with_environment`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pinned {
    pub gemini: bool,
    pub chat: bool,
    pub speech: bool,
    pub listening: bool,
}

/// Google's Gemini API as `second.json` sets it, the defaults applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gemini {
    pub base_url: String,
    pub chat_model: String,
    pub speech_model: String,
}

/// `None` when the variable is unset or empty: the second route is off.
/// Where the product's voice unit names the second route's configuration
/// (`deploy/product/lamp-voice.service`).
pub const PRODUCT_PATH: &str = "/etc/lampOS/voice/second.json";
/// The product's configuration, as `lamp-update install` places it
/// (`deploy/product/settings/second.json`, its `install::SECOND`).
pub const PRODUCT: &str = include_str!("../../../deploy/product/settings/second.json");

/// The product's configuration placed at [`PRODUCT_PATH`] when the voice's
/// unit asks for the second route there and nothing is there (#1940, the
/// reviewer's P1 at 00:09). An update round brings this binary and the
/// voice's new unit, but never what is under `/etc/lampOS`: only `lamp-update
/// install` places it, and a round runs the updater the lamp already has
/// (docs/updates.md). Without this, the first round would start a voice
/// that can't start, put every part back, and refuse every later build. It
/// is placed as install places it: this process user's, 0600, written whole
/// and then given its name. Its bytes are install's default, so a later
/// install keeps it up to date as its own. Any other path, a route other
/// than `second`, or a file already there (even another one) is left
/// alone. Returns whether it placed it.
pub fn place_product_if_missing(
    route: Option<&std::ffi::OsStr>,
    configured: Option<&std::ffi::OsStr>,
) -> io::Result<bool> {
    place_if_missing(route, configured, Path::new(PRODUCT_PATH), PRODUCT)
}

fn place_if_missing(
    route: Option<&std::ffi::OsStr>,
    configured: Option<&std::ffi::OsStr>,
    product: &Path,
    text: &str,
) -> io::Result<bool> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if route != Some(std::ffi::OsStr::new("second")) || configured.map(Path::new) != Some(product) {
        return Ok(false);
    }
    match std::fs::symlink_metadata(product) {
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let folder = product
        .parent()
        .ok_or_else(|| io::Error::other("the configuration's path has no folder"))?;
    let placing = folder.join(".second.json.placing");
    // One a cut left half written is not this one.
    let _ = std::fs::remove_file(&placing);
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&placing)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&placing, product)?;
    std::fs::File::open(folder)?.sync_all()?;
    Ok(true)
}

/// The coordinator uses the speech terms in the second route's file.
pub fn load_from_env() -> io::Result<Option<SecondConfig>> {
    from_setting(std::env::var_os(SECOND_CONFIG_ENV), |name| {
        std::env::var_os(name)
    })
}

pub(crate) fn from_setting(
    value: Option<OsString>,
    _var: impl Fn(&str) -> Option<OsString>,
) -> io::Result<Option<SecondConfig>> {
    match value {
        Some(path) if !path.is_empty() => {
            let file = load_from_path(Path::new(&path))?;
            Ok(Some(file))
        }
        _ => Ok(None),
    }
}

/// The second route's file. One that does not read is refused, naming the
/// file and why: a broken configuration is not run on. Fields this build
/// does not read are named once in the journal.
pub fn load_from_path(path: &Path) -> io::Result<SecondConfig> {
    let (config, line) = load_reporting(path)?;
    if let Some(line) = line {
        eprintln!("lamp-voice second: {line}");
    }
    Ok(config)
}

/// The file, and the journal line for its fields this build does not read.
fn load_reporting(path: &Path) -> io::Result<(SecondConfig, Option<String>)> {
    let data = read_private(path, 16_384)?;
    // Gemini's key moved to the voice unit's credential: a file that still
    // names the old field is refused by name, so the person setting the lamp
    // up is told where the key goes now, and the key is never read here.
    if serde_json::from_slice::<serde_json::Value>(&data)
        .ok()
        .and_then(|value| value.get("gemini_credential_file").cloned())
        .is_some()
    {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "gemini_credential_file is no longer read: Gemini's key is the voice unit's credential gemini.key (LoadCredential=gemini.key:<file>)",
        ));
    }
    let raw: Raw = serde_json::from_slice(&data)
        .map_err(|error| unreadable("second route configuration", path, error))?;
    let line = unread_fields(path, &raw.unread)?;
    let given = |value: Option<String>| value.filter(|v| !v.is_empty());
    let tts_provider = match given(raw.tts_provider).as_deref() {
        None | Some("openai") => TtsProvider::OpenAi,
        Some("elevenlabs") => TtsProvider::ElevenLabs,
        Some(_) => {
            return Err(invalid(
                io::ErrorKind::InvalidInput,
                "tts_provider must be openai or elevenlabs",
            ));
        }
    };
    if raw.llm_model.is_empty() {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "llm_model is required",
        ));
    }
    let llm_base_url = checked_url(raw.llm_base_url)?;
    let stt_base_url = given(raw.stt_base_url).unwrap_or_else(|| llm_base_url.clone());
    let tts_base_url = given(raw.tts_base_url).unwrap_or_else(|| llm_base_url.clone());
    let stt_file =
        given(raw.stt_credential_file).unwrap_or_else(|| raw.llm_credential_file.clone());
    let tts_file =
        given(raw.tts_credential_file).unwrap_or_else(|| raw.llm_credential_file.clone());
    let stt = match given(raw.deepgram_credential_file) {
        Some(file) => Stt::Deepgram { key: key(&file)? },
        None => Stt::Autonomous {
            base_url: checked_service_url(stt_base_url)?,
            key: key(&stt_file)?,
        },
    };
    let llm_extra = raw.llm_extra.unwrap_or_default();
    if llm_extra.len() > 16 || OWN_FIELDS.iter().any(|own| llm_extra.contains_key(*own)) {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "llm_extra may add at most 16 fields, none of the request's own",
        ));
    }
    let model = |name: Option<String>, default: &str| {
        gemini_model(given(name).unwrap_or_else(|| default.to_owned()))
    };
    let gemini = Gemini {
        base_url: checked_url(
            given(raw.gemini_base_url).unwrap_or_else(|| GEMINI_BASE_URL.to_owned()),
        )?,
        chat_model: model(raw.gemini_chat_model, GEMINI_CHAT_MODEL)?,
        speech_model: model(raw.gemini_speech_model, GEMINI_SPEECH_MODEL)?,
    };
    let search = match (given(raw.search_url), given(raw.search_credential_file)) {
        (None, None) => None,
        (Some(url), Some(file)) => Some(SearchService {
            url: checked_url(url)?,
            key: key(&file)?,
            extra: raw.search_extra.unwrap_or_default(),
        }),
        _ => {
            return Err(invalid(
                io::ErrorKind::InvalidInput,
                "search_url and search_credential_file go together",
            ));
        }
    };
    // A model's slug goes in the request's body: letters, digits and the
    // marks OpenRouter's slugs use.
    let slug = |name: Option<String>, default: &str| -> io::Result<String> {
        let name = given(name).unwrap_or_else(|| default.to_owned());
        if name.len() > 128
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '/' | ':'))
        {
            return Err(invalid(
                io::ErrorKind::InvalidInput,
                "a model name is letters, digits, '-', '.', '_', '/' and ':'",
            ));
        }
        Ok(name)
    };
    let openrouter_model = slug(raw.openrouter_model, OPENROUTER_MODEL)?;
    let openrouter_effort = match given(raw.openrouter_reasoning_effort) {
        Some(effort) => match effort.as_str() {
            "none" | "minimal" | "low" | "medium" | "high" => effort,
            _ => {
                return Err(invalid(
                    io::ErrorKind::InvalidInput,
                    "openrouter_reasoning_effort is none, minimal, low, medium or high",
                ));
            }
        },
        None => least_effort(&openrouter_model).to_owned(),
    };
    let hosted = Hosted {
        openrouter_model,
        openrouter_effort,
        deepseek_model: slug(raw.deepseek_model, DEEPSEEK_MODEL)?,
        deepseek_base_url: given(raw.deepseek_base_url)
            .map(checked_url)
            .transpose()?
            .or_else(|| relay_deepseek(&llm_base_url)),
        own_deepseek: None,
        relay_deepseek_base_url: None,
        lamps_voice: None,
        lamps_own: None,
        own_chat: None,
        own_gemini_voice: None,
        own_pcm_voice: None,
    };
    let config = SecondConfig {
        agent_url: None,
        search,
        hosted,
        llm_key: key(&raw.llm_credential_file)?,
        llm_base_url,
        llm_model: raw.llm_model,
        stt,
        stt_language: given(raw.stt_language),
        stt_key_terms: Vec::new(),
        tts_base_url: checked_service_url(tts_base_url)?,
        tts_key: key(&tts_file)?,
        tts_provider,
        tts_voice: given(raw.tts_voice),
        tts_model: given(raw.tts_model).map(gemini_model).transpose()?,
        llm_extra,
        gemini,
        pinned: Pinned::default(),
    };
    Ok((config, line))
}

/// Where systemd gives a unit its credentials (`LoadCredential=`).
pub const CREDENTIALS_ENV: &str = "CREDENTIALS_DIRECTORY";
/// The voice unit's credential for OpenRouter
/// (`LoadCredential=openrouter.key:/etc/lampOS/policy/jev.key`, the key the
/// Policy already uses).
pub const OPENROUTER_CREDENTIAL: &str = "openrouter.key";
/// The voice unit's credential for DeepSeek's own API
/// (`LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key`).
pub const DEEPSEEK_CREDENTIAL: &str = "deepseek.key";
/// The voice unit's credential for Google's Gemini API, for
/// `LAMP_SECOND_CHAT=gemini` and `LAMP_SECOND_SPEECH=gemini`
/// (`LoadCredential=gemini.key:/etc/lampOS/voice/gemini.key`).
pub const GEMINI_CREDENTIAL: &str = "gemini.key";

/// The key in the unit's credential `name`, in `directory` (the unit's
/// `CREDENTIALS_DIRECTORY`), read as the other keys are; why not, naming the
/// credential and never its contents.
pub fn unit_credential(directory: Option<&std::ffi::OsStr>, name: &str) -> io::Result<Key> {
    let directory = directory
        .filter(|directory| Path::new(directory).is_absolute())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "the voice unit has no credentials ({CREDENTIALS_ENV} is not set): {name} is given by LoadCredential={name}:<file>"
                ),
            )
        })?;
    credential(&Path::new(directory).join(name)).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("the voice unit's credential {name}: {error}"),
        )
    })
}

/// `on`: a person's own DeepSeek and Deepgram keys are used when the
/// voice unit has them (#2094, `docs/own-keys.md`); anything else, or
/// unset, and they are never read.
pub const OWN_KEYS_ENV: &str = "LAMP_OWN_KEYS";
/// The person's keys as the voice unit's credentials: root's helper keeps
/// them in one folder, loaded whole (`LoadCredential=own:<folder>`), so
/// each file is `own_<name>`.
pub const OWN_DEEPSEEK_KEY: &str = "own_deepseek.key";
/// The DeepSeek endpoint the person gave with their key, one https URL.
pub const OWN_DEEPSEEK_URL: &str = "own_deepseek.url";
pub const OWN_DEEPGRAM_KEY: &str = "own_deepgram.key";
/// The person's own OpenAI-compatible model (#8362): its key, its https
/// endpoint and its model's name, as root's helper keeps them.
pub const OWN_COMPATIBLE_KEY: &str = "own_openai_compatible.key";
pub const OWN_COMPATIBLE_URL: &str = "own_openai_compatible.url";
pub const OWN_COMPATIBLE_MODEL: &str = "own_openai_compatible.model";
/// The person's own OpenRouter key and model (#8420); its endpoint is
/// OpenRouter's own, [`OPENROUTER_BASE_URL`].
pub const OWN_OPENROUTER_KEY: &str = "own_openrouter.key";
pub const OWN_OPENROUTER_MODEL: &str = "own_openrouter.model";
/// The person's own Gemini key and model (#8420); its endpoint is Google's
/// own, [`GEMINI_BASE_URL`].
pub const OWN_GEMINI_KEY: &str = "own_gemini.key";
pub const OWN_GEMINI_MODEL: &str = "own_gemini.model";
/// The person's own Anthropic key and model (#8420); its endpoint is
/// Anthropic's own, [`ANTHROPIC_BASE_URL`].
pub const OWN_ANTHROPIC_KEY: &str = "own_anthropic.key";
pub const OWN_ANTHROPIC_MODEL: &str = "own_anthropic.model";
/// Anthropic's API, whose OpenAI-compatible chat the person's own
/// Anthropic model is asked at (#8420).
pub const ANTHROPIC_BASE_URL: &str = lamp_msgs::own_model::ANTHROPIC_API;

/// A model's name as it goes in a request's body (`lamp_msgs::own_model`).
use lamp_msgs::own_model::fits_model;

impl SecondConfig {
    /// The route as it is without the person's own OpenAI-compatible model:
    /// the lamp's own chat, for the search and the memory's passes, which
    /// only DeepSeek's own API and the relay serve (#8362). The voice stays
    /// as it is.
    pub fn lamps_own(&self) -> std::borrow::Cow<'_, Self> {
        match &self.hosted.lamps_own {
            Some(hosted) => {
                let mut config = self.clone();
                config.hosted = Hosted {
                    lamps_voice: self.hosted.lamps_voice.clone(),
                    own_gemini_voice: self.hosted.own_gemini_voice.clone(),
                    own_pcm_voice: self.hosted.own_pcm_voice.clone(),
                    lamps_own: None,
                    own_chat: None,
                    ..(**hosted).clone()
                };
                std::borrow::Cow::Owned(config)
            }
            None => std::borrow::Cow::Borrowed(self),
        }
    }
}
/// The person's ElevenLabs key and voice ID (#8367), beside the others.
pub const OWN_ELEVENLABS_KEY: &str = "own_elevenlabs.key";
pub const OWN_ELEVENLABS_VOICE: &str = "own_elevenlabs.voice";
/// ElevenLabs' own API, where the person's voice is asked for.
pub const ELEVENLABS_API: &str = "https://api.elevenlabs.io/v1";
/// The person's Gemini key and voice name (#8754), beside the others: root's
/// keys helper keeps them as `gemini_voice.key` and `gemini_voice.voice`.
pub const OWN_GEMINI_VOICE_KEY: &str = "own_gemini_voice.key";
pub const OWN_GEMINI_VOICE_VOICE: &str = "own_gemini_voice.voice";
/// The person's Gradium and HeyGen keys and voice IDs (root's keys helper
/// keeps them as `gradium.key`, `gradium.voice`, `heygen.key` and
/// `heygen.voice`).
pub const OWN_GRADIUM_KEY: &str = "own_gradium.key";
pub const OWN_GRADIUM_VOICE: &str = "own_gradium.voice";
pub const OWN_HEYGEN_KEY: &str = "own_heygen.key";
pub const OWN_HEYGEN_VOICE: &str = "own_heygen.voice";

impl SecondConfig {
    /// With the person's own keys when `on` and the unit has them: DeepSeek's
    /// chat, search and observation pass at their endpoint (absent:
    /// DeepSeek's own API) with their key, over the relay; speech to text
    /// straight to Deepgram with theirs. One journal line each, naming whose
    /// key, never a key or a URL. A key that can't be read is passed over
    /// for the relay, said by its error's kind. Off: as it was, no line.
    pub fn with_own_keys(
        self,
        on: bool,
        credentials: Option<&std::ffi::OsStr>,
    ) -> (Self, Vec<String>) {
        let switched = lamp_msgs::own_voice::switched_from_environment();
        self.with_own_keys_in(
            on,
            credentials,
            switched.as_deref(),
            crate::language::at_start(),
        )
    }

    /// [`Self::with_own_keys`] with a test lamp's `LAMP_OWN_ELEVENLABS_URL`
    /// given (`switched`, `lamp_msgs::own_voice::switched`, read only under
    /// its gate, [`LOOPBACK_SERVICES_ENV`] `on`, #8394's P2): the person's
    /// ElevenLabs voice goes there in place of [`ELEVENLABS_API`], and one
    /// more journal line names its host.
    pub fn with_own_keys_at(
        self,
        on: bool,
        credentials: Option<&std::ffi::OsStr>,
        switched: Option<&str>,
    ) -> (Self, Vec<String>) {
        self.with_own_keys_in(on, credentials, switched, None)
    }

    /// [`Self::with_own_keys_at`] with the lamp's `language` given (`None`
    /// is English): the person's Gradium or HeyGen voice is left out where
    /// the service lacks it, as Phonon is where the lamp is not in English,
    /// and the lamp's own voice speaks, with one journal line saying so.
    pub fn with_own_keys_in(
        mut self,
        on: bool,
        credentials: Option<&std::ffi::OsStr>,
        switched: Option<&str>,
        language: Option<crate::language::Language>,
    ) -> (Self, Vec<String>) {
        if !on {
            return (self, Vec::new());
        }
        let own = |name: &str| match unit_credential(credentials, name) {
            Ok(key) => Ok(Some(key)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.kind()),
        };
        let mut lines = Vec::new();
        // The person's own model (#8362, #8420): an OpenAI-compatible one,
        // else OpenRouter's, over DeepSeek's own key if more were somehow
        // there; said only when it is there.
        let read = |name: &str| -> Result<String, io::ErrorKind> {
            Ok(own(name)?
                .ok_or(io::ErrorKind::NotFound)?
                .expose()
                .trim()
                .to_owned())
        };
        let model = |name: &str| {
            let model = read(name)?;
            fits_model(&model)
                .then_some(model)
                .ok_or(io::ErrorKind::InvalidData)
        };
        let compatible = own(OWN_COMPATIBLE_KEY).and_then(|key| {
            let Some(key) = key else { return Ok(None) };
            let url =
                checked_url(read(OWN_COMPATIBLE_URL)?).map_err(|_| io::ErrorKind::InvalidData)?;
            Ok(Some((key, url, model(OWN_COMPATIBLE_MODEL)?)))
        });
        // A named provider's key and model, at its own fixed endpoint.
        let named = |key: &str, url: &str, model_file: &str| {
            own(key).and_then(|key| {
                let Some(key) = key else { return Ok(None) };
                Ok(Some((key, url.to_owned(), model(model_file)?)))
            })
        };
        let (chat, found) = match compatible {
            // The first named provider with a key, in the order every user of
            // the person's keys takes (`lamp_msgs::own_model::PRECEDENCE`).
            Ok(None) => lamp_msgs::own_model::PRECEDENCE
                .into_iter()
                .filter_map(|service| {
                    use lamp_msgs::own_model::Model;
                    let chat = match service {
                        Model::OpenRouter => OwnChat::OpenRouter,
                        Model::Gemini => OwnChat::Gemini,
                        Model::Anthropic => OwnChat::Anthropic,
                        Model::OpenAiCompatible | Model::DeepSeek => return None,
                    };
                    let id = service.id();
                    let found = named(
                        &format!("own_{id}.key"),
                        service.base()?,
                        &format!("own_{id}.model"),
                    );
                    Some((chat, found))
                })
                .find(|(_, found)| !matches!(found, Ok(None)))
                .unwrap_or((OwnChat::OpenRouter, Ok(None))),
            found => (OwnChat::OpenAiCompatible, found),
        };
        let compatible_line = match found {
            Ok(Some((key, url, model))) => {
                let line = match chat {
                    OwnChat::OpenAiCompatible => format!(
                        "OpenAI-compatible: the person's own key, at {}, model {model} (LAMP_OWN_KEYS)",
                        host(&url)
                    ),
                    OwnChat::OpenRouter | OwnChat::Gemini | OwnChat::Anthropic => format!(
                        "{}: the person's own key, model {model} (LAMP_OWN_KEYS)",
                        chat.name()
                    ),
                };
                let lamps_own = self.hosted.clone();
                self.hosted.relay_deepseek_base_url = self.hosted.deepseek_base_url.replace(url);
                self.hosted.deepseek_model = model;
                self.hosted.own_deepseek = Some(key);
                self.hosted.lamps_own = Some(Box::new(lamps_own));
                self.hosted.own_chat = Some(chat);
                Some(line)
            }
            Ok(None) => None,
            Err(kind) => Some(format!(
                "{}: the relay, the person's key could not be read ({kind}) (LAMP_OWN_KEYS)",
                chat.name()
            )),
        };
        let deepseek = own(OWN_DEEPSEEK_KEY).and_then(|key| {
            let Some(key) = key else { return Ok(None) };
            let url = match own(OWN_DEEPSEEK_URL)? {
                Some(url) => checked_url(url.expose().trim().to_owned())
                    .map_err(|_| io::ErrorKind::InvalidData)?,
                None => DEEPSEEK_BASE_URL.to_owned(),
            };
            Ok(Some((key, url)))
        });
        lines.push(match deepseek {
            Ok(Some(_)) if self.hosted.lamps_own.is_some() => {
                "DeepSeek: the person's own model in its place (LAMP_OWN_KEYS)".to_owned()
            }
            Ok(Some((key, url))) => {
                let line = format!(
                    "DeepSeek: the person's own key, at {} (LAMP_OWN_KEYS)",
                    host(&url)
                );
                self.hosted.relay_deepseek_base_url = self.hosted.deepseek_base_url.replace(url);
                self.hosted.own_deepseek = Some(key);
                line
            }
            Ok(None) => "DeepSeek: the relay, no key of the person's (LAMP_OWN_KEYS)".to_owned(),
            Err(kind) => format!(
                "DeepSeek: the relay, the person's key could not be read ({kind}) (LAMP_OWN_KEYS)"
            ),
        });
        lines.push(match own(OWN_DEEPGRAM_KEY) {
            Ok(Some(key)) => {
                self.stt = Stt::Deepgram { key };
                "Deepgram: the person's own key (LAMP_OWN_KEYS)".to_owned()
            }
            Ok(None) => "Deepgram: the relay, no key of the person's (LAMP_OWN_KEYS)".to_owned(),
            Err(kind) => format!(
                "Deepgram: the relay, the person's key could not be read ({kind}) (LAMP_OWN_KEYS)"
            ),
        });
        // The person's Gemini voice (#8754): their key and voice name straight
        // at Google, over the language's and the chosen voice, whatever the
        // configured voice is; that one is left as it is, the lamp's own, for
        // the fallback. Said only when its key is there. One own voice is
        // kept at a time; were both there, Gemini's speaks (a fixed order).
        let gemini_voice = own(OWN_GEMINI_VOICE_KEY).and_then(|key| {
            let Some(key) = key else { return Ok(None) };
            let voice = own(OWN_GEMINI_VOICE_VOICE)?
                .map(|voice| voice.expose().trim().to_owned())
                .filter(|voice| {
                    !voice.is_empty()
                        && voice.len() <= 64
                        && voice.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .ok_or(io::ErrorKind::InvalidData)?;
            Ok(Some(OwnGeminiVoice { key, voice }))
        });
        let gemini_voice_line = match gemini_voice {
            Ok(Some(voice)) => {
                self.hosted.own_gemini_voice = Some(voice);
                Some(
                    "Gemini voice: the person's own key and voice, the lamp's own voice kept for when it fails (LAMP_OWN_KEYS)"
                        .to_owned(),
                )
            }
            Ok(None) => None,
            Err(kind) => Some(format!(
                "Gemini voice: the lamp's own voice, the person's key or voice could not be read ({kind}) (LAMP_OWN_KEYS)"
            )),
        };
        // The person's Gradium or HeyGen voice: their key and voice ID
        // straight at the service's own API, over the language's and the
        // chosen voice, as Gemini's is; the lamp's kept for the fallback.
        // One own voice is kept at a time; were more there, a fixed order:
        // Gemini's, then Gradium's, then HeyGen's. Said only when its key is
        // there. Where the service lacks the lamp's language, the lamp's own
        // voice speaks, said once.
        let mut pcm_lines = Vec::new();
        if self.hosted.own_gemini_voice.is_none() {
            for provider in [PcmProvider::Gradium, PcmProvider::HeyGen] {
                let (key_file, voice_file) = provider.credentials();
                let found = own(key_file).and_then(|key| {
                    let Some(key) = key else { return Ok(None) };
                    let voice = own(voice_file)?
                        .map(|voice| voice.expose().trim().to_owned())
                        .filter(|voice| lamp_msgs::own_voice::fits_voice_id(provider.id(), voice))
                        .ok_or(io::ErrorKind::InvalidData)?;
                    Ok(Some(OwnPcmVoice {
                        provider,
                        key,
                        voice,
                    }))
                });
                let name = provider.name();
                match found {
                    Ok(Some(_)) if !provider.speaks(language) => pcm_lines.push(format!(
                        "{name} voice: the lamp's own voice, {name} does not speak the lamp's language ({}) (LAMP_OWN_KEYS)",
                        language.map_or("en", crate::language::Language::code)
                    )),
                    Ok(Some(voice)) => {
                        self.hosted.own_pcm_voice = Some(voice);
                        pcm_lines.push(format!(
                            "{name} voice: the person's own key and voice, the lamp's own voice kept for when it fails (LAMP_OWN_KEYS)"
                        ));
                    }
                    Ok(None) => {}
                    Err(kind) => pcm_lines.push(format!(
                        "{name} voice: the lamp's own voice, the person's key or voice could not be read ({kind}) (LAMP_OWN_KEYS)"
                    )),
                }
                if self.hosted.own_pcm_voice.is_some() {
                    break;
                }
            }
        }
        // The person's voice (#8367): their key and voice ID straight at
        // ElevenLabs, over the language's and the chosen voice; the lamp's
        // kept for the fallback. Only when the route speaks with ElevenLabs,
        // and not beside the person's Gemini, Gradium or HeyGen voice.
        let mut switched_line = None;
        if self.tts_provider == TtsProvider::ElevenLabs
            && self.hosted.own_gemini_voice.is_none()
            && self.hosted.own_pcm_voice.is_none()
        {
            let voice = own(OWN_ELEVENLABS_KEY).and_then(|key| {
                let Some(key) = key else { return Ok(None) };
                let id = own(OWN_ELEVENLABS_VOICE)?
                    .map(|id| id.expose().trim().to_owned())
                    .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .ok_or(io::ErrorKind::InvalidData)?;
                Ok(Some((key, id)))
            });
            lines.push(match voice {
                Ok(Some((key, id))) => {
                    let at = switched.unwrap_or(ELEVENLABS_API);
                    switched_line = switched.map(|at| format!(
                        "ElevenLabs: the person's own voice goes to {}, not ElevenLabs' own API (LAMP_OWN_ELEVENLABS_URL, test lamps only)",
                        host(at)
                    ));
                    self.hosted.lamps_voice = Some(LampsVoice {
                        base_url: std::mem::replace(&mut self.tts_base_url, at.to_owned()),
                        key: std::mem::replace(&mut self.tts_key, key),
                        voice: self.tts_voice.replace(id),
                    });
                    "ElevenLabs: the person's own key and voice (LAMP_OWN_KEYS)".to_owned()
                }
                Ok(None) => "ElevenLabs: the lamp's own voice, no key of the person's (LAMP_OWN_KEYS)".to_owned(),
                Err(kind) => format!(
                    "ElevenLabs: the lamp's own voice, the person's key or voice could not be read ({kind}) (LAMP_OWN_KEYS)"
                ),
            });
        }
        lines.extend(gemini_voice_line);
        lines.extend(pcm_lines);
        lines.extend(compatible_line);
        lines.extend(switched_line);
        (self, lines)
    }
}

/// A URL's host, as the journal names where the person's words go: never
/// its path.
pub fn host(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or("")
}

/// The least OpenRouter's `reasoning.effort` may be for `model`: Gemini 3
/// cannot stop thinking, so `minimal`; any other is asked not to think.
pub fn least_effort(model: &str) -> &'static str {
    if model.starts_with("google/") {
        "minimal"
    } else {
        "none"
    }
}

/// A key from a private credential file, read as `second.json`'s are.
pub(crate) fn credential(file: &Path) -> io::Result<Key> {
    key(file
        .to_str()
        .ok_or_else(|| invalid(io::ErrorKind::InvalidInput, "credential path must be UTF-8"))?)
}

fn invalid(kind: io::ErrorKind, message: &'static str) -> io::Error {
    io::Error::new(kind, message)
}

fn key(file: &str) -> io::Result<Key> {
    if !Path::new(file).is_absolute() {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "credential path must be absolute",
        ));
    }
    let text = read_credential(Path::new(file))?;
    if text.trim().is_empty() {
        return Err(invalid(
            io::ErrorKind::InvalidData,
            "credential file is empty",
        ));
    }
    Ok(Key(text))
}

/// A Gemini model's name, a path segment of the request's URL.
fn gemini_model(name: String) -> io::Result<String> {
    if name.len() > 128
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
    {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "a model name is letters, digits, '-', '.' and '_'",
        ));
    }
    Ok(name)
}

impl SecondConfig {
    /// With [`AGENT_URL_ENV`],
    /// [`SPEECH_BASE_URL_ENV`], [`LISTENING_BASE_URL_ENV`], and [`SPEECH_MODEL_ENV`]
    /// as `var` gives them, over the file's; unset or
    /// empty, the file's stay. Refused as the file's fields are, naming the
    /// variable.
    pub fn with_environment(mut self, var: impl Fn(&str) -> Option<OsString>) -> io::Result<Self> {
        let given = |name: &str| -> io::Result<Option<String>> {
            var(name)
                .filter(|value| !value.is_empty())
                .map(|value| {
                    value.into_string().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("{name} is not Unicode"),
                        )
                    })
                })
                .transpose()
        };
        fn named(name: &'static str) -> impl Fn(io::Error) -> io::Error {
            move |error| io::Error::new(error.kind(), format!("{name}: {error}"))
        }
        self.agent_url = given(AGENT_URL_ENV)?
            .as_deref()
            .map(AgentUrl::parse)
            .transpose()
            .map_err(named(AGENT_URL_ENV))?;
        if let Some(url) = given(SPEECH_BASE_URL_ENV)? {
            self.tts_base_url = checked_service_url(url).map_err(named(SPEECH_BASE_URL_ENV))?;
            self.pinned.speech = true;
        }
        if let Some(url) = given(LISTENING_BASE_URL_ENV)? {
            let url = checked_service_url(url).map_err(named(LISTENING_BASE_URL_ENV))?;
            if let Stt::Autonomous { base_url, .. } = &mut self.stt {
                *base_url = url;
            }
            self.pinned.listening = true;
        }
        // The chosen voice's model: Gemini's, or the configured voice's
        // (ElevenLabs, OpenAI); only the voice in use reads its own (#1712:
        // the owner, "use v4 turbo").
        if let Some(model) = given(SPEECH_MODEL_ENV)? {
            let model = gemini_model(model).map_err(named(SPEECH_MODEL_ENV))?;
            self.gemini.speech_model = model.clone();
            self.tts_model = Some(model);
        }
        // The owner's language (#4473), over the file's and the unit's: its
        // speech to text, and an ElevenLabs model and voice that speak it.
        // English, unset or unknown changes nothing.
        if let Some(language) = crate::language::from_var(&var) {
            self.stt_language = Some(language.stt().to_owned());
            if self.tts_provider == TtsProvider::ElevenLabs {
                if let Some(model) = language.speech_model() {
                    self.tts_model = Some(model.to_owned());
                }
                self.tts_voice = Some(language.voice().to_owned());
            }
        }
        // The owner's chosen voice (#5394, `LAMP_CHOSEN_VOICE=on`), over the
        // language's; none kept, or one this build lacks, changes nothing.
        if self.tts_provider == TtsProvider::ElevenLabs
            && let Some(voice) = crate::chosen_voice::voice(&var)
        {
            self.tts_voice = Some(voice);
        }
        Ok(self)
    }
}

/// The desktop-only switch that lets the speech-to-text and text-to-speech
/// base URLs be plain `http://127.0.0.1:PORT` or `http://[::1]:PORT` (a local
/// service, lamp-sim's, reached by the real voice). Off unless it is exactly
/// `on`; no product unit sets it (a test reads the units). Also the gate of
/// a test lamp's `LAMP_OWN_ELEVENLABS_URL` (`lamp_msgs::own_voice::GATE`,
/// #8394's P2), read under it by the voice and the keys helper alike.
pub const LOOPBACK_SERVICES_ENV: &str = "LAMP_VOICE_LOOPBACK_SERVICES";

/// Whether [`LOOPBACK_SERVICES_ENV`] is `on`.
pub(crate) fn loopback_services_on() -> bool {
    switch_is_on(std::env::var(LOOPBACK_SERVICES_ENV).ok().as_deref())
}

/// `on`, and nothing else (not `ON`, `1`, `true` or ` on`).
fn switch_is_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The parsed `url` when it is a plain local service address: scheme `http`
/// (or `ws`), its PARSED host the literal `127.0.0.1` or `::1` (never
/// `localhost`, a name or another address), no user, password, query or
/// fragment, at most 2048 bytes. Says nothing about the switch.
fn loopback_parsed(url: &str) -> Option<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).ok()?;
    // `host_str` is the parsed host: an IPv4 as its dotted form, an IPv6 in
    // brackets; a name stays a name, so `localhost` is not either.
    (url.len() <= 2048
        && matches!(parsed.scheme(), "http" | "ws")
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && matches!(parsed.host_str(), Some("127.0.0.1" | "[::1]")))
    .then_some(parsed)
}

/// Whether `url` is a plain local service address ([`loopback_parsed`]).
pub(crate) fn is_loopback_literal(url: &str) -> bool {
    loopback_parsed(url).is_some()
}

/// [`checked_url`] for a speech-to-text or text-to-speech base URL (and for
/// them only, never the language model's, Gemini's, DeepSeek's or the search's):
/// https as ever, or, with [`LOOPBACK_SERVICES_ENV`] `on`, a local plain
/// `http` address ([`loopback_parsed`]), kept as it parsed, so the address
/// stored is the one checked. Anything else is refused as before.
pub(crate) fn checked_service_url(url: String) -> io::Result<String> {
    checked_service_url_with(url, loopback_services_on())
}

/// [`checked_service_url`] with the switch given (the tests', so that none
/// sets a process-wide variable).
fn checked_service_url_with(url: String, loopback_on: bool) -> io::Result<String> {
    if loopback_on
        && let Some(parsed) = loopback_parsed(&url).filter(|parsed| parsed.scheme() == "http")
    {
        // The parsed form writes a bare host's path as `/`; the base URLs are
        // kept without a trailing slash.
        let stored = parsed.as_str();
        let stored = if parsed.path() == "/" {
            stored.trim_end_matches('/')
        } else {
            stored
        };
        return Ok(stored.to_owned());
    }
    checked_url(url)
}

/// A service URL as the file's are taken: https, a host, no `?`, `#` or `@`,
/// at most 2048 bytes; the relay's near addresses are checked the same (#2882).
pub(crate) fn checked_url(url: String) -> io::Result<String> {
    if !lamp_msgs::own_model::https_url(&url) {
        return Err(invalid(
            io::ErrorKind::InvalidInput,
            "service URL must be https with a host",
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    fn directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-second-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn private(path: &Path, text: &str) {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    /// The configuration with `extra` fields, beside an LLM key file.
    fn written(name: &str, extra: &str) -> (PathBuf, PathBuf) {
        let directory = directory(name);
        let llm = directory.join("llm.key");
        private(&llm, "llm-secret\n");
        let config = directory.join("second.json");
        private(
            &config,
            &format!(
                r#"{{"llm_base_url":"https://llm.example.invalid/v1","llm_model":"m","llm_credential_file":"{}"{extra}}}"#,
                llm.display()
            ),
        );
        (directory, config)
    }

    #[test]
    fn an_unset_or_empty_variable_leaves_the_route_off() {
        assert!(from_setting(None, |_| None).unwrap().is_none());
        assert!(
            from_setting(Some(OsString::new()), |_| None)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn absent_stt_and_tts_settings_are_the_llms() {
        let (_, config) = written("fallback", r#","stt_base_url":"","tts_voice":"alloy""#);
        let route = load_from_path(&config).unwrap();
        assert_eq!(route.llm_key.expose(), "llm-secret");
        assert_eq!(
            route.stt,
            Stt::Autonomous {
                base_url: "https://llm.example.invalid/v1".into(),
                key: route.llm_key.clone(),
            }
        );
        assert_eq!(route.tts_base_url, route.llm_base_url);
        assert_eq!(route.tts_key, route.llm_key);
        assert_eq!(route.tts_provider, TtsProvider::OpenAi);
        assert_eq!(route.tts_voice.as_deref(), Some("alloy"));
        assert!(!format!("{route:?}").contains("llm-secret"));
    }

    #[test]
    fn a_deepgram_credential_selects_deepgram() {
        let directory = directory("deepgram");
        let deepgram = directory.join("deepgram.key");
        private(&deepgram, "dg-secret");
        let (_, config) = written(
            "deepgram",
            &format!(
                r#","deepgram_credential_file":"{}","tts_provider":"elevenlabs","tts_base_url":"https://tts.example.invalid""#,
                deepgram.display()
            ),
        );
        let route = load_from_path(&config).unwrap();
        assert_eq!(
            route.stt,
            Stt::Deepgram {
                key: Key("dg-secret".into())
            }
        );
        assert_eq!(route.tts_provider, TtsProvider::ElevenLabs);
        assert_eq!(route.tts_base_url, "https://tts.example.invalid");
    }

    #[test]
    fn a_key_written_in_the_configuration_is_refused() {
        let (_, config) = written("inline", r#","llm_api_key":"sk-inline""#);
        let error = load_from_path(&config).unwrap_err();
        assert!(error.to_string().contains("llm_api_key"), "{error}");
        assert!(!error.to_string().contains("sk-inline"));
    }

    /// A key pasted into the wrong field is refused, and neither the error
    /// nor a journal line quotes it (#2061): serde's kind and place only.
    #[test]
    fn a_key_pasted_into_a_known_field_is_never_quoted() {
        for (name, extra) in [
            (
                "planted-provider",
                r#","tts_provider":"sk-test-PLANTED-0000""#,
            ),
            ("planted-extra", r#","llm_extra":"sk-test-PLANTED-0000""#),
        ] {
            let (_, config) = written(name, extra);
            let error = load_reporting(&config).err().unwrap();
            assert!(!format!("{error} {error:?}").contains("PLANTED"), "{error}");
        }
        let (_, config) = written(
            "planted-extra-place",
            r#","llm_extra":"sk-test-PLANTED-0000""#,
        );
        let error = load_from_path(&config).unwrap_err().to_string();
        let (why, column) = error.rsplit_once(" column ").unwrap();
        assert!(why.ends_with(": Data at line 1"), "{error}");
        assert!(column.parse::<usize>().is_ok(), "{error}");
    }

    /// A field a newer build writes is read past and named once at start
    /// (#1505, #1680); a known field with a bad value is still refused.
    #[test]
    fn a_field_from_a_newer_build_is_read_past_and_named() {
        let (_, config) = written("newer", r#","tts_speed":1.2,"newer":{"a":[1]}"#);
        let (route, line) = load_reporting(&config).unwrap();
        assert_eq!(route.llm_model, "m");
        assert_eq!(
            line.unwrap(),
            format!(
                "{}: fields this build does not read, ignored: newer, tts_speed",
                config.display()
            )
        );
        let (_, plain) = written("plain", "");
        assert_eq!(load_reporting(&plain).unwrap().1, None);
        let (_, bad) = written("newer-bad", r#","newer":1,"stt_language":7"#);
        let error = load_from_path(&bad).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains(bad.to_str().unwrap()), "{error}");
    }

    #[test]
    fn an_unknown_tts_provider_is_refused() {
        let (_, config) = written("provider", r#","tts_provider":"polly""#);
        let error = load_from_path(&config).unwrap_err();
        assert!(error.to_string().contains("openai or elevenlabs"));
    }

    #[test]
    fn a_credential_others_can_read_is_refused() {
        let (directory, config) = written("mode", "");
        fs::set_permissions(directory.join("llm.key"), fs::Permissions::from_mode(0o644)).unwrap();
        let error = load_from_path(&config).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_plain_http_url_is_refused() {
        let (_, config) = written("http", r#","tts_base_url":"http://tts.example.invalid""#);
        assert!(load_from_path(&config).is_err());
    }

    /// Without its fields, Gemini is Google's own API, its key left to the
    /// Live route's, and the research's two models; nothing extra is sent.
    #[test]
    fn gemini_defaults_to_googles_api_and_the_researched_models() {
        let (_, config) = written("gemini-defaults", "");
        let route = load_from_path(&config).unwrap();
        assert_eq!(
            route.gemini,
            Gemini {
                base_url: GEMINI_BASE_URL.into(),
                chat_model: GEMINI_CHAT_MODEL.into(),
                speech_model: GEMINI_SPEECH_MODEL.into(),
            }
        );
        assert!(route.llm_extra.is_empty());
    }

    /// Gemini's key is the voice unit's credential `gemini.key`, never a
    /// field of this file: a file that still names one is refused, so a key
    /// put there is never passed over in silence.
    #[test]
    fn gemini_and_the_extra_chat_fields_are_taken_as_written() {
        let directory = directory("gemini-set");
        let google = directory.join("google.key");
        private(&google, "g-secret\n");
        let (_, config) = written(
            "gemini-key-field",
            &format!(r#","gemini_credential_file":"{}""#, google.display()),
        );
        let refused = load_from_path(&config).unwrap_err().to_string();
        assert!(refused.contains("gemini_credential_file"), "{refused}");
        assert!(!refused.contains("g-secret"));
        let (_, config) = written(
            "gemini-set",
            r#","gemini_base_url":"https://gemini.example.invalid/v1beta","gemini_chat_model":"gemini-3.5-flash-lite","gemini_speech_model":"gemini-3.8-flash-tts","llm_extra":{"thinking":{"type":"disabled"}}"#,
        );
        let route = load_from_path(&config).unwrap();
        assert_eq!(
            route.gemini.base_url,
            "https://gemini.example.invalid/v1beta"
        );
        assert_eq!(route.gemini.chat_model, "gemini-3.5-flash-lite");
        assert_eq!(route.gemini.speech_model, "gemini-3.8-flash-tts");
        assert_eq!(
            serde_json::Value::Object(route.llm_extra.clone()),
            serde_json::json!({"thinking": {"type": "disabled"}})
        );
    }

    /// #1712: the unit's Gemini endpoint and voice are taken over the
    /// file's, unset or empty leave the file's, and a bad one is refused
    /// naming its variable, as the file's fields are.

    #[test]
    fn the_units_gemini_endpoint_voice_and_key_terms_go_over_the_files() {
        let (_, config) = written("gemini-env", "");
        let route = || load_from_path(&config).unwrap();
        let set = route()
            .with_environment(|name| match name {
                SPEECH_MODEL_ENV => Some("gemini-3.8-flash-tts".into()),
                _ => None,
            })
            .unwrap();
        assert_eq!(set.gemini.base_url, route().gemini.base_url);
        assert_eq!(set.gemini.speech_model, "gemini-3.8-flash-tts");
        assert_eq!(set.tts_model.as_deref(), Some("gemini-3.8-flash-tts"));
        assert_eq!(route().tts_model, None, "the provider's own default");
        let (_, turbo) = written(
            "tts-model",
            r#","tts_provider":"elevenlabs","tts_model":"eleven_v4_turbo""#,
        );
        assert_eq!(
            load_from_path(&turbo).unwrap().tts_model.as_deref(),
            Some("eleven_v4_turbo")
        );
        let (_, odd) = written("tts-model-odd", r#","tts_model":"../x""#);
        assert!(load_from_path(&odd).is_err());
        assert_eq!(set.gemini.chat_model, GEMINI_CHAT_MODEL);
        let unset = route().with_environment(|_| Some("".into())).unwrap();
        assert_eq!(unset.gemini, route().gemini);
        assert!(set.stt_key_terms.is_empty());
        for (name, value) in [
            (SPEECH_BASE_URL_ENV, "http://plain.example.invalid"),
            (LISTENING_BASE_URL_ENV, "https://relay.example.invalid/#x"),
            (SPEECH_MODEL_ENV, "tts/../chat"),
        ] {
            let refused = route()
                .with_environment(|asked| (asked == name).then(|| value.into()))
                .unwrap_err()
                .to_string();
            assert!(refused.starts_with(name), "{refused}");
        }
    }

    /// #2882: speech's and listening's own addresses go over the file's,
    /// unset or empty leave the file's, and listening's leaves Deepgram's.
    #[test]
    fn the_units_speech_and_listening_addresses_go_over_the_files() {
        let (_, config) = written("speech-listening-env", "");
        let route = || load_from_path(&config).unwrap();
        // Another host than the company relay's: a complete API base.
        let near = "https://near.example.invalid/api/v1/ai/v1";
        let set = route()
            .with_environment(|name| {
                [SPEECH_BASE_URL_ENV, LISTENING_BASE_URL_ENV]
                    .contains(&name)
                    .then(|| near.into())
            })
            .unwrap();
        assert_eq!(set.tts_base_url, near);
        assert!(matches!(&set.stt, Stt::Autonomous { base_url, .. } if base_url == near));
        assert_ne!(route().tts_base_url, near);
        assert!(matches!(&route().stt, Stt::Autonomous { base_url, .. } if base_url != near));
        let unset = route().with_environment(|_| Some("".into())).unwrap();
        assert_eq!(unset.tts_base_url, route().tts_base_url);
        assert!(
            matches!((&unset.stt, &route().stt), (Stt::Autonomous { base_url: a, .. }, Stt::Autonomous { base_url: b, .. }) if a == b)
        );
        let mut deepgram = route();
        deepgram.stt = Stt::Deepgram {
            key: Key("deepgram-test-key".into()),
        };
        let kept = deepgram
            .with_environment(|name| (name == LISTENING_BASE_URL_ENV).then(|| near.into()))
            .unwrap();
        assert!(matches!(kept.stt, Stt::Deepgram { .. }));
    }

    #[test]
    fn agent_url_accepts_only_an_explicit_loopback_adapter() {
        let (_, file) = written("agent-urls", "");
        let config = load_from_path(&file).unwrap();
        let read = |url: &str| {
            config
                .clone()
                .with_environment(|name| (name == AGENT_URL_ENV).then(|| url.into()))
        };
        assert!(read("").unwrap().agent_url.is_none());
        for url in ["http://127.0.0.1:8765/v1", "http://[::1]:8765/v1/"] {
            let endpoint = read(url).unwrap().agent_url.unwrap().completions();
            assert_eq!(endpoint.path(), "/v1/chat/completions");
            assert_eq!(endpoint.port(), Some(8765));
        }
        for url in [
            "http://127.0.0.1:0/v1",
            "http://127.0.0.1:65536/v1",
            "http://127.1:8765/v1",
            "http://localhost:8765/v1",
            "http://10.0.0.1:8765/v1",
            "http://secret@127.0.0.1:8765/v1",
            "http://127.0.0.1:8765/v1?secret",
            "http://127.0.0.1:8765/v1#secret",
            "http://127.0.0.1:8765/../v1",
        ] {
            let err = read(url).unwrap_err().to_string();
            assert!(err.contains(AGENT_URL_ENV) && !err.contains("secret"));
        }
    }

    /// #2882: each address the unit's environment gives is pinned, so the
    /// relay's near address never goes over it; unset or empty, none is.
    #[test]
    fn the_units_addresses_are_pinned_and_only_those() {
        let (_, config) = written("pinned-env", "");
        let route = || load_from_path(&config).unwrap();
        assert_eq!(route().pinned, Pinned::default());
        let empty = route().with_environment(|_| Some("".into())).unwrap();
        assert_eq!(empty.pinned, Pinned::default());
        for (name, pinned) in [
            (
                SPEECH_BASE_URL_ENV,
                Pinned {
                    speech: true,
                    ..Pinned::default()
                },
            ),
            (
                LISTENING_BASE_URL_ENV,
                Pinned {
                    listening: true,
                    ..Pinned::default()
                },
            ),
        ] {
            let set = route()
                .with_environment(|asked| {
                    (asked == name).then(|| "https://near.example.invalid/ai".into())
                })
                .unwrap();
            assert_eq!(set.pinned, pinned, "{name}");
        }
    }

    /// OpenRouter's pinned DeepSeek snapshot and DeepSeek's own Flash by
    /// default, each asked to think as little as it can; a model set is
    /// taken, a strange name or effort refused.
    #[test]
    fn the_hosted_chats_default_to_the_owners_picks_and_think_least() {
        let (_, config) = written("hosted-defaults", "");
        assert_eq!(
            load_from_path(&config).unwrap().hosted,
            Hosted {
                openrouter_model: "deepseek/deepseek-v4.1-flash-1017".into(),
                openrouter_effort: "none".into(),
                deepseek_model: "deepseek-flash".into(),
                deepseek_base_url: None,
                own_deepseek: None,
                relay_deepseek_base_url: None,
                lamps_voice: None,
                lamps_own: None,
                own_chat: None,
                own_gemini_voice: None,
                own_pcm_voice: None,
            }
        );
        let (_, config) = written(
            "hosted-set",
            r#","openrouter_model":"google/gemini-3.6-flash","deepseek_model":"deepseek-v4-pro""#,
        );
        let hosted = load_from_path(&config).unwrap().hosted;
        assert_eq!(hosted.openrouter_model, "google/gemini-3.6-flash");
        assert_eq!(hosted.openrouter_effort, "minimal");
        assert_eq!(hosted.deepseek_model, "deepseek-v4-pro");
        let (_, config) = written("hosted-effort", r#","openrouter_reasoning_effort":"low""#);
        assert_eq!(
            load_from_path(&config).unwrap().hosted.openrouter_effort,
            "low"
        );
        for extra in [
            r#","openrouter_reasoning_effort":"max""#,
            r#","openrouter_model":"deepseek flash""#,
            r#","deepseek_model":"x\"y""#,
        ] {
            let (_, config) = written("hosted-refused", extra);
            assert!(load_from_path(&config).is_err(), "{extra}");
        }
    }

    /// #2094: the person's keys, absent, present and removed, give the
    /// relay, their own and the relay again; off, they are never read; one
    /// that can't be read is passed over; no line holds a key or the URL.
    /// El's P1 on #2978: the product's own `second.json`, as `lamp-update`
    /// places it (the file a round keeps from an older updater is the same),
    /// reaches DeepSeek through the company relay with no
    /// `LAMP_SECOND_DEEPSEEK_BASE_URL`, and its chat may be routed near
    /// (#2882). An own key over it keeps the relay to fall back to (El's
    /// P2). Another host gets nothing; a `deepseek_base_url` or the
    /// variable goes over the default.
    #[test]
    fn the_company_relay_reaches_deepseek_through_itself() {
        const RELAY: &str = "https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek";
        assert_eq!(
            relay_deepseek("https://campaign-api.autonomous.ai/api/v1/ai").as_deref(),
            Some(RELAY)
        );
        assert_eq!(
            relay_deepseek("https://campaign-api.autonomous.ai/api/v1/ai/").as_deref(),
            Some(RELAY)
        );
        assert_eq!(relay_deepseek("https://llm.example.invalid/v1"), None);
        assert_eq!(
            relay_deepseek("http://campaign-api.autonomous.ai/api/v1/ai"),
            None
        );
        assert_eq!(
            relay_deepseek("https://campaign-api.autonomous.ai.example.invalid/ai"),
            None
        );
        // The product's file, its key at a test path.
        let folder = directory("product-relay-deepseek");
        let llm = folder.join("credential");
        private(&llm, "relay-secret\n");
        let product = include_str!("../../../deploy/product/settings/second.json")
            .replace("/etc/lampOS/voice/credential", &llm.display().to_string());
        let file = folder.join("second.json");
        private(&file, &product);
        let route = load_from_path(&file).unwrap();
        assert_eq!(route.hosted.deepseek_base_url.as_deref(), Some(RELAY));
        assert_eq!(route.pinned, Pinned::default());
        let deepseek = crate::second_provider::worker::RouteFlags {
            chat: Some(crate::second_provider::worker::ChatRoute::DeepSeek),
            ..Default::default()
        };
        assert!(crate::second_provider::worker::relay_routable(&route, deepseek, None).chat);
        // Its key is the relay's, with no deepseek.key (El's P3).
        assert_eq!(
            crate::second_provider::worker::deepseek_key(&route, None)
                .unwrap()
                .expose(),
            "relay-secret"
        );
        // An own key over it: the relay to fall back to.
        let units = directory("product-relay-own");
        private(&units.join(OWN_DEEPSEEK_KEY), "sk-own-2978-000000000000\n");
        let (own, _) = route.clone().with_own_keys(true, Some(units.as_os_str()));
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some(DEEPSEEK_BASE_URL)
        );
        assert_eq!(own.hosted.relay_deepseek_base_url.as_deref(), Some(RELAY));
        // A file's own address, or the variable, goes over the default.
        let named = product.replace(
            "\"tts_provider\"",
            "\"deepseek_base_url\":\"https://other.example.invalid/deepseek\",\"tts_provider\"",
        );
        private(&file, &named);
        assert_eq!(
            load_from_path(&file)
                .unwrap()
                .hosted
                .deepseek_base_url
                .as_deref(),
            Some("https://other.example.invalid/deepseek")
        );
    }

    #[test]
    fn the_persons_own_keys_are_used_only_with_the_switch_and_never_shown() {
        let planted = "sk-planted-2094-0000000000000000";
        let (_, config) = written("own-keys", "");
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-keys-units");
        let dir = Some(units.as_os_str());
        // Absent: the relay.
        let (absent, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(absent, relay);
        assert!(
            lines.iter().all(|line| line.contains("the relay")),
            "{lines:?}"
        );
        // Present.
        private(&units.join(OWN_DEEPSEEK_KEY), &format!("{planted}\n"));
        private(&units.join(OWN_DEEPGRAM_KEY), planted);
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(own.hosted.own_deepseek.as_ref().unwrap().expose(), planted);
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some(DEEPSEEK_BASE_URL)
        );
        // No relay was set in this file: none to fall back to.
        assert_eq!(own.hosted.relay_deepseek_base_url, None);
        assert!(matches!(&own.stt, Stt::Deepgram { key } if key.expose() == planted));
        assert_eq!(
            lines,
            [
                "DeepSeek: the person's own key, at api.deepseek.com (LAMP_OWN_KEYS)",
                "Deepgram: the person's own key (LAMP_OWN_KEYS)"
            ]
        );
        assert!(!format!("{own:?}").contains(planted));
        // Their endpoint, taken; one that is not https is not.
        private(
            &units.join(OWN_DEEPSEEK_URL),
            "https://deepseek.example.invalid/v1\n",
        );
        let mut relayed = relay.clone();
        relayed.hosted.deepseek_base_url = Some("https://relay.example.invalid/deepseek".into());
        let (own, lines) = relayed.with_own_keys(true, dir);
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some("https://deepseek.example.invalid/v1")
        );
        assert_eq!(
            own.hosted.relay_deepseek_base_url.as_deref(),
            Some("https://relay.example.invalid/deepseek")
        );
        // The host by name, never its path.
        assert_eq!(
            lines[0],
            "DeepSeek: the person's own key, at deepseek.example.invalid (LAMP_OWN_KEYS)"
        );
        private(
            &units.join(OWN_DEEPSEEK_URL),
            "http://deepseek.example.invalid",
        );
        let (passed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(passed.hosted, relay.hosted);
        assert!(lines[0].contains("could not be read"), "{lines:?}");
        assert!(
            !lines.join(" ").contains("deepseek.example.invalid"),
            "{lines:?}"
        );
        fs::remove_file(units.join(OWN_DEEPSEEK_URL)).unwrap();
        // Off: never read.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // Not private: passed over for the relay, never shown.
        fs::set_permissions(
            units.join(OWN_DEEPGRAM_KEY),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let (open, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(open.stt, relay.stt);
        assert!(lines[1].contains("could not be read"), "{lines:?}");
        // Removed: the relay again.
        fs::remove_file(units.join(OWN_DEEPSEEK_KEY)).unwrap();
        fs::remove_file(units.join(OWN_DEEPGRAM_KEY)).unwrap();
        let (removed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(removed, relay);
        for line in &lines {
            assert!(
                line.contains("the relay") && !line.contains(planted),
                "{line}"
            );
        }
        // No unit credentials at all: the relay.
        let (none, _) = relay.clone().with_own_keys(true, None);
        assert_eq!(none, relay);
    }

    /// #8367: the person's own ElevenLabs key and voice ID, kept by root's
    /// helper as `elevenlabs.key` and `elevenlabs.voice`, speak the lamp's
    /// live speech straight at ElevenLabs' own API in their voice, with one
    /// journal line that names neither the key nor the voice ID. Off, the
    /// same files change nothing.
    #[test]
    fn a_test_lamps_switch_sends_the_persons_voice_to_its_address() {
        let (_, config) = written("own-voice-switched", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-voice-switched-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_elevenlabs.key"), "sk-planted-8394\n");
        private(&units.join("own_elevenlabs.voice"), "PersonVoice8394\n");
        let at = "https://campaign-api.autonomous.ai/api/v1/ai";
        let (own, lines) = relay.clone().with_own_keys_at(true, dir, Some(at));
        assert_eq!(own.tts_base_url, at);
        assert_eq!(own.tts_key.expose(), "sk-planted-8394");
        assert!(
            lines.contains(&"ElevenLabs: the person's own voice goes to campaign-api.autonomous.ai, not ElevenLabs' own API (LAMP_OWN_ELEVENLABS_URL, test lamps only)".to_owned()),
            "{lines:?}"
        );
        // Unset: ElevenLabs' own API, and no such line.
        let (own, lines) = relay.clone().with_own_keys_at(true, dir, None);
        assert_eq!(own.tts_base_url, ELEVENLABS_API);
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("LAMP_OWN_ELEVENLABS_URL")),
            "{lines:?}"
        );
        // No key of the person's: the switch changes nothing.
        fs::remove_file(units.join("own_elevenlabs.key")).unwrap();
        let (alone, lines) = relay.clone().with_own_keys_at(true, dir, Some(at));
        assert_eq!(alone.tts_base_url, relay.tts_base_url);
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("LAMP_OWN_ELEVENLABS_URL")),
            "{lines:?}"
        );
    }

    /// #8394's P2 (the first builder): a unit's `LAMP_OWN_ELEVENLABS_URL`
    /// without its gate, this crate's switch for test addresses, which no
    /// product unit sets, is ignored: the person's key and voice go to
    /// ElevenLabs' own API alone, with no line of the switch. With the gate,
    /// a test lamp's, the address it names, as before.
    #[test]
    fn without_its_gate_the_switch_leaves_the_persons_voice_at_elevenlabs() {
        assert_eq!(lamp_msgs::own_voice::GATE, LOOPBACK_SERVICES_ENV);
        let (_, config) = written("own-voice-ungated", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-voice-ungated-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_elevenlabs.key"), "sk-planted-8394\n");
        private(&units.join("own_elevenlabs.voice"), "PersonVoice8394\n");
        let at = "https://relay.example.invalid/api/v1/ai";
        // The address read from a unit that sets the switch, and the gate
        // as `gate` gives it.
        let unit = |gate: Option<&str>| {
            lamp_msgs::own_voice::switched(|name| match name {
                lamp_msgs::own_voice::ENVIRONMENT => Some(at.to_owned()),
                lamp_msgs::own_voice::GATE => gate.map(str::to_owned),
                _ => None,
            })
        };
        for gate in [None, Some("ON"), Some("1")] {
            let (own, lines) = relay
                .clone()
                .with_own_keys_at(true, dir, unit(gate).as_deref());
            assert_eq!(own.tts_base_url, "https://api.elevenlabs.io/v1", "{gate:?}");
            assert_eq!(own.tts_key.expose(), "sk-planted-8394", "{gate:?}");
            assert!(
                !lines
                    .iter()
                    .any(|line| line.contains(lamp_msgs::own_voice::ENVIRONMENT)),
                "{gate:?}: {lines:?}"
            );
        }
        let (own, _) = relay.with_own_keys_at(true, dir, unit(Some("on")).as_deref());
        assert_eq!(own.tts_base_url, at);
    }

    #[test]
    fn the_persons_elevenlabs_key_and_voice_speak_in_place_of_the_lamps() {
        let planted = "sk-planted-8367-elevenlabs-fake";
        let voice = "PersonVoice8367abcdef";
        let (_, config) = written("own-voice", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-voice-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_elevenlabs.key"), &format!("{planted}\n"));
        private(&units.join("own_elevenlabs.voice"), &format!("{voice}\n"));
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(own.tts_base_url, "https://api.elevenlabs.io/v1");
        assert_eq!(own.tts_key.expose(), planted);
        assert_eq!(own.tts_voice.as_deref(), Some(voice));
        assert!(
            lines
                .contains(&"ElevenLabs: the person's own key and voice (LAMP_OWN_KEYS)".to_owned()),
            "{lines:?}"
        );
        for line in &lines {
            assert!(!line.contains(planted) && !line.contains(voice), "{line}");
        }
        assert!(!format!("{own:?}").contains(planted));
        // Off: the same files are never read, the route as it was.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // A voice ID without its key is no own voice: the lamp's.
        fs::remove_file(units.join("own_elevenlabs.key")).unwrap();
        let (alone, _) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            (&alone.tts_base_url, &alone.tts_key, &alone.tts_voice),
            (&relay.tts_base_url, &relay.tts_key, &relay.tts_voice)
        );
    }

    /// #8754: the person's own Gemini key and voice name, kept by root's
    /// helper as `gemini_voice.key` and `gemini_voice.voice`, become the
    /// route's own Gemini voice with one journal line that names neither the
    /// key nor the voice; the configured voice (`tts_*`) is left as it is,
    /// the lamp's own, kept for the fallback. Off, the same files change
    /// nothing; a voice name without its key, or a bad name, is no voice.
    #[test]
    fn the_persons_gemini_voice_key_and_voice_are_kept_beside_the_lamps_voice() {
        let planted = "AIza-planted-8754-gemini-fake";
        for provider in [r#","tts_provider":"elevenlabs""#, ""] {
            let (_, config) = written("own-gemini-voice", provider);
            let relay = load_from_path(&config).unwrap();
            let units = directory("own-gemini-voice-units");
            let dir = Some(units.as_os_str());
            private(&units.join("own_gemini_voice.key"), &format!("{planted}\n"));
            private(&units.join("own_gemini_voice.voice"), "Kore\n");
            let (own, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(
                own.hosted.own_gemini_voice,
                Some(OwnGeminiVoice {
                    key: Key::for_test(planted),
                    voice: "Kore".into()
                })
            );
            // The lamp's own voice as it was: the fallback.
            assert_eq!(
                (
                    &own.tts_base_url,
                    &own.tts_key,
                    &own.tts_voice,
                    own.tts_provider
                ),
                (
                    &relay.tts_base_url,
                    &relay.tts_key,
                    &relay.tts_voice,
                    relay.tts_provider
                )
            );
            assert_eq!(own.hosted.lamps_voice, None);
            assert!(
                lines.contains(&"Gemini voice: the person's own key and voice, the lamp's own voice kept for when it fails (LAMP_OWN_KEYS)".to_owned()),
                "{lines:?}"
            );
            for line in &lines {
                assert!(!line.contains(planted) && !line.contains("Kore"), "{line}");
            }
            assert!(!format!("{own:?}").contains(planted));
            // Off: never read.
            let (off, lines) = relay.clone().with_own_keys(false, dir);
            assert_eq!(off, relay);
            assert!(lines.is_empty());
            // A bad name: no voice, said by its kind.
            private(&units.join("own_gemini_voice.voice"), "../x\n");
            let (bad, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(bad.hosted.own_gemini_voice, None);
            assert!(
                lines.iter().any(|line| line.starts_with("Gemini voice: the lamp's own voice, the person's key or voice could not be read")),
                "{lines:?}"
            );
            // A voice name without its key: no line, nothing changed.
            private(&units.join("own_gemini_voice.voice"), "Kore\n");
            fs::remove_file(units.join("own_gemini_voice.key")).unwrap();
            let (alone, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(alone.hosted.own_gemini_voice, None);
            assert!(
                !lines.iter().any(|line| line.starts_with("Gemini voice")),
                "{lines:?}"
            );
        }
    }

    /// #8754: were both own voices' files there (the helper keeps one at a
    /// time), the person's Gemini voice speaks and ElevenLabs' is not put
    /// in the lamp's place: one own voice, never a guess. The model and
    /// voice of the Gemini voice are Google's own, the ones the helper's
    /// check asks.
    #[test]
    fn with_both_own_voices_there_the_gemini_one_speaks() {
        let (_, config) = written("own-both-voices", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-both-voices-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_elevenlabs.key"), "sk-planted-8754\n");
        private(&units.join("own_elevenlabs.voice"), "PersonVoice8754\n");
        private(&units.join("own_gemini_voice.key"), "AIza-planted-8754\n");
        private(&units.join("own_gemini_voice.voice"), "Puck\n");
        let (own, _) = relay.clone().with_own_keys(true, dir);
        assert!(own.hosted.own_gemini_voice.is_some());
        assert_eq!(own.hosted.lamps_voice, None);
        assert_eq!(own.tts_key, relay.tts_key);
        assert_eq!(GEMINI_BASE_URL, lamp_msgs::own_voice::GEMINI_API);
        assert_eq!(GEMINI_SPEECH_MODEL, "gemini-3.8-flash-lite-tts");
    }

    /// The person's own Gradium or HeyGen key and voice ID, kept by root's
    /// helper as `<service>.key` and `<service>.voice`, become the route's
    /// own voice with one journal line that names neither the key nor the
    /// voice; the configured voice is left as it is, the lamp's own, kept
    /// for the fallback. Off, the same files change nothing; a voice without
    /// its key, or a bad ID, is no voice. Gradium's IDs may hold `-` and `_`.
    #[test]
    fn the_persons_gradium_and_heygen_voices_are_kept_beside_the_lamps_voice() {
        for (provider, key_file, voice_file, key, voice, name) in [
            (
                PcmProvider::Gradium,
                "own_gradium.key",
                "own_gradium.voice",
                "gd_planted-gradium-fake",
                "NoJdNY6JTz-VJLwz",
                "Gradium",
            ),
            (
                PcmProvider::HeyGen,
                "own_heygen.key",
                "own_heygen.voice",
                "hg_planted-heygen-fake",
                "83548de556df48ba8c09c42a57c51d85",
                "HeyGen",
            ),
        ] {
            let (_, config) = written(
                &format!("own-{name}-voice"),
                r#","tts_provider":"elevenlabs""#,
            );
            let relay = load_from_path(&config).unwrap();
            let units = directory(&format!("own-{name}-voice-units"));
            let dir = Some(units.as_os_str());
            private(&units.join(key_file), &format!("{key}\n"));
            private(&units.join(voice_file), &format!("{voice}\n"));
            let (own, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(
                own.hosted.own_pcm_voice,
                Some(OwnPcmVoice {
                    provider,
                    key: Key::for_test(key),
                    voice: voice.into()
                })
            );
            assert_eq!(own.hosted.own_gemini_voice, None);
            // The lamp's own voice as it was: the fallback.
            assert_eq!(
                (&own.tts_base_url, &own.tts_key, &own.tts_voice),
                (&relay.tts_base_url, &relay.tts_key, &relay.tts_voice)
            );
            assert_eq!(own.hosted.lamps_voice, None);
            assert!(
                lines.contains(&format!("{name} voice: the person's own key and voice, the lamp's own voice kept for when it fails (LAMP_OWN_KEYS)")),
                "{lines:?}"
            );
            for line in &lines {
                assert!(!line.contains(key) && !line.contains(voice), "{line}");
            }
            assert!(!format!("{own:?}").contains(key));
            let (off, lines) = relay.clone().with_own_keys(false, dir);
            assert_eq!(off, relay);
            assert!(lines.is_empty());
            // A bad ID: no voice, said by its kind.
            private(&units.join(voice_file), "../x\n");
            let (bad, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(bad.hosted.own_pcm_voice, None);
            assert!(
                lines.iter().any(|line| line.starts_with(&format!("{name} voice: the lamp's own voice, the person's key or voice could not be read"))),
                "{lines:?}"
            );
            // A voice ID without its key: no line, nothing changed.
            private(&units.join(voice_file), &format!("{voice}\n"));
            fs::remove_file(units.join(key_file)).unwrap();
            let (alone, lines) = relay.clone().with_own_keys(true, dir);
            assert_eq!(alone.hosted.own_pcm_voice, None);
            assert!(
                !lines
                    .iter()
                    .any(|line| line.starts_with(&format!("{name} voice"))),
                "{lines:?}"
            );
        }
        // HeyGen's IDs are letters and digits: a dash is no voice.
        let (_, config) = written("own-heygen-dash", "");
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-heygen-dash-units");
        private(&units.join("own_heygen.key"), "hg_planted\n");
        private(&units.join("own_heygen.voice"), "ab-cd\n");
        let (own, _) = relay.with_own_keys(true, Some(units.as_os_str()));
        assert_eq!(own.hosted.own_pcm_voice, None);
    }

    /// The lamp's language gates Gradium as it gates Phonon: where Gradium
    /// lacks it (Vietnamese, Chinese, Danish) its voice is left out, with
    /// one line, and the lamp's own speaks; HeyGen speaks all the lamp's
    /// languages, and Gradium all the others.
    #[test]
    fn a_language_gradium_lacks_leaves_the_lamps_own_voice() {
        use crate::language::Language;
        let (_, config) = written("own-gradium-language", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-gradium-language-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_gradium.key"), "gd_planted\n");
        private(&units.join("own_gradium.voice"), "NoJdNY6JTz-VJLwz\n");
        for language in [
            None,
            Some(Language::French),
            Some(Language::Japanese),
            Some(Language::Korean),
            Some(Language::Spanish),
        ] {
            let (own, _) = relay.clone().with_own_keys_in(true, dir, None, language);
            assert!(own.hosted.own_pcm_voice.is_some(), "{language:?}");
        }
        for language in [Language::Vietnamese, Language::Chinese, Language::Danish] {
            let (own, lines) = relay
                .clone()
                .with_own_keys_in(true, dir, None, Some(language));
            assert_eq!(own.hosted.own_pcm_voice, None, "{language:?}");
            assert_eq!(
                (&own.tts_base_url, &own.tts_key, &own.tts_voice),
                (&relay.tts_base_url, &relay.tts_key, &relay.tts_voice)
            );
            assert!(
                lines.contains(&format!("Gradium voice: the lamp's own voice, Gradium does not speak the lamp's language ({}) (LAMP_OWN_KEYS)", language.code())),
                "{lines:?}"
            );
        }
        // HeyGen speaks every language the lamp does.
        fs::remove_file(units.join("own_gradium.key")).unwrap();
        private(&units.join("own_heygen.key"), "hg_planted\n");
        private(
            &units.join("own_heygen.voice"),
            "83548de556df48ba8c09c42a57c51d85\n",
        );
        for language in [Language::Vietnamese, Language::Chinese, Language::Danish] {
            let (own, _) = relay
                .clone()
                .with_own_keys_in(true, dir, None, Some(language));
            assert!(own.hosted.own_pcm_voice.is_some(), "{language:?}");
        }
    }

    /// One own voice at a time: were more than one's files there (the helper
    /// keeps one), Gemini's, then Gradium's, then HeyGen's speaks, and
    /// ElevenLabs' is not put in the lamp's place.
    #[test]
    fn with_more_own_voices_there_one_speaks_in_a_fixed_order() {
        let (_, config) = written("own-voices-order", r#","tts_provider":"elevenlabs""#);
        let relay = load_from_path(&config).unwrap();
        let units = directory("own-voices-order-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_elevenlabs.key"), "sk-planted\n");
        private(&units.join("own_elevenlabs.voice"), "PersonVoice\n");
        private(&units.join("own_heygen.key"), "hg_planted\n");
        private(
            &units.join("own_heygen.voice"),
            "83548de556df48ba8c09c42a57c51d85\n",
        );
        let (own, _) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_pcm_voice.as_ref().map(|v| v.provider),
            Some(PcmProvider::HeyGen)
        );
        assert_eq!(own.hosted.lamps_voice, None);
        private(&units.join("own_gradium.key"), "gd_planted\n");
        private(&units.join("own_gradium.voice"), "NoJdNY6JTz-VJLwz\n");
        let (own, _) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_pcm_voice.as_ref().map(|v| v.provider),
            Some(PcmProvider::Gradium)
        );
        private(&units.join("own_gemini_voice.key"), "AIza-planted\n");
        private(&units.join("own_gemini_voice.voice"), "Puck\n");
        let (own, _) = relay.clone().with_own_keys(true, dir);
        assert!(own.hosted.own_gemini_voice.is_some());
        assert_eq!(own.hosted.own_pcm_voice, None);
    }

    /// #8362 step 1b: the person's own OpenAI-compatible model (Grok and the
    /// like) as the helper keeps it, `own_openai_compatible.key`, `.url` and
    /// `.model`: the chat goes to their endpoint with their key and model,
    /// over the relay it falls back to, said in one line by host and model,
    /// never the key or the path. Off, none of it is read.
    #[test]
    fn the_persons_openai_compatible_model_is_used_only_with_the_switch() {
        let planted = "sk-planted-8362-0000000000000000";
        let (_, config) = written("own-compatible", "");
        let mut relay = load_from_path(&config).unwrap();
        relay.hosted.deepseek_base_url = Some("https://relay.example.invalid/deepseek".into());
        let units = directory("own-compatible-units");
        let dir = Some(units.as_os_str());
        private(
            &units.join("own_openai_compatible.key"),
            &format!("{planted}\n"),
        );
        private(
            &units.join("own_openai_compatible.url"),
            "https://api.compatible.invalid/v1\n",
        );
        private(&units.join("own_openai_compatible.model"), "grok-4\n");
        // Off: as it was, byte for byte, and no line.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // On.
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_deepseek.as_ref().map(Key::expose),
            Some(planted)
        );
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some("https://api.compatible.invalid/v1")
        );
        assert_eq!(own.hosted.deepseek_model, "grok-4");
        assert_eq!(
            own.hosted.relay_deepseek_base_url.as_deref(),
            Some("https://relay.example.invalid/deepseek")
        );
        assert!(
            lines.contains(
                &"OpenAI-compatible: the person's own key, at api.compatible.invalid, model grok-4 (LAMP_OWN_KEYS)"
                    .to_owned()
            ),
            "{lines:?}"
        );
        assert!(!format!("{own:?}").contains(planted));
        assert!(!lines.join(" ").contains(planted), "{lines:?}");
        assert!(!lines.join(" ").contains("/v1"), "{lines:?}");
        // An endpoint that is not https: passed over for the relay.
        private(
            &units.join("own_openai_compatible.url"),
            "http://api.compatible.invalid/v1",
        );
        let (passed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(passed.hosted, relay.hosted);
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("OpenAI-compatible: the relay")
                    && line.contains("could not be read")),
            "{lines:?}"
        );
    }

    /// #8420: the person's own OpenRouter key and model, kept as
    /// `openrouter.key` and `.model` (no endpoint: OpenRouter's is fixed),
    /// speak the lamp's chat at OpenRouter's own API with their key and
    /// model, over the relay it falls back to, said in one line by name and
    /// model, never the key. Off, none of it is read.
    #[test]
    fn the_persons_openrouter_model_is_used_only_with_the_switch() {
        let planted = "sk-or-planted-8420-0000000000000000";
        let (_, config) = written("own-openrouter", "");
        let mut relay = load_from_path(&config).unwrap();
        relay.hosted.deepseek_base_url = Some("https://relay.example.invalid/deepseek".into());
        let units = directory("own-openrouter-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_openrouter.key"), &format!("{planted}\n"));
        private(&units.join("own_openrouter.model"), "openai/gpt-4o-mini\n");
        // Off: as it was, byte for byte, and no line.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // On.
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_deepseek.as_ref().map(Key::expose),
            Some(planted)
        );
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some(OPENROUTER_BASE_URL)
        );
        assert_eq!(own.hosted.deepseek_model, "openai/gpt-4o-mini");
        assert_eq!(
            own.hosted.relay_deepseek_base_url.as_deref(),
            Some("https://relay.example.invalid/deepseek")
        );
        assert_eq!(
            own.hosted.lamps_own.as_deref(),
            Some(&relay.hosted),
            "the lamp's own kept for the search and the memory"
        );
        assert!(
            lines.contains(
                &"OpenRouter: the person's own key, model openai/gpt-4o-mini (LAMP_OWN_KEYS)"
                    .to_owned()
            ),
            "{lines:?}"
        );
        assert!(!format!("{own:?}").contains(planted));
        assert!(!lines.join(" ").contains(planted), "{lines:?}");
        // A model's name that can't go in a request: passed over for the relay.
        private(&units.join("own_openrouter.model"), "gpt 4; drop");
        let (passed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(passed.hosted, relay.hosted);
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("OpenRouter: the relay")
                    && line.contains("could not be read")),
            "{lines:?}"
        );
    }

    /// #8420: the person's own Gemini key and model, kept as `gemini.key`
    /// and `.model` (no endpoint: Gemini's is fixed), speak the lamp's chat
    /// at Google's own API with their key and model, asked as Gemini's chat,
    /// over the relay it falls back to, said in one line by name and model,
    /// never the key. Off, none of it is read.
    #[test]
    fn the_persons_gemini_model_is_used_only_with_the_switch() {
        let planted = "AIza-planted-8420-00000000000000000000";
        let (_, config) = written("own-gemini", "");
        let mut relay = load_from_path(&config).unwrap();
        relay.hosted.deepseek_base_url = Some("https://relay.example.invalid/deepseek".into());
        let units = directory("own-gemini-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_gemini.key"), &format!("{planted}\n"));
        private(&units.join("own_gemini.model"), "gemini-2.5-flash\n");
        // Off: as it was, byte for byte, and no line.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // On.
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_deepseek.as_ref().map(Key::expose),
            Some(planted)
        );
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some("https://generativelanguage.googleapis.com/v1beta")
        );
        assert_eq!(own.hosted.deepseek_model, "gemini-2.5-flash");
        assert_eq!(format!("{:?}", own.hosted.own_chat), "Some(Gemini)");
        assert_eq!(
            own.hosted.relay_deepseek_base_url.as_deref(),
            Some("https://relay.example.invalid/deepseek")
        );
        assert_eq!(
            own.hosted.lamps_own.as_deref(),
            Some(&relay.hosted),
            "the lamp's own kept for the search and the memory"
        );
        assert!(
            lines.contains(
                &"Gemini: the person's own key, model gemini-2.5-flash (LAMP_OWN_KEYS)".to_owned()
            ),
            "{lines:?}"
        );
        assert!(!format!("{own:?}").contains(planted));
        assert!(!lines.join(" ").contains(planted), "{lines:?}");
        // A model's name that can't go in a request: passed over for the relay.
        private(&units.join("own_gemini.model"), "gemini 2.5; drop");
        let (passed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(passed.hosted, relay.hosted);
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("Gemini: the relay")
                    && line.contains("could not be read")),
            "{lines:?}"
        );
    }

    /// #8420: the person's own Anthropic key and model, kept as
    /// `anthropic.key` and `.model` (no endpoint: Anthropic's is fixed),
    /// speak the lamp's chat at Anthropic's OpenAI-compatible API with their
    /// key and model, asked as Anthropic's chat, over the relay it falls
    /// back to, said in one line by name and model, never the key. Off,
    /// none of it is read.
    #[test]
    fn the_persons_anthropic_model_is_used_only_with_the_switch() {
        let planted = "sk-ant-planted-8420-0000000000000000000";
        let (_, config) = written("own-anthropic", "");
        let mut relay = load_from_path(&config).unwrap();
        relay.hosted.deepseek_base_url = Some("https://relay.example.invalid/deepseek".into());
        let units = directory("own-anthropic-units");
        let dir = Some(units.as_os_str());
        private(&units.join("own_anthropic.key"), &format!("{planted}\n"));
        private(&units.join("own_anthropic.model"), "claude-sonnet-4-5\n");
        // Off: as it was, byte for byte, and no line.
        let (off, lines) = relay.clone().with_own_keys(false, dir);
        assert_eq!(off, relay);
        assert!(lines.is_empty());
        // On.
        let (own, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(
            own.hosted.own_deepseek.as_ref().map(Key::expose),
            Some(planted)
        );
        assert_eq!(
            own.hosted.deepseek_base_url.as_deref(),
            Some("https://api.anthropic.com/v1")
        );
        assert_eq!(own.hosted.deepseek_model, "claude-sonnet-4-5");
        assert_eq!(format!("{:?}", own.hosted.own_chat), "Some(Anthropic)");
        assert_eq!(
            own.hosted.relay_deepseek_base_url.as_deref(),
            Some("https://relay.example.invalid/deepseek")
        );
        assert_eq!(
            own.hosted.lamps_own.as_deref(),
            Some(&relay.hosted),
            "the lamp's own kept for the search and the memory"
        );
        assert!(
            lines.contains(
                &"Anthropic: the person's own key, model claude-sonnet-4-5 (LAMP_OWN_KEYS)"
                    .to_owned()
            ),
            "{lines:?}"
        );
        assert!(!format!("{own:?}").contains(planted));
        assert!(!lines.join(" ").contains(planted), "{lines:?}");
        // A model's name that can't go in a request: passed over for the relay.
        private(&units.join("own_anthropic.model"), "claude 4; drop");
        let (passed, lines) = relay.clone().with_own_keys(true, dir);
        assert_eq!(passed.hosted, relay.hosted);
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("Anthropic: the relay")
                    && line.contains("could not be read")),
            "{lines:?}"
        );
    }

    /// #2094: the voice's drop-in (and, #8367, the product's unit) turns
    /// the switch on and loads the keys' folder as `own`, so each file is the `own_<file>` read here, the
    /// files root's helper writes.
    #[test]
    fn the_own_keys_drop_in_loads_the_folder_the_names_here_read() {
        let drop_in = include_str!("../../../deploy/product/own-keys-voice.conf");
        assert!(drop_in.contains(&format!("Environment={OWN_KEYS_ENV}=on\n")));
        assert!(drop_in.contains("LoadCredential=own:/etc/lampOS/voice/own\n"));
        assert!(drop_in.contains("ConfigurationDirectory=lampOS/voice/own\n"));
        for (name, file) in [
            (OWN_DEEPSEEK_KEY, "deepseek.key"),
            (OWN_DEEPSEEK_URL, "deepseek.url"),
            (OWN_DEEPGRAM_KEY, "deepgram.key"),
        ] {
            assert_eq!(name, format!("own_{file}"));
        }
        // #8367: on in the product, the product's own unit carries the same
        // lines, never the test lamps' own voice address.
        let product = include_str!("../../../deploy/product/lamp-voice.service");
        for line in [
            format!("Environment={OWN_KEYS_ENV}=on\n"),
            "LoadCredential=own:/etc/lampOS/voice/own\n".to_owned(),
            "ConfigurationDirectory=lampOS/voice/own\n".to_owned(),
        ] {
            assert!(product.contains(&line), "{line}");
        }
        assert!(!product.contains("Environment=LAMP_OWN_ELEVENLABS_URL"));
    }

    /// A unit's credential is read from its `CREDENTIALS_DIRECTORY`, as the
    /// other keys are; without one, or without the file, the error names the
    /// credential and nothing of a key.
    #[test]
    fn a_units_credential_is_read_from_its_directory_and_never_shown() {
        let directory = directory("unit-credentials");
        private(&directory.join("openrouter.key"), "or-secret\n");
        let key = unit_credential(Some(directory.as_os_str()), OPENROUTER_CREDENTIAL).unwrap();
        assert_eq!(key.expose(), "or-secret");
        assert_eq!(format!("{key:?}"), "Key([REDACTED])");
        let missing = unit_credential(Some(directory.as_os_str()), DEEPSEEK_CREDENTIAL)
            .unwrap_err()
            .to_string();
        assert!(missing.contains("deepseek.key"), "{missing}");
        let unset = unit_credential(None, DEEPSEEK_CREDENTIAL)
            .unwrap_err()
            .to_string();
        assert!(unset.contains("CREDENTIALS_DIRECTORY"), "{unset}");
        assert!(
            unit_credential(
                Some(std::ffi::OsStr::new("relative")),
                OPENROUTER_CREDENTIAL
            )
            .is_err()
        );
    }

    /// A web search is named by its URL and key file together, or not at all.
    #[test]
    fn a_search_service_needs_its_url_and_key_together() {
        let (_, config) = written("search-none", "");
        assert_eq!(load_from_path(&config).unwrap().search, None);
        let directory = directory("search-set");
        let search = directory.join("search.key");
        private(&search, "s-secret");
        let (_, config) = written(
            "search-set",
            &format!(
                r#","search_url":"https://search.example.invalid/search","search_credential_file":"{}","search_extra":{{"type":"instant"}}"#,
                search.display()
            ),
        );
        let route = load_from_path(&config).unwrap();
        let service = route.search.unwrap();
        assert_eq!(service.url, "https://search.example.invalid/search");
        assert_eq!(service.key, Key("s-secret".into()));
        assert_eq!(service.extra["type"], "instant");
        let (_, config) = written(
            "search-half",
            r#","search_url":"https://search.example.invalid/search""#,
        );
        assert!(load_from_path(&config).is_err());
    }

    /// #1712, the first builder at 21:08 and 21:14: the product's template
    /// (`deploy/product/settings/second.json`, which install places) is a
    /// configuration this loader takes, on the relay with the one key a lamp
    /// already has, `/etc/lampOS/voice/credential`: speech to text and the
    /// voice fall back to the text model's base and key, and the voice is
    /// ElevenLabs.
    #[test]
    fn the_products_template_loads_on_the_relay_with_the_lamps_one_key() {
        let template = include_str!("../../../deploy/product/settings/second.json");
        let value: serde_json::Value = serde_json::from_str(template).unwrap();
        let named: Vec<&str> = value
            .as_object()
            .unwrap()
            .iter()
            .filter(|(field, _)| field.ends_with("_credential_file"))
            .filter_map(|(_, path)| path.as_str())
            .collect();
        assert_eq!(named, ["/etc/lampOS/voice/credential"]);
        let directory = directory("template");
        let key = directory.join("credential");
        private(&key, "relay-secret\n");
        let config = directory.join("second.json");
        private(
            &config,
            &template.replace("/etc/lampOS/voice/credential", &key.display().to_string()),
        );
        let route = load_from_path(&config).unwrap();
        assert_eq!(route.llm_key.expose(), "relay-secret");
        assert_eq!(route.tts_key, route.llm_key);
        assert_eq!(route.tts_base_url, route.llm_base_url);
        assert_eq!(route.tts_provider, TtsProvider::ElevenLabs);
        assert_eq!(
            route.stt,
            Stt::Autonomous {
                base_url: route.llm_base_url.clone(),
                key: route.llm_key.clone(),
            }
        );
        assert!(
            route
                .llm_base_url
                .starts_with("https://campaign-api.autonomous.ai/")
        );
        fs::remove_dir_all(&directory).unwrap();
    }

    /// #1940, the reviewer's P1 at 00:09: an update round brings the
    /// second route's unit without `second.json`, so the voice places the
    /// product's: only for `second` at the product's path, only when
    /// nothing is there, private, and loadable at once.
    #[test]
    fn the_products_configuration_is_placed_only_when_the_route_asks_and_none_is_there() {
        use std::ffi::OsStr;
        let directory = directory("placed");
        let product = directory.join("second.json");
        let at = Some(product.as_os_str());
        let second = Some(OsStr::new("second"));
        // Not asked: another route, no route, or another path.
        for (route, configured) in [
            (Some(OsStr::new("gemini")), at),
            (None, at),
            (second, Some(OsStr::new("/elsewhere/second.json"))),
            (second, None),
        ] {
            assert!(!place_if_missing(route, configured, &product, PRODUCT).unwrap());
            assert!(!product.exists());
        }
        // Asked and missing: placed whole, 0600, a leftover half-write gone.
        fs::write(directory.join(".second.json.placing"), "{").unwrap();
        assert!(place_if_missing(second, at, &product, PRODUCT).unwrap());
        assert_eq!(fs::read_to_string(&product).unwrap(), PRODUCT);
        assert_eq!(
            fs::metadata(&product).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!directory.join(".second.json.placing").exists());
        // The voice can read it as it reads its own.
        assert!(read_private(&product, 16_384).is_ok());
        // Already there, even another: left alone.
        private(&product, "{\"llm_base_url\":\"https://x.example.invalid\"}");
        assert!(!place_if_missing(second, at, &product, PRODUCT).unwrap());
        assert!(
            fs::read_to_string(&product)
                .unwrap()
                .contains("x.example.invalid")
        );
        assert_eq!(PRODUCT_PATH, "/etc/lampOS/voice/second.json");
        fs::remove_dir_all(&directory).unwrap();
    }

    /// A model name goes into the request's URL: only a plain name; and
    /// `llm_extra` cannot replace what the request itself says.
    #[test]
    fn a_strange_model_name_or_extra_field_is_refused() {
        for extra in [
            r#","gemini_chat_model":"../models/x""#,
            r#","gemini_speech_model":"tts?key=1""#,
            r#","llm_extra":{"model":"other"}"#,
            r#","llm_extra":{"messages":[]}"#,
            r#","gemini_base_url":"http://gemini.example.invalid""#,
        ] {
            let (_, config) = written("gemini-refused", extra);
            assert!(load_from_path(&config).is_err(), "{extra}");
        }
    }

    /// The owner's language (#4473): English, no file, an empty one or an
    /// unknown value leave the product's route exactly as it was; vi, ja, zh
    /// and ko each tell speech to text their language and speak with a model
    /// and a voice that speak it.
    #[test]
    fn the_owners_language_sets_the_speech_and_english_changes_nothing() {
        let (directory, config) = written("language", r#","tts_provider":"elevenlabs""#);
        let file = directory.join("language");
        let product = |name: &str| match name {
            SPEECH_MODEL_ENV => Some("eleven_v4_turbo".into()),
            crate::language::FILE_ENVIRONMENT => Some(file.clone().into()),
            _ => None,
        };
        let route = || load_from_path(&config).unwrap();
        let _ = fs::remove_file(&file);
        let today = route().with_environment(product).unwrap();
        assert_eq!(today.stt_language, None);
        assert_eq!(today.tts_model.as_deref(), Some("eleven_v4_turbo"));
        assert_eq!(today.tts_voice, None);
        for english in ["", "en", "en\n", "de"] {
            fs::write(&file, english).unwrap();
            assert_eq!(
                route().with_environment(product).unwrap(),
                today,
                "{english:?}"
            );
        }
        // Korean keeps English's model (v4 turbo, which reads the speech
        // tags), in Kanna's voice.
        for (code, voice, model) in [
            ("vi", "Ngan", "eleven_flash_v2_5"),
            ("ja", "Shizuka", "eleven_flash_v2_5"),
            ("zh", "Amy", "eleven_flash_v2_5"),
            ("ko", "Kanna", "eleven_v4_turbo"),
            // French (#8381): English's default voice on flash, until a
            // French speaker picks one.
            ("fr", "Rachel", "eleven_flash_v2_5"),
            // Danish (#9703): the same, until a Danish speaker picks one.
            ("da", "Rachel", "eleven_flash_v2_5"),
            // Spanish (#10520): the same, until a Spanish speaker picks one.
            ("es", "Rachel", "eleven_flash_v2_5"),
        ] {
            fs::write(&file, format!("{code}\n")).unwrap();
            let spoken = route().with_environment(product).unwrap();
            assert_eq!(spoken.stt_language.as_deref(), Some(code));
            assert_eq!(spoken.tts_model.as_deref(), Some(model), "{code}");
            assert_eq!(spoken.tts_voice.as_deref(), Some(voice), "{code}");
        }
        assert!(crate::second_provider::speech_tags::read_by(
            "eleven_v4_turbo",
            None
        ));
        // OpenAI's voice keeps its own model and voice; only the hearing changes.
        let (_, openai) = written("language-openai", "");
        fs::write(&file, "ja").unwrap();
        let spoken = load_from_path(&openai)
            .unwrap()
            .with_environment(product)
            .unwrap();
        assert_eq!(spoken.stt_language.as_deref(), Some("ja"));
        assert_eq!(spoken.tts_model.as_deref(), Some("eleven_v4_turbo"));
        assert_eq!(spoken.tts_voice, None);
    }
}

#[cfg(test)]
mod loopback_tests {
    use super::*;

    const ADDRESSES: [&str; 6] = [
        "http://127.0.0.1:8123",
        "http://127.0.0.1:8123/v1",
        "http://[::1]:8123",
        "http://[::1]:8123/v1",
        "ws://127.0.0.1:8123",
        "ws://[::1]:9",
    ];

    #[test]
    fn only_the_two_loopback_literals_are_local_plain_addresses() {
        for url in ADDRESSES {
            assert!(is_loopback_literal(url), "{url}");
        }
        for url in [
            "http://localhost:8123",
            "http://127.0.0.2:8123",
            "http://0.0.0.0:8123",
            "http://192.168.1.5:8123",
            "http://example.invalid:8123",
            "http://127.0.0.1.example.invalid:8123",
            "http://user@127.0.0.1:8123",
            "http://user:pass@127.0.0.1:8123",
            "http://127.0.0.1:8123/?a=1",
            "http://127.0.0.1:8123/#x",
            "https://127.0.0.1:8123",
            "wss://127.0.0.1:8123",
            "ftp://127.0.0.1",
            "127.0.0.1:8123",
            "",
        ] {
            assert!(!is_loopback_literal(url), "{url}");
        }
        let long = format!("http://127.0.0.1:8123/{}", "a".repeat(2048));
        assert!(!is_loopback_literal(&long));
    }

    #[test]
    fn a_local_plain_address_needs_the_switch_and_everything_else_is_as_before() {
        for url in ADDRESSES {
            // A base URL is `http` only (the STT socket's `ws` is made from
            // it); a `ws` address is a literal, not a base.
            assert_eq!(
                checked_service_url_with(url.to_owned(), true).is_ok(),
                url.starts_with("http://"),
                "{url}"
            );
            // Off: the refusal every plain address has always had.
            let refused = checked_service_url_with(url.to_owned(), false);
            if url.starts_with("http://") {
                assert_eq!(
                    refused.unwrap_err().to_string(),
                    "service URL must be https with a host",
                    "{url}"
                );
            }
        }
        // On, a plain address that is not local is still refused, and an https
        // address is taken as ever.
        for url in [
            "http://localhost:8123",
            "http://example.invalid",
            "http://127.0.0.2:8123",
            "http://user@127.0.0.1:8123",
        ] {
            assert_eq!(
                checked_service_url_with(url.to_owned(), true)
                    .unwrap_err()
                    .to_string(),
                "service URL must be https with a host",
                "{url}"
            );
        }
        assert!(checked_service_url_with("https://stt.example.invalid/v1".into(), true).is_ok());
        assert!(checked_service_url_with("https://stt.example.invalid/v1".into(), false).is_ok());
    }

    /// The address kept is the parsed one, the one that was checked: the
    /// looser spellings of 127.0.0.1 come out as it, and a stray newline or
    /// tab is gone.
    #[test]
    fn the_address_kept_is_the_one_that_was_checked() {
        for (given, kept) in [
            ("http://127.0.0.1:8123", "http://127.0.0.1:8123"),
            ("http://127.0.0.1:8123/", "http://127.0.0.1:8123"),
            ("http://127.0.0.1:8123/v1", "http://127.0.0.1:8123/v1"),
            ("http://0x7f.0.0.1:8123", "http://127.0.0.1:8123"),
            ("http://127.1:8123", "http://127.0.0.1:8123"),
            ("HTTP://127.0.0.1:8123", "http://127.0.0.1:8123"),
            ("http://127.0.0.1:8123\n", "http://127.0.0.1:8123"),
            ("http://[::1]:8123", "http://[::1]:8123"),
        ] {
            assert_eq!(
                checked_service_url_with(given.to_owned(), true).unwrap(),
                kept,
                "{given:?}"
            );
        }
    }

    #[test]
    fn the_language_models_address_never_takes_a_plain_local_one() {
        // `checked_url`, which the language model's, Gemini's, DeepSeek's and the
        // search's addresses use, knows nothing of the switch.
        for url in ADDRESSES {
            assert!(checked_url(url.to_owned()).is_err(), "{url}");
        }
    }

    #[test]
    fn the_switch_is_on_only_when_it_says_on() {
        assert!(switch_is_on(Some("on")));
        for value in [
            None,
            Some(""),
            Some("ON"),
            Some("On"),
            Some("1"),
            Some("true"),
            Some(" on"),
            Some("on "),
        ] {
            assert!(!switch_is_on(value), "{value:?}");
        }
    }

    /// Every unit and drop-in of the product, `deploy/product`'s `.service`
    /// and `.conf` files, with its text: more than 20 of them.
    fn product_units() -> Vec<(std::path::PathBuf, String)> {
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
        let mut units = Vec::new();
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            // The units and the drop-ins (`own-keys-voice.conf`, ...) all
            // carry `Environment=` lines.
            if path
                .extension()
                .is_none_or(|extension| extension != "service" && extension != "conf")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            units.push((path, text));
        }
        assert!(
            units.len() > 20,
            "only {} product units found in {}",
            units.len(),
            directory.display()
        );
        units
    }

    #[test]
    fn no_product_unit_sets_the_loopback_switch() {
        for (path, text) in product_units() {
            assert!(
                !text.contains(LOOPBACK_SERVICES_ENV),
                "{} sets {LOOPBACK_SERVICES_ENV}: a desktop-only switch, never a product's",
                path.display()
            );
        }
    }

    /// #8394's P2: no product unit or drop-in sets the test lamps' address
    /// for the person's own ElevenLabs voice either, which the loopback
    /// switch gates (`lamp_msgs::own_voice`).
    #[test]
    fn no_product_unit_sets_the_own_elevenlabs_url() {
        for (path, text) in product_units() {
            assert!(
                !text.contains(lamp_msgs::own_voice::ENVIRONMENT),
                "{} sets {}: test lamps only, never a product's",
                path.display(),
                lamp_msgs::own_voice::ENVIRONMENT
            );
        }
    }
}

#[cfg(test)]
mod company_relay_tests {
    #[test]
    fn only_https_on_the_company_relays_host_is_the_relay() {
        use super::on_company_relay as on;
        assert!(on("https://campaign-api.autonomous.ai/api/v1/ai"));
        assert!(on(
            "https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek"
        ));
        assert!(!on("http://campaign-api.autonomous.ai/api/v1/ai"));
        assert!(!on("https://api.deepseek.com"));
        assert!(!on("https://campaign-api.autonomous.ai.example/api"));
        assert!(!on("https://evil.example/campaign-api.autonomous.ai"));
    }
}
