//! A person's own DeepSeek and Deepgram keys (#2094, `docs/own-keys.md`):
//! given at setup or from the app, checked once against the service before
//! they are kept, and kept only in the voice's credential folder.
//!
//! Off unless `PAI_OWN_KEYS=on`. Root writes them: setup itself, which runs
//! as root, and after setup `pai-setup keys`, root's helper on its own
//! socket (`pai-setup-keys.socket`), which `pai-cloud` asks for the app.
//! It has the network the check needs, which the names' helper does not.
//!
//! A key is in the request line, the check's header and its file, nowhere
//! else: never a reply, an error or a journal line. [`Asked`]'s `Debug`
//! hides it, and the check's error is said by its kind alone.
use crate::serve::write_private;
use serde_json::{Value, json};
use std::{
    fmt, fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

/// The switch, on setup, `pai-cloud` and the voice. The helper does not
/// read it: its unit passes `--enable`, and it is closed while the switch is
/// off because its units are not installed, `pai-cloud` answers "not on
/// this lamp" and only `pai-cloud` may ask (the reviewer's P3 3 on #2167).
pub const ENVIRONMENT: &str = "PAI_OWN_KEYS";

/// Whether the switch is on, as `var` gives it.
pub fn on(var: Option<&str>) -> bool {
    var == Some("on")
}

/// The folder the voice loads whole (`LoadCredential=own:<folder>`).
pub const FOLDER: &str = "/etc/pai/voice/own";

/// The longest request line read, in bytes.
pub const LINE_MOST: usize = 4_096;
/// The longest key kept, in bytes.
pub const KEY_MOST: usize = 512;
/// How long one check may take, its connection included.
pub const CHECK_WITHIN: Duration = Duration::from_secs(5);
/// DeepSeek's own API, when the person names no endpoint.
pub const DEEPSEEK_BASE_URL: &str = pai_msgs::own_model::DEEPSEEK_API;
/// Deepgram's call that answers 200 for a key it takes, and nothing more.
pub const DEEPGRAM_CHECK_URL: &str = "https://api.deepgram.com/v1/auth/token";
/// ElevenLabs' API: the check asks `<it>/voices/<voice_id>` (#8367).
pub const ELEVENLABS_API: &str = "https://api.elevenlabs.io/v1";
/// OpenRouter's API (#8420): fixed, so its key goes nowhere else. The check
/// asks `<it>/key` and then `<it>/models/<model>/endpoints`.
pub const OPENROUTER_API: &str = pai_msgs::own_model::OPENROUTER_API;
/// Gemini's OpenAI-compatible API (#8420): fixed, so its key goes nowhere
/// else. The check asks `<it>/models/<model>`.
pub const GEMINI_API: &str = pai_msgs::own_model::GEMINI_OPENAI_API;
/// Anthropic's API (#8420): fixed, so its key goes nowhere else. The check
/// asks `<it>/models/<model>` with [`ANTHROPIC_VERSION`]; the voice chats at
/// its OpenAI-compatible `<it>/chat/completions`.
pub const ANTHROPIC_API: &str = pai_msgs::own_model::ANTHROPIC_API;
/// The `anthropic-version` its model read is asked with.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";
/// The most an OpenAI-compatible endpoint's model list is read (#8362).
pub const MODELS_MOST: usize = 1 << 20;
/// How long the agent's tool check may take (#8735), after the key's own
/// check: with [`CHECK_WITHIN`] still under `pai-cloud`'s 15 s wait.
pub const TOOLS_WITHIN: Duration = Duration::from_secs(6);
/// The tool check's `max_tokens`: a call to a tool with no arguments, and
/// Gemini's minimal thinking before it.
pub const TOOLS_MAX_TOKENS: u32 = 256;
/// The model DeepSeek's own key is asked for, as the voice asks it
/// (`pai_voice::second_config::DEEPSEEK_MODEL`).
pub const DEEPSEEK_MODEL: &str = "deepseek-flash";
/// The longest voice ID taken: ElevenLabs' are 20 letters and digits.
pub const VOICE_ID_MOST: usize = 64;
/// The person's ElevenLabs voice ID, kept beside its key.
pub const ELEVENLABS_VOICE_FILE: &str = "elevenlabs.voice";
/// The person's Gemini voice name (#8754), kept beside its key.
pub const GEMINI_VOICE_FILE: &str = "gemini_voice.voice";
/// Google's native Gemini API, where a person's own Gemini voice is checked
/// (#8754): `POST <it>/models/<`[`GEMINI_SPEECH_MODEL`]`>:generateContent`.
pub const GEMINI_VOICE_API: &str = pai_msgs::own_voice::GEMINI_API;
/// The speech model the check asks, the one the voice speaks in.
pub const GEMINI_SPEECH_MODEL: &str = pai_msgs::own_voice::GEMINI_SPEECH_MODEL;
/// The person's Gradium voice ID, kept beside its key.
pub const GRADIUM_VOICE_FILE: &str = "gradium.voice";
/// Gradium's API, where a person's own Gradium voice is checked:
/// `POST` [`pai_msgs::own_voice::gradium_speech`] of it.
pub const GRADIUM_VOICE_API: &str = pai_msgs::own_voice::GRADIUM_API;
/// The person's HeyGen voice ID, kept beside its key.
pub const HEYGEN_VOICE_FILE: &str = "heygen.voice";
/// HeyGen's API, where a person's own HeyGen voice is checked:
/// `POST` [`pai_msgs::own_voice::heygen_speech`] of it.
pub const HEYGEN_VOICE_API: &str = pai_msgs::own_voice::HEYGEN_API;
/// The unit the helper restarts at a quiet moment, so the voice takes it.
pub const VOICE_UNIT: &str = "pai-voice.service";
/// Phonon's unit (#8754): restarted with the voice, so it starts on the
/// person's choice (its `ConditionPathExists=` on [`pai_msgs::phonon::CHOSEN_FILE`])
/// and stops when it is removed. A lamp without the unit says so in the
/// journal and is left as it is.
pub const PHONON_UNIT: &str = "pai-phonon.service";

/// The one unit whose processes may ask the helper (Third's privacy read on
/// #2094): `pai-cloud`, which carries the app's request. It runs as
/// `lampos` like the other parts, so its user can't tell it apart; its
/// cgroup can, which only root can move a process into.
pub const ASKER_UNIT: &str = "pai-cloud.service";

/// Where the system's manager puts [`ASKER_UNIT`] (`Slice=pai-parts.slice`
/// in its product unit): the asker's cgroup is this or one under it, never a
/// `pai-cloud.service` elsewhere, such as one a user's own manager could
/// make under `user@<uid>.service` (the reviewer's P3 1 on #2167).
pub const ASKER_CGROUP: &str = "/pai.slice/pai-parts.slice/pai-cloud.service";

/// The refusal to any other peer, before its line is read.
pub const NOT_THE_ASKER: &str = "only the app's link may change the lamp's keys";

/// The one other unit that may ask the change helper, and only for the
/// turn-off (#5747): `pai-skills`, whose unplug turns the lamp off after a
/// confirmed fold and a spoken yes (unplug.md). Told apart from
/// `pai-cloud` by its cgroup, as [`ASKER_UNIT`] is.
pub const TURN_OFF_UNIT: &str = "pai-skills.service";

/// Where the system's manager puts [`TURN_OFF_UNIT`]
/// (`Slice=pai-parts.slice` in its product unit), as [`ASKER_CGROUP`].
pub const TURN_OFF_CGROUP: &str = "/pai.slice/pai-parts.slice/pai-skills.service";

/// Where the system's manager puts [`VOICE_UNIT`] (`Slice=pai-voice.slice`
/// in its product unit): the voice may ask the change helper for the
/// language or the voice alone, as the person at the lamp asked them out loud
/// (`pai_voice::language_asked`), told apart by its cgroup as
/// [`ASKER_UNIT`] is.
pub const VOICE_CGROUP: &str = "/pai.slice/pai-voice.slice/pai-voice.service";

/// Whether `/proc/<pid>/cgroup`'s text puts the process in [`ASKER_UNIT`]
/// at the system's place for it, [`ASKER_CGROUP`] (or a cgroup under it):
/// the unified hierarchy's line (`0::…`), or systemd's own on a hybrid one
/// (`…:name=systemd:…`).
pub fn from_asker(cgroup: &str) -> bool {
    in_cgroup(cgroup, ASKER_CGROUP)
}

/// [`from_asker`] for [`TURN_OFF_UNIT`] at [`TURN_OFF_CGROUP`].
pub fn from_turn_off_asker(cgroup: &str) -> bool {
    in_cgroup(cgroup, TURN_OFF_CGROUP)
}

/// [`from_asker`] for [`VOICE_UNIT`] at [`VOICE_CGROUP`].
pub fn from_voice_asker(cgroup: &str) -> bool {
    in_cgroup(cgroup, VOICE_CGROUP)
}

fn in_cgroup(cgroup: &str, place: &str) -> bool {
    cgroup.lines().any(|line| {
        let mut fields = line.splitn(3, ':');
        let (Some(_), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return false;
        };
        (controllers.is_empty() || controllers == "name=systemd")
            && path
                .strip_prefix(place)
                .is_some_and(|below| below.is_empty() || below.starts_with('/'))
    })
}

/// The cgroup text of the peer on standard input (the socket systemd hands
/// over), by its credentials (`SO_PEERCRED`). Peer credentials are read on
/// Linux only; elsewhere there is no peer's cgroup.
fn peer_cgroup() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let stdin = std::io::stdin();
        let peer = rustix::net::sockopt::socket_peercred(&stdin).ok()?;
        fs::read_to_string(format!("/proc/{}/cgroup", peer.pid.as_raw_nonzero())).ok()
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// The peer on standard input as the kernel names it (`SO_PEERCRED`): its
/// uid, and its cgroup's text read now from `/proc/<pid>/cgroup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub uid: u32,
    pub cgroup: String,
}

/// [`Peer`] of standard input, when it is a socket with a peer whose
/// cgroup can still be read. Linux only; elsewhere none.
pub fn socket_peer() -> Option<Peer> {
    #[cfg(target_os = "linux")]
    {
        let stdin = std::io::stdin();
        let peer = rustix::net::sockopt::socket_peercred(&stdin).ok()?;
        let cgroup =
            fs::read_to_string(format!("/proc/{}/cgroup", peer.pid.as_raw_nonzero())).ok()?;
        Some(Peer {
            uid: peer.uid.as_raw(),
            cgroup,
        })
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Whether standard input is a socket (a helper on a socket systemd hands
/// over), not the helper run by hand.
pub fn stdin_is_socket() -> bool {
    let stdin = std::io::stdin();
    rustix::fs::fstat(&stdin).is_ok_and(|stat| {
        rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::Socket
    })
}

/// Whether the peer on standard input is in [`ASKER_UNIT`], by its
/// credentials and its cgroup.
pub fn peer_is_asker() -> bool {
    peer_cgroup().is_some_and(|cgroup| from_asker(&cgroup))
}

/// Whether the peer on standard input is in [`TURN_OFF_UNIT`], by its
/// credentials and its cgroup.
pub fn peer_is_turn_off_asker() -> bool {
    peer_cgroup().is_some_and(|cgroup| from_turn_off_asker(&cgroup))
}

/// Whether the peer on standard input is in [`VOICE_UNIT`], by its
/// credentials and its cgroup.
pub fn peer_is_voice_asker() -> bool {
    peer_cgroup().is_some_and(|cgroup| from_voice_asker(&cgroup))
}

/// Whether a helper on a socket systemd hands over (the change, Wi-Fi and
/// keys helpers' `Accept=yes` units) must refuse its peer before reading its
/// line: standard input is a socket and its peer isn't in [`ASKER_UNIT`].
/// Standard input that isn't a socket is the helper run by hand, by root,
/// which already may do anything the helper does.
pub fn socket_peer_refused() -> bool {
    let stdin = std::io::stdin();
    let socket = rustix::fs::fstat(&stdin).is_ok_and(|stat| {
        rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::Socket
    });
    socket && !peer_is_asker()
}

/// A service a person may bring their own key for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    DeepSeek,
    Deepgram,
    /// The lamp's voice (#8367): a key and a voice ID.
    ElevenLabs,
    /// A person's own model at any OpenAI-compatible endpoint, Grok and the
    /// like (#8362 step 1b): a key, its endpoint and a model.
    OpenAiCompatible,
    /// A person's own model at OpenRouter, by name (#8420): a key and a
    /// model, at [`OPENROUTER_API`] alone.
    OpenRouter,
    /// A person's own Gemini model, by name (#8420): a key and a model, at
    /// [`GEMINI_API`] alone.
    Gemini,
    /// A person's own Anthropic model, by name (#8420): a key and a model,
    /// at [`ANTHROPIC_API`] alone.
    Anthropic,
    /// The lamp's voice in Gemini's (#8754): a key and a voice name, at
    /// [`GEMINI_VOICE_API`] alone. Apart from [`Service::Gemini`], the
    /// model, so neither removes the other.
    GeminiVoice,
    /// The lamp's voice in Gradium's: a key and a voice ID, at
    /// [`GRADIUM_VOICE_API`] alone.
    Gradium,
    /// The lamp's voice in HeyGen's: a key and a voice ID, at
    /// [`HEYGEN_VOICE_API`] alone.
    HeyGen,
}

impl Service {
    pub const ALL: [Service; 10] = [
        Service::DeepSeek,
        Service::Deepgram,
        Service::ElevenLabs,
        Service::OpenAiCompatible,
        Service::OpenRouter,
        Service::Gemini,
        Service::Anthropic,
        Service::GeminiVoice,
        Service::Gradium,
        Service::HeyGen,
    ];

    /// The services that are the lamp's model: one own key among them is
    /// kept at a time, so the model in use is never a guess (#8362). In
    /// `pai_msgs::own_model::PRECEDENCE`'s order, which the voice and
    /// pai-cloud's forwarder take (a test holds them the same, #8735).
    pub const MODELS: [Service; 5] = [
        Service::OpenAiCompatible,
        Service::OpenRouter,
        Service::Gemini,
        Service::Anthropic,
        Service::DeepSeek,
    ];

    /// The services that are the lamp's voice (#8754): one own voice among
    /// them is kept at a time, as for [`Self::MODELS`].
    pub const VOICES: [Service; 4] = [
        Service::ElevenLabs,
        Service::GeminiVoice,
        Service::Gradium,
        Service::HeyGen,
    ];

    /// Whether it is one of [`Self::VOICES`]: a key and a voice ID.
    pub fn is_voice(self) -> bool {
        Self::VOICES.contains(&self)
    }

    /// The name the app and the reply use.
    pub fn id(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::Deepgram => "deepgram",
            Self::ElevenLabs => "elevenlabs",
            Self::OpenAiCompatible => "openai_compatible",
            Self::OpenRouter => "openrouter",
            Self::Gemini => "gemini",
            Self::Anthropic => "anthropic",
            Self::GeminiVoice => "gemini_voice",
            Self::Gradium => pai_msgs::own_voice::GRADIUM_SERVICE,
            Self::HeyGen => pai_msgs::own_voice::HEYGEN_SERVICE,
        }
    }

    /// The name a person reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::Deepgram => "Deepgram",
            Self::ElevenLabs => "ElevenLabs",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::OpenRouter => "OpenRouter",
            Self::Gemini => "Gemini",
            Self::Anthropic => "Anthropic",
            Self::GeminiVoice => "Gemini",
            Self::Gradium => "Gradium",
            Self::HeyGen => "HeyGen",
        }
    }

    /// The name the journal's line gives it: [`Self::name`], with Gemini's
    /// voice told apart from Gemini's model.
    pub fn said_name(self) -> &'static str {
        match self {
            Self::GeminiVoice => "Gemini voice",
            Self::Gradium => "Gradium voice",
            Self::HeyGen => "HeyGen voice",
            service => service.name(),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.id() == id)
    }

    /// The key's file in the folder.
    pub fn key_file(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek.key",
            Self::Deepgram => "deepgram.key",
            Self::ElevenLabs => "elevenlabs.key",
            Self::OpenAiCompatible => "openai_compatible.key",
            Self::OpenRouter => "openrouter.key",
            Self::Gemini => "gemini.key",
            Self::Anthropic => "anthropic.key",
            Self::GeminiVoice => "gemini_voice.key",
            Self::Gradium => "gradium.key",
            Self::HeyGen => "heygen.key",
        }
    }

    /// The endpoint's file beside the key, for a service that takes one.
    pub fn url_file(self) -> Option<&'static str> {
        match self {
            Self::DeepSeek => Some(DEEPSEEK_URL_FILE),
            Self::OpenAiCompatible => Some("openai_compatible.url"),
            Self::Deepgram
            | Self::ElevenLabs
            | Self::OpenRouter
            | Self::Gemini
            | Self::Anthropic
            | Self::GeminiVoice
            | Self::Gradium
            | Self::HeyGen => None,
        }
    }

    /// The voice's file beside the key, for a voice service.
    pub fn voice_file(self) -> Option<&'static str> {
        match self {
            Self::ElevenLabs => Some(ELEVENLABS_VOICE_FILE),
            Self::GeminiVoice => Some(GEMINI_VOICE_FILE),
            Self::Gradium => Some(GRADIUM_VOICE_FILE),
            Self::HeyGen => Some(HEYGEN_VOICE_FILE),
            _ => None,
        }
    }

    /// The model's file beside the key, for a service that is given one.
    pub fn model_file(self) -> Option<&'static str> {
        match self {
            Self::OpenAiCompatible => Some("openai_compatible.model"),
            Self::OpenRouter => Some("openrouter.model"),
            Self::Gemini => Some("gemini.model"),
            Self::Anthropic => Some("anthropic.model"),
            Self::DeepSeek
            | Self::Deepgram
            | Self::ElevenLabs
            | Self::GeminiVoice
            | Self::Gradium
            | Self::HeyGen => None,
        }
    }

    /// A named model provider's own endpoint (#8420): fixed, never the
    /// app's, so its key goes to that provider alone.
    pub fn endpoint(self) -> Option<&'static str> {
        match self {
            Self::OpenRouter => Some(OPENROUTER_API),
            Self::Gemini => Some(GEMINI_API),
            Self::Anthropic => Some(ANTHROPIC_API),
            _ => None,
        }
    }

    /// The last check's code (`works`, `refused`, `unreached`): never a key.
    pub fn checked_file(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek.checked",
            Self::Deepgram => "deepgram.checked",
            Self::ElevenLabs => "elevenlabs.checked",
            Self::OpenAiCompatible => "openai_compatible.checked",
            Self::OpenRouter => "openrouter.checked",
            Self::Gemini => "gemini.checked",
            Self::Anthropic => "anthropic.checked",
            Self::GeminiVoice => "gemini_voice.checked",
            Self::Gradium => "gradium.checked",
            Self::HeyGen => "heygen.checked",
        }
    }

    /// `keys.get`'s `offers` entry (#8362, #8367): `kind` sets the model
    /// services and the voice apart, `fields` the plain fields beside the
    /// key. No model list yet: the service's default. A named provider's
    /// fixed `endpoint` (#8420), for the app to show as it is. Gemini's
    /// voice also lists the `voices` it takes (#8754). Gradium's and
    /// HeyGen's list the `languages` they speak, which the app shows beside
    /// the lamp's own: a lamp that speaks another keeps its own voice. An
    /// optional `note` is one plain sentence for the app to show under the
    /// key field; absent, never null, where a service has none.
    pub fn offer(self) -> Value {
        let mut offer = json!({
            "service": self.id(),
            "name": self.name(),
            "kind": if self.is_voice() { "voice" } else { "model" },
            "models": [],
            "base_url": self.url_file().is_some(),
            "fields": match self {
                Self::ElevenLabs | Self::GeminiVoice | Self::Gradium | Self::HeyGen => {
                    json!(["voice_id"])
                }
                Self::OpenAiCompatible | Self::OpenRouter | Self::Gemini | Self::Anthropic => {
                    json!(["model"])
                }
                Self::DeepSeek | Self::Deepgram => json!([]),
            },
        });
        if let Some(endpoint) = self.endpoint() {
            offer["endpoint"] = json!(endpoint);
        }
        if self == Self::GeminiVoice {
            offer["voices"] = json!(pai_msgs::own_voice::GEMINI_VOICES);
        }
        if let Some(languages) = pai_msgs::own_voice::languages(self.id()) {
            offer["languages"] = json!(languages);
        }
        if self == Self::HeyGen {
            offer["note"] = json!(pai_msgs::own_voice::HEYGEN_NOTE);
        }
        offer
    }
}

