//! A streamed OpenAI-compatible chat completion with function tools: text
//! as it is written, then the tool calls the model asked for. The caller
//! runs the tools and sends their results back as `tool` messages.
use super::watch::{Opens, Watch};
use super::{Error, Result, chat_client, chunk, fresh_client_watched, openai_base};
use crate::second_config::SecondConfig;
use crate::second_provider::gesture::{Offer, Port};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// One message of the conversation, in the wire's own shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub role: &'static str,
    /// Text, or for a look the text and its picture as parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// The model's reasoning for its calls, given back as it came.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_details: Option<Value>,
}

impl Message {
    fn new(role: &'static str, content: Option<String>) -> Self {
        Self {
            role,
            content: content.map(Value::String),
            tool_calls: Vec::new(),
            tool_call_id: None,
            reasoning_details: None,
        }
    }

    /// [`Message::assistant_calls`], with the reasoning the model gave for
    /// them, if any ([`ChatEvent::Reasoning`]).
    pub fn assistant_calls_with(
        text: Option<String>,
        calls: &[ToolCall],
        reasoning: Option<Value>,
    ) -> Self {
        let mut message = Self::assistant_calls(text, calls);
        message.reasoning_details = reasoning;
        message
    }
    pub fn system(text: impl Into<String>) -> Self {
        Self::new("system", Some(text.into()))
    }
    /// Its words: the text, or a look's text part.
    pub fn words(&self) -> Option<&str> {
        match self.content.as_ref()? {
            Value::String(text) => Some(text),
            Value::Array(parts) => parts
                .iter()
                .find_map(|part| part.get("text").and_then(Value::as_str)),
            _ => None,
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self::new("user", Some(text.into()))
    }
    /// What the person asked, with the picture the lamp's eye took for it,
    /// as an OpenAI image part (a JPEG `data:` URL).
    pub fn user_seeing(text: impl Into<String>, jpeg: &[u8]) -> Self {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut message = Self::new("user", None);
        message.content = Some(json!([
            {"type": "text", "text": text.into()},
            {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg))}},
        ]));
        message
    }
    pub fn assistant(text: impl Into<String>) -> Self {
        Self::new("assistant", Some(text.into()))
    }
    /// The model's turn that asked for these calls, with what it said first.
    pub fn assistant_calls(text: Option<String>, calls: &[ToolCall]) -> Self {
        let mut message = Self::new("assistant", text.filter(|t| !t.is_empty()));
        message.tool_calls = calls
            .iter()
            .map(|call| {
                // A change read as `make_skill`'s is given back as the
                // `change_skill` call the model made (#8008).
                let (name, args) = crate::made_change::as_asked(&call.name, &call.args)
                    .unwrap_or_else(|| (call.name.clone(), call.args.clone()));
                let mut asked = json!({
                    "id": call.id,
                    "type": "function",
                    "function": {"name": name, "arguments": args.to_string()},
                });
                // Given back as it came: Gemini's thought signature rides
                // here, and a call sent back without it is refused.
                if let Some(extra) = &call.extra {
                    asked["extra_content"] = extra.clone();
                }
                asked
            })
            .collect();
        message
    }
    /// One call's result.
    pub fn tool(call_id: impl Into<String>, result: impl Into<String>) -> Self {
        let mut message = Self::new("tool", Some(result.into()));
        message.tool_call_id = Some(call_id.into());
        message
    }
}

/// The most tool calls one streamed reply may carry.
pub const MOST_CALLS: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The arguments object; `{}` when the model sent none.
    pub args: Value,
    /// The call's `extra_content`, as the service sent it: through Gemini's
    /// OpenAI-compatible endpoint the model's thought signature, which the
    /// next round must carry back with the call ([`Message::assistant_calls`]).
    pub extra: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatEvent {
    Text(String),
    /// Every call of the turn, once the model has finished asking.
    ToolCalls(Vec<ToolCall>),
    /// A call's name, as the stream names it, once per call: when its
    /// arguments begin, so the name is whole, before they are and before
    /// [`ChatEvent::ToolCalls`] (the reader El's HOLD on #7554: a reply
    /// held for the lamp's own make line is let go as soon as its round
    /// shows a `make_skill` call). Not every call has one: a call with no
    /// arguments is named only in [`ChatEvent::ToolCalls`].
    Calling(String),
    /// A call's name and its first argument's name, once per call, as soon
    /// as the stream has that argument's name whole, after
    /// [`ChatEvent::Calling`] and before [`ChatEvent::ToolCalls`] (#7554:
    /// a `make_skill` call whose first argument is its `request` is a new
    /// make, and the lamp says its opening at once when the model gave
    /// none). A call whose arguments open with no name has none.
    Argued(String, String),
    /// The model's `reasoning_details` for the calls of this round, given
    /// back unchanged with them in the next ([`Message::assistant_calls_with`]),
    /// as OpenRouter asks; before [`ChatEvent::ToolCalls`].
    Reasoning(Value),
    /// The service searched the web for this answer: the first chunk that
    /// carried its results (`annotations`, OpenRouter's web plugin). Once.
    Searched,
    Done,
}

/// A streamed call's name as the voice reads it: `change_skill` is
/// `make_skill`'s call with `change` (#8008, [`crate::made_change::as_make`]),
/// so a change keeps a make's held opening, queue and said line.
fn as_make_name(name: &str) -> String {
    if name == crate::made_change::FUNCTION {
        crate::made_skill::MAKE.to_owned()
    } else {
        name.to_owned()
    }
}

/// The lamp's tools as OpenAI function declarations.
fn functions(tools: &[lamp_gemini::Tool]) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            let parameters = tool
                .parameters
                .clone()
                .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": parameters,
                },
            })
        })
        .collect()
}

/// The lamp's tools as they stand now: asked at each chat request, as a
/// Live session is told them when it opens (`thread::Recalling::equipped`),
/// so the executive's come and go with the executive.
pub type Declare = Arc<dyn Fn() -> Vec<lamp_gemini::Tool> + Send + Sync>;

/// Of the tools declared now, those a request with these messages is given
/// ([`Chat::narrowing`]): with `LAMP_SECOND_FEW_TOOLS=on`, a spoken turn's
/// few until the model asks for the rest (#1712, the first builder at
/// 18:56).
pub type Narrow =
    Arc<dyn Fn(Vec<lamp_gemini::Tool>, &[Message]) -> Vec<lamp_gemini::Tool> + Send + Sync>;

/// The function a request with these messages must call, if any
/// ([`Chat::forcing`]): sent as the request's `tool_choice`.
pub type Force = Arc<dyn Fn(&[Message]) -> Option<Forced> + Send + Sync>;

/// A function a request must call ([`Force`]), and the one value one of
/// its string parameters may take, if any: that parameter is then told
/// only that value and is required (`LAMP_TASKS_NAMED_ASK`: `who` is the
/// agent the words name, #1722). A function without that parameter is
/// told as declared. With `fields`, the function is told only those
/// parameters, all required (the approve round of
/// `LAMP_SKILL_WRITE_YES`: `approve_id` and `answer`, #6921).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forced {
    pub name: &'static str,
    pub only: Option<(&'static str, &'static str)>,
    pub fields: Option<&'static [&'static str]>,
}

/// `tool`'s parameters cut to `fields`, each required; a field it does
/// not declare is left out.
fn kept_fields(tool: &mut lamp_gemini::Tool, fields: &[&str]) {
    let Some(parameters) = tool.parameters.as_mut() else {
        return;
    };
    let Some(properties) = parameters
        .get_mut("properties")
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    properties.retain(|name, _| fields.contains(&name.as_str()));
    let kept: Vec<Value> = fields
        .iter()
        .filter(|field| properties.contains_key(**field))
        .map(|field| json!(field))
        .collect();
    parameters["required"] = Value::Array(kept);
}

/// `tool`'s parameters with `parameter` told only `value`, and required,
/// when it has that parameter.
fn pinned(tool: &mut lamp_gemini::Tool, (parameter, value): (&str, &str)) {
    let Some(parameters) = tool.parameters.as_mut() else {
        return;
    };
    let Some(property) = parameters
        .get_mut("properties")
        .and_then(|properties| properties.get_mut(parameter))
    else {
        return;
    };
    property["enum"] = json!([value]);
    match parameters.get_mut("required").and_then(Value::as_array_mut) {
        Some(required) => {
            if !required.iter().any(|name| name == parameter) {
                required.push(json!(parameter));
            }
        }
        None => parameters["required"] = json!([parameter]),
    }
}

/// How much Gemini thinks before it answers through its OpenAI-compatible
/// endpoint: the floor, as thinking cannot be turned off on Gemini 3 (the
/// research of 19 Oct; 0.80 to 0.83 s to the first token, published).
pub const GEMINI_REASONING: &str = "minimal";

/// A chat connection idle this long is opened ahead as a line begins
/// ([`Chat::warm`]): the client's pool keeps an idle one 90 s (25 s with
/// `LAMP_SECOND_CHAT_KEPT=on`, when a line after 25 s opens a new one
/// anyway), and the service may close it sooner.
pub const WARM_AFTER: std::time::Duration = std::time::Duration::from_secs(60);
/// [`WARM_AFTER`] for a client that keeps an idle connection only
/// `CHAT_POOL_IDLE` (`LAMP_SECOND_CHAT_KEPT=on`): a little under it, so a line
/// after its connection went still finds one opened ahead.
pub const WARM_AFTER_KEPT: std::time::Duration = std::time::Duration::from_secs(20);
/// At most this much of the warming answer is read: enough to finish a
/// models list, so its connection goes back to the pool.
const WARM_BYTES: usize = 256 << 10;
/// The most an answer of the person's own Anthropic model takes (#8420):
/// set, as Anthropic asks, and taken by every Claude model, the oldest
/// (Claude 3 Haiku) included.
// ponytail: one bound for every model; per-model if a longer answer is wanted.
const ANTHROPIC_MAX_TOKENS: u32 = 4096;
/// The `anthropic-version` Anthropic's model list is asked with.
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// When an answer or a warm on a chat's client last ended ([`Chat::send_watched`]).
type LastEnded = Arc<std::sync::Mutex<Option<std::time::Instant>>>;

/// Whether a connection the chat's client keeps is known to be in its pool
/// (#9658): set when an answer's or a warm's body was read to its end, cleared
/// when an answer is dropped before its body's end or that end is not read.
type Kept = Arc<std::sync::atomic::AtomicBool>;

/// After an answer's `Done`, how long its body's end is waited for, off the
/// answer's path ([`ChatStream::next`]), and how many more bytes are read for
/// it. A relay ends the body a few ms after `[DONE]`; one that doesn't loses
/// the connection as before (#9658).
const AFTER_DONE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
const AFTER_DONE_BYTES: usize = 64 << 10;

/// A first try waits this long at most for an answer's body's end still being
/// read (#9658, Builder 2's P3 on #10327, as #9834 did): a tool round posted
/// right after round 1's `Done` takes the connection round 1 is giving back.
/// Never longer, and only while that read runs.
const AFTER_DONE_HANDOFF: std::time::Duration = std::time::Duration::from_millis(40);

/// The chat's client, shared with its [`Rewarm`]: a raced warm keeps the
/// winner's ([`super::warm_get_raced`], #9658).
type Shared = Arc<std::sync::RwLock<reqwest::Client>>;

/// Makes another client alike to the chat's, for a raced warm.
type Make = Arc<dyn Fn() -> Result<reqwest::Client> + Send + Sync>;

pub struct Chat {
    pub(in crate::second_provider) gesture: std::sync::OnceLock<Arc<Port>>,
    client: Shared,
    /// Another client like `client`, its connector watched by the same
    /// [`Opens`], for each of a raced warm's other `GET`s.
    make: Make,
    url: String,
    auth: String,
    model: String,
    /// Fields the request also carries (`llm_extra`, or Gemini's reasoning).
    extra: serde_json::Map<String, Value>,
    /// The model takes a look's picture.
    sees: bool,
    declare: Declare,
    /// Which of the declared tools a request is given, if not all.
    narrow: std::sync::OnceLock<Narrow>,
    /// Which function a request must call, if any.
    force: std::sync::OnceLock<Force>,
    /// When the last request went, for the journal: a connection idle past
    /// the client's pool keep (`chat_client`: 90 s, or 25 s with
    /// `LAMP_SECOND_CHAT_KEPT=on`) is made anew.
    last_sent: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    /// When an answer or a warm on this client last ended, for the journal:
    /// what a connection kept since then has been idle. A second try's never
    /// counts, its connection not being kept.
    last_ended: LastEnded,
    /// Whether a connection is kept for the next request ([`Kept`]): with
    /// none, a line's warm is due whatever the clock says ([`Chat::warm`]).
    kept: Kept,
    /// Held while an answer's body's end is read ([`read_to_its_end`]), for
    /// [`AFTER_DONE_HANDOFF`].
    reading: Arc<tokio::sync::Semaphore>,
    /// The chat's warm is in use: [`Chat::warm`] has run on it
    /// (`LAMP_SECOND_CHAT_WARM`). Then an answer dropped before its `Done`
    /// warms the connection at once ([`Rewarm`], #9658).
    warm_on: Arc<std::sync::atomic::AtomicBool>,
    /// The client's connector, watched: whether a request opened a new
    /// connection or took one kept.
    opens: Opens,
    /// The last request's tools and first message, hashed, for the
    /// journal: a service's prompt cache holds only a prefix that is the
    /// same as before ([`Prefix`]).
    last_prefix: std::sync::Mutex<Option<Prefix>>,
    /// Idle this long, a line's warm opens the connection ahead:
    /// [`WARM_AFTER`], or [`WARM_AFTER_KEPT`] with a kept client.
    warm_after: std::time::Duration,
    /// Gemini's 400 for a bad key is [`Error::KeyInvalid`]: the person's
    /// own Gemini alone (#8420).
    key_400: bool,
    /// Chat requests go gzip-compressed, the relay's alone
    /// (`LAMP_SECOND_CHAT_GZIP`, #9658): the latch set once the service has
    /// refused a compressed body. `None`: always plain.
    gzip: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Anthropic's: its warm asks `models` with `x-api-key`, never a
    /// bearer, which its model list refuses (#8420).
    anthropic: bool,
}

