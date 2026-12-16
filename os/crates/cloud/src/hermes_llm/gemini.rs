//! Google's Gemini API on the forwarder, so Gemini CLI on the lamp chats
//! through it with no key of the person's own
//! (`GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:7741/v1/deepseek`, the
//! forwarder's token as `GEMINI_API_KEY`, sent as `x-goog-api-key`), #10676.
//! Gemini CLI 0.73.0 calls, under [`PREFIX`]:
//! - `{model}:generateContent`: one JSON answer (its model router's
//!   classifier, which asks for JSON matching a schema);
//! - `{model}:streamGenerateContent?alt=sse`: the turn, as Server-Sent
//!   Events, each `data:` one `GenerateContentResponse`;
//! - `{model}:countTokens`: only for a turn carrying media.
//!
//! The model sits in the path, so these are matched by prefix
//! ([`asked_path`]). A generate body is made a Chat Completions one for the
//! same upstream path as any chat ([`chat_request`]), and the chat's answer
//! made Gemini's again ([`Reply`]).
//!
//! The request: `systemInstruction` as one system message; `contents`'
//! text, `functionCall` and `functionResponse` parts as the chat's content,
//! `tool_calls` and `tool` messages (a call's id kept, else made and matched
//! to its response by name); a model turn's `thought` text, and the
//! reasoning this forwarder put in a call's `thoughtSignature`, as
//! `reasoning_content` (DeepSeek asks its reasoning back within a tool
//! turn); `inlineData` and `fileData` as a one-line note, as the lamp's
//! DeepSeek reads no media; `tools`' `functionDeclarations`
//! (`parametersJsonSchema`, else `parameters` with Gemini's upper-case types
//! made JSON Schema's); `toolConfig`'s calling mode; and `generationConfig`'s
//! `temperature`, `topP`, `stopSequences` and `maxOutputTokens` (capped at
//! [`MOST_TOKENS`]). A `responseMimeType` of `application/json` asks the
//! chat for a JSON object (`response_format`), its `responseJsonSchema` or
//! `responseSchema` written into the system message. `topK`,
//! `thinkingConfig`, `candidateCount`, safety settings and Google's own
//! tools (search, code execution) are not passed. Any model asked is asked
//! as the forwarder's model and said back as the one asked
//! (`modelVersion`).
//!
//! Upstream is always asked to stream, as for [`super::messages`]. Text and
//! reasoning (`thought` parts) are sent as they come; the function calls,
//! whole, with `finishReason` and `usageMetadata` in the last chunk. An
//! upstream refusal is Google's error JSON with its status. An error inside
//! the stream (a cut answer, one with no `finish_reason`) is Google's
//! `error` JSON bare, with no `data:` and no line end: `@google/genai`
//! 1.30.0 throws an API error for a read that is that JSON alone, and a
//! read it shares with `data:` lines stays unparsed in its buffer, which
//! it throws as an incomplete segment when the stream ends. A `data:` line
//! holding the error would be an empty response instead, a finished turn
//! after a tool result. `countTokens` is answered here as a guess, a token
//! per four bytes ([`count_tokens`]).
use super::messages::{MOST_HELD, MOST_TOKENS, whole};
use base64::Engine;
use serde_json::{Value, json};

/// Gemini's paths under the forwarder's base: `{PREFIX}{model}:{method}`.
pub const PREFIX: &str = "/v1/deepseek/v1beta/models/";

/// What a Gemini path asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Generate,
    Stream,
    Count,
}

/// The model and method of a Gemini `path` (no query); `None` for any other
/// path, or a method not served.
pub fn asked_path(path: &str) -> Option<(&str, Method)> {
    let (model, method) = path.strip_prefix(PREFIX)?.rsplit_once(':')?;
    if model.is_empty() || model.contains('/') {
        return None;
    }
    let method = match method {
        "generateContent" => Method::Generate,
        "streamGenerateContent" => Method::Stream,
        "countTokens" => Method::Count,
        _ => return None,
    };
    Some((model, method))
}

/// What the caller asked, for the answer: the model said back and whether
/// to stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub model: String,
    pub stream: bool,
}