/// DeepSeek's endpoint, kept beside its key.
pub const DEEPSEEK_URL_FILE: &str = "deepseek.url";

/// One key given, checked for its shape. The key is never shown.
#[derive(Clone, PartialEq, Eq)]
pub struct Given {
    pub service: Service,
    pub key: String,
    /// DeepSeek's endpoint; Deepgram has none.
    pub base_url: Option<String>,
    /// ElevenLabs' voice ID (#8367), Gemini's voice name (#8754), Gradium's
    /// or HeyGen's voice ID, 1 to 64 letters and digits (and for Gradium
    /// `-` and `_`); the others have none.
    pub voice_id: Option<String>,
    /// The OpenAI-compatible or OpenRouter model (#8362, #8420); the others
    /// are given none.
    pub model: Option<String>,
}

impl fmt::Debug for Given {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Given")
            .field("service", &self.service)
            .field("key", &"<hidden>")
            .field("base_url", &self.base_url)
            .field("voice_id", &self.voice_id)
            .field("model", &self.model)
            .finish()
    }
}

/// What one request line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Check the key and keep it if it works.
    Set(Given),
    /// A voice service's voice alone, beside the key kept (#8367, #8754).
    Voice(Service, String),
    /// "Use the lamp's own again": the key removed.
    Remove(Service),
    /// Phonon on the lamp (#8754, `docs/phonon.md`), no key: a voice
    /// chosen, or `None` for the lamp's own voice again.
    Phonon(Option<pai_msgs::phonon::Voice>),
    /// Whose key each service uses.
    Which,
}

/// A key's shape: 1 to 512 printable ASCII characters, trimmed.
pub fn fit_key(key: &str) -> Result<String, &'static str> {
    let key = key.trim();
    if key.is_empty() || key.len() > KEY_MOST || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("a key is 1 to 512 letters, digits and marks, with no spaces");
    }
    Ok(key.to_owned())
}

/// An endpoint: an explicit https URL with a host, no user, query or
/// fragment (the voice's own rule), with no trailing `/`.
pub fn fit_url(url: &str) -> Result<String, &'static str> {
    let url = url.trim().trim_end_matches('/');
    let host = url
        .strip_prefix("https://")
        .map(|rest| rest.split('/').next().unwrap_or(""));
    if url.len() > 2048
        || url.contains(['?', '#', '@'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
        || host.is_none_or(str::is_empty)
    {
        return Err("the endpoint must be an https address");
    }
    Ok(url.to_owned())
}

/// A voice ID's shape: 1 to [`VOICE_ID_MOST`] ASCII letters and digits,
/// trimmed, so it is a path segment of the check and the voice's request.
pub fn fit_voice(id: &str) -> Result<String, &'static str> {
    let id = id.trim();
    if id.is_empty() || id.len() > VOICE_ID_MOST || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("a voice ID is 1 to 64 letters and digits");
    }
    Ok(id.to_owned())
}

/// [`fit_voice`] for `service`'s own shape of ID: Gradium's library holds
/// IDs with `-` and `_` (`pai_msgs::own_voice::fits_voice_id`).
pub fn fit_voice_for(service: Service, id: &str) -> Result<String, &'static str> {
    let id = id.trim();
    if !pai_msgs::own_voice::fits_voice_id(service.id(), id) {
        return Err(if service == Service::Gradium {
            "a voice ID is 1 to 64 letters, digits, '-' and '_'"
        } else {
            "a voice ID is 1 to 64 letters and digits"
        });
    }
    Ok(id.to_owned())
}

/// A model's name, as the voice takes one in a request's body: 1 to 128
/// letters, digits, `-`, `.`, `_`, `/` and `:`.
pub fn fit_model(model: &str) -> Result<String, &'static str> {
    let model = model.trim();
    if model.is_empty()
        || model.len() > 128
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._/:".contains(&b))
    {
        return Err("a model name is letters, digits, '-', '.', '_', '/' and ':'");
    }
    Ok(model.to_owned())
}

/// A model service's key as the app gives it, each part checked for its
/// shape: an OpenAI-compatible one's endpoint and model (#8362); a named
/// provider's model, at its own fixed endpoint, any endpoint sent refused
/// (#8420).
pub fn given_model(
    service: Service,
    key: &str,
    base_url: Option<&str>,
    model: Option<&str>,
) -> Result<Given, &'static str> {
    let key = fit_key(key)?;
    let sent = base_url.map(str::trim).filter(|url| !url.is_empty());
    let (base_url, model) = match (service.endpoint(), sent) {
        (Some(_), Some(_)) => {
            return Err(match service {
                Service::Gemini => "Gemini takes no endpoint",
                Service::Anthropic => "Anthropic takes no endpoint",
                _ => "OpenRouter takes no endpoint",
            });
        }
        (Some(endpoint), None) => (
            endpoint.to_owned(),
            model.ok_or(match service {
                Service::Gemini => "a Gemini key needs its model",
                Service::Anthropic => "an Anthropic key needs its model",
                _ => "an OpenRouter key needs its model",
            })?,
        ),
        (None, sent) => (
            fit_url(sent.ok_or("an OpenAI-compatible key needs its endpoint")?)?,
            model.ok_or("an OpenAI-compatible key needs its model")?,
        ),
    };
    let model = fit_model(model)?;
    Ok(Given {
        service,
        key,
        base_url: Some(base_url),
        voice_id: None,
        model: Some(model),
    })
}

/// A key as setup's request or the app gives it, checked for its shape.
pub fn given(service: Service, key: &str, base_url: Option<&str>) -> Result<Given, &'static str> {
    let key = fit_key(key)?;
    let base_url = match (
        service,
        base_url.map(str::trim).filter(|url| !url.is_empty()),
    ) {
        (Service::DeepSeek, Some(url)) => Some(fit_url(url)?),
        (Service::DeepSeek, None) => Some(DEEPSEEK_BASE_URL.to_owned()),
        (Service::Deepgram, None) => None,
        (Service::Deepgram, Some(_)) => return Err("Deepgram takes no endpoint"),
        (Service::ElevenLabs, None) => None,
        (Service::ElevenLabs, Some(_)) => return Err("ElevenLabs takes no endpoint"),
        (Service::GeminiVoice, None) => None,
        (Service::GeminiVoice, Some(_)) => return Err("Gemini takes no endpoint"),
        (Service::Gradium, None) => None,
        (Service::Gradium, Some(_)) => return Err("Gradium takes no endpoint"),
        (Service::HeyGen, None) => None,
        (Service::HeyGen, Some(_)) => return Err("HeyGen takes no endpoint"),
        (
            Service::OpenAiCompatible | Service::OpenRouter | Service::Gemini | Service::Anthropic,
            url,
        ) => {
            return given_model(service, &key, url, None);
        }
    };
    Ok(Given {
        service,
        key,
        base_url,
        voice_id: None,
        model: None,
    })
}

/// The one line `pai-cloud` sends: `{"set": service, "key", "base_url"?,
/// "voice_id"?}`, a voice service's `{"set": "elevenlabs" | "gemini_voice" |
/// "gradium" | "heygen", "voice_id"}` alone,
/// `{"remove": service}` or `{"which": true}`. Never echoes a key or a
/// voice ID.
pub fn parse(line: &str) -> Result<Asked, String> {
    if line.len() > LINE_MOST {
        return Err("the request is too long".into());
    }
    let value: Value = serde_json::from_str(line).map_err(|_| "the request is not JSON")?;
    let object = value.as_object().ok_or("the request is not an object")?;
    let service = |field: &str| -> Result<Service, String> {
        object
            .get(field)
            .and_then(Value::as_str)
            .and_then(Service::from_id)
            .ok_or_else(|| {
                "the service is deepseek, deepgram, elevenlabs, openai_compatible, openrouter, gemini, anthropic, gemini_voice, gradium or heygen"
                    .to_owned()
            })
    };
    // Phonon (#8754): no key, only a voice offered.
    if object.get("set").and_then(Value::as_str) == Some(pai_msgs::phonon::SERVICE) {
        if object
            .keys()
            .any(|field| !["set", "voice_id"].contains(&field.as_str()))
        {
            return Err("Phonon is set with set and voice_id only: it takes no key".into());
        }
        return object
            .get("voice_id")
            .and_then(Value::as_str)
            .and_then(pai_msgs::phonon::voice)
            .map(|voice| Asked::Phonon(Some(voice)))
            .ok_or_else(|| "the voice is not one of Phonon's".into());
    }
    if object.len() == 1
        && object.get("remove").and_then(Value::as_str) == Some(pai_msgs::phonon::SERVICE)
    {
        return Ok(Asked::Phonon(None));
    }
    if object.contains_key("set") {
        if object
            .keys()
            .any(|field| !["set", "key", "base_url", "voice_id", "model"].contains(&field.as_str()))
        {
            return Err("a key is set with set, key, base_url and voice_id only".into());
        }
        let set = service("set")?;
        if set.model_file().is_none() && object.contains_key("model") {
            return Err("a key is set with set, key, base_url and voice_id only".into());
        }
        let voice_id = match (set, object.get("voice_id")) {
            (_, None | Some(Value::Null)) => None,
            (voice, Some(Value::String(id))) if voice.is_voice() => Some(fit_voice_for(voice, id)?),
            (voice, Some(_)) if voice.is_voice() => {
                return Err("a voice ID is 1 to 64 letters and digits".into());
            }
            (_, Some(_)) => return Err("only ElevenLabs takes a voice ID".into()),
        };
        if set.is_voice() && !object.contains_key("key") {
            return voice_id
                .map(|id| Asked::Voice(set, id))
                .ok_or_else(|| "the key must be text".into());
        }
        let key = object
            .get("key")
            .and_then(Value::as_str)
            .ok_or("the key must be text")?;
        let base_url = match object.get("base_url") {
            None | Some(Value::Null) => None,
            Some(Value::String(url)) => Some(url.as_str()),
            Some(_) => return Err("the endpoint must be text".into()),
        };
        if set.model_file().is_some() {
            let model = match object.get("model") {
                None | Some(Value::Null) => None,
                Some(Value::String(model)) => Some(model.as_str()),
                Some(_) => return Err("the model must be text".into()),
            };
            return Ok(Asked::Set(given_model(set, key, base_url, model)?));
        }
        return Ok(Asked::Set(Given {
            voice_id,
            ..given(set, key, base_url)?
        }));
    }
    if object.len() != 1 {
        return Err("the request holds one change".into());
    }
    if object.contains_key("remove") {
        return Ok(Asked::Remove(service("remove")?));
    }
    if object.get("which") == Some(&Value::Bool(true)) {
        return Ok(Asked::Which);
    }
    Err("the request names nothing this lamp does with keys".into())
}

/// What the one check came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The service took the key: it is kept.
    Works,
    /// The service refused it (401 or 403): it is not kept.
    Refused,
    /// ElevenLabs took the key but has no such voice on its account (400
    /// or 404, #8367), or Gemini answered a 400 not about the key, its
    /// voice name not one it has (#8754), or Gradium or HeyGen answered a
    /// 4xx other than their key's and their limits': nothing is kept.
    VoiceRefused,
    /// HeyGen took the key (403) but it lacks the `voices:write`
    /// permission speech needs: not kept.
    NoPermission,
    /// HeyGen took the key (402) but its API credit is empty: not kept.
    NoCredit,
    /// No answer that says either: it is not kept, and nothing changes.
    Unreached,
    /// The service took it but it could not be written (a full or failing
    /// disk): the person's key for that service is removed as far as it can
    /// be, so the lamp uses its own, and the voice is restarted to take that
    /// (the reviewer's P3 2 on #2167).
    NotKept,
    /// The OpenAI-compatible endpoint took the key but lists no model by the
    /// name given (#8362): not kept, and its list is never said back.
    NoModel,
    /// A model service took the key, but its chat made no tool call (#8735):
    /// kept for the voice, while the agent stays on the relay.
    WorksNoTools,
}

impl Verdict {
    /// The plain answer, for the person. A key that works says where the
    /// person's words go now, by host (Third's privacy read on #2094).
    pub fn words(self, given: &Given) -> String {
        let service = given.service;
        match self {
            Self::Works if service.is_voice() => {
                format!("that key and voice work: {}", goes_where(given))
            }
            Self::Works => format!("that key works: {}", goes_where(given)),
            Self::WorksNoTools => format!(
                "that key works for the lamp's voice: {}. It made no tool call, so the lamp's agent stays on the lamp's own model",
                goes_where(given)
            ),
            Self::Refused => "that key was refused".into(),
            Self::VoiceRefused if service == Service::GeminiVoice => {
                "that key works, but Gemini has no voice by that name; nothing changed".into()
            }
            Self::VoiceRefused if matches!(service, Service::Gradium | Service::HeyGen) => {
                format!(
                    "that key works, but {} has no voice by that ID; nothing changed",
                    service.name()
                )
            }
            Self::VoiceRefused => {
                "that key works, but that voice ID isn't on its ElevenLabs account; nothing changed"
                    .into()
            }
            Self::NoPermission => {
                "that HeyGen key does not have the voices:write permission; nothing changed".into()
            }
            Self::NoCredit => "the HeyGen account has no API credit; nothing changed".into(),
            Self::Unreached if service == Service::OpenAiCompatible => {
                "the lamp couldn't reach that endpoint to check that key; nothing changed".into()
            }
            Self::NoModel if service == Service::OpenAiCompatible => {
                "that endpoint has no model by that name".into()
            }
            Self::NoModel => format!("{} has no model by that name", service.name()),
            Self::Unreached => format!(
                "the lamp couldn't reach {} to check that key; nothing changed",
                service.name()
            ),
            Self::NotKept => "the key could not be kept; the lamp uses its own now".into(),
        }
    }

    /// The answer's code in the contract (#2094, El 11:1x): `works`,
    /// `refused`, `unreached` or `not_kept`; `works_no_tools` (#8735).
    pub fn code(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::WorksNoTools => "works_no_tools",
            Self::Refused => "refused",
            Self::VoiceRefused => "voice_refused",
            Self::NoPermission | Self::NoCredit => "refused",
            Self::Unreached => "unreached",
            Self::NotKept => "not_kept",
            Self::NoModel => "bad_field",
        }
    }

    /// From the service's HTTP status.
    pub fn of_status(status: u16) -> Self {
        match status {
            200..=299 => Self::Works,
            401 | 403 => Self::Refused,
            _ => Self::Unreached,
        }
    }
}

/// The endpoint's host, which the person is told and the journal names:
/// never a path, a key or a port's absence guessed.
pub fn host(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or("")
}