/// A request's tools and first message, hashed: what has to stay the same
/// from one request to the next for a service's prompt cache to hold
/// (#1712, the first builder at 18:56).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Prefix {
    tools: u64,
    first: u64,
}

impl Prefix {
    fn of(body: &Value) -> Self {
        let hash = |value: &Value| {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            value.to_string().hash(&mut hasher);
            hasher.finish()
        };
        Self {
            tools: hash(&body["tools"]),
            first: hash(&body["messages"][0]),
        }
    }
}

impl Chat {
    /// The configured OpenAI-compatible chat (`llm_*`, the relay on the
    /// lamps), with `llm_extra`.
    pub fn new(config: &SecondConfig, declare: Declare) -> Result<Self> {
        let mut chat = Self::with(
            &config.llm_base_url,
            &config.llm_model,
            config.llm_key.expose(),
            declare,
        )?;
        chat.extra = config.llm_extra.clone();
        Ok(chat)
    }

    /// Gemini called directly, through its OpenAI-compatible endpoint
    /// (`<base>/openai/chat/completions`, the key as a bearer token), with
    /// thinking at [`GEMINI_REASONING`]. The lamp's tools and a look's
    /// picture go as they go to the configured chat.
    pub fn gemini(base_url: &str, model: &str, key: &str, declare: Declare) -> Result<Self> {
        let mut chat = Self::with(
            &format!("{}/openai", base_url.trim_end_matches('/')),
            model,
            key,
            declare,
        )?;
        chat.extra
            .insert("reasoning_effort".into(), json!(GEMINI_REASONING));
        Ok(chat)
    }

    /// [`Self::gemini`] for the person's own key (#8420): a 400 for the key
    /// itself is [`Error::KeyInvalid`], which falls back to the lamp's own.
    pub fn gemini_own(base_url: &str, model: &str, key: &str, declare: Declare) -> Result<Self> {
        let mut chat = Self::gemini(base_url, model, key, declare)?;
        chat.key_400 = true;
        Ok(chat)
    }

    /// Anthropic's OpenAI-compatible chat for the person's own key (#8420):
    /// `<base>/chat/completions` with the key as a bearer, plain OpenAI chat
    /// with [`ANTHROPIC_MAX_TOKENS`], which every Claude model takes.
    pub fn anthropic(base_url: &str, model: &str, key: &str, declare: Declare) -> Result<Self> {
        let mut chat = Self::with(base_url, model, key, declare)?;
        chat.extra
            .insert("max_tokens".into(), json!(ANTHROPIC_MAX_TOKENS));
        chat.anthropic = true;
        Ok(chat)
    }

    /// OpenRouter's OpenAI-compatible chat (`LAMP_SECOND_CHAT=openrouter`):
    /// `model` a slug of its public list, its providers tried fastest first
    /// (`provider.sort: "latency"`), thinking at `effort`
    /// (`reasoning.effort`), and with `search` (`LAMP_SECOND_SEARCH=openrouter`)
    /// its web plugin on Exa (`plugins`, the `instant` mode, three results),
    /// which searches before every answer. Read from OpenRouter's docs on 19
    /// Oct. The lamp's tools and a look's picture go as for the relay.
    pub fn openrouter(
        model: &str,
        effort: &str,
        key: &str,
        declare: Declare,
        search: bool,
    ) -> Result<Self> {
        Self::openrouter_at(
            crate::second_config::OPENROUTER_BASE_URL,
            model,
            effort,
            key,
            declare,
            search,
        )
    }

    pub(crate) fn openrouter_at(
        base_url: &str,
        model: &str,
        effort: &str,
        key: &str,
        declare: Declare,
        search: bool,
    ) -> Result<Self> {
        let mut chat = Self::with(base_url, model, key, declare)?;
        chat.extra
            .insert("provider".into(), json!({"sort": "latency"}));
        chat.extra
            .insert("reasoning".into(), json!({"effort": effort}));
        if search {
            chat.extra.insert(
                "plugins".into(),
                json!([{"id": "web", "engine": "exa", "mode": "instant", "max_results": 3}]),
            );
        }
        Ok(chat)
    }

    /// DeepSeek's own OpenAI-compatible chat (`LAMP_SECOND_CHAT=deepseek`),
    /// with thinking set, never left to its default (on): off for the lamp,
    /// on only for the probe. A model that takes no picture
    /// ([`crate::second_config::DEEPSEEK_TEXT_ONLY`]) is never sent one.
    pub fn deepseek(model: &str, key: &str, declare: Declare, thinking: bool) -> Result<Self> {
        Self::deepseek_at(
            crate::second_config::DEEPSEEK_BASE_URL,
            model,
            key,
            declare,
            thinking,
        )
    }

    /// The temperature a reply to a person is asked at ([`Self::replying`]).
    pub(crate) const REPLY_TEMPERATURE: f64 = 0.3;

    /// A chat that answers a person: asked at [`Self::REPLY_TEMPERATURE`]
    /// rather than DeepSeek's default 1.0 (#9695 temp03, 12 Dec: on 68 v9
    /// questions whose replies had flipped between good and not, three
    /// samples each, 37 were good in all three at 0.3 against 30 at the
    /// default, paired 12 to 5; no kind did worse by more than one sample).
    /// Only the reply chats call it (`services.rs`), including replies with
    /// a person's own DeepSeek key. Memory's observer, summary and nightly
    /// passes, a person's own model (#8362) and the probes send no temperature.
    /// The three reply callers use thinking=false; temp03 measured that path.
    /// Results: https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7641622170
    pub(crate) fn replying(mut self) -> Self {
        self.extra
            .insert("temperature".into(), json!(Self::REPLY_TEMPERATURE));
        self
    }

    pub(crate) fn deepseek_at(
        base_url: &str,
        model: &str,
        key: &str,
        declare: Declare,
        thinking: bool,
    ) -> Result<Self> {
        let mut chat = Self::with(base_url, model, key, declare)?;
        chat.extra.insert(
            "thinking".into(),
            json!({"type": if thinking { "enabled" } else { "disabled" }}),
        );
        chat.sees = !crate::second_config::DEEPSEEK_TEXT_ONLY.contains(&model);
        // The answer's last chunk says how much of the prompt its cache held
        // (`prompt_cache_hit_tokens`, #1712, the first builder at 18:56).
        chat.extra
            .insert("stream_options".into(), json!({"include_usage": true}));
        Ok(chat)
    }

    /// The person's own OpenAI-compatible model (#8362): asked plainly, as
    /// another service may refuse a field it does not know, unless it is
    /// DeepSeek's (the model named `deepseek...`, at `api.deepseek.com`, or
    /// at the `relay`'s DeepSeek address): then as [`Self::deepseek_at`],
    /// thinking off, as DeepSeek thinks by default and refuses a forced
    /// `tool_choice` while thinking (400, kit-8420 on 24 Nov).
    pub(crate) fn own_compatible(
        base_url: &str,
        model: &str,
        key: &str,
        declare: Declare,
        relay: Option<&str>,
    ) -> Result<Self> {
        let deepseek = model.to_ascii_lowercase().starts_with("deepseek")
            || crate::second_config::host(base_url) == "api.deepseek.com"
            || relay == Some(base_url);
        if deepseek {
            Self::deepseek_at(base_url, model, key, declare, false)
        } else {
            Self::with(base_url, model, key, declare)
        }
    }

    /// Whether the model is sent a look's picture.
    pub fn sees(&self) -> bool {
        self.sees
    }

    /// The connection opened ahead, as a line begins, when no request went
    /// in the last [`WARM_AFTER`], or [`WARM_AFTER_KEPT`] with a kept client
    /// (`LAMP_SECOND_CHAT_WARM=on`, #1712), or whenever no connection is
    /// known to be kept, whatever the clock says (#9658: a follow-up 10 s
    /// after an answer whose body's end went unread paid a new handshake): a GET
    /// of the service's `models`, read whole, so the line's chat goes on a
    /// connection already made. Its status and how long it took; `None`
    /// when not due, or when it failed (the chat then connects as before).
    pub async fn warm(&self) -> Option<(u16, std::time::Duration)> {
        self.warm_on
            .store(true, std::sync::atomic::Ordering::Release);
        self.rewarm().warm(self.warm_after).await
    }

    /// What a warm needs, to be done without the chat ([`Rewarm`]).
    fn rewarm(&self) -> Rewarm {
        let key = self.auth.strip_prefix("Bearer ").unwrap_or_default();
        Rewarm {
            client: self.client.clone(),
            make: self.make.clone(),
            models: self.url.replacen("/chat/completions", "/models", 1),
            headers: if self.anthropic {
                vec![
                    ("x-api-key", key.to_owned()),
                    ("anthropic-version", ANTHROPIC_VERSION.to_owned()),
                ]
            } else {
                vec![("authorization", self.auth.clone())]
            },
            last_sent: self.last_sent.clone(),
            kept: self.kept.clone(),
            last_ended: self.last_ended.clone(),
        }
    }

    /// Its requests are given only the tools `narrow` keeps of those
    /// declared, for their messages. Set once: a second call changes
    /// nothing.
    pub fn narrowing(&self, narrow: Narrow) {
        let _ = self.narrow.set(narrow);
    }

    /// A request whose messages `force` names a function for, when that
    /// function is among those it is given, must call it (`tool_choice`,
    /// the OpenAI form, which DeepSeek takes; `LAMP_TASKS_NAMED_ASK`,
    /// #1722), with the one value it names for a parameter, if it names
    /// one ([`Forced::only`]). Never with `only`. Set once: a second call
    /// changes nothing.
    pub fn forcing(&self, force: Force) {
        let _ = self.force.set(force);
    }

    /// This client is the company relay's: with `on`
    /// (`LAMP_SECOND_CHAT_GZIP`, [`super::chat_gzip_on`]) its requests go
    /// compressed until the relay refuses one. Never for a person's own-key
    /// service.
    pub fn on_the_relay(mut self, on: bool) -> Self {
        self.gzip = on.then(|| Arc::new(std::sync::atomic::AtomicBool::new(false)));
        self
    }

    pub(crate) fn with(base_url: &str, model: &str, key: &str, declare: Declare) -> Result<Self> {
        let opens = Opens::default();
        let (client, kept) = chat_client(&opens, base_url)?;
        let watched = opens.clone();
        let watched_url = base_url.to_owned();
        Ok(Self {
            gesture: Default::default(),
            client: Arc::new(std::sync::RwLock::new(client)),
            make: Arc::new(move || chat_client(&watched, &watched_url).map(|(client, _)| client)),
            opens,
            last_ended: LastEnded::default(),
            kept: Kept::default(),
            reading: Arc::new(tokio::sync::Semaphore::new(1)),
            warm_on: Arc::default(),
            warm_after: if kept { WARM_AFTER_KEPT } else { WARM_AFTER },
            key_400: false,
            gzip: None,
            anthropic: false,
            url: format!("{}/chat/completions", openai_base(base_url)),
            auth: format!("Bearer {key}"),
            model: model.to_owned(),
            extra: serde_json::Map::new(),
            sees: true,
            declare,
            narrow: std::sync::OnceLock::new(),
            force: std::sync::OnceLock::new(),
            last_sent: Arc::default(),
            last_prefix: std::sync::Mutex::new(None),
        })
    }

    /// The request's body, with the tools declared now, as narrowed for
    /// its messages.
    #[cfg(test)]
    pub(crate) fn body(&self, messages: &[Message]) -> Value {
        self.body_only(messages, None)
    }

    /// [`Self::body`], with only the tools named in `only` when given, and
    /// then never narrowed: a held line's round is told those alone.
    fn body_only(&self, messages: &[Message], only: Option<&[&str]>) -> Value {
        self.body_without(messages, only, &[])
    }