/// A generate request `body` for `asked` as the Chat Completions body for
/// `model`; `None` when it isn't one.
pub fn chat_request(body: &[u8], asked: Asked, model: &str) -> Option<(Vec<u8>, Asked)> {
    let gemini: Value = serde_json::from_slice(body).ok()?;
    let config = &gemini["generationConfig"];
    let mut system = texts(
        gemini["systemInstruction"]["parts"]
            .as_array()
            .map_or(&[], Vec::as_slice),
    );
    let json_asked = config["responseMimeType"] == "application/json";
    if json_asked {
        let schema = match &config["responseJsonSchema"] {
            Value::Null => json_schema(config["responseSchema"].clone()),
            schema => schema.clone(),
        };
        let mut said = String::from("Answer with one JSON object only, no other text.");
        if !schema.is_null() {
            said.push_str(&format!(" It must match this JSON schema: {schema}"));
        }
        system = [system, said].join("\n\n").trim().to_owned();
    }
    let mut chat = vec![];
    if !system.is_empty() {
        chat.push(json!({"role": "system", "content": system}));
    }
    let mut calls = Calls::default();
    for content in gemini["contents"].as_array()? {
        let parts = content["parts"].as_array()?;
        match content["role"].as_str() {
            Some("model") => chat.push(calls.assistant(parts)),
            _ => chat.extend(calls.user(parts)),
        }
    }
    let most = config["maxOutputTokens"].as_u64().unwrap_or(MOST_TOKENS);
    let mut out = json!({
        "model": model,
        "messages": chat,
        "stream": true,
        "stream_options": {"include_usage": true},
        "max_tokens": most.min(MOST_TOKENS),
    });
    for (from, to) in [("temperature", "temperature"), ("topP", "top_p")] {
        if config[from].is_number() {
            out[to] = config[from].clone();
        }
    }
    if config["stopSequences"].is_array() {
        out["stop"] = config["stopSequences"].clone();
    }
    if json_asked {
        out["response_format"] = json!({"type": "json_object"});
    }
    let tools: Vec<Value> = gemini["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["functionDeclarations"].as_array())
        .flatten()
        .map(|declared| {
            let parameters = match &declared["parametersJsonSchema"] {
                Value::Null if declared["parameters"].is_object() => {
                    json_schema(declared["parameters"].clone())
                }
                Value::Null => json!({"type": "object", "properties": {}}),
                schema => schema.clone(),
            };
            json!({"type": "function", "function": {
                "name": declared["name"],
                "description": declared["description"].as_str().unwrap_or_default(),
                "parameters": parameters,
            }})
        })
        .collect();
    if !tools.is_empty() {
        out["tools"] = tools.into();
        let calling = &gemini["toolConfig"]["functionCallingConfig"];
        match calling["mode"].as_str() {
            Some("ANY") => match calling["allowedFunctionNames"].as_array() {
                Some(names) if names.len() == 1 => {
                    out["tool_choice"] = json!({"type": "function", "function": {"name": names[0]}})
                }
                _ => out["tool_choice"] = "required".into(),
            },
            Some("NONE") => out["tool_choice"] = "none".into(),
            _ => {}
        }
    }
    Some((out.to_string().into_bytes(), asked))
}

/// Gemini's OpenAPI schema (`"type": "OBJECT"`) as JSON Schema's
/// (`"object"`): every `type` string made lower case.
fn json_schema(mut schema: Value) -> Value {
    match &mut schema {
        Value::Object(fields) => {
            for (key, value) in fields.iter_mut() {
                match value {
                    Value::String(kind) if key == "type" => *kind = kind.to_ascii_lowercase(),
                    _ => *value = json_schema(value.take()),
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                *item = json_schema(item.take());
            }
        }
        _ => {}
    }
    schema
}

/// The text of a turn's non-thought text parts, a note for each media part.
fn texts(parts: &[Value]) -> String {
    parts
        .iter()
        .filter(|part| part["thought"] != true)
        .filter_map(|part| {
            if let Some(text) = part["text"].as_str() {
                return Some(text.to_owned());
            }
            (part["inlineData"].is_object() || part["fileData"].is_object())
                .then(|| "[a file or image was here; this model reads text only]".to_owned())
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The calls made in the request so far and not yet answered, so each
/// function response is sent with its call's id.
#[derive(Default)]
struct Calls {
    made: usize,
    open: Vec<(String, String)>,
}

impl Calls {
    /// A model turn: its text, reasoning and calls.
    fn assistant(&mut self, parts: &[Value]) -> Value {
        let mut reasoning: Vec<String> = parts
            .iter()
            .filter(|part| part["thought"] == true)
            .filter_map(|part| part["text"].as_str().map(str::to_owned))
            .collect();
        let mut calls = vec![];
        for part in parts {
            if let Some(kept) = part["thoughtSignature"].as_str().and_then(reasoning_from) {
                reasoning.push(kept);
            }
            let call = &part["functionCall"];
            let Some(name) = call["name"].as_str() else {
                continue;
            };
            self.made += 1;
            let id = call["id"]
                .as_str()
                .map_or_else(|| format!("call_lamp{}", self.made), str::to_owned);
            self.open.push((name.to_owned(), id.clone()));
            let args = match &call["args"] {
                Value::Object(_) => call["args"].to_string(),
                _ => "{}".into(),
            };
            calls.push(json!({"id": id, "type": "function",
                "function": {"name": name, "arguments": args}}));
        }
        let text = texts(parts);
        let mut out = json!({"role": "assistant", "content": text});
        if !calls.is_empty() {
            if text.is_empty() {
                out["content"] = Value::Null;
            }
            out["tool_calls"] = calls.into();
        }
        if !reasoning.is_empty() {
            out["reasoning_content"] = reasoning.join("\n\n").into();
        }
        out
    }

    /// A user turn: its function responses first, as `tool` messages (they
    /// must follow the assistant's calls), then its text, if any.
    fn user(&mut self, parts: &[Value]) -> Vec<Value> {
        let mut out: Vec<Value> = parts
            .iter()
            .filter(|part| part["functionResponse"].is_object())
            .map(|part| {
                let answered = &part["functionResponse"];
                let name = answered["name"].as_str().unwrap_or_default();
                let given = answered["id"].as_str();
                // Its call's id, by id, else the first open call of its name.
                let at = self
                    .open
                    .iter()
                    .position(|(_, id)| Some(id.as_str()) == given)
                    .or_else(|| self.open.iter().position(|(called, _)| called == name));
                let id = match at {
                    Some(at) => self.open.remove(at).1,
                    None => given.map_or_else(|| format!("call_lamp_{name}"), str::to_owned),
                };
                let response = &answered["response"];
                let content = match (response["output"].as_str(), response["error"].as_str()) {
                    (_, Some(error)) => format!("Error: {error}"),
                    (Some(output), None) => output.to_owned(),
                    (None, None) => response.to_string(),
                };
                json!({"role": "tool", "tool_call_id": id, "content": content})
            })
            .collect();
        let text = texts(parts);
        if !text.is_empty() {
            out.push(json!({"role": "user", "content": text}));
        }
        out
    }
}

/// A call's `thoughtSignature` as the reasoning this forwarder put in it
/// ([`Reply`]); `None` for any other (Gemini CLI's own placeholder).
fn reasoning_from(signature: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(signature)
        .ok()?;
    String::from_utf8(bytes)
        .ok()?
        .strip_prefix(SIGNED)
        .map(str::to_owned)
}

/// What starts the reasoning kept in a call's `thoughtSignature`.
const SIGNED: &str = "lamp-reasoning:";

/// `countTokens`' answer for a Gemini `body`: a guess, a token per four
/// bytes of its contents, system instruction and tools.
pub fn count_tokens(body: &[u8]) -> Option<String> {
    let asked: Value = serde_json::from_slice(body).ok()?;
    let bytes: usize = [
        "contents",
        "systemInstruction",
        "tools",
        "generateContentRequest",
    ]
    .iter()
    .filter(|key| !asked[**key].is_null())
    .map(|key| asked[*key].to_string().len())
    .sum();
    Some(json!({"totalTokens": bytes.div_ceil(4)}).to_string())
}

/// A chat answer made a Gemini answer as its pieces pass: [`Reply::begin`]
/// with the upstream status, [`Reply::feed`] each piece, [`Reply::end`].
pub struct Reply {
    asked: Asked,
    id: String,
    ok: bool,
    status: u16,
    /// Upstream answers in Server-Sent Events.
    sse: bool,
    held: Vec<u8>,
    /// Not streamed: the text and reasoning so far, for the one answer.
    text: String,
    thought: String,
    /// The reasoning so far, kept in the first call's `thoughtSignature`.
    reasoning: String,
    /// The calls so far, by their chat index: id, name, arguments.
    calls: Vec<(u64, String, String, String)>,
    finish: Option<&'static str>,
    usage: Value,
    failed: bool,
}

impl Reply {
    pub fn new(asked: Asked) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        Self {
            asked,
            id: format!("lamp{nanos:x}"),
            ok: false,
            status: 0,
            sse: false,
            held: vec![],
            text: String::new(),
            thought: String::new(),
            reasoning: String::new(),
            calls: vec![],
            finish: None,
            usage: Value::Null,
            failed: false,
        }
    }

    /// The `Content-Type` to answer with, for an upstream answer of
    /// `status` and `kind`.
    pub fn begin(&mut self, status: u16, kind: &str) -> &'static str {
        self.status = status;
        self.ok = (200..300).contains(&status);
        self.sse = kind.contains("text/event-stream");
        if self.ok && self.asked.stream {
            "text/event-stream"
        } else {
            "application/json"
        }
    }

    /// An upstream piece: the chunks it finishes, when streamed.
    pub fn feed(&mut self, piece: &[u8]) -> Vec<u8> {
        if self.failed {
            return vec![];
        }
        if self.held.len() + piece.len() > MOST_HELD {
            self.held = vec![];
            return self.fail("the model's answer is too large");
        }
        self.held.extend_from_slice(piece);
        if !(self.ok && self.sse) {
            return vec![];
        }
        let Some(last) = self.held.iter().rposition(|byte| *byte == b'\n') else {
            return vec![];
        };
        let lines: Vec<u8> = self.held.drain(..=last).collect();
        let mut out = vec![];
        for line in lines.split(|byte| *byte == b'\n') {
            out.extend(self.line(line));
        }
        out
    }

    /// The answer's last bytes: the last chunk, the one JSON answer, or the
    /// error.
    pub fn end(&mut self) -> Vec<u8> {
        let held = std::mem::take(&mut self.held);
        if !self.ok {
            return wire(&refusal(self.status, &held)).into_bytes();
        }
        let mut out = if self.sse {
            self.line(&held)
        } else if let Some(chunk) = serde_json::from_slice::<Value>(&held).ok().map(whole) {
            self.chunk(&chunk)
        } else if !self.failed {
            self.fail("the model's answer can't be read")
        } else {
            vec![]
        };
        // No finish_reason: upstream stopped early, not a finished turn.
        if !self.failed && self.finish.is_none() {
            out.extend(self.fail("the model's answer ended before it finished"));
        }
        if self.failed {
            return out;
        }
        let mut parts: Vec<Value> = vec![];
        if !self.asked.stream {
            if !self.thought.is_empty() {
                parts.push(json!({"text": self.thought, "thought": true}));
            }
            if !self.text.is_empty() {
                parts.push(json!({"text": self.text}));
            }
        }
        for (at, (_, id, name, arguments)) in self.calls.iter().enumerate() {
            let args: Value = serde_json::from_str(arguments).unwrap_or_else(|_| json!({}));
            let mut part = json!({"functionCall": {"id": id, "name": name, "args": args}});
            if at == 0 && !self.reasoning.is_empty() {
                part["thoughtSignature"] = base64::engine::general_purpose::STANDARD
                    .encode(format!("{SIGNED}{}", self.reasoning))
                    .into();
            }
            parts.push(part);
        }
        let mut last = self.response(parts);
        last["candidates"][0]["finishReason"] = self.finish.into();
        if self.usage.is_object() {
            last["usageMetadata"] = self.usage.clone();
        }
        out.extend(self.said(&last));
        out
    }

    /// The answer cut on the way: its error, as [`Reply::end`] would send it;
    /// cut only after its `finish_reason`, the turn was all received, so it
    /// ends as [`Reply::end`] ends it.
    pub fn cut(&mut self) -> Vec<u8> {
        if self.failed || !self.ok || self.finish.is_some() {
            return self.end();
        }
        self.fail("the model's answer was cut on the way")
    }

    /// One `GenerateContentResponse` of `parts`.
    fn response(&self, parts: Vec<Value>) -> Value {
        json!({"candidates": [{"content": {"role": "model", "parts": parts}, "index": 0}],
            "modelVersion": self.asked.model, "responseId": self.id})
    }

    /// `response` as sent: a `data:` line when streamed, else the one JSON.
    fn said(&self, response: &Value) -> Vec<u8> {
        if self.asked.stream {
            format!("data: {}\n\n", wire(response)).into_bytes()
        } else {
            wire(response).into_bytes()
        }
    }

    /// The error, bare JSON even in a stream (see the module's words).
    fn fail(&mut self, message: &str) -> Vec<u8> {
        self.failed = true;
        wire(&json!({"error": {"code": 500, "message": message, "status": "INTERNAL"}}))
            .into_bytes()
    }

    fn line(&mut self, line: &[u8]) -> Vec<u8> {
        let line = String::from_utf8_lossy(line);
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            return vec![];
        };
        match serde_json::from_str::<Value>(data) {
            Ok(chunk) => self.chunk(&chunk),
            Err(_) => vec![],
        }
    }

    /// One chat chunk: its text and reasoning sent (streamed) or kept, its
    /// calls, finish and usage kept for the end.
    fn chunk(&mut self, chunk: &Value) -> Vec<u8> {
        if self.failed {
            return vec![];
        }
        if let Some(error) = chunk.get("error") {
            let message = error["message"].as_str().unwrap_or("the model failed");
            return self.fail(message);
        }
        if chunk["usage"].is_object() {
            self.usage = usage(&chunk["usage"]);
        }
        let choice = &chunk["choices"][0];
        let delta = &choice["delta"];
        let said = |field: &str| delta[field].as_str().filter(|text| !text.is_empty());
        let mut parts = vec![];
        if let Some(text) = said("reasoning_content") {
            self.reasoning.push_str(text);
            parts.push(json!({"text": text, "thought": true}));
        }
        if let Some(text) = said("content") {
            parts.push(json!({"text": text}));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let at = call["index"].as_u64().unwrap_or(0);
            if !self.calls.iter().any(|(index, ..)| *index == at) {
                let id = call["id"]
                    .as_str()
                    .map_or_else(|| format!("call_lamp{at}"), str::to_owned);
                self.calls.push((at, id, String::new(), String::new()));
            }
            let Some((_, _, name, arguments)) =
                self.calls.iter_mut().find(|(index, ..)| *index == at)
            else {
                continue;
            };
            name.push_str(call["function"]["name"].as_str().unwrap_or_default());
            arguments.push_str(call["function"]["arguments"].as_str().unwrap_or_default());
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish = Some(match reason {
                "length" => "MAX_TOKENS",
                "content_filter" => "SAFETY",
                _ => "STOP",
            });
        }
        if parts.is_empty() {
            return vec![];
        }
        if !self.asked.stream {
            for part in &parts {
                let kept = if part["thought"] == true {
                    &mut self.thought
                } else {
                    &mut self.text
                };
                kept.push_str(part["text"].as_str().unwrap_or_default());
            }
            return vec![];
        }
        let response = self.response(parts);
        self.said(&response)
    }
}

/// A chat `usage` in Gemini's words.
fn usage(usage: &Value) -> Value {
    let count = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
    let prompt = count("/prompt_tokens").unwrap_or(0);
    let answer = count("/completion_tokens").unwrap_or(0);
    let thoughts = count("/completion_tokens_details/reasoning_tokens").unwrap_or(0);
    let cached = count("/prompt_cache_hit_tokens")
        .or_else(|| count("/prompt_tokens_details/cached_tokens"))
        .unwrap_or(0);
    json!({"promptTokenCount": prompt,
        "candidatesTokenCount": answer.saturating_sub(thoughts),
        "thoughtsTokenCount": thoughts,
        "cachedContentTokenCount": cached,
        "totalTokenCount": prompt + answer})
}

/// `value` as JSON for the stream: U+2028 and U+2029, which serde leaves
/// raw in strings, escaped, since `@google/genai`'s line regex `.` stops at
/// them and its stream would stall on that line. Still the same JSON: they
/// only ever sit inside strings.
fn wire(value: &Value) -> String {
    value
        .to_string()
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// An upstream refusal of `status` as Google's error, its message kept.
fn refusal(status: u16, body: &[u8]) -> Value {
    let kind = match status {
        400 | 422 => "INVALID_ARGUMENT",
        401 => "UNAUTHENTICATED",
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        413 => "INVALID_ARGUMENT",
        429 => "RESOURCE_EXHAUSTED",
        503 | 529 => "UNAVAILABLE",
        504 => "DEADLINE_EXCEEDED",
        _ => "INTERNAL",
    };
    let said: Option<Value> = serde_json::from_slice(body).ok();
    let message = said
        .as_ref()
        .and_then(|said| {
            said["error"]["message"]
                .as_str()
                .or(said["message"].as_str())
        })
        .map_or_else(
            || format!("the model's endpoint answered {status}"),
            str::to_owned,
        );
    json!({"error": {"code": status, "message": message, "status": kind}})
}

#[cfg(test)]
mod tests;