/// What goes where with the person's own key, by name.
pub fn goes_where(given: &Given) -> String {
    match given.service {
        Service::DeepSeek
        | Service::OpenAiCompatible
        | Service::OpenRouter
        | Service::Gemini
        | Service::Anthropic => format!(
            "your conversations now go to {} with your key: your words, what the lamp remembers that's sent with them, and what it sees when asked to look",
            host(given.base_url.as_deref().unwrap_or(DEEPSEEK_BASE_URL))
        ),
        Service::Deepgram => {
            "your speech now goes to Deepgram under your account and its retention terms".into()
        }
        Service::ElevenLabs => "the lamp now speaks in your ElevenLabs voice, and what it says goes to ElevenLabs under your account and its terms".into(),
        Service::GeminiVoice => "the lamp now speaks in your Gemini voice, and what it says goes to Google's Gemini API under your account and its terms".into(),
        Service::Gradium => "the lamp now speaks in your Gradium voice, and what it says goes to Gradium under your account and its terms".into(),
        Service::HeyGen => "the lamp now speaks in your HeyGen voice, and what it says goes to HeyGen under your account and its terms".into(),
    }
}

/// The check, injected for tests.
pub trait Check {
    fn check(&mut self, given: &Given) -> Verdict;
}

/// TLS 1.2 and 1.3 with the `ring` provider and the webpki roots, as the
/// other lampOS clients have it.
fn tls() -> Option<rustls::ClientConfig> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Some(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// The real check: one request, [`CHECK_WITHIN`] at most, no redirect.
/// DeepSeek: `GET <endpoint>/models` with the key as the bearer; Deepgram:
/// `GET` [`DEEPGRAM_CHECK_URL`] with `Token <key>`; ElevenLabs: `GET`
/// [`ELEVENLABS_API`]`/voices/<voice_id>` with `xi-api-key`, which tries
/// the key and the voice at once (#8367); Gemini's voice: `POST`
/// [`GEMINI_VOICE_API`]`/models/<model>:generateContent` with
/// `x-goog-api-key`, one word said in that voice (#8754); Gradium's and
/// HeyGen's voice: `POST` of their speech address, one word said in that
/// voice, the key in `x-api-key` and `X-Api-Key`.
pub struct HttpCheck {
    /// Deepgram's address, a test's local server in place of it.
    pub deepgram: String,
    /// ElevenLabs' API root, a test's local server in place of it.
    pub elevenlabs: String,
    /// Gemini's native API root for the voice's check, a test's local
    /// server in place of it.
    pub gemini_voice: String,
    /// Gradium's API root for the voice's check, a test's local server in
    /// place of it.
    pub gradium: String,
    /// HeyGen's API root for the voice's check, a test's local server in
    /// place of it.
    pub heygen: String,
    /// A test lamp's `PAI_OWN_ELEVENLABS_URL`, read only under its gate
    /// (`pai_msgs::own_voice`, #8394's P2): the check goes there, as the
    /// voice's speech will.
    pub switched: Option<String>,
    https_only: bool,
    /// Whether a model key's check also asks for a tool call (#8735).
    tools: bool,
}

impl Default for HttpCheck {
    fn default() -> Self {
        Self {
            deepgram: DEEPGRAM_CHECK_URL.to_owned(),
            elevenlabs: ELEVENLABS_API.to_owned(),
            gemini_voice: GEMINI_VOICE_API.to_owned(),
            gradium: GRADIUM_VOICE_API.to_owned(),
            heygen: HEYGEN_VOICE_API.to_owned(),
            switched: pai_msgs::own_voice::switched_from_environment(),
            https_only: true,
            tools: true,
        }
    }
}

impl HttpCheck {
    /// A check that may ask a plain local server: tests only.
    #[cfg(test)]
    fn local(deepgram: String) -> Self {
        Self {
            elevenlabs: deepgram.clone(),
            gemini_voice: deepgram.clone(),
            gradium: deepgram.clone(),
            heygen: deepgram.clone(),
            deepgram,
            switched: None,
            https_only: false,
            tools: false,
        }
    }

    fn client(&self) -> Option<reqwest::Client> {
        reqwest::Client::builder()
            .tls_backend_preconfigured(tls()?)
            .https_only(self.https_only)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(CHECK_WITHIN)
            .build()
            .ok()
    }

    /// The agent's tool check (#8735): [`tools_asked`] once, with the key as
    /// the bearer, as the voice chats. Whether a tool call came back.
    async fn calls_tools(&self, given: &Given) -> Option<bool> {
        let (url, body) = tools_asked(given);
        let response = self
            .client()?
            .post(url)
            .bearer_auth(&given.key)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return Some(false);
        }
        let reply: Value =
            serde_json::from_slice(&read_within(response, MODELS_MOST).await?).ok()?;
        Some(
            reply["choices"][0]["message"]["tool_calls"]
                .as_array()
                .is_some_and(|calls| !calls.is_empty()),
        )
    }

    async fn ask(&self, given: &Given) -> Option<Verdict> {
        let client = self.client()?;
        let request = match given.service {
            // OpenRouter's model list is public: `/key` alone refuses a key.
            Service::OpenRouter => client
                .get(format!(
                    "{}/key",
                    given.base_url.as_deref().unwrap_or(OPENROUTER_API)
                ))
                .bearer_auth(&given.key),
            // Gemini's one model, read with the key (#8420).
            Service::Gemini => client
                .get(format!(
                    "{}/models/{}",
                    given.base_url.as_deref().unwrap_or(GEMINI_API),
                    given.model.as_deref().unwrap_or_default()
                ))
                .bearer_auth(&given.key),
            // Anthropic's one model, read with its own headers: its model
            // read takes no bearer (#8420).
            Service::Anthropic => client
                .get(format!(
                    "{}/models/{}",
                    given.base_url.as_deref().unwrap_or(ANTHROPIC_API),
                    given.model.as_deref().unwrap_or_default()
                ))
                .header("x-api-key", &given.key)
                .header("anthropic-version", ANTHROPIC_VERSION),
            Service::DeepSeek | Service::OpenAiCompatible => client
                .get(format!(
                    "{}/models",
                    given.base_url.as_deref().unwrap_or(DEEPSEEK_BASE_URL)
                ))
                .bearer_auth(&given.key),
            Service::Deepgram => client
                .get(&self.deepgram)
                .header("authorization", format!("Token {}", given.key)),
            Service::ElevenLabs => {
                let id = given.voice_id.as_deref().unwrap_or_default();
                match &self.switched {
                    None => client.get(format!("{}/voices/{id}", self.elevenlabs)),
                    // A test lamp's address (pai_msgs::own_voice): one
                    // word said in that voice, as the speech will ask.
                    Some(base) => {
                        let (_, url) = pai_msgs::own_voice::check(Some(base), id);
                        let body = serde_json::json!({
                            "text": "Hi.",
                            "model_id": pai_msgs::own_voice::CHECK_MODEL,
                        });
                        client
                            .post(url)
                            .header("content-type", "application/json")
                            .body(body.to_string())
                    }
                }
                .header("xi-api-key", &given.key)
            }
            // One word said in the person's voice, in the model the voice
            // speaks in: the key and the voice name at once (#8754).
            Service::GeminiVoice => client
                .post(format!(
                    "{}/models/{GEMINI_SPEECH_MODEL}:generateContent",
                    self.gemini_voice
                ))
                .header("x-goog-api-key", &given.key)
                .header("content-type", "application/json")
                .body(gemini_voice_body(given.voice_id.as_deref().unwrap_or_default()).to_string()),
            // One word said in the person's voice, in the audio the voice
            // plays: the key and the voice ID at once. The audio of a 2xx
            // is never read.
            Service::Gradium => client
                .post(pai_msgs::own_voice::gradium_speech(&self.gradium))
                .header("x-api-key", &given.key)
                .header("content-type", "application/json")
                .body(
                    pai_msgs::own_voice::gradium_body(
                        given.voice_id.as_deref().unwrap_or_default(),
                        "Hi.",
                    )
                    .to_string(),
                ),
            Service::HeyGen => client
                .post(pai_msgs::own_voice::heygen_speech(&self.heygen))
                .header("x-api-key", &given.key)
                .header("content-type", "application/json")
                .body(
                    pai_msgs::own_voice::heygen_body(
                        given.voice_id.as_deref().unwrap_or_default(),
                        "Hi.",
                    )
                    .to_string(),
                ),
        };
        // The error is dropped whole: reqwest's names the URL.
        let response = tokio::time::timeout(CHECK_WITHIN, request.send())
            .await
            .ok()?
            .ok()?;
        let status = response.status().as_u16();
        // Gemini's voice (#8754): a bad key is a 400 there too, told by its
        // body; any other 400 is the voice name's. The audio of a 2xx is
        // never read.
        if given.service == Service::GeminiVoice {
            if status != 400 {
                return Some(Verdict::of_status(status));
            }
            let body = read_within(response, MODELS_MOST).await?;
            let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            return Some(if gemini_key_invalid(&said) {
                Verdict::Refused
            } else {
                Verdict::VoiceRefused
            });
        }
        // Gradium's and HeyGen's voices: 401 and 403 refuse the key (HeyGen's
        // 403 says the key lacks `voices:write`, its 402 that the credit is
        // empty), a request or rate limit (408, 429) says nothing about the
        // voice, and any other 4xx is the voice's.
        match (given.service, status) {
            (Service::HeyGen, 403) => return Some(Verdict::NoPermission),
            (Service::HeyGen, 402) => return Some(Verdict::NoCredit),
            (Service::Gradium | Service::HeyGen, 401 | 403) => return Some(Verdict::Refused),
            (Service::Gradium | Service::HeyGen, 408 | 429) => return Some(Verdict::Unreached),
            (Service::Gradium | Service::HeyGen, 400..=499) => {
                return Some(Verdict::VoiceRefused);
            }
            (Service::Gradium | Service::HeyGen, status) => {
                return Some(Verdict::of_status(status));
            }
            _ => {}
        }
        let model = match (given.service, status, given.model.as_deref()) {
            (Service::ElevenLabs, 400 | 404, _) => return Some(Verdict::VoiceRefused),
            // The key taken, then the model (#8420): its endpoints, a public
            // read asked without the key, where 404 is no such model.
            (Service::OpenRouter, 200..=299, Some(model)) => {
                let endpoints = client
                    .get(format!(
                        "{}/models/{model}/endpoints",
                        given.base_url.as_deref().unwrap_or(OPENROUTER_API)
                    ))
                    .send();
                let status = tokio::time::timeout(CHECK_WITHIN, endpoints)
                    .await
                    .ok()?
                    .ok()?
                    .status()
                    .as_u16();
                return Some(match status {
                    404 => Verdict::NoModel,
                    status => Verdict::of_status(status),
                });
            }
            (Service::Gemini | Service::Anthropic, 404, _) => return Some(Verdict::NoModel),
            // Any 2xx is Anthropic's model: an alias is answered by its
            // dated id, so the id isn't matched (#8420).
            // A bad key is a 400 at Gemini, told by its body, read below.
            (Service::OpenAiCompatible | Service::Gemini, 200..=299, Some(model))
            | (Service::Gemini, 400, Some(model)) => model,
            _ => return Some(Verdict::of_status(status)),
        };
        // The endpoint's own list decides the model (#8362): read within
        // the same bound and at most [`MODELS_MOST`], never said back.
        let body = read_within(response, MODELS_MOST).await?;
        let listed: Value = serde_json::from_slice(&body).ok()?;
        if given.service == Service::Gemini {
            // The model's own id, `models/<id>` or `<id>`.
            let id = listed["id"].as_str().unwrap_or_default();
            return Some(match status {
                400 if gemini_key_invalid(&listed) => Verdict::Refused,
                400 => Verdict::Unreached,
                _ if id == model || id.strip_prefix("models/") == Some(model) => Verdict::Works,
                _ => Verdict::NoModel,
            });
        }
        let found = listed["data"]
            .as_array()?
            .iter()
            .any(|entry| entry["id"].as_str() == Some(model));
        Some(if found {
            Verdict::Works
        } else {
            Verdict::NoModel
        })
    }
}

/// A response's body, each chunk within [`CHECK_WITHIN`], at most `most`
/// bytes: `None` past it. Never said back.
async fn read_within(mut response: reqwest::Response, most: usize) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Ok(Ok(Some(chunk))) = tokio::time::timeout(CHECK_WITHIN, response.chunk()).await {
        body.extend_from_slice(&chunk);
        if body.len() > most {
            return None;
        }
    }
    Some(body)
}

/// The one chat the agent's tool check asks (#8735): `<base>/chat/completions`
/// at the endpoint and model the key was checked with, one tool with no
/// arguments, `tool_choice: "required"` and [`TOOLS_MAX_TOKENS`]. DeepSeek
/// thinking off, as it refuses a forced `tool_choice` while thinking, and
/// Gemini at its minimal thinking, as the voice asks them.
pub fn tools_asked(given: &Given) -> (String, Value) {
    let service = given.service;
    let base = given
        .base_url
        .as_deref()
        .or(service.endpoint())
        .unwrap_or(DEEPSEEK_BASE_URL)
        .trim_end_matches('/');
    let model = given.model.as_deref().unwrap_or(DEEPSEEK_MODEL);
    let mut body = json!({
        "model": model,
        "messages": [{"role": "user", "content": "Call the ping tool."}],
        "tools": [{"type": "function", "function": {
            "name": "ping",
            "description": "Says the lamp is here.",
            "parameters": {"type": "object", "properties": {}},
        }}],
        "tool_choice": "required",
        "max_tokens": TOOLS_MAX_TOKENS,
        "stream": false,
    });
    let deepseek = service == Service::DeepSeek
        || (service == Service::OpenAiCompatible
            && (model.to_ascii_lowercase().starts_with("deepseek")
                || host(base) == "api.deepseek.com"));
    if deepseek {
        body["thinking"] = json!({"type": "disabled"});
    }
    if service == Service::Gemini {
        body["reasoning_effort"] = json!("minimal");
    }
    (format!("{base}/chat/completions"), body)
}

/// The check's one request body for Gemini's voice (#8754): "Hi." said in
/// `voice`, as the voice asks for a sentence (`net::gemini_tts::body`).
pub fn gemini_voice_body(voice: &str) -> Value {
    json!({
        "contents": [{"role": "user", "parts": [{"text": "Hi."}]}],
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": {"voiceConfig": {"prebuiltVoiceConfig": {"voiceName": voice}}},
        },
    })
}