    /// [`Self::body_only`], never declaring the tools named in `without`.
    fn body_without(&self, messages: &[Message], only: Option<&[&str]>, without: &[&str]) -> Value {
        let mut body = json!({"model": self.model, "stream": true, "messages": messages});
        let mut declared = self.declared(messages, only, without);
        let forced = only
            .is_none()
            .then(|| self.forced_among(messages, &declared))
            .flatten();
        if let Some(Forced { name, only, fields }) = forced
            && let Some(tool) = declared.iter_mut().find(|tool| tool.name == name)
        {
            if let Some(fields) = fields {
                kept_fields(tool, fields);
            }
            if let Some(only) = only {
                pinned(tool, only);
            }
        }
        let tools = functions(&declared);
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
        }
        if let Some(Forced { name, .. }) = forced {
            body["tool_choice"] = json!({"type": "function", "function": {"name": name}});
        }
        // The configuration refuses any of the request's own fields here.
        for (field, value) in &self.extra {
            if body.get(field).is_none() {
                body[field] = value.clone();
            }
        }
        body
    }

    /// The tools a request on `messages` is given: those declared now but
    /// `without`, then only those in `only`, or else as narrowed.
    fn declared(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
        without: &[&str],
    ) -> Vec<lamp_gemini::Tool> {
        let mut declared = (self.declare)();
        if let Some(port) = self.gesture.get() {
            port.declare(&mut declared);
        }
        declared.retain(|tool| !without.contains(&tool.name.as_str()));
        if let Some(only) = only {
            declared.retain(|tool| only.contains(&tool.name.as_str()));
        } else if let Some(narrow) = self.narrow.get() {
            declared = narrow(declared, messages);
        }
        declared
    }

    /// Whether a request on `messages`, never declaring `without`, is given
    /// the function `name` (`LAMP_MEMORY_REPLACES`'s turn line, #2510).
    pub fn declares(&self, messages: &[Message], without: &[&str], name: &str) -> bool {
        self.declared(messages, None, without)
            .iter()
            .any(|tool| tool.name == name)
    }

    /// The function a request on `messages`, never declaring `without`,
    /// must call, by name ([`Self::forcing`]): none when nothing is forced
    /// or the one forced isn't given. Round 1's journal line (#8022).
    pub fn forced(&self, messages: &[Message], without: &[&str]) -> Option<&'static str> {
        self.forced_among(messages, &self.declared(messages, None, without))
            .map(|forced| forced.name)
    }

    /// The function a request on `messages`, given `declared`, must call
    /// ([`Self::forcing`]), when it is among them.
    fn forced_among(&self, messages: &[Message], declared: &[lamp_gemini::Tool]) -> Option<Forced> {
        self.force
            .get()
            .and_then(|force| force(messages))
            .filter(|forced| declared.iter().any(|tool| tool.name == forced.name))
    }

    /// A request's bytes and tool count on `messages`, as
    /// [`Self::send_watched`] would make it now and its journal line counts
    /// them (`LAMP_CUT_IN_PROMPT_LOG`, #6218).
    pub fn measured(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
        without: &[&str],
    ) -> (usize, usize) {
        let body = self.body_without(messages, only, without);
        let tools = body["tools"].as_array().map_or(0, Vec::len);
        (body.to_string().len(), tools)
    }

    /// The request as [`Self::send`] makes it, for a probe that makes it
    /// by hand (`probe-cascade --wire`): its URL, its authorization and
    /// its body.
    pub(crate) fn wire(&self, messages: &[Message]) -> (&str, &str, Value) {
        (&self.url, &self.auth, self.body_only(messages, None))
    }

    pub async fn send(&self, messages: &[Message]) -> Result<ChatStream> {
        self.send_only(messages, None).await
    }

    /// [`Self::send`], told only the tools named in `only`, when given.
    pub async fn send_only(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
    ) -> Result<ChatStream> {
        self.send_without(messages, only, &[]).await
    }

    /// [`Self::send_only`], never declaring the tools named in `without`.
    pub async fn send_without(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
        without: &[&str],
    ) -> Result<ChatStream> {
        self.send_watched(messages, only, without, None).await
    }

    /// [`Self::send_without`], saying how far it gets to `watch`, and on a
    /// client and a connection of its own when `watch` asks for one
    /// ([`Watch::on_a_new_connection`]), whose request neither the warm nor the
    /// next request's journal line counts as this client's.
    pub async fn send_watched(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
        without: &[&str],
        watch: Option<&Watch>,
    ) -> Result<ChatStream> {
        let body = self.body_without(messages, only, without);
        let offer = self.gesture.get().and_then(|port| {
            body["tools"]
                .as_array()?
                .iter()
                .find(|tool| tool["function"]["name"] == "gesture")?;
            port.offer(lamp_ipc::monotonic_us())
        });
        let own = match watch.and_then(Watch::own_opens) {
            Some(opens) => Some((fresh_client_watched(&opens, &self.url)?, opens)),
            None => None,
        };
        let kept_client = current(&self.client);
        let (client, opens) = match &own {
            Some((client, opens)) => (client, opens),
            None => (&kept_client, &self.opens),
        };
        let second = own.is_some();
        // A first try right after an answer's `Done` waits briefly for its
        // body's end, so it takes that connection (#9658). Said with its
        // outcome, and before `asked`, so the service's own time to begin is
        // told apart (the Reviewer-lead's P3-a on #10339).
        if !second && self.reading.available_permits() == 0 {
            let waited = std::time::Instant::now();
            let ended = tokio::time::timeout(AFTER_DONE_HANDOFF, self.reading.acquire())
                .await
                .is_ok_and(|permit| permit.is_ok());
            // The read's own outcome, stored before it lets the permit go: a read that failed, passed its bound
            // or met `connection: close` ended without giving the connection back (the Reviewer-lead's P3-1 on
            // #10339).
            let back = ended && self.kept.load(std::sync::atomic::Ordering::Acquire);
            eprintln!(
                "lamp-voice second: chat: waited {} ms for the last answer's end: {}",
                waited.elapsed().as_millis(),
                match (ended, back) {
                    (true, true) => "ended, its connection back",
                    (true, false) => "ended, its connection not kept",
                    (false, _) => "not yet, the chat goes on without it",
                }
            );
        }
        let asked = std::time::Instant::now();
        let before = self
            .last_sent
            .lock()
            .ok()
            .and_then(|mut last| if second { *last } else { last.replace(asked) });
        let prefix = Prefix::of(&body);
        let prefix_before = self
            .last_prefix
            .lock()
            .ok()
            .and_then(|mut last| if second { *last } else { last.replace(prefix) });
        let opened_before = opens.began();
        let mut going = std::pin::pin!(super::post_chat(
            client,
            &self.url,
            ("authorization", &self.auth),
            &body,
            self.key_400,
            self.gzip.as_deref(),
        ));
        // One poll sets it going: there the client takes a kept connection, or
        // begins to open a new one. It says so for a request that never
        // answers too, which waiting for its response would not.
        let wire = super::super::stage_clocks::Wire::post_polled();
        let polled =
            std::future::poll_fn(|context| std::task::Poll::Ready(going.as_mut().poll(context)))
                .await;
        let new = opens.began() != opened_before;
        if !second {
            let ended = self.last_ended.lock().ok().and_then(|ended| *ended);
            eprintln!(
                "lamp-voice second: {}",
                connection_told(new, ended.map(|at| asked.duration_since(at)))
            );
        }
        if let Some(watch) = watch {
            watch.reach().went(new.then(|| opens.clone()));
        }
        let response = match polled {
            std::task::Poll::Ready(response) => response,
            std::task::Poll::Pending => going.await,
        }?;
        if let Some(watch) = watch {
            watch.reach().answer_began();
        }
        if let Some(wire) = &wire {
            wire.success_headers();
        }
        // What was asked and how soon the service began to answer, without
        // words (#1712, the first builder at 18:26: the chat's first event
        // came in 0.9 to 1.9 s on lamp-4ace, 0.7 s from the probe).
        eprintln!(
            "lamp-voice second: {}{}",
            asked_told(
                &body,
                asked.elapsed(),
                before.map(|at| asked.duration_since(at))
            ) + &prefix_told(prefix, prefix_before),
            if second { "; the second try" } else { "" }
        );
        Ok(ChatStream {
            offer,
            wire,
            response: Some(response),
            body_ended: false,
            kept: (!second).then(|| self.kept.clone()),
            reading: (!second).then(|| self.reading.clone()),
            rewarm: (!second && self.warm_on.load(std::sync::atomic::Ordering::Acquire))
                .then(|| self.rewarm()),
            lines: Lines::default(),
            deltas: Deltas::default(),
            ready: Vec::new(),
            done: false,
            asked,
            first: None,
            last_ended: (!second).then(|| self.last_ended.clone()),
            model: self.model.clone(),
        })
    }
}

/// A chat request in the journal's words: its size, its messages and tools,
/// how soon its answer began (the response's headers), and how long before
/// it the last request went, which says whether its connection was kept.
fn asked_told(
    body: &Value,
    began: std::time::Duration,
    since_last: Option<std::time::Duration>,
) -> String {
    let count = |field: &str| body[field].as_array().map_or(0, Vec::len);
    format!(
        "chat request {} bytes, {} messages, {} tools; its answer began in {} ms; {}",
        body.to_string().len(),
        count("messages"),
        count("tools"),
        began.as_millis(),
        since_last.map_or(
            "the first request of this client".to_owned(),
            |since| format!("the last request {} s before", since.as_secs())
        )
    )
}

/// The connection a chat request went on, in the journal's words: a new one, or
/// one kept, as the client's connector shows, and how long before it the client's
/// last answer or warm ended, which a kept connection has been idle since, as
/// the pool gives back the one it had last. It never says whether that
/// connection still leads anywhere.
fn connection_told(new: bool, since_ended: Option<std::time::Duration>) -> String {
    let which = if new {
        "new"
    } else {
        "kept, no new one opened for this request"
    };
    let since = since_ended.map_or(
        "no answer or warm has ended on this client".to_owned(),
        |since| {
            format!(
                "the client's last answer or warm ended {} s before",
                since.as_secs()
            )
        },
    );
    format!("chat connection: {which}; {since}")
}

/// An answer or a warm on this client ended, now.
fn told_ended(last_ended: &LastEnded) {
    if let Ok(mut ended) = last_ended.lock() {
        *ended = Some(std::time::Instant::now());
    }
}

/// Whether a request's tools and first message are the last request's, for
/// its journal line; nothing for a client's first request.
fn prefix_told(now: Prefix, before: Option<Prefix>) -> String {
    let Some(before) = before else {
        return String::new();
    };
    match (now.tools == before.tools, now.first == before.first) {
        (true, true) => "; its tools and first message as the last request's",
        (true, false) => "; its tools as the last request's, its first message not",
        (false, true) => "; its first message as the last request's, its tools not",
        (false, false) => "; neither its tools nor its first message as the last request's",
    }
    .to_owned()
}

/// A `usage`'s prompt tokens and those the service's cache held:
/// DeepSeek's `prompt_cache_hit_tokens`, or OpenAI's form,
/// `prompt_tokens_details.cached_tokens`.
pub fn cache_counts(usage: Option<&Value>) -> (Option<u64>, Option<u64>) {
    let count = |pointer: &str| usage?.pointer(pointer)?.as_u64();
    (
        count("/prompt_tokens"),
        count("/prompt_cache_hit_tokens").or_else(|| count("/prompt_tokens_details/cached_tokens")),
    )
}

/// An answer in the journal's words, when it has ended (#1712, the first
/// builder at 18:56): when its first words or call came and when it ended,
/// after the request went, and the service's count of its tokens, with how
/// many of the prompt's its cache held. DeepSeek says that as
/// `prompt_cache_hit_tokens`, OpenAI's form as
/// `prompt_tokens_details.cached_tokens`. Never its words.
fn answer_told(
    usage: Option<&Value>,
    first: Option<std::time::Duration>,
    ended: std::time::Duration,
) -> String {
    let first = first.map_or("no words or call".to_owned(), |first| {
        format!("its first words or call {} ms", first.as_millis())
    });
    let tokens = match usage {
        None => "no usage given".to_owned(),
        Some(usage) => {
            let count = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
            let (prompt, cached) = cache_counts(Some(usage));
            let missed =
                count("/prompt_cache_miss_tokens").or_else(|| prompt?.checked_sub(cached?));
            let said = |count: Option<u64>| count.map_or("?".to_owned(), |n| n.to_string());
            match cached {
                Some(cached) => format!(
                    "{} prompt tokens, {cached} from the cache, {} not; {} completion tokens",
                    said(prompt),
                    said(missed),
                    said(count("/completion_tokens"))
                ),
                None => format!(
                    "{} prompt tokens, the cache not said; {} completion tokens",
                    said(prompt),
                    said(count("/completion_tokens"))
                ),
            }
        }
    };
    format!(
        "chat answer: {first} and its end {} ms after it was asked; {tokens}",
        ended.as_millis()
    )
}

pub struct ChatStream {
    offer: Option<Offer>,
    wire: Option<super::super::stage_clocks::Wire>,
    /// `None` once `Done` has handed it to [`read_to_its_end`].
    response: Option<reqwest::Response>,
    /// The body ended while the answer was read.
    body_ended: bool,
    /// The chat's [`Kept`], told whether the connection went back to the
    /// pool. A second try's never counts, its connection not being kept.
    kept: Option<Kept>,
    /// The chat's read in flight, held by [`read_to_its_end`].
    reading: Option<Arc<tokio::sync::Semaphore>>,
    /// With the chat's warm in use: the warm an answer dropped before its
    /// `Done` starts (#9658).
    rewarm: Option<Rewarm>,
    lines: Lines,
    deltas: Deltas,
    /// Decoded events not yet handed out, newest last.
    ready: Vec<ChatEvent>,
    done: bool,
    /// When the request went, and how long after it the first words or
    /// call came, for [`answer_told`].
    asked: std::time::Instant,
    first: Option<std::time::Duration>,
    /// Told when the answer ends, on a client that keeps its connection.
    last_ended: Option<LastEnded>,
    /// The model asked, for the day's tally ([`crate::day_tally`], #7347).
    model: String,
}

impl ChatStream {
    /// The service's count of the answer's tokens, once the chunk that
    /// carries it has come (the last, with DeepSeek's `include_usage`).
    pub fn usage(&self) -> Option<&Value> {
        self.deltas.usage.as_ref()
    }

    /// Whether the service stopped the answer at its cap on tokens
    /// (`finish_reason` `length`): a stream that ended whole on an answer
    /// that did not.
    pub fn stopped_at_length(&self) -> bool {
        self.deltas.at_length
    }