/// Whether Gemini's error body refuses the key (#8420): it answers a bad key
/// with 400, not 401. Its OpenAI-compatible endpoint says "Please pass a valid
/// API key" (seen live on 24 Nov, as an object or a one-item array), its
/// native API `API_KEY_INVALID`. Any other 400 is the request's own.
fn gemini_key_invalid(body: &Value) -> bool {
    let error = match body {
        Value::Array(items) => items.first().map_or(&Value::Null, |item| &item["error"]),
        _ => &body["error"],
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

impl Check for HttpCheck {
    fn check(&mut self, given: &Given) -> Verdict {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return Verdict::Unreached;
        };
        // The whole check within the bound, however many requests it asks.
        let verdict = runtime
            .block_on(async { tokio::time::timeout(CHECK_WITHIN, self.ask(given)).await })
            .ok()
            .flatten()
            .unwrap_or(Verdict::Unreached);
        if verdict != Verdict::Works || !self.tools || !Service::MODELS.contains(&given.service) {
            return verdict;
        }
        // The agent's tool check (#8735), within its own bound: a chat with
        // no tool call, an error or no answer in time keeps the key for the
        // voice and leaves the agent on the relay.
        let tools = runtime
            .block_on(async { tokio::time::timeout(TOOLS_WITHIN, self.calls_tools(given)).await });
        if tools == Ok(Some(true)) {
            Verdict::Works
        } else {
            Verdict::WorksNoTools
        }
    }
}

/// The folder of the person's keys, root's, 0700, each file 0600.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store(pub PathBuf);

impl Store {
    fn folder(&self) -> io::Result<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.0)?;
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700))
    }

    /// Keep a key that worked, and DeepSeek's endpoint beside it: the old
    /// key removed first, then the endpoint, then the key, so a voice that
    /// starts in between never sends one key to another key's endpoint.
    pub fn keep(&self, given: &Given) -> io::Result<()> {
        self.folder()?;
        let service = given.service;
        if let (Some(url), Some(file)) = (&given.base_url, service.url_file()) {
            remove(&self.0.join(service.key_file()))?;
            write_private(&self.0.join(file), format!("{url}\n").as_bytes())?;
        }
        if let (Some(id), Some(file)) = (&given.voice_id, service.voice_file()) {
            write_private(&self.0.join(file), format!("{id}\n").as_bytes())?;
        }
        // An OpenAI-compatible model's name, before its key (#8362).
        if let (Some(model), Some(file)) = (&given.model, service.model_file()) {
            write_private(&self.0.join(file), format!("{model}\n").as_bytes())?;
        }
        write_private(&self.0.join(service.key_file()), given.key.as_bytes())?;
        // One own voice at a time (#8754): the person's ElevenLabs or
        // Gemini voice takes Phonon's place.
        if service.is_voice() {
            remove(&self.0.join(pai_msgs::phonon::CHOSEN_FILE))?;
        }
        // One own model at a time (#8362): keeping one model service's key
        // takes the other's away, so the model in use is never a guess.
        if Service::MODELS.contains(&service) {
            for other in Service::MODELS
                .into_iter()
                .filter(|other| *other != service)
            {
                self.remove(other)?;
            }
        }
        // One own voice at a time (#8754), as for the models.
        if service.is_voice() {
            for other in Service::VOICES
                .into_iter()
                .filter(|other| *other != service)
            {
                self.remove(other)?;
            }
        }
        Ok(())
    }

    /// The last check's code for `service`, kept beside its key; best
    /// effort, as it holds nothing a voice reads (#8362). Only in a folder
    /// already there: a refused first key leaves nothing on the lamp. A
    /// model key that works adds the agent's tool check on a second line
    /// (#8735): `tools` or `no_tools`.
    pub fn checked(&self, service: Service, verdict: Verdict) {
        let model = Service::MODELS.contains(&service);
        let code = match verdict {
            Verdict::Works if model => "works\ntools",
            Verdict::WorksNoTools => "works\nno_tools",
            Verdict::Works => "works",
            Verdict::Refused
            | Verdict::NoModel
            | Verdict::VoiceRefused
            | Verdict::NoPermission
            | Verdict::NoCredit => "refused",
            Verdict::Unreached => "unreached",
            Verdict::NotKept => return,
        };
        if self.0.is_dir() {
            let _ = write_private(&self.0.join(service.checked_file()), code.as_bytes());
        }
    }

    /// A voice service's kept key with `voice_id` in place of the kept
    /// voice, for a voice changed alone; `None` with no key kept.
    pub fn with_kept_key(&self, service: Service, voice_id: String) -> Option<Given> {
        let key = fs::read_to_string(self.0.join(service.key_file())).ok()?;
        Some(Given {
            service,
            key,
            base_url: None,
            voice_id: Some(voice_id),
            model: None,
        })
    }

    /// Phonon chosen in `voice` (#8754): the person's ElevenLabs or Gemini
    /// voice removed, one own voice at a time, as keeping either of those
    /// removes Phonon ([`Self::keep`]), and then Phonon's choice kept. Its
    /// choice is written last (Fifth's P3 3 on #8768's pull request), so a
    /// removal that fails leaves the old voice and never both: the voice
    /// would take Phonon at its next start.
    pub fn keep_phonon(&self, voice: pai_msgs::phonon::Voice) -> io::Result<()> {
        self.folder()?;
        for service in Service::VOICES {
            self.remove(service)?;
        }
        write_private(
            &self.0.join(pai_msgs::phonon::CHOSEN_FILE),
            format!("{}\n", voice.name).as_bytes(),
        )
    }

    /// The Phonon voice chosen, if any.
    pub fn phonon(&self) -> Option<pai_msgs::phonon::Voice> {
        fs::read_to_string(self.0.join(pai_msgs::phonon::CHOSEN_FILE))
            .ok()
            .and_then(|text| pai_msgs::phonon::voice(text.lines().next().unwrap_or("")))
    }

    /// A voice service's kept voice ID, if any.
    pub fn voice_id(&self, service: Service) -> Option<String> {
        fs::read_to_string(self.0.join(service.voice_file()?))
            .ok()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty())
    }

    /// Remove a service's key, and its endpoint, model or voice after it.
    /// One that is not there is removed already. Whether any file was there.
    pub fn remove(&self, service: Service) -> io::Result<bool> {
        let mut removed = remove(&self.0.join(service.key_file()))?;
        for file in [
            service.url_file(),
            service.model_file(),
            service.voice_file(),
        ]
        .into_iter()
        .flatten()
        {
            removed |= remove(&self.0.join(file))?;
        }
        removed |= remove(&self.0.join(service.checked_file()))?;
        Ok(removed)
    }

    /// The `.checked` record's two lines: the key's check, then a model
    /// key's tool check (#8735). Never a key.
    fn checked_lines(&self, service: Service) -> (Option<String>, Option<String>) {
        let text = fs::read_to_string(self.0.join(service.checked_file())).unwrap_or_default();
        let mut lines = text
            .lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty());
        (lines.next(), lines.next())
    }

    /// Whether the person's key is there for `service`.
    pub fn has(&self, service: Service) -> bool {
        self.0.join(service.key_file()).is_file()
    }

    /// `{"deepseek": "own" | "lamp", "deepgram": "own" | "lamp", "since":
    /// {"deepseek", "deepgram"}, "deepseek_host"}`: whose key, since when it
    /// was kept (RFC 3339 UTC, `null` for the lamp's own) and the host
    /// DeepSeek's goes to (`null` for the lamp's own). Never a key. #8735:
    /// `in_use.agent` (`own` | `relay`) and `in_use.agent_why`, and each
    /// offer's `agent`, from the tool check kept in `.checked`.
    pub fn which(&self) -> Value {
        let mut which = serde_json::Map::new();
        let mut since = serde_json::Map::new();
        for service in Service::ALL {
            let kept = fs::metadata(self.0.join(service.key_file()))
                .ok()
                .filter(fs::Metadata::is_file);
            which.insert(
                service.id().into(),
                if kept.is_some() { "own" } else { "lamp" }.into(),
            );
            since.insert(
                service.id().into(),
                json!(
                    kept.and_then(|meta| meta.modified().ok())
                        .map(crate::serve::rfc3339)
                ),
            );
        }
        let host = self
            .has(Service::DeepSeek)
            .then(|| fs::read_to_string(self.0.join(DEEPSEEK_URL_FILE)).ok())
            .flatten()
            .map(|url| host(url.trim()).to_owned())
            .filter(|host| !host.is_empty());
        which.insert("since".into(), Value::Object(since));
        which.insert("deepseek_host".into(), json!(host));
        // #8367: the voice ID in use beside its key; a voice ID isn't a
        // secret, the key never comes back.
        let voice = |service: Service| self.has(service).then(|| self.voice_id(service)).flatten();
        which.insert(
            "voice_id".into(),
            json!({
                "elevenlabs": voice(Service::ElevenLabs),
                "gemini_voice": voice(Service::GeminiVoice),
                "gradium": voice(Service::Gradium),
                "heygen": voice(Service::HeyGen),
            }),
        );
        // #8362: the OpenAI-compatible endpoint's host, the model and the
        // last check by service, and which own model is in use. Never a key.
        let read = |service: Service, file: Option<&str>| {
            self.has(service)
                .then(|| fs::read_to_string(self.0.join(file?)).ok())
                .flatten()
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let compatible = Service::OpenAiCompatible;
        which.insert(
            "openai_compatible_host".into(),
            json!(
                read(compatible, compatible.url_file())
                    .map(|url| self::host(&url).to_owned())
                    .filter(|host| !host.is_empty())
            ),
        );
        let mut model = serde_json::Map::new();
        let mut checked = serde_json::Map::new();
        for service in Service::ALL {
            model.insert(
                service.id().into(),
                json!(read(service, service.model_file())),
            );
            let code = self
                .checked_lines(service)
                .0
                .filter(|code| ["works", "refused", "unreached"].contains(&code.as_str()));
            checked.insert(service.id().into(), json!(code));
        }
        which.insert("model".into(), Value::Object(model));
        which.insert("checked".into(), Value::Object(checked));
        let in_use = Service::MODELS
            .into_iter()
            .find(|service| self.has(*service));
        // #8754: the own voice in use, one at a time as the model is.
        let voice_in_use = Service::VOICES
            .into_iter()
            .find(|service| self.has(*service))
            .map(Service::id);
        // #8735: what the agent uses, `own` only for an in-use model key whose
        // chat made a tool call, and why not, by a short code.
        let why = match in_use.map(|service| self.checked_lines(service)) {
            Some((Some(code), Some(tools))) if code == "works" && tools == "tools" => None,
            Some((_, Some(tools))) if tools == "no_tools" => Some("no_tool_calls"),
            Some((Some(code), _)) if code == "refused" => Some("refused"),
            // Kept before the tool check was asked: set again to check it.
            Some(_) => Some("unchecked"),
            None if voice_in_use.is_some() => Some("tts_only"),
            None => Some("no_model_key"),
        };
        which.insert(
            "in_use".into(),
            json!({
                "model": in_use.map(Service::id),
                "agent": if why.is_none() { "own" } else { "relay" },
                "agent_why": why,
                "voice": voice_in_use,
            }),
        );
        which.insert(
            "offers".into(),
            Value::Array(
                Service::ALL
                    .into_iter()
                    .map(|service| {
                        let mut offer = service.offer();
                        // A model service serves the agent unless its kept
                        // key's tool check failed (#8735).
                        offer["agent"] = json!(
                            Service::MODELS.contains(&service)
                                && !(self.has(service)
                                    && self.checked_lines(service).1.as_deref()
                                        == Some("no_tools"))
                        );
                        offer
                    })
                    .collect(),
            ),
        );
        Value::Object(which)
    }
}

/// Remove `path`; one that is not there is removed already. Whether it was
/// there.
fn remove(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    }
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(true)
}

/// Check a key and keep it only if it works. The plain answer, and whether
/// the lamp's keys changed. A key that worked but could not be written may
/// have removed the one kept before (`keep` takes the old key away first):
/// so the service's key is removed as far as it can be, said as
/// [`Verdict::NotKept`], and counted as a change, for the voice to restart.
///
/// The check's code is kept in `.checked` here, for setup's keys and
/// `keys.set`'s alike, so `keys.get` says the agent's tool check (#8735).
pub fn check_and_keep(given: &Given, store: &Store, check: &mut impl Check) -> (Verdict, bool) {
    let (verdict, changed) = match check.check(given) {
        verdict @ (Verdict::Works | Verdict::WorksNoTools) => match store.keep(given) {
            Ok(()) => (verdict, true),
            Err(_) => {
                let _ = store.remove(given.service);
                (Verdict::NotKept, true)
            }
        },
        verdict => (verdict, false),
    };
    store.checked(given.service, verdict);
    (verdict, changed)
}

/// The refusal's code for Phonon chosen on a lamp without
/// `pai-phonon.service` (#8754).
pub const NOT_ON_THIS_LAMP: &str = "not_on_this_lamp";

/// A refusal in the contract's shape: the person's words and its code.
pub fn refused(why: &str, code: &str) -> Value {
    json!({"refused": why, "code": code})
}

/// What an answered request did, for the journal and what follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// The voice must take the change at its next start.
    pub restart_voice: bool,
    /// `pai-cloud` must take it: a model key changed (#8735), which #8742's
    /// forwarder loads by `LoadCredential=`, copied only at its start. After
    /// the voice's restart when `restart_voice` is set too, else alone (the
    /// agents' model, #10758).
    pub restart_cloud: bool,
    /// `pai-phonon` must start or stop (#8754): Phonon was chosen or
    /// removed, which it reads only as it starts.
    pub restart_phonon: bool,
    /// The journal's line: which service and what happened, never a key.
    pub said: String,
}

/// How long after the voice's restart returns `pai-cloud` restarts, when a
/// model key changed: the reply is written and flushed to pai-cloud before
/// [`restart_after`] starts, and pai-cloud publishes it on its 50 ms online
/// tick while connected. A fixed wait, not a rest: a room with sound never
/// gives 45 s of rest (kit-8735 runs 2 and 3, option (b) on #8741).
pub const CLOUD_AFTER_REPLY: std::time::Duration = std::time::Duration::from_secs(5);

/// After a key change is answered: the voice restarted once it has rested
/// 1 s, a turn in flight waited out ([`crate::change::KEY_CHANGE_QUIET`],
/// #8710), and no update is at work, lamp-update's lock held through every
/// restart. When `done.restart_phonon`, [`PHONON_UNIT`] restarts first
/// (#8754): it starts only while the person's choice exists and reads it as
/// it starts, so a removed choice stops it; the voice, restarted after it,
/// says what Phonon can't until it is ready. A lamp without the unit says so
/// here and the voice still restarts. `pai-cloud`, when `done.restart_cloud`, restarts
/// [`CLOUD_AFTER_REPLY`] (5 s) after the voice's restart returns (with no
/// voice owed, the agents' model of #10758, 5 s after the quiet wait and the
/// lock), with no further rest waited for, so its reply is relayed first while the link is up. With
/// the link down at the change, the reply held in pai-cloud's memory is lost
/// at its restart; the key is kept and `keys.get` says so. The journal's
/// lines.
///
/// One attempt: when the lamp is not quiet in time or the lock cannot be
/// taken, nothing restarts. The helper itself goes through [`settle_restarts`],
/// which keeps what is still owed and tries again.
pub fn restart_after(
    done: &Done,
    ears: &mut impl crate::change::Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl crate::change::Systemd,
) -> Vec<String> {
    use crate::change;
    let _held = match change::quiet_and_unlocked(
        ears,
        records,
        change::KEY_CHANGE_QUIET,
        change::QUIET_MOST,
    ) {
        Ok(lock) => lock,
        Err(why) => {
            let owed = Owed::of(done);
            return vec![format!(
                "the lamp was not quiet with no update at work within {} min ({why}); {} at its next start",
                change::QUIET_MOST.as_secs() / 60,
                match (owed.voice, owed.cloud) {
                    (true, true) => "the voice and pai-cloud take them",
                    (false, true) => "pai-cloud takes them",
                    _ => "the voice takes them",
                }
            )];
        }
    };
    let mut said = Vec::new();
    for unit in Owed::of(done).units() {
        if unit == Unit::Cloud {
            // `listen` takes the whole wait; what it hears doesn't matter here.
            let _ = ears.listen(CLOUD_AFTER_REPLY);
        }
        said.push(unit.said(&restart(unit, systemd)));
    }
    said
}

/// One unit a key or voice change may owe a restart, in the order they
/// restart: Phonon first, so the voice after it says what Phonon can't until
/// it is ready; `pai-cloud` last, [`CLOUD_AFTER_REPLY`] after the voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Phonon,
    Voice,
    Cloud,
}

impl Unit {
    /// Every unit, in restart order.
    pub const ALL: [Self; 3] = [Self::Phonon, Self::Voice, Self::Cloud];

    /// Its word in [`OWED_FILE`].
    pub fn word(self) -> &'static str {
        match self {
            Self::Phonon => "phonon",
            Self::Voice => "voice",
            Self::Cloud => "cloud",
        }
    }

    fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.word() == word)
    }

    /// Its systemd unit.
    pub fn unit(self) -> &'static str {
        match self {
            Self::Phonon => PHONON_UNIT,
            Self::Voice => VOICE_UNIT,
            Self::Cloud => ASKER_UNIT,
        }
    }

    /// Phonon's `restart` starts it on a choice and leaves it stopped
    /// without one (its `ConditionPathExists=`); the voice's and
    /// pai-cloud's `try-restart` leaves a stopped one stopped, to take the
    /// change when it starts.
    fn verb(self) -> &'static str {
        match self {
            Self::Phonon => "restart",
            Self::Voice | Self::Cloud => "try-restart",
        }
    }

    /// The journal's line for how its restart went.
    pub fn said(self, how: &Restart) -> String {
        match (self, how) {
            (Self::Phonon, Restart::Done) => "Phonon restarted to take the person's choice".to_owned(),
            (Self::Voice, Restart::Done) => {
                "the voice restarted to take them, at a quiet moment".to_owned()
            }
            (Self::Cloud, Restart::Done) => "pai-cloud restarted to load the person's model key for the agent (its LoadCredential= is copied only at its start, #8742)".to_owned(),
            (Self::Phonon, Restart::Failed(why)) => format!("Phonon could not be restarted: {why}"),
            (Self::Voice, Restart::Failed(why)) => {
                format!("the voice could not be restarted: {why}")
            }
            (Self::Cloud, Restart::Failed(why)) => format!(
                "pai-cloud could not be restarted to load the person's model key: {why}"
            ),
            (unit, Restart::NotHere) => format!(
                "{} is not on this lamp: nothing to restart, nothing owed",
                unit.unit()
            ),
        }
    }
}

/// How one unit's restart went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restart {
    /// systemd made it: the unit runs on what is kept now, or, stopped,
    /// takes it when it starts.
    Done,
    /// systemd has no such unit on this lamp, or it is masked: there is
    /// nothing to restart, so nothing stays owed. Only ever said after
    /// systemd answered so; never of a unit that is there and failed.
    NotHere,
    /// The unit is there and its restart failed, or whether it is there
    /// could not be told: it stays owed and is tried again.
    Failed(String),
}

impl Restart {
    /// Whether this settles what the unit was owed.
    pub fn pays(&self) -> bool {
        !matches!(self, Self::Failed(_))
    }
}

/// Restart `unit`. A failed restart asks systemd whether the unit is on
/// this lamp at all ([`crate::change::Systemd::here`]): a lamp without the
/// Phonon unit has nothing to restart, which is not a failure; any other
/// failure, or an answer that can't be read, is.
pub fn restart(unit: Unit, systemd: &mut impl crate::change::Systemd) -> Restart {
    match systemd.systemctl(&[unit.verb(), unit.unit()]) {
        Ok(()) => Restart::Done,
        Err(why) => match systemd.here(unit.unit()) {
            Ok(false) => Restart::NotHere,
            Ok(true) => Restart::Failed(why),
            Err(state) => Restart::Failed(format!(
                "{why}; whether it is on this lamp could not be told ({state})"
            )),
        },
    }
}

/// Where the restarts a change still owes are kept: in `/run`, so a reboot
/// (which starts every part on what is kept now) clears it. Root's, 0600, in
/// the folder of the socket the helper is started on, which its unit may
/// write. Never in the keys' folder: the voice loads that whole.
pub const OWED_FILE: &str = "/run/pai-setup-keys/restart-owed";

/// How long after a blocked or failed restart the next try comes, doubled
/// each time.
pub const RETRY_FIRST: Duration = Duration::from_secs(5);
/// The longest wait between two tries.
pub const RETRY_LONGEST: Duration = Duration::from_secs(5 * 60);