    /// The next event; `None` after `Done`. Each wait for the service is
    /// bounded by the client's stall limit.
    pub async fn next(&mut self) -> Result<Option<ChatEvent>> {
        loop {
            if !self.ready.is_empty() {
                let event = self.ready.remove(0);
                if let (Some(offer), ChatEvent::ToolCalls(calls)) = (&self.offer, &event) {
                    offer.received(calls);
                }
                return Ok(Some(event));
            }
            if self.done {
                return Ok(None);
            }
            let next = match self.response.as_mut() {
                Some(response) => chunk(response).await?,
                None => None,
            };
            if next.is_none() {
                self.body_ended = true;
            }
            match next {
                Some(bytes) => {
                    for data in self.lines.push(&bytes) {
                        self.ready.extend(self.deltas.data(&data)?);
                    }
                    if self.lines.partial.len() > MAX_LINE {
                        return Err(Error::Protocol("chat stream line length"));
                    }
                }
                None => self.ready.extend(self.deltas.end()?),
            }
            if let Some(wire) = self.wire.take_if(|_| {
                self.ready
                    .iter()
                    .any(|event| matches!(event, ChatEvent::Text(text) if !text.trim().is_empty()))
            }) {
                wire.first_text();
            }
            if self.first.is_none()
                && self
                    .ready
                    .iter()
                    .any(|event| matches!(event, ChatEvent::Text(_) | ChatEvent::ToolCalls(_)))
            {
                self.first = Some(self.asked.elapsed());
            }
            if self.ready.last() == Some(&ChatEvent::Done) {
                self.done = true;
                // The body's end, read off the answer's path, so its connection
                // goes back to the pool for the next chat (#9658).
                if let Some(response) = self.response.take() {
                    read_to_its_end(
                        response,
                        self.body_ended,
                        self.kept.clone(),
                        self.reading.clone(),
                    );
                }
                if let Some(last_ended) = &self.last_ended {
                    told_ended(last_ended);
                }
                eprintln!(
                    "lamp-voice second: {}",
                    answer_told(self.deltas.usage.as_ref(), self.first, self.asked.elapsed())
                );
                // Counted for the day, with LAMP_VOICE_DAY_TALLY=on (#7347).
                crate::day_tally::answered(&self.model, self.deltas.usage.as_ref());
            }
        }
    }
}

/// An answer dropped before its `Done` (a stop, a failed line) loses its
/// connection: no connection is known to be kept (#9658).
impl Drop for ChatStream {
    fn drop(&mut self) {
        if self.response.is_some()
            && !self.body_ended
            && let Some(kept) = &self.kept
        {
            kept.store(false, std::sync::atomic::Ordering::Release);
            // The next chat (a retired early chat's final one, the PM's
            // c7644067392) finds a connection opened ahead (#9658).
            if let Some(rewarm) = self.rewarm.take()
                && let Ok(runtime) = tokio::runtime::Handle::try_current()
            {
                runtime.spawn(async move {
                    if let Some((status, took)) = rewarm.warm(std::time::Duration::ZERO).await {
                        eprintln!(
                            "lamp-voice second: the chat's connection opened ahead in {} ms (HTTP {status}), after an answer dropped before its end",
                            took.as_millis()
                        );
                    }
                });
            }
        }
    }
}

/// What a chat's warm needs, cheap to copy, so an answer dropped before its
/// `Done` can warm the connection without its chat ([`ChatStream`]'s `Drop`).
struct Rewarm {
    client: Shared,
    make: Make,
    models: String,
    headers: Vec<(&'static str, String)>,
    last_sent: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    kept: Kept,
    last_ended: LastEnded,
}

impl Rewarm {
    /// The warm ([`Chat::warm`]): due after `after` with a connection kept,
    /// at once with none. Read whole, it keeps one.
    async fn warm(&self, after: std::time::Duration) -> Option<(u16, std::time::Duration)> {
        let after = if self.kept.load(std::sync::atomic::Ordering::Acquire) {
            after
        } else {
            std::time::Duration::ZERO
        };
        let headers: Vec<(&'static str, &str)> = self
            .headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        // Raced over the chat's client and `WARM_RACE` - 1 more, each with a
        // pool of its own: the chat keeps the winner's, with its connection
        // (#9658; the Reviewer-lead's HOLD on #10371).
        let mut clients = vec![current(&self.client)];
        clients.extend((1..super::WARM_RACE).filter_map(|_| (self.make)().ok()));
        let (winner, (status, took, _, ended, keeps)) = super::warm_get_raced(
            &clients,
            &self.last_sent,
            after,
            &self.models,
            &headers,
            WARM_BYTES,
        )
        .await?;
        if winner != 0
            && let Ok(mut client) = self.client.write()
        {
            *client = clients.swap_remove(winner);
        }
        drop(clients);
        told_ended(&self.last_ended);
        self.kept
            .store(ended && keeps, std::sync::atomic::Ordering::Release);
        Some((status, took))
    }
}

/// The chat's client as it is now (a raced warm may have changed it).
fn current(client: &Shared) -> reqwest::Client {
    client.read().map_or_else(
        |poisoned| poisoned.into_inner().clone(),
        |client| client.clone(),
    )
}

/// After `Done`: the answer's body read to its end in a task of its own,
/// bounded by [`AFTER_DONE_WAIT`] and [`AFTER_DONE_BYTES`], so the connection
/// returns to the client's pool and the next chat takes it, with nothing
/// waiting on it (#9658). Whether it did goes to `kept`.
fn read_to_its_end(
    mut response: reqwest::Response,
    ended: bool,
    kept: Option<Kept>,
    reading: Option<Arc<tokio::sync::Semaphore>>,
) {
    // A response that closes its connection keeps none, read whole or not
    // (Reviewer 3's P3 on #10327).
    let keeps = super::keeps_its_connection(&response);
    let tell = move |back: bool| {
        let back = back && keeps;
        if let Some(kept) = kept {
            kept.store(back, std::sync::atomic::Ordering::Release);
        }
    };
    if ended {
        tell(true);
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        tell(false);
        return;
    };
    // Taken here, before the task runs, so a chat posted at once waits for it.
    // An older read still holding it (up to 2 s) leaves this one unwaited for
    // (the Reviewer-lead's P3-b on #10339): rare, and it costs only a new
    // connection.
    let held = reading.and_then(|reading| reading.try_acquire_owned().ok());
    runtime.spawn(async move {
        let back = tokio::time::timeout(AFTER_DONE_WAIT, async {
            let mut read = 0;
            loop {
                match response.chunk().await {
                    Ok(Some(bytes)) => {
                        read += bytes.len();
                        if read > AFTER_DONE_BYTES {
                            return false;
                        }
                    }
                    Ok(None) => return true,
                    Err(_) => return false,
                }
            }
        })
        .await
        .unwrap_or(false);
        // The connection is back in the pool once the response is dropped.
        drop(response);
        tell(back);
        drop(held);
    });
}

/// No completion chunk comes near this; a stream without line ends does.
const MAX_LINE: usize = 1 << 20;

/// Server-sent events' `data:` payloads from bytes cut anywhere.
#[derive(Default)]
pub(crate) struct Lines {
    partial: Vec<u8>,
}

impl Lines {
    /// Bytes of a line not yet ended.
    pub fn pending(&self) -> usize {
        self.partial.len()
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.partial.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(end) = self.partial.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            if let Some(data) = line.trim_end_matches(['\r', '\n']).strip_prefix("data:") {
                out.push(data.trim_start().to_owned());
            }
        }
        out
    }
}

#[derive(Default)]
struct Pending {
    id: String,
    name: String,
    arguments: String,
    extra: Option<Value>,
    /// [`ChatEvent::Calling`] went out for it.
    named: bool,
    /// [`ChatEvent::Argued`] went out for it, or its arguments' opening
    /// was read past without a first name.
    argued: bool,
}

/// How far into a call's arguments its first name is looked for: past
/// it, the arguments open with none, and the rest is not read again.
const FIRST_ARGUMENT_WITHIN: usize = 256;

/// The first argument's name in a call's arguments streamed so far, once
/// it is whole (`{"request"` gives `request`); none yet, or none at all.
fn first_argument(arguments: &str) -> Option<String> {
    let rest = arguments.trim_start().strip_prefix('{')?.trim_start();
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut name = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(name),
            '\\' => name.push(chars.next()?),
            c => name.push(c),
        }
    }
    None
}

/// Chunks of the completion to events. Tool calls arrive in fragments
/// keyed by `index` and are handed out whole at the end.
#[derive(Default)]
pub(crate) struct Deltas {
    calls: Vec<Pending>,
    /// A chunk said why the completion stopped (`finish_reason`).
    finished: bool,
    /// That reason was the service's cap on the answer's tokens
    /// (`length`): the stream ended whole, the answer did not.
    at_length: bool,
    /// `reasoning_details` as they came, in order.
    reasoning: Vec<Value>,
    /// A chunk carried the web search's results.
    searched: bool,
    /// The service's count of the answer's tokens (`usage`), from the chunk
    /// that carried it: the last, with DeepSeek's `include_usage`.
    usage: Option<Value>,
}

impl Deltas {
    /// The stream ended. Without `[DONE]` it is whole only if a chunk said
    /// why the completion stopped; otherwise it was cut, and the words so
    /// far are not the answer.
    pub fn end(&mut self) -> Result<Vec<ChatEvent>> {
        if self.finished {
            self.data("[DONE]")
        } else {
            Err(Error::Protocol("chat stream cut"))
        }
    }