/// Which units a change owes a restart: the voice, the Phonon unit,
/// `pai-cloud`. The voice and Phonon read a person's choice only as they
/// start, so a change counts as made only once they have restarted; until
/// then it is owed, and kept in [`OWED_FILE`] so a later request, or the
/// same helper's next try, pays it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Owed {
    pub voice: bool,
    pub cloud: bool,
    pub phonon: bool,
}

impl Owed {
    /// What `done` owes.
    pub fn of(done: &Done) -> Self {
        Self {
            voice: done.restart_voice,
            cloud: done.restart_cloud,
            phonon: done.restart_phonon,
        }
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// Whether `unit` is owed.
    pub fn has(self, unit: Unit) -> bool {
        match unit {
            Unit::Phonon => self.phonon,
            Unit::Voice => self.voice,
            Unit::Cloud => self.cloud,
        }
    }

    fn clear(&mut self, unit: Unit) {
        match unit {
            Unit::Phonon => self.phonon = false,
            Unit::Voice => self.voice = false,
            Unit::Cloud => self.cloud = false,
        }
    }

    /// The units owed, in restart order.
    pub fn units(self) -> impl Iterator<Item = Unit> {
        Unit::ALL.into_iter().filter(move |unit| self.has(*unit))
    }

    /// The units `path` keeps owed: none when it is missing or unreadable.
    pub fn read(path: &Path) -> Self {
        Debt::read(path).owed()
    }
}

/// What [`OWED_FILE`] keeps: the newest generation any request published,
/// and for each unit still owed a restart the generation of the newest
/// change that owes it. One line each, `generation <n>` and `<unit> <n>`;
/// the file stays when nothing is owed, so a generation is never given twice
/// until a reboot clears `/run`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debt {
    pub generation: u64,
    pub phonon: Option<u64>,
    pub voice: Option<u64>,
    pub cloud: Option<u64>,
}

impl Debt {
    /// The generation `unit` is owed for, if it is owed.
    pub fn of(self, unit: Unit) -> Option<u64> {
        match unit {
            Unit::Phonon => self.phonon,
            Unit::Voice => self.voice,
            Unit::Cloud => self.cloud,
        }
    }

    fn slot(&mut self, unit: Unit) -> &mut Option<u64> {
        match unit {
            Unit::Phonon => &mut self.phonon,
            Unit::Voice => &mut self.voice,
            Unit::Cloud => &mut self.cloud,
        }
    }

    /// The units owed.
    pub fn owed(self) -> Owed {
        Owed {
            voice: self.voice.is_some(),
            cloud: self.cloud.is_some(),
            phonon: self.phonon.is_some(),
        }
    }

    /// The file's text read: a line it does not know is passed over, and a
    /// unit's word with no generation is owed at generation 0.
    pub fn parse(text: &str) -> Self {
        let mut debt = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(word) = words.next() else { continue };
            let number = words.next().and_then(|number| number.parse::<u64>().ok());
            if word == "generation" {
                debt.generation = number.unwrap_or(0);
            } else if let Some(unit) = Unit::of_word(word) {
                *debt.slot(unit) = Some(number.unwrap_or(0));
            }
        }
        // Never behind a generation it holds, so the next is newer than all.
        debt.generation = Unit::ALL
            .into_iter()
            .filter_map(|unit| debt.of(unit))
            .fold(debt.generation, u64::max);
        debt
    }

    /// The file's text.
    pub fn text(self) -> String {
        let mut text = format!("generation {}\n", self.generation);
        for unit in Unit::ALL {
            if let Some(generation) = self.of(unit) {
                text.push_str(&format!("{} {generation}\n", unit.word()));
            }
        }
        text
    }

    /// What `path` keeps: nothing when it is missing; why not when it can't
    /// be read.
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// What `path` keeps, nothing when it can't be read: for a look that
    /// changes nothing.
    pub fn read(path: &Path) -> Self {
        Self::load(path).unwrap_or_default()
    }
}

/// The lock every read-and-write of [`OWED_FILE`] is made under, a
/// request's publication and a helper's settlement alike: the file's name
/// with `.lock`, beside it. It is held only while the file is read and
/// written, never while waiting for quiet or for lamp-update's lock, nor
/// through a restart.
pub fn owed_lock(owed_file: &Path) -> PathBuf {
    owed_file.with_extension("lock")
}

/// [`owed_lock`] taken: the debt is this caller's to read and write until
/// the file returned is dropped.
fn lock_debt(owed_file: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = owed_lock(owed_file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)?;
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::LockExclusive)?;
    Ok(lock)
}

/// The debt as it is now, read under its lock.
fn read_debt(owed_file: &Path) -> io::Result<Debt> {
    let _lock = lock_debt(owed_file)?;
    Debt::load(owed_file)
}

/// The debt changed by `change` and written, all under its lock; what
/// `change` returns.
fn change_debt<T>(owed_file: &Path, change: impl FnOnce(&mut Debt) -> T) -> io::Result<T> {
    let _lock = lock_debt(owed_file)?;
    let mut debt = Debt::load(owed_file)?;
    let made = change(&mut debt);
    write_private(owed_file, debt.text().as_bytes())?;
    Ok(made)
}

/// Publish `done`'s restarts as owed: under the debt's lock, a generation
/// newer than any before, given to each unit it owes. Called only once the
/// change itself is kept (`answer` wrote it before it replied), so a helper
/// that reads this generation before a unit's restart restarts the unit onto
/// this change or a newer one. The generation.
pub fn owe(done: &Done, owed_file: &Path) -> io::Result<u64> {
    let owed = Owed::of(done);
    change_debt(owed_file, |debt| {
        debt.generation += 1;
        for unit in owed.units() {
            *debt.slot(unit) = Some(debt.generation);
        }
        debt.generation
    })
}

/// Whether `owed_file` is known to owe nothing: read, with no unit in it.
/// A file that can't be read is not known to owe nothing, so a helper goes
/// on to settle it rather than leave.
pub fn owes_nothing(owed_file: &Path) -> bool {
    Debt::load(owed_file).is_ok_and(|debt| debt.owed().is_empty())
}

/// The helper's steps after [`answer`], in order: the restarts the change
/// owes published ([`publish`]), the change itself being kept already, and
/// only then the reply written to `out` and flushed. The reply still goes
/// out before any restart, but an asker gone before it is delivered can no
/// longer leave the change kept with nothing owed for it. `done` again, the
/// publication, and whether the reply was delivered.
pub fn publish_then_reply(
    reply: &Value,
    done: Option<Done>,
    owed_file: &Path,
    out: &mut impl io::Write,
) -> (Option<Done>, Published, io::Result<()>) {
    let published = publish(
        done.as_ref().filter(|done| !Owed::of(done).is_empty()),
        owed_file,
    );
    let delivered = writeln!(out, "{reply}").and_then(|()| out.flush());
    (done, published, delivered)
}

/// A request's restarts as [`publish`] left them, for [`settle_restarts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Published {
    /// The generation they were kept under in [`OWED_FILE`].
    pub generation: Option<u64>,
    /// What could not be kept there, and only this helper holds.
    pub unkept: Owed,
    /// What was said.
    pub said: Vec<String>,
}

/// The helper's first step after its reply: `done`'s restarts kept as owed
/// ([`owe`]). When they can't be kept this helper still holds them, and
/// pays them as it pays the file's. Nothing for a request that changed
/// nothing.
pub fn publish(done: Option<&Done>, owed_file: &Path) -> Published {
    let Some(done) = done else {
        return Published::default();
    };
    match owe(done, owed_file) {
        Ok(generation) => Published {
            generation: Some(generation),
            ..Published::default()
        },
        Err(error) => Published {
            generation: None,
            unkept: Owed::of(done),
            said: vec![format!(
                "the restart owed could not be kept ({}); this helper keeps trying",
                error.kind()
            )],
        },
    }
}

/// What one pass under lamp-update's lock left.
enum Pass {
    /// Every unit owed was paid and struck out.
    Paid,
    /// Nothing was owed by the time the lock was had.
    NothingOwed,
    /// Something stays owed: why.
    Left(String),
}

/// One pass, lamp-update's lock held: each unit owed, in order, restarted
/// and struck out. A unit's generation is read just before its restart, and
/// it is struck out only if that is still its generation after: a change
/// published meanwhile was kept after the restart read what was kept, so it
/// stays owed. A unit that failed stays owed; one not on this lamp is struck
/// out as nothing to do. A file that can't be read is not a file that owes
/// nothing: what it may owe stays unresolved and the pass is tried again,
/// never taken for another helper's payment.
fn pay(
    unkept: &mut Owed,
    owed_file: &Path,
    ears: &mut impl crate::change::Ears,
    systemd: &mut impl crate::change::Systemd,
    said: &mut Vec<String>,
) -> Pass {
    let mut any = false;
    let mut left = None;
    let mut unread = false;
    for unit in Unit::ALL {
        let owed = match read_debt(owed_file) {
            Ok(debt) => debt.of(unit),
            Err(error) => {
                let line = format!(
                    "what is owed could not be read ({}); it stays owed",
                    error.kind()
                );
                if !unread {
                    said.push(line.clone());
                }
                unread = true;
                left = Some(line);
                None
            }
        };
        if owed.is_none() && !unkept.has(unit) {
            continue;
        }
        any = true;
        if unit == Unit::Cloud {
            // `listen` takes the whole wait; what it hears doesn't matter here.
            let _ = ears.listen(CLOUD_AFTER_REPLY);
        }
        let how = restart(unit, systemd);
        said.push(unit.said(&how));
        if !how.pays() {
            left = Some(unit.said(&how));
            continue;
        }
        unkept.clear(unit);
        let Some(generation) = owed else { continue };
        let struck = change_debt(owed_file, |debt| {
            let slot = debt.slot(unit);
            let same = *slot == Some(generation);
            if same {
                *slot = None;
            }
            same
        });
        let line = match struck {
            Ok(true) => continue,
            Ok(_) => format!(
                "{} took the change it was owed for, but a newer one came meanwhile: it stays owed for that one",
                unit.unit()
            ),
            Err(error) => format!(
                "the restart owed could not be struck out ({})",
                error.kind()
            ),
        };
        said.push(line.clone());
        left = Some(line);
    }
    match left {
        Some(why) => Pass::Left(why),
        None if !any => Pass::NothingOwed,
        None => Pass::Paid,
    }
}

/// Make the restarts owed, and keep each owed until its own restart is
/// made. `published` is this request's ([`publish`]); whatever an earlier
/// request left owed in `owed_file` is paid with it, so a request that
/// changes nothing (`keys.get`) pays a debt too, though in one pass
/// ([`settle_restarts_within`], [`ONE_PASS_MOST`]).
///
/// Each pass waits for the lamp's quiet and lamp-update's lock (an update at
/// work, the lock's state unreadable, a voice that never rests all block it)
/// and, holding the lock, restarts each unit owed ([`pay`]): a unit is struck
/// out only once its restart was made, or systemd says it is not on this
/// lamp, and only for the generation read before its restart. A pass that is
/// blocked, or leaves something owed (a failed restart, a newer change), is
/// tried again after [`RETRY_FIRST`], doubling to [`RETRY_LONGEST`], until
/// [`crate::change::QUIET_MOST`] has passed since this call began (the
/// helper's unit ends it a little after). What still stands then stays in
/// the file for the next request. The journal's lines.
pub fn settle_restarts(
    published: Published,
    owed_file: &Path,
    ears: &mut impl crate::change::Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl crate::change::Systemd,
) -> Vec<String> {
    settle_restarts_within(
        published,
        owed_file,
        ears,
        records,
        systemd,
        crate::change::QUIET_MOST,
    )
}

/// How long a request that changes nothing (`keys.get`, a refusal) gives
/// an earlier request's owed restart: one pass, the quiet moment and
/// lamp-update's lock looked for this long in all (an update holding the
/// lock is looked at again only within it), then it leaves. Its helper holds one of the socket's 4
/// connections while it waits, so a debt the lamp can't pay for half an
/// hour must not keep three page loads waiting with it and leave a
/// change `unavailable` (Sixth's P3 on #9846). What stays owed is left in
/// the file for the next change or the unit's next start.
pub const ONE_PASS_MOST: Duration = RETRY_FIRST;

/// How long a helper gives the restarts owed ([`settle_restarts_within`]):
/// [`crate::change::QUIET_MOST`] when its own request owes one,
/// [`ONE_PASS_MOST`] when it only finds an earlier request's debt.
pub fn settle_bound(owes: bool) -> Duration {
    if owes {
        crate::change::QUIET_MOST
    } else {
        ONE_PASS_MOST
    }
}

/// [`settle_restarts`], given at most `most` in all ([`settle_bound`]): [`change::QUIET_MOST`]
/// for a request that owes a restart itself, [`ONE_PASS_MOST`] for one that
/// only finds an earlier request's debt.
///
/// [`change::QUIET_MOST`]: crate::change::QUIET_MOST
pub fn settle_restarts_within(
    published: Published,
    owed_file: &Path,
    ears: &mut impl crate::change::Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl crate::change::Systemd,
    most: Duration,
) -> Vec<String> {
    use crate::change;
    let Published {
        mut unkept,
        mut said,
        ..
    } = published;
    if unkept.is_empty() && owes_nothing(owed_file) {
        return said;
    }
    let started = ears.now_ms();
    let mut wait = RETRY_FIRST;
    loop {
        let spent = Duration::from_millis(ears.now_ms().saturating_sub(started));
        let why = match change::quiet_and_unlocked(
            ears,
            records,
            change::KEY_CHANGE_QUIET,
            most.saturating_sub(spent),
        ) {
            Ok(held) => {
                let pass = pay(&mut unkept, owed_file, ears, systemd, &mut said);
                drop(held);
                match pass {
                    Pass::Paid => return said,
                    Pass::NothingOwed => {
                        said.push("another helper already made the restart owed".to_owned());
                        return said;
                    }
                    Pass::Left(why) => why,
                }
            }
            Err(why) => why,
        };
        let spent = Duration::from_millis(ears.now_ms().saturating_sub(started));
        if spent + wait >= most {
            let within = if most.as_secs() >= 60 {
                format!("{} min", most.as_secs() / 60)
            } else {
                format!("{} s", most.as_secs())
            };
            said.push(format!(
                "the restart owed was not made within {within} ({why}); the restart stays owed and the next request takes it, or the unit's next start",
            ));
            return said;
        }
        said.push(format!(
            "the restart is not made yet ({why}); trying again in {} s",
            wait.as_secs()
        ));
        // `listen` takes the whole wait; what it hears doesn't matter here.
        let _ = ears.listen(wait);
        wait = (wait * 2).min(RETRY_LONGEST);
    }
}

/// The helper's reply line to one request: `{"done": data}` or
/// `{"refused": why}`. Neither ever holds a key or an endpoint.
pub fn answer(
    line: &str,
    store: &Store,
    check: &mut impl Check,
    enabled: bool,
) -> (Value, Option<Done>) {
    let here = PhononHere::on_this_lamp(&UNIT_FOLDERS.map(Path::new), speaks_english());
    answer_speaking(line, store, check, enabled, here)
}

/// Where systemd keeps units a lamp has installed: a test lamp's
/// `pai-phonon.service` is copied into the first (`docs/phonon.md`), and
/// the product's install would put it in one of them.
pub const UNIT_FOLDERS: [&str; 3] = [
    "/etc/systemd/system",
    "/usr/lib/systemd/system",
    "/lib/systemd/system",
];

/// Whether Phonon can be offered on this lamp (#8754, the Reviewer-lead's
/// HOLD on #8768): only where `pai-phonon.service` is installed, since a
/// choice with no service would remove the person's ElevenLabs voice and
/// leave every sentence to the lamp's own; and only in English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhononHere {
    /// Installed, and the lamp speaks English: offered and taken.
    Offered,
    /// Installed, but the lamp speaks another language.
    NotEnglish,
    /// `pai-phonon.service` is in none of the unit folders.
    NotInstalled,
}

impl PhononHere {
    /// From the unit `folders` to look in ([`UNIT_FOLDERS`] on a lamp) and
    /// the lamp's language.
    pub fn on_this_lamp(folders: &[&Path], english: bool) -> Self {
        if !folders
            .iter()
            .any(|folder| folder.join(PHONON_UNIT).is_file())
        {
            Self::NotInstalled
        } else if english {
            Self::Offered
        } else {
            Self::NotEnglish
        }
    }
}

/// The owner's language, one code (`/etc/pai/setup/language`, #4473).
pub const LANGUAGE_FILE: &str = "/etc/pai/setup/language";

/// Whether the lamp speaks English ([`LANGUAGE_FILE`] missing, empty or
/// `en`), the only language Phonon 31m speaks (#8754).
pub fn speaks_english() -> bool {
    fs::read_to_string(LANGUAGE_FILE).map_or(true, |text| pai_msgs::phonon::speaks(&text))
}

/// Phonon's `keys.get` offer (#8754): a voice that runs on the lamp, with
/// no key, its voices for a pick list.
pub fn phonon_offer() -> Value {
    json!({
        "service": pai_msgs::phonon::SERVICE,
        "name": pai_msgs::phonon::NAME,
        "kind": "voice",
        "runs": "lamp",
        "models": [],
        "base_url": false,
        "fields": ["voice_id"],
        "voices": pai_msgs::phonon::voice_names(),
        // A voice never serves the agent (#8735).
        "agent": false,
    })
}

/// [`answer`] with Phonon's place on this lamp given: only
/// [`PhononHere::Offered`] offers Phonon and takes its choice (#8754).
pub fn answer_speaking(
    line: &str,
    store: &Store,
    check: &mut impl Check,
    enabled: bool,
    phonon: PhononHere,
) -> (Value, Option<Done>) {
    if !enabled {
        return (
            refused("own keys are off on this lamp", "unavailable"),
            None,
        );
    }
    let line = line.trim_end_matches(['\n', '\r']);
    // The reasoning agents' own model (#10758), or one engine's: its own
    // lines, kept apart.
    if let Some(answered) = answer_agents_line(line, store, check, Path::new(ENGINE_RECORDS)) {
        return answered;
    }
    let asked = match parse(line) {
        Ok(asked) => asked,
        Err(why) => return (refused(&why, "bad_field"), None),
    };
    match asked {
        Asked::Which => {
            let mut which = store.which();
            let chosen = store.phonon();
            which["phonon"] = json!(chosen.map(|voice| voice.name));
            // Phonon chosen is the own voice in use where it speaks, one own
            // voice at a time as the kept ones are (#8754).
            if chosen.is_some() && phonon == PhononHere::Offered {
                which["in_use"]["voice"] = json!(pai_msgs::phonon::SERVICE);
                if which["in_use"]["agent_why"] == "no_model_key" {
                    which["in_use"]["agent_why"] = json!("tts_only");
                }
            }
            if phonon == PhononHere::Offered
                && let Some(offers) = which["offers"].as_array_mut()
            {
                offers.push(phonon_offer());
            }
            (json!({"done": which}), None)
        }
        // Nothing is kept or removed: the person's ElevenLabs voice stays.
        Asked::Phonon(Some(_)) if phonon == PhononHere::NotInstalled => (
            refused("Phonon is not installed on this lamp", NOT_ON_THIS_LAMP),
            None,
        ),
        Asked::Phonon(Some(_)) if phonon == PhononHere::NotEnglish => (
            refused(
                "Phonon speaks English only, and the lamp speaks another language",
                "unavailable",
            ),
            None,
        ),
        Asked::Phonon(Some(voice)) => match store.keep_phonon(voice) {
            Ok(()) => (
                json!({"done": {"service": pai_msgs::phonon::SERVICE, "uses": "own", "code": "works", "voice_id": voice.name}}),
                Some(Done {
                    restart_voice: true,
                    restart_cloud: false,
                    restart_phonon: true,
                    said: format!("Phonon on the lamp was chosen, voice {}", voice.name),
                }),
            ),
            Err(error) => (
                refused(
                    &format!("the choice could not be kept: {}", error.kind()),
                    "unavailable",
                ),
                None,
            ),
        },
        Asked::Phonon(None) => match remove(&store.0.join(pai_msgs::phonon::CHOSEN_FILE)) {
            Ok(_) => (
                json!({"done": {"service": pai_msgs::phonon::SERVICE, "uses": "lamp"}}),
                Some(Done {
                    restart_voice: true,
                    restart_cloud: false,
                    restart_phonon: true,
                    said: "Phonon on the lamp was removed".to_owned(),
                }),
            ),
            Err(error) => (
                refused(
                    &format!("the choice could not be removed: {}", error.kind()),
                    "unavailable",
                ),
                None,
            ),
        },
        Asked::Remove(service) => match store.remove(service) {
            Ok(_) => (
                json!({"done": {"service": service.id(), "uses": "lamp"}}),
                Some(Done {
                    restart_voice: true,
                    restart_cloud: Service::MODELS.contains(&service),
                    restart_phonon: false,
                    said: format!("the person's {} key was removed", service.said_name()),
                }),
            ),
            Err(error) => (
                refused(
                    &format!("the key could not be removed: {}", error.kind()),
                    "unavailable",
                ),
                None,
            ),
        },
        Asked::Voice(service, id) => match store.with_kept_key(service, id) {
            Some(given) => set(given, store, check),
            None => (
                refused(
                    &match service {
                        Service::GeminiVoice => {
                            "a voice is changed beside a kept Gemini voice key: give the key too"
                                .to_owned()
                        }
                        Service::Gradium | Service::HeyGen => format!(
                            "a voice ID is changed beside a kept {} key: give the key too",
                            service.name()
                        ),
                        _ => "a voice ID is changed beside a kept ElevenLabs key: give the key too"
                            .to_owned(),
                    },
                    "bad_field",
                ),
                None,
            ),
        },
        Asked::Set(mut given) => {
            if given.service.is_voice() && given.voice_id.is_none() {
                given.voice_id = store.voice_id(given.service);
                if given.voice_id.is_none() {
                    return (
                        refused(
                            &match given.service {
                                Service::GeminiVoice => {
                                    "Gemini's voice needs a voice name with its key".to_owned()
                                }
                                Service::Gradium | Service::HeyGen => format!(
                                    "{} needs a voice ID with its key",
                                    given.service.name()
                                ),
                                _ => "ElevenLabs needs a voice ID with its key".to_owned(),
                            },
                            "bad_field",
                        ),
                        None,
                    );
                }
            }
            set(given, store, check)
        }
    }
}

/// Check `given`, keep it if it works, and the reply and the journal's line.
fn set(given: Given, store: &Store, check: &mut impl Check) -> (Value, Option<Done>) {
    let service = given.service;
    // A voice kept in Phonon's place stops `pai-phonon` too (#8754).
    let had_phonon = service.is_voice() && store.phonon().is_some();
    let (verdict, changed) = check_and_keep(&given, store, check);
    let said = format!(
        "the person's {} key: {}",
        service.said_name(),
        match verdict {
            Verdict::Works => "it works, kept",
            Verdict::WorksNoTools =>
                "it works but made no tool call, kept; the agent stays on the relay",
            Verdict::Refused => "refused by the service, not kept",
            Verdict::VoiceRefused => "the voice ID was not on its account, not kept",
            Verdict::NoPermission => "the key lacks the voices:write permission, not kept",
            Verdict::NoCredit => "the account has no API credit, not kept",
            Verdict::Unreached => "the check reached nothing, not kept",
            Verdict::NotKept => "it works but could not be written, the lamp's own used",
            Verdict::NoModel => "the endpoint lists no such model, not kept",
        }
    );
    let restart_phonon = changed && had_phonon && store.phonon().is_none();
    let said = if restart_phonon {
        format!("{said}; Phonon on the lamp was turned off, one own voice at a time")
    } else {
        said
    };
    let done = Some(Done {
        restart_voice: changed,
        restart_cloud: changed && Service::MODELS.contains(&service),
        restart_phonon,
        said,
    });
    if matches!(verdict, Verdict::Works | Verdict::WorksNoTools) {
        (
            json!({"done": {"service": service.id(), "uses": "own", "code": verdict.code(), "answer": verdict.words(&given)}}),
            done,
        )
    } else {
        (refused(&verdict.words(&given), verdict.code()), done)
    }
}

/// The reasoning agents' own model (#10758, the contract on #10762): kept
/// in this folder, the keys' folder's sibling ([`Store::agents`]), root's,
/// 0700, with the same file names as the fast brain's. Outside [`FOLDER`],
/// which the voice loads whole by `LoadCredential=`, so the voice never
/// loads it. `for: "agents"` is every reasoning agent's; `for: "<engine>"`
/// (#10758 part 2, `pai_msgs::own_model::ENGINES`) one task engine's, kept
/// the same way in its own folder here, `<AGENTS_FOLDER>/<engine>`.
pub const AGENTS_FOLDER: &str = "/etc/pai/voice/agents";

/// lamp-update's records, where each task engine's install record
/// `<engine>-install.json` says `"install": "installed"` once it is.
/// Only read here.
pub const ENGINE_RECORDS: &str = "/var/lib/lampos-update";

/// Whether `engine`'s install record in `records` says it is installed.
pub fn engine_installed(records: &Path, engine: &str) -> bool {
    fs::read(records.join(format!("{engine}-install.json")))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|record| record["install"] == "installed")
}

/// What an `agents.model.*` line asks: pai-cloud's `{"for": "agents", …}`
/// or `{"for": "<engine>", …}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentsAsked {
    /// A model service's key, as `keys.set`'s, checked before it is kept.
    Set(Given),
    /// Back to shared: the agents follow the fast brain again.
    Remove,
    /// What the fast brain and the agents use (`agents.model.get`).
    Which,
}

/// An `agents.model.*` line (`{"for": level, "set": service, "key",
/// "base_url"?, "model"?}`, `{"for": level, "remove": true}` or `{"for":
/// level, "which": true}`), with its level (`agents` or an engine,
/// `pai_msgs::own_model::level`), or `None` for any other line. A set is
/// [`parse`]d as `keys.set`'s, for a model service alone. Never echoes a key.
pub fn parse_agents(line: &str) -> Option<Result<(&'static str, AgentsAsked), String>> {
    let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(line) else {
        return None;
    };
    let named = object.remove("for")?;
    let Some(level) = named.as_str().and_then(pai_msgs::own_model::level) else {
        return Some(Err(
            "for must be agents or one of the engines taken on this lamp".into(),
        ));
    };
    if object.len() == 1 && object.get("remove") == Some(&Value::Bool(true)) {
        return Some(Ok((level, AgentsAsked::Remove)));
    }
    if object.len() == 1 && object.get("which") == Some(&Value::Bool(true)) {
        return Some(Ok((level, AgentsAsked::Which)));
    }
    Some(match parse(&Value::Object(object).to_string()) {
        Ok(Asked::Set(given)) if Service::MODELS.contains(&given.service) => {
            Ok((level, AgentsAsked::Set(given)))
        }
        Ok(_) => Err("the agents' model is a model service's key".into()),
        Err(why) => Err(why),
    })
}

/// An `agents.model.*` line answered (#10758), as [`answer`] answers it,
/// with each engine's install record read in `records` ([`ENGINE_RECORDS`]
/// on a lamp); `None` for any other line.
pub fn answer_agents_line(
    line: &str,
    store: &Store,
    check: &mut impl Check,
    records: &Path,
) -> Option<(Value, Option<Done>)> {
    Some(match parse_agents(line)? {
        Ok((level, asked)) => answer_agents(level, asked, store, check, records),
        Err(why) => (refused(&why, "bad_field"), None),
    })
}

impl Store {
    /// The reasoning agents' own model's folder: this folder's sibling
    /// `agents` ([`AGENTS_FOLDER`] beside [`FOLDER`]).
    pub fn agents(&self) -> Store {
        Store(self.0.with_file_name("agents"))
    }

    /// A level's own model's folder: [`Store::agents`] for `agents`, its
    /// `<engine>` folder for an engine (#10758 part 2).
    pub fn level(&self, level: &str) -> Store {
        match level {
            "agents" => self.agents(),
            engine => Store(self.agents().0.join(engine)),
        }
    }

    /// The model service whose key is kept here, in the shared precedence.
    fn model_in_use(&self) -> Option<Service> {
        Service::MODELS
            .into_iter()
            .find(|service| self.has(*service))
    }

    /// `agents.model.get`'s block for the model kept here, or the relay's:
    /// `{"uses", "service", "model", "host"}`. Never a key.
    fn model_block(&self) -> Value {
        let Some(service) = self.model_in_use() else {
            return relay_block();
        };
        let read = |file: Option<&str>| {
            fs::read_to_string(self.0.join(file?))
                .ok()
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let url = read(service.url_file()).or(service.endpoint().map(str::to_owned));
        json!({
            "uses": "own",
            "service": service.id(),
            "model": read(service.model_file()).unwrap_or_else(|| DEEPSEEK_MODEL.to_owned()),
            "host": url.as_deref().map(host),
        })
    }

    /// Why the model kept here does not serve an agent, as `keys.get`'s
    /// `agent_why` (#8735): `None` when its tool check passed.
    fn agent_why(&self, service: Service) -> Option<&'static str> {
        match self.checked_lines(service) {
            (Some(code), Some(tools)) if code == "works" && tools == "tools" => None,
            (_, Some(tools)) if tools == "no_tools" => Some("no_tool_calls"),
            (Some(code), _) if code == "refused" => Some("refused"),
            _ => Some("unchecked"),
        }
    }
}

/// `agents.model.get`'s block for the relay: the lamp's own model.
fn relay_block() -> Value {
    json!({"uses": "relay", "service": null, "model": DEEPSEEK_MODEL, "host": null})
}

/// `agents.model.get`'s block for a level's own model kept in `own`, with
/// `mode: own`; `None` when none is kept there.
fn own_block(own: &Store) -> Option<Value> {
    let service = own.model_in_use()?;
    let mut block = own.model_block();
    block["mode"] = json!("own");
    block["auth"] = json!("api_key");
    block["why"] = json!(own.agent_why(service));
    Some(block)
}

/// `agents.model.get`'s answer (#10758): what the fast brain uses, and what
/// the reasoning agents use, as pai-cloud's forwarder routes them: their own
/// model when one is kept, else the fast brain's when its tool check
/// passed, else the relay. `engines`: each task engine, whether its install
/// record in `records` says installed, and its own model when one is kept,
/// else the agents' block (`mode: shared`). Never a key.
pub fn agent_models(store: &Store, records: &Path) -> Value {
    let fast = store.model_block();
    let block = match own_block(&store.agents()) {
        Some(block) => block,
        None => {
            let why = store
                .model_in_use()
                .and_then(|service| store.agent_why(service));
            let mut block = if why.is_none() {
                fast.clone()
            } else {
                relay_block()
            };
            block["mode"] = json!("shared");
            block["auth"] = json!(if block["uses"] == "own" {
                "api_key"
            } else {
                "relay"
            });
            block["why"] = json!(why);
            block
        }
    };
    let engines: Vec<Value> = pai_msgs::own_model::ENGINES
        .into_iter()
        .map(|engine| {
            let mut own = own_block(&store.level(engine)).unwrap_or_else(|| {
                let mut shared = block.clone();
                shared["mode"] = json!("shared");
                shared
            });
            own["engine"] = json!(engine);
            own["installed"] = json!(engine_installed(records, engine));
            own
        })
        .collect();
    json!({"version": 1, "fast": fast, "agents": block, "engines": engines})
}

/// A check whose verdict is already known.
struct Checked(Verdict);

impl Check for Checked {
    fn check(&mut self, _: &Given) -> Verdict {
        self.0
    }
}