    pub fn data(&mut self, data: &str) -> Result<Vec<ChatEvent>> {
        if data == "[DONE]" {
            let mut out = Vec::new();
            if !self.calls.is_empty() {
                if !self.reasoning.is_empty() {
                    out.push(ChatEvent::Reasoning(Value::Array(std::mem::take(
                        &mut self.reasoning,
                    ))));
                }
                out.push(ChatEvent::ToolCalls(self.take_calls()?));
            }
            out.push(ChatEvent::Done);
            return Ok(out);
        }
        let chunk: Value =
            serde_json::from_str(data).map_err(|_| Error::Protocol("chat stream data"))?;
        let mut out = Vec::new();
        let reason = chunk
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str);
        self.finished |= reason.is_some();
        self.at_length |= reason == Some("length");
        if let Some(usage) = chunk.get("usage").filter(|usage| usage.is_object()) {
            self.usage = Some(usage.clone());
        }
        let Some(delta) = chunk.pointer("/choices/0/delta") else {
            return Ok(out);
        };
        if !self.searched
            && delta["annotations"]
                .as_array()
                .is_some_and(|annotations| !annotations.is_empty())
        {
            self.searched = true;
            out.push(ChatEvent::Searched);
        }
        if let Some(details) = delta["reasoning_details"].as_array() {
            if self.reasoning.len() + details.len() > 256 {
                return Err(Error::Protocol("reasoning details"));
            }
            self.reasoning.extend(details.iter().cloned());
        }
        if let Some(text) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            out.push(ChatEvent::Text(text.to_owned()));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let id = call["id"].as_str().filter(|id| !id.is_empty());
            let mut index = call["index"].as_u64().unwrap_or(0) as usize;
            // A whole new call at an index already taken by another (a
            // service that sends each call whole, without its own index) is
            // the next call, not more of that one.
            if let Some(id) = id
                && self
                    .calls
                    .get(index)
                    .is_some_and(|pending| !pending.id.is_empty() && pending.id != id)
            {
                index = self.calls.len();
            }
            if index >= MOST_CALLS {
                return Err(Error::Protocol("tool call index"));
            }
            if self.calls.len() <= index {
                self.calls.resize_with(index + 1, Pending::default);
            }
            let pending = &mut self.calls[index];
            if let Some(id) = id {
                pending.id = id.to_owned();
            }
            if let Some(extra) = call.get("extra_content").filter(|extra| extra.is_object()) {
                pending.extra = Some(extra.clone());
            }
            if let Some(name) = call.pointer("/function/name").and_then(Value::as_str) {
                pending.name.push_str(name);
            }
            if let Some(part) = call.pointer("/function/arguments").and_then(Value::as_str) {
                pending.arguments.push_str(part);
            }
            if !pending.named && !pending.name.is_empty() && !pending.arguments.is_empty() {
                pending.named = true;
                out.push(ChatEvent::Calling(as_make_name(&pending.name)));
            }
            if pending.named && !pending.argued {
                if let Some(first) = first_argument(&pending.arguments) {
                    pending.argued = true;
                    let first = if pending.name == crate::made_change::FUNCTION {
                        crate::made_change::as_make_argument(&first).to_owned()
                    } else {
                        first
                    };
                    out.push(ChatEvent::Argued(as_make_name(&pending.name), first));
                } else if pending.arguments.len() > FIRST_ARGUMENT_WITHIN {
                    pending.argued = true;
                }
            }
        }
        Ok(out)
    }

    fn take_calls(&mut self) -> Result<Vec<ToolCall>> {
        std::mem::take(&mut self.calls)
            .into_iter()
            .filter(|call| !call.name.is_empty())
            .enumerate()
            .map(|(index, call)| {
                let args = if call.arguments.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&call.arguments)
                        .map_err(|_| Error::Protocol("tool call arguments"))?
                };
                // `change_skill` is read as the `make_skill` call it is run
                // as ([`crate::made_change::as_make`]).
                let (name, args) = match crate::made_change::as_make(&call.name, &args) {
                    Some(made) => (crate::made_skill::MAKE.to_owned(), made),
                    None => (call.name, args),
                };
                Ok(ToolCall {
                    // Its result is matched to it by id: one is made for a
                    // call that came without.
                    id: if call.id.is_empty() {
                        format!("call_{index}")
                    } else {
                        call.id
                    },
                    name,
                    args,
                    extra: call.extra,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::post;
    use super::*;

    /// A loopback HTTP/1.1 service answering each connection with the next of
    /// `answers` (a status line's code), every one `connection: close`; what
    /// each request carried comes back as (compressed, body bytes).
    async fn gzip_service(
        answers: Vec<u16>,
    ) -> (String, tokio::task::JoinHandle<Vec<(bool, Vec<u8>)>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for status in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                let mut buffer = vec![0; 65536];
                let (head_end, length) = loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    data.extend_from_slice(&buffer[..n]);
                    if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .map(|v| v.trim().parse::<usize>().unwrap())
                            .unwrap();
                        break (end + 4, length);
                    }
                };
                while data.len() < head_end + length {
                    let n = socket.read(&mut buffer).await.unwrap();
                    data.extend_from_slice(&buffer[..n]);
                }
                let head = String::from_utf8_lossy(&data[..head_end]).to_lowercase();
                seen.push((
                    head.contains("content-encoding: gzip"),
                    data[head_end..head_end + length].to_vec(),
                ));
                let body = if status == 200 { "{}" } else { "" };
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
            seen
        });
        (url, server)
    }

    fn gzip_body() -> Value {
        json!({"model": "m", "messages": [{"role": "user", "content": "a long enough line ".repeat(200)}]})
    }

    async fn ask(url: &str, latch: Option<&std::sync::atomic::AtomicBool>) -> Result<u16> {
        let (client, _) = chat_client(&Opens::default(), url).unwrap();
        super::super::post_chat(
            &client,
            url,
            ("authorization", "Bearer k"),
            &gzip_body(),
            false,
            latch,
        )
        .await
        .map(|response| response.status().as_u16())
    }

    /// #9658: a compressed body reads back as the same JSON, and a 415 or a
    /// 400 to it that the same request plain gets past latches compression
    /// off for that client alone.
    #[tokio::test]
    async fn a_refusal_the_plain_request_gets_past_latches_compression_off() {
        use std::io::Read;
        for refusal in [415, 400] {
            let latch = std::sync::atomic::AtomicBool::new(false);
            let (url, server) = gzip_service(vec![200, refusal, 200, 200]).await;
            assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
            assert!(!latch.load(std::sync::atomic::Ordering::Relaxed));
            assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
            assert!(
                latch.load(std::sync::atomic::Ordering::Relaxed),
                "{refusal}"
            );
            assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
            let seen = server.await.unwrap();
            let compressed: Vec<bool> = seen.iter().map(|(g, _)| *g).collect();
            // compressed and taken; compressed and refused; the same plain; then plain
            assert_eq!(compressed, [true, true, false, false], "{refusal}");
            let mut first = String::new();
            flate2::read::GzDecoder::new(&seen[0].1[..])
                .read_to_string(&mut first)
                .unwrap();
            assert_eq!(first, gzip_body().to_string());
            assert_eq!(seen[2].1, gzip_body().to_string().into_bytes());
        }
    }

    /// A 400 the plain request gets too is the request's own: compression stays
    /// on, and the next request goes compressed again.
    #[tokio::test]
    async fn a_400_to_both_bodies_leaves_compression_on() {
        let latch = std::sync::atomic::AtomicBool::new(false);
        let (url, server) = gzip_service(vec![400, 400, 200]).await;
        assert!(matches!(
            ask(&url, Some(&latch)).await,
            Err(Error::Status(400))
        ));
        assert!(!latch.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
        let compressed: Vec<bool> = server.await.unwrap().iter().map(|(g, _)| *g).collect();
        assert_eq!(compressed, [true, false, true]);
    }

    /// Reviewer 1's HOLD on #10289: a relay that can't read a compressed body
    /// may answer 422 or a 5xx, not 400 or 415. Any answer but a 2xx or a 429
    /// is asked again plain, once, and compression is latched off for that
    /// client when the plain one is taken.
    #[tokio::test]
    async fn any_refusal_but_429_the_plain_request_gets_past_latches_compression_off() {
        for refusal in [422, 500, 502] {
            let latch = std::sync::atomic::AtomicBool::new(false);
            let (url, server) = gzip_service(vec![refusal, 200, 200]).await;
            assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200, "{refusal}");
            assert!(
                latch.load(std::sync::atomic::Ordering::Relaxed),
                "{refusal}"
            );
            assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
            let compressed: Vec<bool> = server.await.unwrap().iter().map(|(g, _)| *g).collect();
            // compressed and refused; the same plain; then plain
            assert_eq!(compressed, [true, false, false], "{refusal}");
        }
    }

    /// A 429 is the service's limit, not the body's: it isn't asked again
    /// plain. A 5xx to both bodies is the request's own: compression stays on.
    /// A client not on the relay never compresses.
    #[tokio::test]
    async fn a_429_or_a_5xx_to_both_leaves_compression_on_and_an_own_key_client_never_compresses() {
        let latch = std::sync::atomic::AtomicBool::new(false);
        let (url, server) = gzip_service(vec![429, 502, 502, 200, 200]).await;
        assert!(ask(&url, Some(&latch)).await.is_err());
        assert!(!latch.load(std::sync::atomic::Ordering::Relaxed));
        assert!(matches!(
            ask(&url, Some(&latch)).await,
            Err(Error::Status(502))
        ));
        assert!(!latch.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(ask(&url, Some(&latch)).await.unwrap(), 200);
        assert_eq!(ask(&url, None).await.unwrap(), 200);
        let compressed: Vec<bool> = server.await.unwrap().iter().map(|(g, _)| *g).collect();
        // 429: compressed, not asked again; 502 compressed, then plain; compressed; own key plain
        assert_eq!(compressed, [true, true, false, true, false]);
        let off = Chat::with("https://relay.example", "m", "k", Arc::new(Vec::new)).unwrap();
        assert!(off.gzip.is_none());
        assert!(off.on_the_relay(false).gzip.is_none());
        let on = Chat::with("https://relay.example", "m", "k", Arc::new(Vec::new))
            .unwrap()
            .on_the_relay(true);
        assert!(on.gzip.is_some());
    }

    /// #1712: as a line begins, a chat idle past `WARM_AFTER` opens its
    /// connection with a GET of `models`; one used lately, or warmed just
    /// now, is not asked again.
    #[tokio::test]
    async fn an_idle_chat_opens_its_connection_ahead_and_a_busy_one_does_not() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        let server = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut read = vec![0; 4096];
            let n = socket.read(&mut read).await.unwrap();
            let head = String::from_utf8_lossy(&read[..n]).to_string();
            seen.lock()
                .unwrap()
                .push(head.lines().next().unwrap_or_default().to_owned());
            assert!(head.contains("authorization: Bearer k"), "{head}");
            let body = r#"{"data":[]}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let chat = Chat::with(
            &format!("http://{address}/v1"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        let (status, _) = chat.warm().await.expect("warmed");
        assert_eq!(status, 200);
        assert_eq!(*asked.lock().unwrap(), ["GET /v1/models HTTP/1.1"]);
        // Just warmed: not asked again.
        assert!(chat.warm().await.is_none());
        server.await.unwrap();
    }

    /// #1712, the first builder at 18:26: a chat request is journaled by its
    /// size and counts, how soon its answer began, and the gap since the
    /// last request; never its words.
    #[test]
    fn a_chat_request_is_journaled_without_words() {
        let body = json!({
            "model": "m",
            "messages": [{"role": "user", "content": "secret words"}],
            "tools": [{"type": "function"}, {"type": "function"}],
        });
        let told = asked_told(
            &body,
            std::time::Duration::from_millis(412),
            Some(std::time::Duration::from_secs(95)),
        );
        assert_eq!(
            told,
            format!(
                "chat request {} bytes, 1 messages, 2 tools; its answer began in 412 ms; the last request 95 s before",
                body.to_string().len()
            )
        );
        assert!(!told.contains("secret"));
        assert!(
            asked_told(&json!({}), std::time::Duration::ZERO, None)
                .ends_with("the first request of this client")
        );
    }

    /// #1712, the first builder at 18:56: a request's line says whether its
    /// tools and first message are the last request's, which a prompt
    /// cache needs; never its words.
    #[test]
    fn a_requests_line_says_whether_its_tools_and_first_message_are_the_last_ones() {
        let body = |first: &str, tool: &str| {
            json!({
                "messages": [{"role": "system", "content": first}, {"role": "user", "content": "secret words"}],
                "tools": [{"type": "function", "function": {"name": tool}}],
            })
        };
        let before = Prefix::of(&body("You are Lamp.", "light_on"));
        assert_eq!(prefix_told(before, None), "");
        assert_eq!(
            prefix_told(Prefix::of(&body("You are Lamp.", "light_on")), Some(before)),
            "; its tools and first message as the last request's"
        );
        assert_eq!(
            prefix_told(Prefix::of(&body("It is noon.", "light_on")), Some(before)),
            "; its tools as the last request's, its first message not"
        );
        assert_eq!(
            prefix_told(
                Prefix::of(&body("You are Lamp.", "light_off")),
                Some(before)
            ),
            "; its first message as the last request's, its tools not"
        );
        assert_eq!(
            prefix_told(Prefix::of(&body("It is noon.", "light_off")), Some(before)),
            "; neither its tools nor its first message as the last request's"
        );
        // Another user message changes neither.
        let mut later = body("You are Lamp.", "light_on");
        later["messages"][1]["content"] = json!("other words");
        assert_eq!(Prefix::of(&later), before);
    }

    /// #1712, the first builder at 18:56: the answer's usage is kept from
    /// the chunk that carries it, which has no choices, and told with the
    /// cache's part, as DeepSeek or OpenAI's form says it.
    #[test]
    fn an_answers_usage_is_kept_and_told_with_the_caches_part() {
        let mut deltas = Deltas::default();
        let mut events = deltas
            .data(r#"{"choices":[{"delta":{"content":"Hi."},"finish_reason":"stop"}]}"#)
            .unwrap();
        events.extend(
            deltas
                .data(r#"{"choices":[],"usage":{"prompt_tokens":8123,"completion_tokens":42,"prompt_cache_hit_tokens":7936,"prompt_cache_miss_tokens":187}}"#)
                .unwrap(),
        );
        events.extend(deltas.data("[DONE]").unwrap());
        assert_eq!(events, [ChatEvent::Text("Hi.".into()), ChatEvent::Done]);
        let ms = std::time::Duration::from_millis;
        assert_eq!(
            answer_told(deltas.usage.as_ref(), Some(ms(812)), ms(1430)),
            "chat answer: its first words or call 812 ms and its end 1430 ms after it was asked; 8123 prompt tokens, 7936 from the cache, 187 not; 42 completion tokens"
        );
        let openai = json!({"prompt_tokens": 900, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": 768}});
        assert!(
            answer_told(Some(&openai), Some(ms(5)), ms(9))
                .ends_with("; 900 prompt tokens, 768 from the cache, 132 not; 5 completion tokens")
        );
        assert!(
            answer_told(Some(&json!({"prompt_tokens": 900})), None, ms(9)).ends_with(
                "no words or call and its end 9 ms after it was asked; 900 prompt tokens, the cache not said; ? completion tokens"
            )
        );
        assert!(answer_told(None, None, ms(9)).ends_with("; no usage given"));
    }

    /// The day's tally replayed from the journal (#7664) reads this line's
    /// tokens back as the live tally counts them, in every form it takes.
    #[test]
    fn the_replayed_tally_reads_an_answers_line_back() {
        use crate::day_tally::{Model, replay};
        let ms = std::time::Duration::from_millis;
        let day = replay::day_named("2026-11-18").unwrap();
        let counted = |usage: Option<Value>| {
            let line = format!(
                "2026-11-18T10:00:00+0700 lamp-52e6 lamp-voice[7]: lamp-voice second: {}",
                answer_told(usage.as_ref(), Some(ms(5)), ms(9))
            );
            replay::replayed([line.as_str()], day).all()
        };
        let model = |prompt, cached, completion, uncounted| Model {
            answers: 1,
            uncounted,
            prompt_tokens: prompt,
            cached_tokens: cached,
            completion_tokens: completion,
        };
        let deepseek = json!({"prompt_tokens": 8123, "completion_tokens": 42, "prompt_cache_hit_tokens": 7936, "prompt_cache_miss_tokens": 187});
        assert_eq!(counted(Some(deepseek)), model(8123, 7936, 42, 0));
        let openai = json!({"prompt_tokens": 900, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": 768}});
        assert_eq!(counted(Some(openai)), model(900, 768, 5, 0));
        assert_eq!(
            counted(Some(json!({"prompt_tokens": 900}))),
            model(900, 0, 0, 0)
        );
        assert_eq!(counted(Some(json!({}))), model(0, 0, 0, 1));
        assert_eq!(counted(None), model(0, 0, 0, 1));
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Feed recorded bytes cut at every `|`.
    fn events(recorded: &str) -> Vec<ChatEvent> {
        let mut lines = Lines::default();
        let mut deltas = Deltas::default();
        recorded
            .split('|')
            .flat_map(|piece| lines.push(piece.as_bytes()))
            .flat_map(|data| deltas.data(&data).unwrap())
            .collect()
    }

    #[test]
    fn text_split_across_chunks_comes_out_whole() {
        let recorded = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\r\n\r\n\
            da|ta: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
            data: {\"choices\":[{\"del|ta\":{\"content\":\"lo.\"}}]}\n\n\
            : keep-alive comment\n\n\
            data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
            data: [DO|NE]\n\n";
        assert_eq!(
            events(recorded),
            [
                ChatEvent::Text("Hel".into()),
                ChatEvent::Text("lo.".into()),
                ChatEvent::Done
            ]
        );
    }

    /// #8008: a `change_skill` call is read as the `make_skill` call it is
    /// run as, as it streams and whole (its `name` first a change's, never
    /// a new make's), and given back in the history as the model made it.
    #[test]
    fn a_change_skill_call_is_read_as_make_skills_and_given_back_as_made() {
        let recorded = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_c","type":"function","function":{"name":"change_skill","arguments":"{\"name\": \"rain"}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":" check\", \"request\": \"at seven thirty\"}"}}]}}]}

data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}

data: [DONE]
"#;
        let made = ToolCall {
            id: "call_c".into(),
            name: crate::made_skill::MAKE.into(),
            args: json!({"change": "rain check", "request": "at seven thirty"}),
            extra: None,
        };
        assert_eq!(
            events(recorded),
            [
                ChatEvent::Calling(crate::made_skill::MAKE.into()),
                ChatEvent::Argued(crate::made_skill::MAKE.into(), "change".into()),
                ChatEvent::ToolCalls(vec![made.clone()]),
                ChatEvent::Done
            ]
        );
        assert_eq!(
            crate::make_skill_local::new_make_argument("change"),
            Some(false)
        );
        let history = Message::assistant_calls(None, &[made]);
        let asked = &history.tool_calls[0]["function"];
        assert_eq!(asked["name"], crate::made_change::FUNCTION);
        let args: Value = serde_json::from_str(asked["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(
            args,
            json!({"name": "rain check", "request": "at seven thirty"})
        );
    }

    #[test]
    fn tool_call_fragments_are_joined_by_index() {
        let recorded = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"the_time","arguments":""}}]}}]}