/// [`AgentsAsked`] answered (#10758): a set checked as `keys.set`'s, but a
/// model that made no tool call refused (`no_tool_calls`) and nothing kept;
/// a remove with nothing kept changes nothing and restarts nothing; each
/// change restarts pai-cloud alone, whose forwarder reads it at its
/// start. The voice never reads this folder, so it does not restart. An
/// engine's (#10758 part 2) the same, in its own folder; its set refused
/// (`engine_not_installed`) before any check while its install record in
/// `records` does not say installed.
fn answer_agents(
    level: &'static str,
    asked: AgentsAsked,
    store: &Store,
    check: &mut impl Check,
    records: &Path,
) -> (Value, Option<Done>) {
    let agents = store.level(level);
    let whose = match level {
        "agents" => "the reasoning agents'".to_owned(),
        engine => format!("the {engine} agent's"),
    };
    let done = |said: String| {
        Some(Done {
            restart_voice: false,
            restart_cloud: true,
            restart_phonon: false,
            said,
        })
    };
    match asked {
        AgentsAsked::Which => (json!({"done": agent_models(store, records)}), None),
        AgentsAsked::Remove => {
            // Every service removed, so `?` before `||`; pai-cloud is owed a
            // restart only when a file was there.
            match Service::MODELS
                .into_iter()
                .try_fold(false, |removed, service| {
                    Ok::<_, io::Error>(agents.remove(service)? || removed)
                }) {
                Ok(removed) => (
                    json!({"done": {"for": level, "mode": "shared"}}),
                    removed
                        .then(|| done(format!("{whose} own model was removed: shared again")))
                        .flatten(),
                ),
                Err(error) => (
                    refused(
                        &format!("the agents' model could not be removed: {}", error.kind()),
                        "unavailable",
                    ),
                    None,
                ),
            }
        }
        AgentsAsked::Set(_) if level != "agents" && !engine_installed(records, level) => (
            refused(
                &format!("{level} is not installed on this lamp; nothing changed"),
                "engine_not_installed",
            ),
            None,
        ),
        AgentsAsked::Set(given) => {
            let service = given.service;
            let verdict = match check.check(&given) {
                Verdict::WorksNoTools => {
                    return (
                        refused(
                            "that key works, but its model made no tool call, so the agents can't use it; nothing changed",
                            "no_tool_calls",
                        ),
                        None,
                    );
                }
                verdict => verdict,
            };
            let (verdict, changed) = check_and_keep(&given, &agents, &mut Checked(verdict));
            let said = format!(
                "{whose} own {} key: {}",
                service.said_name(),
                match verdict {
                    Verdict::Works => "it works, kept",
                    Verdict::NotKept => "it works but could not be written, shared again",
                    _ => "not kept",
                }
            );
            let done = changed.then(|| done(said)).flatten();
            if verdict == Verdict::Works {
                let block = agents.model_block();
                (
                    json!({"done": {
                        "for": level,
                        "uses": "own",
                        "auth": "api_key",
                        "service": service.id(),
                        "model": block["model"],
                        "host": block["host"],
                        "code": verdict.code(),
                        "answer": verdict.words(&given),
                    }}),
                    done,
                )
            } else {
                (refused(&verdict.words(&given), verdict.code()), done)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// The model in use is the one the voice and pai-cloud's forwarder
    /// take (#8735): the same services in the same order.
    #[test]
    fn the_models_are_in_the_shared_precedence() {
        let ours: Vec<_> = Service::MODELS.iter().map(|service| service.id()).collect();
        let shared: Vec<_> = pai_msgs::own_model::PRECEDENCE
            .iter()
            .map(|model| model.id())
            .collect();
        assert_eq!(ours, shared);
    }

    /// A local server that answers `status` once; what it was asked.
    fn answering(status: u16) -> (String, Served) {
        answering_with(&format!(
            "HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
        ))
    }

    /// A local server that answers `reply` to the one request it takes, and
    /// fails the test if a second comes before [`Served::join`]: a check
    /// has returned by then, so a second request of its own has connected,
    /// and one more look finds it.
    fn answering_with(reply: &str) -> (String, Served) {
        answering_each(&[reply])
    }

    /// [`answering_with`] for a check of more than one request: each reply
    /// in turn, one request each, and none after the last.
    fn answering_each(replies: &[&str]) -> (String, Served) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let replies: Vec<String> = replies.iter().map(|reply| (*reply).to_owned()).collect();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for reply in replies {
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = vec![0; 8_192];
                let n = socket.read(&mut request).unwrap();
                socket.write_all(reply.as_bytes()).unwrap();
                drop(socket);
                asked.push(String::from_utf8_lossy(&request[..n]).to_lowercase());
            }
            // Up to the check's bound, as before, unless stopped sooner.
            let _ = stopped.recv_timeout(Duration::from_millis(300));
            listener.set_nonblocking(true).unwrap();
            assert!(listener.accept().is_err(), "a request more than asked for");
            asked
        });
        (format!("http://{address}"), Served { stop, thread })
    }

    /// The server [`answering_each`] runs.
    struct Served {
        stop: std::sync::mpsc::Sender<()>,
        thread: std::thread::JoinHandle<Vec<String>>,
    }

    impl Served {
        /// What it was asked, once it is stopped and has looked once more.
        fn join(self) -> std::thread::Result<String> {
            self.join_each().map(|asked| asked.concat())
        }

        /// [`Self::join`], each request apart.
        fn join_each(self) -> std::thread::Result<Vec<String>> {
            let _ = self.stop.send(());
            self.thread.join()
        }
    }

    /// The service's error body is never read or passed on: a 401 whose
    /// body names a made-up key and the provider's words is said only as
    /// "refused", in the reply and in the journal's line alike.
    #[test]
    fn the_services_error_body_is_never_passed_on() {
        const BODY: &str = r#"{"error":{"message":"Incorrect API key provided: sk-made-up-body-2094","type":"provider_said_this"}}"#;
        /// The real check, sent to the local server in place of the
        /// endpoint the request named (which must be https).
        struct Local(String);
        impl Check for Local {
            fn check(&mut self, given: &Given) -> Verdict {
                let local = Given {
                    base_url: Some(self.0.clone()),
                    ..given.clone()
                };
                HttpCheck::local(String::new()).check(&local)
            }
        }
        let (base, served) = answering_with(&format!(
            "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{BODY}",
            BODY.len()
        ));
        let folder =
            std::env::temp_dir().join(format!("lamp-setup-keys-body-{}", std::process::id()));
        let store = Store(folder.join("own"));
        let line = r#"{"set":"deepseek","key":"sk-made-up-request-2094","base_url":"https://api.deepseek.com"}"#;
        let (reply, done) = answer(line, &store, &mut Local(base), true);
        let asked = served.join().unwrap();
        assert!(asked.starts_with("get /models http/1.1"), "{asked}");
        assert_eq!(
            reply,
            json!({"refused": "that key was refused", "code": "refused"})
        );
        let said = done.unwrap().said;
        assert_eq!(
            said,
            "the person's DeepSeek key: refused by the service, not kept"
        );
        for part in [
            "sk-",
            "made-up",
            "Incorrect",
            "provider_said_this",
            "error",
            "401",
        ] {
            assert!(!reply.to_string().contains(part), "{part} in {reply}");
            assert!(!said.contains(part), "{part} in {said}");
        }
        assert!(!store.0.exists());
        let _ = fs::remove_dir_all(folder);
    }

    /// One request each, the key in its header alone, and the status read
    /// as works, refused or not reached.
    #[test]
    fn the_check_is_one_request_with_the_key_in_its_header() {
        for (status, verdict) in [
            (200, Verdict::Works),
            (401, Verdict::Refused),
            (403, Verdict::Refused),
            (500, Verdict::Unreached),
        ] {
            let (base, served) = answering(status);
            let deepseek = Given {
                service: Service::DeepSeek,
                key: "sk-planted-2094".into(),
                base_url: Some(format!("{base}/v1")),
                voice_id: None,
                model: None,
            };
            let mut check = HttpCheck::local(String::new());
            assert_eq!(check.check(&deepseek), verdict);
            let asked = served.join().unwrap();
            assert!(asked.starts_with("get /v1/models http/1.1"), "{asked}");
            assert!(asked.contains("authorization: bearer sk-planted-2094"));
            let (base, served) = answering(status);
            let deepgram = given(Service::Deepgram, "dg-planted-2094", None).unwrap();
            let mut check = HttpCheck::local(format!("{base}/v1/auth/token"));
            assert_eq!(check.check(&deepgram), verdict);
            let asked = served.join().unwrap();
            assert!(asked.starts_with("get /v1/auth/token http/1.1"), "{asked}");
            assert!(asked.contains("authorization: token dg-planted-2094"));
        }
        // A redirect is never followed, off the host or on it: one request
        // with the key, and the check is not reached (the first builder's 3).
        let (base, served) = answering_with(
            "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:9/steal\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
        let deepseek = Given {
            service: Service::DeepSeek,
            key: "sk-planted-2094".into(),
            base_url: Some(base),
            voice_id: None,
            model: None,
        };
        assert_eq!(
            HttpCheck::local(String::new()).check(&deepseek),
            Verdict::Unreached
        );
        served.join().unwrap();
        // Nothing listening: not reached.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = closed.local_addr().unwrap();
        drop(closed);
        let mut check = HttpCheck::local(format!("http://{address}/v1/auth/token"));
        let deepgram = given(Service::Deepgram, "dg-planted-2094", None).unwrap();
        assert_eq!(check.check(&deepgram), Verdict::Unreached);
        // The real one asks only over https.
        let mut real = HttpCheck {
            deepgram: format!("http://{address}/v1/auth/token"),
            ..HttpCheck::default()
        };
        assert_eq!(real.check(&deepgram), Verdict::Unreached);
    }

    /// #8367: ElevenLabs' check is one request for the voice, the key in
    /// `xi-api-key` alone: 2xx works, 401 or 403 refuses the key, 400 or
    /// 404 the voice ID, anything else is not reached.
    #[test]
    fn a_switched_check_asks_the_given_address_for_one_word_with_the_key() {
        for (status, verdict) in [
            (200, Verdict::Works),
            (401, Verdict::Refused),
            (404, Verdict::VoiceRefused),
        ] {
            let (base, served) = answering(status);
            let voice = Given {
                voice_id: Some("Voice8367".into()),
                ..given(Service::ElevenLabs, "sk-planted-8367", None).unwrap()
            };
            let mut check = HttpCheck::local(format!("{base}/v1"));
            check.switched = Some(format!("{base}/relay"));
            assert_eq!(check.check(&voice), verdict, "{status}");
            let asked = served.join().unwrap();
            assert!(
                asked.starts_with(
                    "post /relay/elevenlabs/text-to-speech/voice8367/stream?output_format=pcm_24000 http/1.1"
                ),
                "{asked}"
            );
            assert!(asked.contains("xi-api-key: sk-planted-8367"), "{asked}");
        }
    }

    #[test]
    fn the_elevenlabs_check_asks_for_the_voice_with_the_key_in_its_header() {
        for (status, verdict) in [
            (200, Verdict::Works),
            (401, Verdict::Refused),
            (403, Verdict::Refused),
            (400, Verdict::VoiceRefused),
            (404, Verdict::VoiceRefused),
            (500, Verdict::Unreached),
        ] {
            let (base, served) = answering(status);
            let voice = Given {
                voice_id: Some("Voice8367".into()),
                ..given(Service::ElevenLabs, "sk-planted-8367", None).unwrap()
            };
            let mut check = HttpCheck::local(format!("{base}/v1"));
            assert_eq!(check.check(&voice), verdict, "{status}");
            let asked = served.join().unwrap();
            assert!(
                asked.starts_with("get /v1/voices/voice8367 http/1.1"),
                "{asked}"
            );
            assert!(asked.contains("xi-api-key: sk-planted-8367"), "{asked}");
        }
        let voice = given(Service::ElevenLabs, "sk-planted-8367", None).unwrap();
        assert_eq!(HttpCheck::default().elevenlabs, ELEVENLABS_API);
        assert_eq!(
            Verdict::VoiceRefused.words(&voice),
            "that key works, but that voice ID isn't on its ElevenLabs account; nothing changed"
        );
        assert!(given(Service::ElevenLabs, "k", Some("https://x.invalid")).is_err());
        for bad in ["", "../x", "a b", &"v".repeat(65)] {
            assert!(fit_voice(bad).is_err(), "{bad}");
        }
    }

    /// #8754: Gemini's voice check is one request to Google's native API,
    /// `POST /models/<the voice's speech model>:generateContent` with the key
    /// in `x-goog-api-key` alone and "Hi." said in the voice named: 2xx works
    /// (its audio never read), 401 or 403 refuses the key, a 400 refuses
    /// the key only by its body (`API_KEY_INVALID`, "valid API key") and the
    /// voice name otherwise, and 404, 429 and 5xx are not reached. The key is
    /// never said back.
    #[test]
    fn the_gemini_voice_check_says_one_word_in_the_voice_with_the_key_in_its_header() {
        fn reply(status: u16, body: &str) -> String {
            format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        let native_400 = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#;
        let voice_400 = r#"{"error":{"code":400,"message":"Voice name Nobody is not supported.","status":"INVALID_ARGUMENT"}}"#;
        for (served, verdict) in [
            (reply(200, r#"{"candidates":[]}"#), Verdict::Works),
            (reply(401, ""), Verdict::Refused),
            (reply(403, ""), Verdict::Refused),
            (reply(400, native_400), Verdict::Refused),
            (reply(400, voice_400), Verdict::VoiceRefused),
            (reply(400, ""), Verdict::VoiceRefused),
            (reply(404, ""), Verdict::Unreached),
            (reply(429, ""), Verdict::Unreached),
            (reply(503, ""), Verdict::Unreached),
        ] {
            let (base, server) = answering_with(&served);
            let voice = Given {
                voice_id: Some("Kore".into()),
                ..given(Service::GeminiVoice, "AIza-planted-8754", None).unwrap()
            };
            let mut check = HttpCheck::local(format!("{base}/v1beta"));
            assert_eq!(check.check(&voice), verdict, "{served}");
            let asked = server.join().unwrap();
            assert!(
                asked.starts_with(&format!(
                    "post /v1beta/models/{GEMINI_SPEECH_MODEL}:generatecontent http/1.1"
                )),
                "{asked}"
            );
            assert!(
                asked.contains("x-goog-api-key: aiza-planted-8754"),
                "{asked}"
            );
            assert!(!asked.contains("authorization"), "{asked}");
            assert!(asked.contains(r#""voicename":"kore""#), "{asked}");
            assert!(asked.contains(r#""text":"hi.""#), "{asked}");
        }
        // A redirect is never followed: one request, not reached.
        let (base, server) = answering_with(
            "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:9/steal\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
        let voice = Given {
            voice_id: Some("Kore".into()),
            ..given(Service::GeminiVoice, "AIza-planted-8754", None).unwrap()
        };
        assert_eq!(
            HttpCheck::local(format!("{base}/v1beta")).check(&voice),
            Verdict::Unreached
        );
        server.join().unwrap();
        // Google's own API, and the model the voice speaks in.
        assert_eq!(
            HttpCheck::default().gemini_voice,
            "https://generativelanguage.googleapis.com/v1beta"
        );
        assert_eq!(GEMINI_SPEECH_MODEL, "gemini-3.8-flash-lite-tts");
        assert_eq!(
            Verdict::VoiceRefused.words(&voice),
            "that key works, but Gemini has no voice by that name; nothing changed"
        );
        assert!(given(Service::GeminiVoice, "k", Some("https://x.invalid")).is_err());
    }

    /// Gradium's voice check is one request to its speech address, `POST
    /// /speech/tts` with the key in `x-api-key` alone and "Hi." said in the
    /// voice named, as raw 24 kHz audio: 2xx works (its audio never read),
    /// 401 and 403 refuse the key, 408 and 429 and 5xx are not reached, and
    /// any other 4xx refuses the voice. The key is never said back.
    #[test]
    fn the_gradium_check_says_one_word_in_the_voice_with_the_key_in_its_header() {
        fn reply(status: u16, body: &str) -> String {
            format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        for (served, verdict) in [
            (reply(200, ""), Verdict::Works),
            (
                reply(401, r#"{"detail":"API key is revoked or expired"}"#),
                Verdict::Refused,
            ),
            (reply(403, ""), Verdict::Refused),
            (
                reply(400, r#"{"detail":"unknown voice"}"#),
                Verdict::VoiceRefused,
            ),
            (reply(404, ""), Verdict::VoiceRefused),
            (reply(422, ""), Verdict::VoiceRefused),
            (reply(408, ""), Verdict::Unreached),
            (reply(429, ""), Verdict::Unreached),
            (reply(503, ""), Verdict::Unreached),
        ] {
            let (base, server) = answering_with(&served);
            let voice = Given {
                voice_id: Some("NoJdNY6JTz-VJLwz".into()),
                ..given(Service::Gradium, "gd_planted_key", None).unwrap()
            };
            let mut check = HttpCheck::local(format!("{base}/api"));
            assert_eq!(check.check(&voice), verdict, "{served}");
            let asked = server.join().unwrap();
            assert!(
                asked.starts_with("post /api/speech/tts http/1.1"),
                "{asked}"
            );
            assert!(asked.contains("x-api-key: gd_planted_key"), "{asked}");
            assert!(!asked.contains("authorization"), "{asked}");
            assert!(
                asked.contains(r#""voice_id":"nojdny6jtz-vjlwz""#),
                "{asked}"
            );
            assert!(asked.contains(r#""text":"hi.""#), "{asked}");
            assert!(asked.contains(r#""output_format":"pcm_24000""#), "{asked}");
            assert!(asked.contains(r#""only_audio":true"#), "{asked}");
        }
        // A redirect is never followed: one request, not reached.
        let (base, server) = answering_with(
            "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:9/steal\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
        let voice = Given {
            voice_id: Some("v".into()),
            ..given(Service::Gradium, "gd_planted_key", None).unwrap()
        };
        assert_eq!(
            HttpCheck::local(format!("{base}/api")).check(&voice),
            Verdict::Unreached
        );
        server.join().unwrap();
        // Gradium's own API; no endpoint is taken.
        assert_eq!(HttpCheck::default().gradium, "https://api.gradium.ai/api");
        assert_eq!(
            Verdict::VoiceRefused.words(&voice),
            "that key works, but Gradium has no voice by that ID; nothing changed"
        );
        assert!(given(Service::Gradium, "k", Some("https://x.invalid")).is_err());
    }

    /// HeyGen's voice check is one request to its streamed speech address,
    /// the key in `X-Api-Key` alone, "Hi." said in the voice named as raw
    /// 24 kHz audio: 2xx works, 401 refuses the key, 403 says the key lacks
    /// `voices:write` in words of its own, 402 that the API credit is empty,
    /// 408 and 429 and 5xx are not reached, and any other 4xx refuses the
    /// voice. The key is never said back.
    #[test]
    fn the_heygen_check_says_one_word_and_tells_a_missing_permission_apart() {
        fn reply(status: u16) -> String {
            format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
        }
        for (status, verdict) in [
            (200, Verdict::Works),
            (401, Verdict::Refused),
            (403, Verdict::NoPermission),
            (402, Verdict::NoCredit),
            (400, Verdict::VoiceRefused),
            (404, Verdict::VoiceRefused),
            (409, Verdict::VoiceRefused),
            (408, Verdict::Unreached),
            (429, Verdict::Unreached),
            (500, Verdict::Unreached),
            (503, Verdict::Unreached),
        ] {
            let (base, server) = answering_with(&reply(status));
            let voice = Given {
                voice_id: Some("83548de556df48ba8c09c42a57c51d85".into()),
                ..given(Service::HeyGen, "hg_planted_key", None).unwrap()
            };
            let mut check = HttpCheck::local(base);
            assert_eq!(check.check(&voice), verdict, "{status}");
            let asked = server.join().unwrap();
            assert!(
                asked.starts_with("post /v3/models/audio/tts/stream http/1.1"),
                "{asked}"
            );
            assert!(asked.contains("x-api-key: hg_planted_key"), "{asked}");
            assert!(!asked.contains("authorization"), "{asked}");
            assert!(
                asked.contains(r#""voice_id":"83548de556df48ba8c09c42a57c51d85""#),
                "{asked}"
            );
            assert!(asked.contains(r#""text":"hi.""#), "{asked}");
            assert!(asked.contains(r#""model":"heygen-voice-1""#), "{asked}");
            assert!(asked.contains(r#""encoding":"pcm""#), "{asked}");
            assert!(asked.contains(r#""sample_rate_hertz":24000"#), "{asked}");
        }
        assert_eq!(HttpCheck::default().heygen, "https://api.heygen.com");
        let voice = Given {
            voice_id: Some("v".into()),
            ..given(Service::HeyGen, "hg_planted_key", None).unwrap()
        };
        assert_eq!(
            Verdict::NoPermission.words(&voice),
            "that HeyGen key does not have the voices:write permission; nothing changed"
        );
        assert_eq!(
            Verdict::NoCredit.words(&voice),
            "the HeyGen account has no API credit; nothing changed"
        );
        assert_eq!(
            (Verdict::NoPermission.code(), Verdict::NoCredit.code()),
            ("refused", "refused")
        );
        assert!(given(Service::HeyGen, "k", Some("https://x.invalid")).is_err());
    }

    /// A Gradium or HeyGen check that gets no answer within
    /// [`CHECK_WITHIN`] is not reached, and changes nothing.
    #[test]
    fn a_gradium_or_heygen_check_with_no_answer_is_not_reached() {
        for service in [Service::Gradium, Service::HeyGen] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let silent = std::thread::spawn(move || {
                // Accept, read, and say nothing until the check gives up.
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = [0; 4_096];
                let _ = socket.read(&mut request);
                std::thread::sleep(CHECK_WITHIN + Duration::from_millis(500));
            });
            let voice = Given {
                voice_id: Some("v".into()),
                ..given(service, "planted-key", None).unwrap()
            };
            let began = std::time::Instant::now();
            assert_eq!(
                HttpCheck::local(base).check(&voice),
                Verdict::Unreached,
                "{service:?}"
            );
            assert!(began.elapsed() < CHECK_WITHIN + Duration::from_secs(2));
            silent.join().unwrap();
        }
    }

    /// Gradium's library holds voice IDs with `-` and `_`, which a request's
    /// body takes; HeyGen's are letters and digits.
    #[test]
    fn a_gradium_voice_id_may_hold_a_dash_and_an_underscore() {
        assert_eq!(
            fit_voice_for(Service::Gradium, " NoJdNY6JTz-VJLwz "),
            Ok("NoJdNY6JTz-VJLwz".to_owned())
        );
        assert_eq!(
            fit_voice_for(Service::Gradium, "Eu9iL_CYe8N-Gkx_"),
            Ok("Eu9iL_CYe8N-Gkx_".to_owned())
        );
        assert!(fit_voice_for(Service::HeyGen, "Eu9iL_CYe8N-Gkx_").is_err());
        assert!(fit_voice_for(Service::ElevenLabs, "a-b").is_err());
        for bad in ["", "../x", "a b", "a/b"] {
            assert!(fit_voice_for(Service::Gradium, bad).is_err(), "{bad:?}");
        }
        assert!(fit_voice_for(Service::Gradium, &"x".repeat(65)).is_err());
        assert_eq!(
            parse(r#"{"set":"gradium","voice_id":"-_aUUFZaJ0CT1gks"}"#),
            Ok(Asked::Voice(Service::Gradium, "-_aUUFZaJ0CT1gks".into()))
        );
        assert!(parse(r#"{"set":"heygen","voice_id":"ab-cd"}"#).is_err());
    }

    /// #8362 step 1b: an OpenAI-compatible key's one check is
    /// `GET <endpoint>/models` with the key as the bearer. It works only when
    /// the endpoint lists the model asked for, so a typed name can't leave
    /// the voice with no model; otherwise it is refused plainly as the
    /// model, and the endpoint's list is never said back.
    #[test]
    fn an_openai_compatible_check_finds_the_model_in_the_endpoints_list() {
        const LISTED: &str = r#"{"object":"list","data":[{"id":"grok-4","object":"model"},{"id":"grok-3-mini","object":"model"}]}"#;
        struct Local(String);
        impl Check for Local {
            fn check(&mut self, given: &Given) -> Verdict {
                let local = Given {
                    base_url: Some(self.0.clone()),
                    ..given.clone()
                };
                HttpCheck::local(String::new()).check(&local)
            }
        }
        for (model, works) in [("grok-4", true), ("grok-9", false)] {
            let (base, served) = answering_with(&format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{LISTED}",
                LISTED.len()
            ));
            let folder = std::env::temp_dir().join(format!(
                "lamp-setup-keys-compatible-{model}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            let store = Store(folder.join("own"));
            let line = json!({"set": "openai_compatible", "key": "sk-made-up-8362", "base_url": "https://api.compatible.invalid/v1", "model": model}).to_string();
            let (reply, done) = answer(&line, &store, &mut Local(format!("{base}/v1")), true);
            // Before the join, so a request refused before its check fails
            // here instead of leaving the server waiting.
            assert!(done.is_some(), "the check never ran: {reply}");
            let asked = served.join().unwrap();
            assert!(asked.starts_with("get /v1/models http/1.1"), "{asked}");
            assert!(asked.contains("authorization: bearer sk-made-up-8362"));
            assert!(!reply.to_string().contains("sk-made-up"), "{reply}");
            assert!(!done.as_ref().unwrap().said.contains("sk-made-up"));
            if works {
                assert_eq!(reply["done"]["code"], "works", "{reply}");
                assert!(store.0.join("openai_compatible.key").is_file());
            } else {
                assert_eq!(
                    reply,
                    json!({"refused": "that endpoint has no model by that name", "code": "bad_field"})
                );
                assert!(!reply.to_string().contains("grok-3-mini"), "{reply}");
                assert!(!store.0.join("openai_compatible.key").exists());
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }

    /// #8735: a model key that works is asked once more, a chat forcing one
    /// tool with the key as the bearer: a tool call back is `Works`, a chat
    /// without one `WorksNoTools`, which is kept.
    #[test]
    fn a_model_check_asks_once_for_a_tool_call() {
        const LISTED: &str = r#"{"object":"list","data":[{"id":"grok-4","object":"model"}]}"#;
        const CALLED: &str = r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"ping","arguments":"{}"}}]}}]}"#;
        const SAID: &str = r#"{"choices":[{"message":{"role":"assistant","content":"pong"}}]}"#;
        let ok = |body: &str| {
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        };
        for (chat, verdict) in [
            (ok(CALLED), Verdict::Works),
            (ok(SAID), Verdict::WorksNoTools),
            (
                "HTTP/1.1 400 X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into(),
                Verdict::WorksNoTools,
            ),
        ] {
            let (base, served) = answering_each(&[&ok(LISTED), &chat]);
            let given = Given {
                service: Service::OpenAiCompatible,
                key: "sk-made-up-8735".into(),
                base_url: Some(format!("{base}/v1")),
                voice_id: None,
                model: Some("grok-4".into()),
            };
            let mut check = HttpCheck::local(String::new());
            check.tools = true;
            assert_eq!(check.check(&given), verdict);
            let asked = served.join_each().unwrap();
            assert!(asked[0].starts_with("get /v1/models http/1.1"), "{asked:?}");
            let tools = &asked[1];
            assert!(
                tools.starts_with("post /v1/chat/completions http/1.1"),
                "{tools}"
            );
            assert!(tools.contains("authorization: bearer sk-made-up-8735"));
            // The body is `tools_asked`'s, pinned here; the server reads one
            // segment of the request, which may end before the body.
            let (url, body) = tools_asked(&given);
            assert_eq!(url, format!("{base}/v1/chat/completions"));
            assert_eq!(body["model"], "grok-4");
            assert_eq!(body["tool_choice"], "required");
            assert_eq!(body["tools"][0]["function"]["name"], "ping");
            assert_eq!(body["max_tokens"], TOOLS_MAX_TOKENS);
            assert!(body.get("thinking").is_none());
        }
        // DeepSeek thinking off, Gemini at its floor, each at its own chat.
        let deepseek = given(Service::DeepSeek, "k", None).unwrap();
        let (url, body) = tools_asked(&deepseek);
        assert_eq!(url, "https://api.deepseek.com/chat/completions");
        assert_eq!(body["model"], DEEPSEEK_MODEL);
        assert_eq!(body["thinking"], json!({"type": "disabled"}));
        let gemini = Given {
            service: Service::Gemini,
            model: Some("gemini-3.6-flash".into()),
            base_url: None,
            ..deepseek
        };
        let (url, body) = tools_asked(&gemini);
        assert_eq!(url, format!("{GEMINI_API}/chat/completions"));
        assert_eq!(body["reasoning_effort"], "minimal");
        assert!(body.get("thinking").is_none());
    }

    /// #8420: OpenRouter's check is two requests to its fixed endpoint:
    /// `GET /key` with the key as the bearer, since its model list is public
    /// and proves nothing about a key, then `GET /models/<model>/endpoints`
    /// without it, where a 404 means no such model. Refused on the first
    /// asks nothing more; the key is never said back.
    #[test]
    fn an_openrouter_check_asks_for_the_key_then_the_models_endpoints() {
        fn status(status: u16) -> String {
            format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
        }
        /// The real check, sent to the local server in place of OpenRouter.
        struct Local(String);
        impl Check for Local {
            fn check(&mut self, given: &Given) -> Verdict {
                assert_eq!(
                    given.base_url.as_deref(),
                    Some("https://openrouter.ai/api/v1")
                );
                let local = Given {
                    base_url: Some(self.0.clone()),
                    ..given.clone()
                };
                HttpCheck::local(String::new()).check(&local)
            }
        }
        let line = json!({"set": "openrouter", "key": "sk-or-made-up-8420", "model": "openai/gpt-4o-mini"}).to_string();
        for (replies, code, asks) in [
            (vec![status(200), status(200)], "works", 2),
            (vec![status(200), status(404)], "bad_field", 2),
            (vec![status(401)], "refused", 1),
            (vec![status(200), status(500)], "unreached", 2),
        ] {
            let replies: Vec<&str> = replies.iter().map(String::as_str).collect();
            let (base, served) = answering_each(&replies);
            let folder = std::env::temp_dir().join(format!(
                "lamp-setup-keys-openrouter-{code}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            let store = Store(folder.join("own"));
            let (reply, done) = answer(&line, &store, &mut Local(format!("{base}/api/v1")), true);
            assert!(done.is_some(), "the check never ran: {reply}");
            let asked = served.join_each().unwrap();
            assert_eq!(asked.len(), asks, "{code}: {asked:?}");
            assert!(
                asked[0].starts_with("get /api/v1/key http/1.1"),
                "{asked:?}"
            );
            assert!(asked[0].contains("authorization: bearer sk-or-made-up-8420"));
            if asks == 2 {
                assert!(
                    asked[1]
                        .starts_with("get /api/v1/models/openai/gpt-4o-mini/endpoints http/1.1"),
                    "{asked:?}"
                );
                assert!(!asked[1].contains("sk-or-made-up"), "{asked:?}");
            }
            let said = done.unwrap().said;
            assert!(!reply.to_string().contains("sk-or"), "{reply}");
            assert!(!said.contains("sk-or"), "{said}");
            if code == "works" {
                assert_eq!(reply["done"]["code"], "works", "{reply}");
                assert!(store.0.join("openrouter.key").is_file());
            } else {
                assert_eq!(reply["code"], code, "{reply}");
                assert!(!store.0.join("openrouter.key").exists());
            }
            if code == "bad_field" {
                assert_eq!(reply["refused"], "OpenRouter has no model by that name");
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }

    /// #8420: Gemini's check is one request to its fixed OpenAI-compatible
    /// endpoint, `GET /models/<model>` with the key as the bearer. Its id
    /// comes back as `models/<id>` or `<id>`; 404 is no such model. A bad
    /// key is a 400 there, not a 401: refused only by its own error body,
    /// as seen live on 24 Nov with a made-up key ("Please pass a valid API
    /// key", `INVALID_ARGUMENT`; the native API's `API_KEY_INVALID`); any
    /// other 400 is not the key's. The key is never said back.
    #[test]
    fn a_gemini_check_reads_the_one_model_and_refuses_a_bad_key_by_its_400() {
        fn reply(status: u16, body: &str) -> String {
            format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        /// The real check, sent to the local server in place of Gemini.
        struct Local(String);
        impl Check for Local {
            fn check(&mut self, given: &Given) -> Verdict {
                assert_eq!(
                    given.base_url.as_deref(),
                    Some("https://generativelanguage.googleapis.com/v1beta/openai")
                );
                let local = Given {
                    base_url: Some(self.0.clone()),
                    ..given.clone()
                };
                HttpCheck::local(String::new()).check(&local)
            }
        }
        let live_400 = r#"{"error":{"code":400,"message":"Please pass a valid API key","status":"INVALID_ARGUMENT"}}"#;
        let native_400 = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#;
        let plain_400 = r#"{"error":{"code":400,"message":"Invalid JSON payload received.","status":"INVALID_ARGUMENT"}}"#;
        let line =
            json!({"set": "gemini", "key": "AIza-made-up-8420", "model": "gemini-2.5-flash"})
                .to_string();
        for (served, code) in [
            (
                reply(
                    200,
                    r#"{"id":"models/gemini-2.5-flash","object":"model","owned_by":"google"}"#,
                ),
                "works",
            ),
            (
                reply(
                    200,
                    r#"{"id":"gemini-2.5-flash","object":"model","owned_by":"google"}"#,
                ),
                "works",
            ),
            (
                reply(404, r#"{"error":{"code":404,"status":"NOT_FOUND"}}"#),
                "bad_field",
            ),
            (reply(400, live_400), "refused"),
            (reply(400, native_400), "refused"),
            (reply(401, ""), "refused"),
            (reply(403, ""), "refused"),
            (reply(400, plain_400), "unreached"),
            (reply(500, ""), "unreached"),
        ] {
            let (base, served) = answering_with(&served);
            let folder = std::env::temp_dir().join(format!(
                "lamp-setup-keys-gemini-{code}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            let store = Store(folder.join("own"));
            let (reply, done) = answer(
                &line,
                &store,
                &mut Local(format!("{base}/v1beta/openai")),
                true,
            );
            assert!(done.is_some(), "the check never ran: {reply}");
            let asked = served.join().unwrap();
            assert!(
                asked.starts_with("get /v1beta/openai/models/gemini-2.5-flash http/1.1"),
                "{asked}"
            );
            assert!(
                asked.contains("authorization: bearer aiza-made-up-8420"),
                "{asked}"
            );
            let said = done.unwrap().said;
            assert!(!reply.to_string().contains("made-up"), "{reply}");
            assert!(!said.contains("made-up"), "{said}");
            if code == "works" {
                assert_eq!(reply["done"]["code"], "works", "{reply}");
                assert!(store.0.join("gemini.key").is_file());
            } else {
                assert_eq!(reply["code"], code, "{reply}");
                assert!(!store.0.join("gemini.key").exists());
            }
            if code == "bad_field" {
                assert_eq!(reply["refused"], "Gemini has no model by that name");
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }

    /// #8420: Anthropic's check is one request to its fixed API, `GET
    /// /models/<model>` with the key as `x-api-key` and `anthropic-version:
    /// 2023-06-01`, never a bearer: its model read takes no bearer (seen
    /// live on 24 Nov with a made-up key: 401, `authentication_error`,
    /// "invalid x-api-key"). Any 2xx is the model, an alias answered by its
    /// dated id; 404 is no such model; 401 and 403 refuse the key; anything
    /// else is unreached. The key is never said back.
    #[test]
    fn an_anthropic_check_reads_the_one_model_with_its_own_headers() {
        fn reply(status: u16, body: &str) -> String {
            format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        /// The real check, sent to the local server in place of Anthropic.
        struct Local(String);
        impl Check for Local {
            fn check(&mut self, given: &Given) -> Verdict {
                assert_eq!(
                    given.base_url.as_deref(),
                    Some("https://api.anthropic.com/v1")
                );
                let local = Given {
                    base_url: Some(self.0.clone()),
                    ..given.clone()
                };
                HttpCheck::local(String::new()).check(&local)
            }
        }
        let live_401 = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"},"request_id":"req_made_up"}"#;
        let line =
            json!({"set": "anthropic", "key": "sk-ant-made-up-8420", "model": "claude-sonnet-4-5"})
                .to_string();
        for (served, code) in [
            (
                reply(
                    200,
                    r#"{"type":"model","id":"claude-sonnet-4-5-20250929","display_name":"Claude Sonnet 4.5","created_at":"2025-09-29T00:00:00Z"}"#,
                ),
                "works",
            ),
            (
                reply(
                    404,
                    r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-sonnet-4-5"}}"#,
                ),
                "bad_field",
            ),
            (reply(401, live_401), "refused"),
            (
                reply(
                    403,
                    r#"{"type":"error","error":{"type":"permission_error","message":"no"}}"#,
                ),
                "refused",
            ),
            (reply(400, r#"{"type":"error"}"#), "unreached"),
            (reply(529, r#"{"type":"error"}"#), "unreached"),
        ] {
            let (base, served) = answering_with(&served);
            let folder = std::env::temp_dir().join(format!(
                "lamp-setup-keys-anthropic-{code}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            let store = Store(folder.join("own"));
            let (reply, done) = answer(&line, &store, &mut Local(format!("{base}/v1")), true);
            assert!(done.is_some(), "the check never ran: {reply}");
            let asked = served.join().unwrap();
            assert!(
                asked.starts_with("get /v1/models/claude-sonnet-4-5 http/1.1"),
                "{asked}"
            );
            assert!(asked.contains("x-api-key: sk-ant-made-up-8420"), "{asked}");
            assert!(asked.contains("anthropic-version: 2023-06-01"), "{asked}");
            assert!(!asked.contains("authorization"), "{asked}");
            let said = done.unwrap().said;
            assert!(!reply.to_string().contains("made-up"), "{reply}");
            assert!(!said.contains("made-up"), "{said}");
            if code == "works" {
                assert_eq!(reply["done"]["code"], "works", "{reply}");
                assert!(store.0.join("anthropic.key").is_file());
            } else {
                assert_eq!(reply["code"], code, "{reply}");
                assert!(!store.0.join("anthropic.key").exists());
            }
            if code == "bad_field" {
                assert_eq!(reply["refused"], "Anthropic has no model by that name");
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }
}