|
data: {"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_b","function":{"name":"remember","arguments":"{\"fa"}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":1,"function":{"arguments":"ct\": \"likes "}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":1,"function":{"arguments":"tea\"}"}}]}}]}

data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}

data: [DONE]
"#;
        // Named as its arguments begin, and its first argument once whole,
        // before the calls whole; the call with none is named only with
        // them.
        assert_eq!(
            events(recorded),
            [
                ChatEvent::Calling("remember".into()),
                ChatEvent::Argued("remember".into(), "fact".into()),
                ChatEvent::ToolCalls(vec![
                    ToolCall {
                        id: "call_a".into(),
                        name: "the_time".into(),
                        args: json!({}),
                        extra: None,
                    },
                    ToolCall {
                        id: "call_b".into(),
                        name: "remember".into(),
                        args: json!({"fact": "likes tea"}),
                        extra: None,
                    },
                ]),
                ChatEvent::Done
            ]
        );
    }

    /// A tool the executive offers after the worker started is declared
    /// from the next request on, and one it takes away is not.
    #[test]
    fn the_tools_are_declared_as_they_stand_at_each_request() {
        let offered: Arc<std::sync::Mutex<Vec<lamp_gemini::Tool>>> = Arc::default();
        let now = offered.clone();
        let chat = Chat::with(
            "http://127.0.0.1:9/v1/",
            "m",
            "k",
            Arc::new(move || now.lock().unwrap().clone()),
        )
        .unwrap();
        let asked = [Message::user("Lights on.")];
        assert!(chat.body(&asked).get("tools").is_none());
        *offered.lock().unwrap() = serde_json::from_value(json!([
            {"name": "light_on", "description": "Light on.", "parameters": {"type": "object", "properties": {}}}
        ]))
        .unwrap();
        assert_eq!(
            chat.body(&asked)["tools"][0]["function"]["name"],
            "light_on"
        );
        offered.lock().unwrap().clear();
        assert!(chat.body(&asked).get("tools").is_none());
    }

    /// A held line's round is told only the functions done though its
    /// answer is held, never narrowed: none, when the
    /// lamp has none of them.
    #[test]
    fn a_round_told_only_some_functions_declares_those_alone() {
        let offered: Vec<lamp_gemini::Tool> = serde_json::from_value(json!([
            {"name": "dance", "description": "Dance."},
            {"name": "reports_stop", "description": "Stop the reports."}
        ]))
        .unwrap();
        let chat = Chat::with(
            "http://127.0.0.1:9/v1/",
            "m",
            "k",
            Arc::new(move || offered.clone()),
        )
        .unwrap();
        // A narrow that keeps nothing: the held round is not narrowed.
        chat.narrowing(Arc::new(|_, _| Vec::new()));
        let asked = [Message::user("Stop sending reports.")];
        let names = |body: Value| -> Vec<String> {
            body["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
                .collect()
        };
        assert!(names(chat.body(&asked)).is_empty());
        assert_eq!(
            names(chat.body_only(&asked, Some(&["reports_stop"]))),
            ["reports_stop"]
        );
        assert!(
            chat.body_only(&asked, Some(&["remember"]))
                .get("tools")
                .is_none()
        );
    }

    /// #2265's follow-up: a line held only by a known face's gap is never
    /// told memory's read, whatever else it is told.
    #[test]
    fn a_body_without_leaves_out_only_the_named_functions() {
        let offered: Vec<lamp_gemini::Tool> = serde_json::from_value(json!([
            {"name": "light_on", "description": "Light."},
            {"name": "recall", "description": "Recall."},
            {"name": "remember", "description": "Remember."}
        ]))
        .unwrap();
        let chat = Chat::with(
            "http://127.0.0.1:9/v1/",
            "m",
            "k",
            Arc::new(move || offered.clone()),
        )
        .unwrap();
        let names = |body: Value| -> Vec<String> {
            body["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
                .collect()
        };
        let asked = [Message::user("And what else?")];
        assert_eq!(
            names(chat.body_only(&asked, None)),
            ["light_on", "recall", "remember"]
        );
        assert_eq!(
            names(chat.body_without(&asked, None, &["recall"])),
            ["light_on", "remember"]
        );
    }

    /// #1712, the first builder at 18:56: a narrowed chat's request is
    /// given the tools its narrow keeps for that request's messages.
    #[test]
    fn a_narrowed_chat_is_given_what_its_narrow_keeps_for_the_messages() {
        let tool = |name: &str| lamp_gemini::Tool {
            name: name.into(),
            description: "A tool.".into(),
            parameters: None,
            silent: false,
        };
        let chat = Chat::with(
            "http://127.0.0.1:9/v1/",
            "m",
            "k",
            Arc::new(move || vec![tool("light_on"), tool("remember")]),
        )
        .unwrap();
        let names = |body: Value| -> Vec<String> {
            body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
                .collect()
        };
        let one = [Message::user("Lights on.")];
        let two = [Message::user("Lights on."), Message::assistant("On.")];
        assert_eq!(names(chat.body(&one)), ["light_on", "remember"]);
        chat.narrowing(Arc::new(|declared, messages| {
            declared.into_iter().take(messages.len()).collect()
        }));
        assert_eq!(names(chat.body(&one)), ["light_on"]);
        assert_eq!(names(chat.body(&two)), ["light_on", "remember"]);
        // What a turn's journal line says was given (#2510): as narrowed,
        // and never what is left out.
        assert!(!chat.declares(&one, &[], "remember"));
        assert!(chat.declares(&two, &[], "remember"));
        assert!(!chat.declares(&two, &["remember"], "remember"));
        // Set once.
        chat.narrowing(Arc::new(|_, _| Vec::new()));
        assert_eq!(names(chat.body(&one)), ["light_on"]);
    }

    /// An end without `[DONE]` is whole after a `finish_reason`, and cut
    /// before one.
    #[test]
    fn a_stream_ended_without_done_is_whole_only_after_a_finish_reason() {
        let mut deltas = Deltas::default();
        deltas
            .data(r#"{"choices":[{"delta":{"content":"It is"},"finish_reason":null}]}"#)
            .unwrap();
        assert_eq!(
            deltas.end().unwrap_err(),
            Error::Protocol("chat stream cut")
        );
        let mut deltas = Deltas::default();
        deltas
            .data(r#"{"choices":[{"delta":{"content":"It is noon."},"finish_reason":null}]}"#)
            .unwrap();
        deltas
            .data(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#)
            .unwrap();
        assert!(!deltas.at_length);
        assert_eq!(deltas.end().unwrap(), [ChatEvent::Done]);
        // Stopped at the service's cap on tokens: whole as a stream, told
        // as stopped at its length.
        let mut deltas = Deltas::default();
        deltas
            .data(r#"{"choices":[{"delta":{"content":"It is"},"finish_reason":"length"}]}"#)
            .unwrap();
        assert!(deltas.at_length);
        assert_eq!(deltas.end().unwrap(), [ChatEvent::Done]);
    }

    /// `LAMP_SECOND_CHAT=gemini`: Google's OpenAI-compatible endpoint, the
    /// key as a bearer token, thinking at its floor, the lamp's tools and a
    /// look's picture as an image part, as the configured chat sends them.
    #[test]
    fn gemini_is_asked_at_its_openai_endpoint_with_minimal_thinking() {
        let tools: Vec<lamp_gemini::Tool> = serde_json::from_value(json!([
            {"name": "light_on", "description": "Light on."}
        ]))
        .unwrap();
        let chat = Chat::gemini(
            "https://generativelanguage.googleapis.com/v1beta/",
            "gemini-3.6-flash",
            "g-key",
            Arc::new(move || tools.clone()),
        )
        .unwrap();
        assert_eq!(
            chat.url,
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        );
        assert_eq!(chat.auth, "Bearer g-key");
        let body = chat.body(&[Message::user_seeing("What is this?", &[0xff, 0xd8])]);
        assert_eq!(body["model"], "gemini-3.6-flash");
        assert_eq!(body["reasoning_effort"], "minimal");
        assert_eq!(body["stream"], true);
        assert_eq!(body["tools"][0]["function"]["name"], "light_on");
        assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
        assert_eq!(
            body["messages"][0]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,/9g="
        );
    }

    /// `llm_extra` rides on the configured chat's request (an endpoint's own
    /// reasoning setting), and never replaces the request's own fields.
    #[test]
    fn the_configured_chat_carries_its_extra_fields() {
        let mut chat = Chat::with(
            "https://relay.example.invalid/v1",
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        chat.extra =
            serde_json::from_value(json!({"thinking": {"type": "disabled"}, "model": "not this"}))
                .unwrap();
        let body = chat.body(&[Message::user("Hi.")]);
        assert_eq!(body["thinking"], json!({"type": "disabled"}));
        assert_eq!(body["model"], "m");
    }

    /// A call's first argument's name is read once it is whole, never from
    /// arguments that open with none.
    #[test]
    fn a_calls_first_argument_is_read_once_whole() {
        assert_eq!(first_argument(" { \"request\""), Some("request".into()));
        assert_eq!(
            first_argument("{\"request\": \"cat"),
            Some("request".into())
        );
        assert_eq!(first_argument("{\"requ"), None);
        assert_eq!(first_argument("{"), None);
        assert_eq!(first_argument("{}"), None);
        assert_eq!(first_argument("[\"request\"]"), None);
    }

    /// Gemini's OpenAI-compatible stream gives each call whole, its thought
    /// signature in `extra_content`; two calls may come at the same index.
    /// Each is its own call, and the signature goes back with it.
    #[test]
    fn whole_calls_keep_their_signatures_and_go_back_with_them() {
        let recorded = r#"data: {"choices":[{"delta":{"role":"assistant","tool_calls":[{"extra_content":{"google":{"thought_signature":"c2ln"}},"function":{"arguments":"{\"level\":30}","name":"set_brightness"},"id":"function-call-1","type":"function"}]},"index":0}]}

data: {"choices":[{"delta":{"tool_calls":[{"function":{"arguments":"{}","name":"the_time"},"id":"function-call-2","type":"function"}]},"index":0,"finish_reason":"tool_calls"}]}

data: [DONE]
"#;
        let got = events(recorded);
        // Each whole call is named as it comes, with its first argument
        // when it has one, then all are handed out.
        assert_eq!(got[0], ChatEvent::Calling("set_brightness".into()));
        assert_eq!(
            got[1],
            ChatEvent::Argued("set_brightness".into(), "level".into())
        );
        assert_eq!(got[2], ChatEvent::Calling("the_time".into()));
        let ChatEvent::ToolCalls(calls) = &got[3] else {
            panic!("{got:?}")
        };
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0].name, "set_brightness");
        assert_eq!(calls[0].args, json!({"level": 30}));
        assert_eq!(
            calls[0].extra,
            Some(json!({"google": {"thought_signature": "c2ln"}}))
        );
        assert_eq!(calls[1].name, "the_time");
        assert_eq!(calls[1].extra, None);
        let back = serde_json::to_value(Message::assistant_calls(None, calls)).unwrap();
        assert_eq!(
            back["tool_calls"][0]["extra_content"],
            json!({"google": {"thought_signature": "c2ln"}})
        );
        assert!(back["tool_calls"][1].get("extra_content").is_none());
    }

    /// `LAMP_SECOND_CHAT=openrouter`: OpenRouter's chat, the pinned model,
    /// its providers tried fastest first, thinking at the effort given, and
    /// its web plugin on Exa only with the search switch; the lamp's tools
    /// and a look's picture as an image part.
    #[test]
    fn openrouter_is_asked_for_the_fastest_provider_and_searches_only_when_switched() {
        let tools: Vec<lamp_gemini::Tool> = serde_json::from_value(json!([
            {"name": "light_on", "description": "Light on."}
        ]))
        .unwrap();
        let declare: Declare = Arc::new(move || tools.clone());
        let plain = Chat::openrouter(
            "deepseek/deepseek-v4.1-flash-1017",
            "none",
            "or-key",
            declare.clone(),
            false,
        )
        .unwrap();
        assert_eq!(plain.url, "https://openrouter.ai/api/v1/chat/completions");
        assert_eq!(plain.auth, "Bearer or-key");
        let body = plain.body(&[Message::user_seeing("What is this?", &[0xff, 0xd8])]);
        assert_eq!(body["model"], "deepseek/deepseek-v4.1-flash-1017");
        assert_eq!(body["provider"], json!({"sort": "latency"}));
        assert_eq!(body["reasoning"], json!({"effort": "none"}));
        assert_eq!(body["tools"][0]["function"]["name"], "light_on");
        assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
        assert!(body.get("plugins").is_none());
        let searching = Chat::openrouter(
            "google/gemini-3.6-flash",
            "minimal",
            "or-key",
            declare,
            true,
        )
        .unwrap();
        let body = searching.body(&[Message::user("Any news?")]);
        assert_eq!(
            body["plugins"],
            json!([{"id": "web", "engine": "exa", "mode": "instant", "max_results": 3}])
        );
        assert_eq!(body["reasoning"], json!({"effort": "minimal"}));
        assert!(searching.sees());
    }

    /// `LAMP_SECOND_CHAT=deepseek`: DeepSeek's own chat, thinking always set,
    /// off unless the probe asks; its text-only model is never sent a picture.
    #[test]
    fn deepseek_is_asked_with_thinking_set_and_its_text_only_model_sees_nothing() {
        let off = Chat::deepseek("deepseek-flash", "ds-key", Arc::new(Vec::new), false).unwrap();
        assert_eq!(off.url, "https://api.deepseek.com/chat/completions");
        assert_eq!(off.auth, "Bearer ds-key");
        let body = off.body(&[Message::user("Hi.")]);
        assert_eq!(body["model"], "deepseek-flash");
        assert_eq!(body["thinking"], json!({"type": "disabled"}));
        assert_eq!(body["stream_options"], json!({"include_usage": true}));
        assert_eq!(
            body.get("temperature"),
            None,
            "only a reply chat is asked at 0.3"
        );
        assert_eq!(
            off.replying().body(&[Message::user("Hi.")])["temperature"],
            json!(0.3)
        );
        let off = Chat::deepseek("deepseek-flash", "ds-key", Arc::new(Vec::new), false).unwrap();
        assert!(off.sees());
        let on = Chat::deepseek("deepseek-v4-pro", "ds-key", Arc::new(Vec::new), true).unwrap();
        assert_eq!(on.body(&[])["thinking"], json!({"type": "enabled"}));
        assert_eq!(on.body(&[]).get("temperature"), None);
        assert!(!on.sees());
    }

    /// #8362, kit-8420 on 24 Nov: the person's own OpenAI-compatible model
    /// is asked with DeepSeek's thinking off when it is DeepSeek's (by its
    /// name, its host or the relay's DeepSeek address), as DeepSeek refuses
    /// a forced `tool_choice` while thinking; any other is sent no
    /// `thinking`, a field OpenAI refuses.
    #[test]
    fn an_own_compatible_deepseek_model_is_asked_with_thinking_off_and_no_other() {
        let tool = lamp_gemini::Tool {
            name: "light_on".into(),
            description: "A tool.".into(),
            parameters: None,
            silent: false,
        };
        let declare: Declare = Arc::new(move || vec![tool.clone()]);
        let own = |base: &str, model: &str| {
            Chat::own_compatible(
                base,
                model,
                "k",
                declare.clone(),
                Some("https://relay.invalid/ds"),
            )
            .unwrap()
        };
        for chat in [
            own("https://llm.example.invalid/v1", "deepseek-flash"),
            own("https://api.deepseek.com", "some-model"),
            own("https://relay.invalid/ds", "some-model"),
        ] {
            assert_eq!(chat.body(&[])["thinking"], json!({"type": "disabled"}));
        }
        let openai = own("https://api.openai.com/v1", "gpt-4o-mini");
        let body = openai.body(&[Message::user("Hi.")]);
        assert_eq!(body["model"], "gpt-4o-mini");
        assert_eq!(body.get("thinking"), None);
        assert_eq!(body.get("stream_options"), None);

        let forced = own("https://llm.example.invalid/v1", "deepseek-flash");
        forced.forcing(Arc::new(|_: &[Message]| {
            Some(Forced {
                name: "light_on",
                only: None,
                fields: None,
            })
        }));
        let body = forced.body(&[Message::user("Light on.")]);
        assert_eq!(
            body["tool_choice"],
            json!({"type": "function", "function": {"name": "light_on"}})
        );
        assert_eq!(body["thinking"], json!({"type": "disabled"}));
    }

    /// OpenRouter's reasoning for a round's calls comes back with them, as
    /// it came; its web search's results are seen once, when they come.
    #[test]
    fn reasoning_goes_back_with_the_calls_and_a_search_is_seen_once() {
        let recorded = r#"data: {"choices":[{"delta":{"annotations":[{"type":"url_citation","url_citation":{"url":"https://a.invalid","title":"A"}}]}}]}

data: {"choices":[{"delta":{"reasoning_details":[{"type":"reasoning.encrypted","data":"c2ln","format":"google-gemini-v1","index":0}]}}]}

data: {"choices":[{"delta":{"annotations":[{"type":"url_citation","url_citation":{"url":"https://b.invalid","title":"B"}}],"tool_calls":[{"index":0,"id":"tool_1","type":"function","function":{"name":"the_time","arguments":"{}"}}]}}]}

data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}

data: [DONE]
"#;
        let got = events(recorded);
        assert_eq!(got[0], ChatEvent::Searched);
        assert_eq!(got[1], ChatEvent::Calling("the_time".into()));
        let details = json!([{"type": "reasoning.encrypted", "data": "c2ln", "format": "google-gemini-v1", "index": 0}]);
        assert_eq!(got[2], ChatEvent::Reasoning(details.clone()));
        let ChatEvent::ToolCalls(calls) = &got[3] else {
            panic!("{got:?}")
        };
        assert_eq!(calls[0].name, "the_time");
        assert_eq!(got[4], ChatEvent::Done);
        assert_eq!(got.len(), 5);
        let back = serde_json::to_value(Message::assistant_calls_with(
            None,
            calls,
            Some(details.clone()),
        ))
        .unwrap();
        assert_eq!(back["reasoning_details"], details);
        let plain = serde_json::to_value(Message::assistant_calls(None, calls)).unwrap();
        assert!(plain.get("reasoning_details").is_none());
    }

    /// A call that came without an id is given one, so its result can be
    /// matched to it.
    #[test]
    fn a_call_without_an_id_is_given_one() {
        let mut deltas = Deltas::default();
        deltas
            .data(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"the_time","arguments":"{}"}}]}}]}"#)
            .unwrap();
        let got = deltas.data("[DONE]").unwrap();
        let ChatEvent::ToolCalls(calls) = &got[0] else {
            panic!("{got:?}")
        };
        assert_eq!(calls[0].id, "call_0");
    }

    #[test]
    fn broken_arguments_are_an_error() {
        let mut deltas = Deltas::default();
        deltas
            .data(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"x","arguments":"{"}}]}}]}"#)
            .unwrap();
        assert_eq!(
            deltas.data("[DONE]").unwrap_err(),
            Error::Protocol("tool call arguments")
        );
    }

    #[test]
    fn a_follow_up_carries_the_calls_and_their_results() {
        let call = ToolCall {
            id: "call_a".into(),
            name: "the_time".into(),
            args: json!({"zone": "local"}),
            extra: None,
        };
        let messages = [
            Message::assistant_calls(Some(String::new()), std::slice::from_ref(&call)),
            Message::tool("call_a", "10:42"),
        ];
        assert_eq!(
            serde_json::to_value(messages).unwrap(),
            json!([
                {"role": "assistant", "tool_calls": [{"id": "call_a", "type": "function",
                    "function": {"name": "the_time", "arguments": "{\"zone\":\"local\"}"}}]},
                {"role": "tool", "content": "10:42", "tool_call_id": "call_a"},
            ])
        );
    }

    #[test]
    fn tools_are_declared_as_functions() {
        let tools: Vec<lamp_gemini::Tool> = serde_json::from_value(json!([
            {"name": "the_time", "description": "Now."},
            {"name": "remember", "description": "Keep a fact.",
             "parameters": {"type": "object", "properties": {"fact": {"type": "string"}}}},
        ]))
        .unwrap();
        assert_eq!(
            functions(&tools),
            [
                json!({"type": "function", "function": {"name": "the_time", "description": "Now.",
                    "parameters": {"type": "object", "properties": {}}}}),
                json!({"type": "function", "function": {"name": "remember", "description": "Keep a fact.",
                    "parameters": {"type": "object", "properties": {"fact": {"type": "string"}}}}}),
            ]
        );
    }

    /// Header-only GET fixture, using the same framing boundary as the TTS
    /// mocks. TCP reads can split one request or contain several requests.
    async fn kept_fixture_connection(
        mut socket: tokio::net::TcpStream,
        reply_after: std::time::Duration,
        processed: Option<Arc<tokio::sync::Notify>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut pending = Vec::new();
        let mut read = [0; 4096];
        loop {
            let n = match socket.read(&mut read).await {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };
            pending.extend_from_slice(&read[..n]);
            while let Some(end) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                if end + 4 > 4096 {
                    return;
                }
                pending.drain(..end + 4);
                if !reply_after.is_zero() {
                    tokio::time::sleep(reply_after).await;
                }
                if socket
                    .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}")
                    .await
                    .is_err()
                {
                    return;
                }
            }
            if pending.len() > 4096 {
                return;
            }
            if let Some(processed) = processed.as_ref() {
                processed.notify_one();
            }
        }
    }

    #[tokio::test]
    async fn the_kept_fixture_answers_a_split_header_once_after_it_is_complete() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let processed = Arc::new(tokio::sync::Notify::new());
        let server_processed = processed.clone();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            kept_fixture_connection(socket, std::time::Duration::ZERO, Some(server_processed))
                .await;
        });
        let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /v1/models HTTP/1.1\r\nHost: fixture\r\n")
            .await
            .unwrap();
        // Observe a completed server read before sending the final separator,
        // rather than hoping that two client writes became two TCP reads.
        tokio::time::timeout(std::time::Duration::from_secs(2), processed.notified())
            .await
            .expect("the fixture did not read the incomplete header");
        client.write_all(b"\r\n").await.unwrap();
        client.shutdown().await.unwrap();
        let mut replies = Vec::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            client.read_to_end(&mut replies),
        )
        .await
        .expect("the fixture did not finish after the write half closed")
        .unwrap();
        server.await.unwrap();
        assert_eq!(replies, b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}");
    }

    /// The journal's line on a request's connection says what the client's
    /// connector shows and no more.
    #[test]
    fn a_requests_connection_is_told_as_measured() {
        let at = |seconds| Some(std::time::Duration::from_secs(seconds));
        assert_eq!(
            connection_told(false, at(20)),
            "chat connection: kept, no new one opened for this request; the client's last answer or warm ended 20 s before"
        );
        assert_eq!(
            connection_told(true, at(120)),
            "chat connection: new; the client's last answer or warm ended 120 s before"
        );
        assert_eq!(
            connection_told(true, None),
            "chat connection: new; no answer or warm has ended on this client"
        );
    }

    /// Watching the chat's connections changes nothing it sends: the same bytes
    /// as the client unwatched, head and body, on a connection of its own too.
    #[tokio::test]
    async fn a_watched_client_sends_the_same_bytes() {
        async fn sent_by(send: impl AsyncFnOnce(String)) -> Vec<u8> {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            // One port for all three, as the host is among the bytes.
            let url = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut read = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    assert!(n > 0, "closed before the whole request");
                    read.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&read);
                    let Some(ends) = text.find("\r\n\r\n") else {
                        continue;
                    };
                    let length: usize = text[..ends]
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|n| n.trim().parse().ok())
                        })
                        .unwrap_or(0);
                    if read.len() >= ends + 4 + length {
                        break;
                    }
                }
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: 14\r\n\r\ndata: [DONE]\n\n",
                    )
                    .await;
                read
            });
            send(url).await;
            let read = server.await.unwrap();
            // The port differs from one run to the next, and nothing else may.
            let text = String::from_utf8(read).unwrap();
            text.lines()
                .filter(|line| !line.to_ascii_lowercase().starts_with("host:"))
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes()
        }
        let asked = || vec![Message::user("hello")];
        let declare = || -> Declare { Arc::new(Vec::new) };
        let plain = sent_by(async |url| {
            let chat = Chat::with(&url, "m", "k", declare()).unwrap();
            let body = chat.body_only(&asked(), None);
            let client = super::super::client_kept(None).unwrap();
            let _ = post(&client, &chat.url, ("authorization", &chat.auth), &body).await;
        })
        .await;
        let watched = sent_by(async |url| {
            let chat = Chat::with(&url, "m", "k", declare()).unwrap();
            let _ = chat.send(&asked()).await;
        })
        .await;
        let own = sent_by(async |url| {
            let chat = Chat::with(&url, "m", "k", declare()).unwrap();
            let watch = Watch::on_a_new_connection(Arc::new(|_| {}));
            let _ = chat.send_watched(&asked(), None, &[], Some(&watch)).await;
        })
        .await;
        assert_eq!(plain, watched);
        assert_eq!(plain, own);
    }

    /// #2602 (`LAMP_SECOND_CHAT_KEPT`): a kept client lets an idle
    /// connection go after its idle limit, so the next request opens a new
    /// one; the default client reuses it.
    #[tokio::test]
    async fn a_kept_client_lets_an_idle_connection_go_and_the_default_reuses_it() {
        async fn connections(kept: Option<std::time::Duration>) -> u64 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let accepted = count.clone();
            let (probe_accepted, probe_seen) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                let mut probe_accepted = Some(probe_accepted);
                loop {
                    let (socket, _) = listener.accept().await.unwrap();
                    accepted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if let Some(told) = probe_accepted.take() {
                        let _ = told.send(());
                    }
                    tokio::spawn(kept_fixture_connection(
                        socket,
                        std::time::Duration::ZERO,
                        None,
                    ));
                }
            });
            // Count this client's openings, not discovery probes accepted by
            // the shared host's listener. Keep a deliberate foreign socket as
            // a negative control without changing the pool or its idle timing.
            let opens = super::super::watch::Opens::default();
            let client = super::super::kept_builder(kept)
                .unwrap()
                .connector_layer(opens.clone())
                .build()
                .unwrap();
            let probe = tokio::net::TcpStream::connect(address).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), probe_seen)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(opens.began(), 0);
            drop(probe);
            for _ in 0..2 {
                let answer = client
                    .get(format!("http://{address}/v1/models"))
                    .send()
                    .await
                    .unwrap();
                answer.bytes().await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            }
            let opened = opens.began();
            let accepted = count.load(std::sync::atomic::Ordering::SeqCst);
            assert!(
                accepted as u64 > opened,
                "accepted={accepted}, opened={opened}"
            );
            server.abort();
            opened
        }
        assert_eq!(
            connections(Some(std::time::Duration::from_millis(200))).await,
            2
        );
        assert_eq!(connections(None).await, 1);
        // The switch reads `on` alone, and the warm comes before the pool
        // lets go (reviewer-two's P3 on #3115).
        assert!(super::super::chat_kept(Some("on")));
        for other in [None, Some("off"), Some("ON"), Some("1"), Some("")] {
            assert!(!super::super::chat_kept(other), "{other:?}");
        }
        assert!(WARM_AFTER_KEPT < crate::second_provider::net::CHAT_POOL_IDLE);
    }

    /// El's P3 on #3115: a kept client keeps at most one idle connection
    /// per host. Two requests at once open two; two more at once, inside
    /// the idle limit, reuse the one kept and open one new (3 in all), where
    /// the default keeps both and reuses them (2 in all).
    #[tokio::test]
    async fn a_kept_client_keeps_one_idle_connection_per_host() {
        async fn connections(idle: Option<std::time::Duration>) -> usize {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let accepted = count.clone();
            tokio::spawn(async move {
                loop {
                    let (socket, _) = listener.accept().await.unwrap();
                    accepted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    // Slow enough that two asks overlap, as before.
                    tokio::spawn(kept_fixture_connection(
                        socket,
                        std::time::Duration::from_millis(50),
                        None,
                    ));
                }
            });
            let client = super::super::client_kept(idle).unwrap();
            let url = format!("http://{address}/v1/models");
            for _ in 0..2 {
                let (one, two) = tokio::join!(client.get(&url).send(), client.get(&url).send());
                one.unwrap().bytes().await.unwrap();
                two.unwrap().bytes().await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            count.load(std::sync::atomic::Ordering::SeqCst)
        }
        assert_eq!(
            connections(Some(std::time::Duration::from_secs(10))).await,
            3
        );
        assert_eq!(connections(None).await, 2);
    }

    /// #9658 (Backend3's finding, the PM's c7643686302): a follow-up chat
    /// reuses the connection the last one came back on. The service sends the
    /// answer's events and `data: [DONE]`, and only 50 ms later the body's
    /// end (the last chunk), as a real relay may. Two chats in a row on one
    /// `Chat` must open one connection, not one each.
    #[tokio::test]
    async fn a_follow_up_chat_reuses_the_connection_when_the_body_ends_after_done() {
        // Both clients: the default, and the product's kept one
        // (`LAMP_SECOND_CHAT_KEPT=on`, idle 25 s).
        // The control is the body's end with the events, as today's tests send it.
        let mut got = Vec::new();
        for kept in [false, true] {
            for end_after in [0, 50] {
                let opened =
                    follow_ups_open(std::time::Duration::from_millis(end_after), kept).await;
                got.push((kept, end_after, opened));
            }
        }
        assert_eq!(
            got,
            [
                (false, 0, (1, 1)),
                (false, 50, (1, 1)),
                (true, 0, (1, 1)),
                (true, 50, (1, 1)),
            ],
            "(kept, the body's end in ms after [DONE], (openings, accepted)): two chats in a row must open one connection"
        );
    }

    /// A local service that keeps each connection and answers every request
    /// with a chunked event stream, "Hi." and `data: [DONE]`, ending the body
    /// `end_after` later: its address, the connections it accepted, and its
    /// task.
    async fn chunked_service(
        end_after: std::time::Duration,
        done_after: std::time::Duration,
    ) -> (
        std::net::SocketAddr,
        Arc<std::sync::atomic::AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        chunked_service_closing(end_after, done_after, false).await
    }

    /// [`chunked_service`], each answer saying `connection: close` when
    /// `close`.
    async fn chunked_service_closing(
        end_after: std::time::Duration,
        done_after: std::time::Duration,
        close: bool,
    ) -> (
        std::net::SocketAddr,
        Arc<std::sync::atomic::AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let accepted = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = accepted.clone();
        let server = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut pending = Vec::new();
                    let mut buffer = [0; 4096];
                    loop {
                        // One whole request: its head, then its body by content-length.
                        let (head, length) = loop {
                            if let Some(end) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                                let head =
                                    String::from_utf8_lossy(&pending[..end]).to_ascii_lowercase();
                                let length: usize = head
                                    .lines()
                                    .find_map(|line| {
                                        line.strip_prefix("content-length:")
                                            .and_then(|n| n.trim().parse().ok())
                                    })
                                    .unwrap_or(0);
                                break (end + 4, length);
                            }
                            match socket.read(&mut buffer).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => pending.extend_from_slice(&buffer[..n]),
                            }
                        };
                        while pending.len() < head + length {
                            match socket.read(&mut buffer).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => pending.extend_from_slice(&buffer[..n]),
                            }
                        }
                        pending.drain(..head + length);
                        let words = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi.\"}}]}\n\n";
                        let done = "data: [DONE]\n\n";
                        let chunk = |events: &str| format!("{:x}\r\n{events}\r\n", events.len());
                        let head = if close {
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\ntransfer-encoding: chunked\r\n\r\n"
                        } else {
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n"
                        };
                        // `done_after` zero: the words and `[DONE]` in one chunk.
                        let first = if done_after.is_zero() {
                            format!("{head}{}", chunk(&format!("{words}{done}")))
                        } else {
                            format!("{head}{}", chunk(words))
                        };
                        if socket.write_all(first.as_bytes()).await.is_err() {
                            return;
                        }
                        let _ = socket.flush().await;
                        if !done_after.is_zero() {
                            tokio::time::sleep(done_after).await;
                            if socket.write_all(chunk(done).as_bytes()).await.is_err() {
                                return;
                            }
                            let _ = socket.flush().await;
                        }
                        // The body's end comes after the answer's last event.
                        if !end_after.is_zero() {
                            tokio::time::sleep(end_after).await;
                        }
                        if socket.write_all(b"0\r\n\r\n").await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (address, accepted, server)
    }

    /// Two chats in a row on one `Chat` against [`chunked_service`]: (the
    /// chat's openings, the connections the service accepted).
    async fn follow_ups_open(end_after: std::time::Duration, kept: bool) -> (u64, usize) {
        let (address, accepted, server) =
            chunked_service(end_after, std::time::Duration::ZERO).await;
        let mut chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        if kept {
            chat.client = Arc::new(std::sync::RwLock::new(
                super::super::kept_builder(Some(crate::second_provider::net::CHAT_POOL_IDLE))
                    .unwrap()
                    .connector_layer(chat.opens.clone())
                    .build()
                    .unwrap(),
            ));
        }
        for _ in 0..2 {
            let mut stream = chat.send(&[Message::user("hello")]).await.unwrap();
            let mut got = Vec::new();
            while let Some(event) = stream.next().await.unwrap() {
                got.push(event);
            }
            assert_eq!(got, [ChatEvent::Text("Hi.".into()), ChatEvent::Done]);
            drop(stream);
            // A follow-up comes later than the body's end.
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let accepted = accepted.load(std::sync::atomic::Ordering::SeqCst);
        server.abort();
        (chat.opens.began(), accepted)
    }

    /// #9658 (the PM's c7644067392): with the chat's warm in use, an early
    /// answer dropped before its `Done` warms the connection at once, so the
    /// final chat that follows opens none of its own on its path.
    #[tokio::test]
    async fn an_answer_dropped_before_its_end_warms_the_connection_for_the_next_chat() {
        let (address, accepted, server) = chunked_service(
            std::time::Duration::from_millis(50),
            std::time::Duration::from_millis(300),
        )
        .await;
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        chat.warm().await.expect("the line's warm");
        // The early chat, dropped at its first words.
        let mut early = chat.send(&[Message::user("hello")]).await.unwrap();
        assert_eq!(
            early.next().await.unwrap(),
            Some(ChatEvent::Text("Hi.".into()))
        );
        drop(early);
        // The rewarm's GET takes this test service's whole slow answer (about
        // 350 ms); a real `models` answers at once.
        tokio::time::sleep(std::time::Duration::from_millis(1_000)).await;
        // The final chat.
        let before = chat.opens.began();
        let mut last = chat.send(&[Message::user("hello there")]).await.unwrap();
        while last.next().await.unwrap().is_some() {}
        assert_eq!(
            chat.opens.began(),
            before,
            "the final chat opened no connection on its path"
        );
        // The line's warm, then the rewarm: each races up to `WARM_RACE`
        // connections (#10371), and how many the service accepts before the
        // first is read whole depends on timing.
        let accepted = accepted.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            (2..=2 * super::super::WARM_RACE).contains(&accepted),
            "the line's warm, then the rewarm: {accepted}"
        );
        server.abort();
    }

    /// #9658 (Builder 2's P3 on #10327): a tool round posted the instant
    /// round 1 is `Done` waits up to `AFTER_DONE_HANDOFF` for round 1's body's
    /// end, and takes its connection.
    #[tokio::test]
    async fn a_tool_round_right_after_done_takes_the_connection_being_given_back() {
        let (address, accepted, server) = chunked_service(
            std::time::Duration::from_millis(20),
            std::time::Duration::ZERO,
        )
        .await;
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        for _ in 0..2 {
            let mut round = chat.send(&[Message::user("hello")]).await.unwrap();
            while round.next().await.unwrap().is_some() {}
            // No pause: the next round goes at once.
        }
        assert_eq!(
            (
                chat.opens.began(),
                accepted.load(std::sync::atomic::Ordering::SeqCst)
            ),
            (1, 1)
        );
        server.abort();
    }

    /// The wait is bounded (the Reviewer-lead's P3-d on #10339): with the
    /// body's end 300 ms after `[DONE]`, the next round goes after about
    /// `AFTER_DONE_HANDOFF`, on a connection of its own, not after the end.
    #[tokio::test]
    async fn a_tool_round_waits_no_longer_than_the_handoff_for_a_late_end() {
        let (address, accepted, server) = chunked_service(
            std::time::Duration::from_millis(300),
            std::time::Duration::ZERO,
        )
        .await;
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        let mut round = chat.send(&[Message::user("hello")]).await.unwrap();
        while round.next().await.unwrap().is_some() {}
        let done = std::time::Instant::now();
        let mut round = chat.send(&[Message::user("hello")]).await.unwrap();
        let waited = done.elapsed();
        while round.next().await.unwrap().is_some() {}
        assert!(
            waited >= AFTER_DONE_HANDOFF && waited < std::time::Duration::from_millis(250),
            "the next round went {waited:?} after Done"
        );
        assert_eq!(accepted.load(std::sync::atomic::Ordering::SeqCst), 2);
        server.abort();
    }

    /// Reviewer 3's P3 on #10327: an answer whose response says
    /// `connection: close` keeps no connection though its body was read to
    /// its end, so the line's warm is due at once.
    #[tokio::test]
    async fn an_answer_that_closes_its_connection_keeps_none() {
        let (address, _, server) =
            chunked_service_closing(std::time::Duration::ZERO, std::time::Duration::ZERO, true)
                .await;
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        let mut round = chat.send(&[Message::user("hello")]).await.unwrap();
        while round.next().await.unwrap().is_some() {}
        drop(round);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(!chat.kept.load(std::sync::atomic::Ordering::Acquire));
        server.abort();
    }

    /// #9658: with no connection known to be kept, a line's warm is due at
    /// once, whatever the clock; with one kept, it waits as before. An answer
    /// read to its end keeps one; an answer dropped before its `Done` doesn't.
    #[tokio::test]
    async fn the_warm_is_due_when_no_connection_is_kept_whatever_the_clock() {
        // [DONE] 300 ms after the words, so an answer can be dropped before it.
        let (address, _, server) = chunked_service(
            std::time::Duration::from_millis(50),
            std::time::Duration::from_millis(300),
        )
        .await;
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "k",
            Arc::new(Vec::new),
        )
        .unwrap();
        let mut stream = chat.send(&[Message::user("hello")]).await.unwrap();
        while stream.next().await.unwrap().is_some() {}
        drop(stream);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(
            chat.kept.load(std::sync::atomic::Ordering::Acquire),
            "read to its end: kept"
        );
        assert!(
            chat.warm().await.is_none(),
            "kept, and asked just now: not due"
        );
        // An answer dropped at its first words, before its Done.
        let mut stream = chat.send(&[Message::user("hello")]).await.unwrap();
        assert_eq!(
            stream.next().await.unwrap(),
            Some(ChatEvent::Text("Hi.".into()))
        );
        drop(stream);
        assert!(
            !chat.kept.load(std::sync::atomic::Ordering::Acquire),
            "dropped before Done: none kept"
        );
        let (status, _) = chat.warm().await.expect("none kept: due at once");
        assert_eq!(status, 200);
        assert!(
            chat.kept.load(std::sync::atomic::Ordering::Acquire),
            "the warm read whole: kept"
        );
        server.abort();
    }

    /// A local plain HTTP server sends a recorded stream in two pieces.
    #[tokio::test]
    async fn a_streamed_reply_is_read_over_http() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            while !String::from_utf8_lossy(&request).contains("\"stream\":true") {
                let n = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..n]);
            }
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n\
                      data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\nda",
                )
                .await
                .unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            socket
                .write_all(b"ta: {\"choices\":[{\"delta\":{\"content\":\" there.\"}}]}\n\ndata: [DONE]\n\n")
                .await
                .unwrap();
            String::from_utf8(request).unwrap()
        });
        let chat = Chat::with(
            &format!("http://{address}/v1/"),
            "m",
            "secret",
            Arc::new(Vec::new),
        )
        .unwrap();
        let mut stream = chat.send(&[Message::user("hello")]).await.unwrap();
        let mut got = Vec::new();
        while let Some(event) = stream.next().await.unwrap() {
            got.push(event);
        }
        assert_eq!(
            got,
            [
                ChatEvent::Text("Hi".into()),
                ChatEvent::Text(" there.".into()),
                ChatEvent::Done
            ]
        );
        let request = server.await.unwrap().to_lowercase();
        assert!(request.starts_with("post /v1/chat/completions http/1.1"));
        assert!(request.contains("authorization: bearer secret"));
        assert!(!request.contains("\"tools\""));
    }
}
