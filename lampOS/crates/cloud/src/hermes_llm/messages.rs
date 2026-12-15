//! Anthropic's Messages API on the forwarder, so Claude Code on the lamp
//! chats through it (`ANTHROPIC_BASE_URL=http://127.0.0.1:7741/v1/deepseek`):
//! a `POST /v1/messages` body made a Chat Completions one for the same
//! upstream path as any chat ([`chat_request`]), and the chat's answer made
//! Anthropic's again ([`Reply`]), a stream as Server-Sent Events, else one
//! JSON message.
//!
//! The request: `system` (a string or text blocks) as one system message;
//! text, `tool_use`, `tool_result` and `thinking` blocks as the chat's
//! content, `tool_calls`, `tool` messages and `reasoning_content` (DeepSeek
//! asks its reasoning back within a tool turn); an image or document as a
//! one-line note, as the lamp's DeepSeek reads no images; `tools`
//! (`input_schema` as `parameters`; a server tool, with none, left out),
//! `tool_choice`, `temperature`, `top_p`, `stop_sequences`, and
//! `max_tokens` capped at [`MOST_TOKENS`]. `thinking`, `top_k` and
//! `metadata` are not passed. Any model asked (Claude Code's `claude-*`,
//! or another set by `ANTHROPIC_MODEL`) is asked as the
//! forwarder's model and said back as the one asked.
//!
//! Upstream is always asked to stream (`stream_options.include_usage`), so
//! one reader serves both kinds of answer; an upstream that answers one
//! JSON anyway is read whole. An upstream refusal is Anthropic's error
//! JSON with its status; an error inside the stream, an `error` event.
//! `count_tokens` is answered here as a guess, a token per four bytes of
//! the request ([`count_tokens`]), which Claude Code takes for its context
//! meter only.
use serde_json::{Value, json};

/// The most output tokens asked: Claude Code asks 32,000 and more, which
/// DeepSeek's chat refuses (its most is 8K).
// ponytail: one cap for every route; a per-model cap if an own model needs more.
pub const MOST_TOKENS: u64 = 8192;
/// The most of an upstream answer held at once: a pending stream line, or
/// a whole JSON answer.
pub(super) const MOST_HELD: usize = 8 * 1024 * 1024;

/// What the caller asked, for the answer: the model said back and whether
/// to stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub model: String,
    pub stream: bool,
}

/// A Messages request `body` as the Chat Completions body for `model`, and
/// what was asked; `None` when it isn't a Messages request.
pub fn chat_request(body: &[u8], model: &str) -> Option<(Vec<u8>, Asked)> {
    let asked: Value = serde_json::from_slice(body).ok()?;
    let mut chat = vec![];
    let system = match &asked["system"] {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => texts(blocks),
        _ => String::new(),
    };
    if !system.is_empty() {
        chat.push(json!({"role": "system", "content": system}));
    }
    for message in asked["messages"].as_array()? {
        let blocks = match &message["content"] {
            Value::String(text) => vec![json!({"type": "text", "text": text})],
            Value::Array(blocks) => blocks.clone(),
            _ => return None,
        };
        match message["role"].as_str()? {
            "assistant" => chat.push(assistant(&blocks)),
            _ => chat.extend(user(&blocks)),
        }
    }
    let mut out = json!({
        "model": model,
        "messages": chat,
        "stream": true,
        "stream_options": {"include_usage": true},
        "max_tokens": asked["max_tokens"].as_u64().unwrap_or(MOST_TOKENS).min(MOST_TOKENS),
    });
    for key in ["temperature", "top_p"] {
        if asked[key].is_number() {
            out[key] = asked[key].clone();
        }
    }
    if asked["stop_sequences"].is_array() {
        out["stop"] = asked["stop_sequences"].clone();
    }
    let tools: Vec<Value> = asked["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|tool| tool["input_schema"].is_object())
        .map(|tool| {
            json!({"type": "function", "function": {
                "name": tool["name"],
                "description": tool["description"].as_str().unwrap_or_default(),
                "parameters": tool["input_schema"],
            }})
        })
        .collect();
    if !tools.is_empty() {
        out["tools"] = tools.into();
        let choice = &asked["tool_choice"];
        match choice["type"].as_str() {
            Some("any") => out["tool_choice"] = "required".into(),
            Some("none") => out["tool_choice"] = "none".into(),
            Some("tool") => {
                out["tool_choice"] =
                    json!({"type": "function", "function": {"name": choice["name"]}})
            }
            _ => {}
        }
    }
    let asked = Asked {
        model: asked["model"].as_str().unwrap_or("claude").to_owned(),
        stream: asked["stream"].as_bool().unwrap_or(false),
    };
    Some((out.to_string().into_bytes(), asked))
}

/// The text of text blocks, a note for each image or document.
fn texts(blocks: &[Value]) -> String {
    blocks
        .iter()
        .filter_map(|block| match block["type"].as_str() {
            Some("text") => block["text"].as_str().map(str::to_owned),
            Some("image") => Some("[an image was here; this model reads text only]".into()),
            Some("document") => Some("[a document was here; this model reads text only]".into()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// A user turn: its tool results first, as `tool` messages (they must follow
/// the assistant's calls), then its text, if any.
fn user(blocks: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = blocks
        .iter()
        .filter(|block| block["type"] == "tool_result")
        .map(|block| {
            let content = match &block["content"] {
                Value::String(text) => text.clone(),
                Value::Array(parts) => texts(parts),
                _ => String::new(),
            };
            let content = if block["is_error"] == true {
                format!("Error: {content}")
            } else {
                content
            };
            json!({"role": "tool", "tool_call_id": block["tool_use_id"], "content": content})
        })
        .collect();
    let text = texts(blocks);
    if !text.is_empty() {
        out.push(json!({"role": "user", "content": text}));
    }
    out
}

/// An assistant turn: its text, reasoning and tool calls.
fn assistant(blocks: &[Value]) -> Value {
    let joined = |kind: &str, field: &str| {
        blocks
            .iter()
            .filter(|block| block["type"] == kind)
            .filter_map(|block| block[field].as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let calls: Vec<Value> = blocks
        .iter()
        .filter(|block| block["type"] == "tool_use")
        .map(|block| {
            json!({"id": block["id"], "type": "function", "function": {
                "name": block["name"],
                "arguments": block["input"].to_string(),
            }})
        })
        .collect();
    let text = joined("text", "text");
    let mut out = json!({"role": "assistant", "content": text});
    if !calls.is_empty() {
        if text.is_empty() {
            out["content"] = Value::Null;
        }
        out["tool_calls"] = calls.into();
    }
    let reasoning = joined("thinking", "thinking");
    if !reasoning.is_empty() {
        out["reasoning_content"] = reasoning.into();
    }
    out
}

/// `count_tokens`' answer for a Messages `body`: a guess, a token per four
/// bytes of its system, messages and tools.
pub fn count_tokens(body: &[u8]) -> Option<String> {
    let asked: Value = serde_json::from_slice(body).ok()?;
    let bytes: usize = ["system", "messages", "tools"]
        .iter()
        .filter(|key| !asked[**key].is_null())
        .map(|key| asked[*key].to_string().len())
        .sum();
    Some(json!({"input_tokens": bytes.div_ceil(4)}).to_string())
}

/// The block being written.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Thinking,
    Text,
    Tool(u64),
}

/// A chat answer made a Messages answer as its pieces pass: [`Reply::begin`]
/// with the upstream status, [`Reply::feed`] each piece, [`Reply::end`].
pub struct Reply {
    asked: Asked,
    id: String,
    ok: bool,
    status: u16,
    /// Upstream answers in Server-Sent Events.
    sse: bool,
    held: Vec<u8>,
    /// The events so far, kept for one JSON when not streamed.
    kept: Vec<Value>,
    open: Option<(Open, usize)>,
    blocks: usize,
    tools: bool,
    stop: Option<&'static str>,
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
            id: format!("msg_lamp{nanos:x}"),
            ok: false,
            status: 0,
            sse: false,
            held: vec![],
            kept: vec![],
            open: None,
            blocks: 0,
            tools: false,
            stop: None,
            usage: json!({"input_tokens": 0, "output_tokens": 0}),
            failed: false,
        }
    }

    /// The `Content-Type` to answer with and its first bytes, for an
    /// upstream answer of `status` and `kind`.
    pub fn begin(&mut self, status: u16, kind: &str) -> (&'static str, Vec<u8>) {
        self.status = status;
        self.ok = (200..300).contains(&status);
        self.sse = kind.contains("text/event-stream");
        if !(self.ok && self.asked.stream) {
            return ("application/json", vec![]);
        }
        let start = json!({"type": "message_start", "message": self.message()});
        ("text/event-stream", sse(&[start, json!({"type": "ping"})]))
    }

    /// An upstream piece: the events it finishes, when streamed.
    pub fn feed(&mut self, piece: &[u8]) -> Vec<u8> {
        if self.failed {
            return vec![];
        }
        if self.held.len() + piece.len() > MOST_HELD {
            self.held = vec![];
            let error = self.fail("the model's answer is too large");
            return self.emit(vec![error]);
        }
        self.held.extend_from_slice(piece);
        if !(self.ok && self.sse) {
            return vec![];
        }
        let Some(last) = self.held.iter().rposition(|byte| *byte == b'\n') else {
            return vec![];
        };
        let lines: Vec<u8> = self.held.drain(..=last).collect();
        let mut events = vec![];
        for line in lines.split(|byte| *byte == b'\n') {
            self.line(line, &mut events);
        }
        self.emit(events)
    }

    /// The answer's last bytes: the message's end, the one JSON message, or
    /// the error.
    pub fn end(&mut self) -> Vec<u8> {
        let held = std::mem::take(&mut self.held);
        if !self.ok {
            return refusal(self.status, &held).to_string().into_bytes();
        }
        let mut events = vec![];
        if self.sse {
            self.line(&held, &mut events);
        } else if let Some(chunk) = serde_json::from_slice::<Value>(&held).ok().map(whole) {
            self.chunk(&chunk, &mut events);
        } else if !self.failed {
            events.push(self.fail("the model's answer can't be read"));
        }
        // No finish_reason: upstream stopped early, not a finished turn.
        if !self.failed && self.stop.is_none() {
            events.push(self.fail("the model's answer ended before it finished"));
        }
        if !self.failed {
            self.close(&mut events);
            events.push(json!({"type": "message_delta",
                "delta": {"stop_reason": self.stop_reason(), "stop_sequence": null},
                "usage": self.usage}));
            events.push(json!({"type": "message_stop"}));
        }
        if self.asked.stream {
            return sse(&events);
        }
        self.kept.extend(events);
        self.folded().to_string().into_bytes()
    }

    /// The answer cut on the way: its error, as [`Reply::end`] would send it.
    pub fn cut(&mut self) -> Vec<u8> {
        if self.failed || !self.ok {
            return self.end();
        }
        let error = self.fail("the model's answer was cut on the way");
        let mut out = self.emit(vec![error]);
        out.extend(self.end());
        out
    }

    fn stop_reason(&self) -> &'static str {
        match self.stop {
            Some("max_tokens") => "max_tokens",
            _ if self.tools => "tool_use",
            Some(reason) => reason,
            None => "end_turn",
        }
    }

    fn emit(&mut self, events: Vec<Value>) -> Vec<u8> {
        if self.asked.stream {
            return sse(&events);
        }
        self.kept.extend(events);
        vec![]
    }

    fn fail(&mut self, message: &str) -> Value {
        self.failed = true;
        json!({"type": "error", "error": {"type": "api_error", "message": message}})
    }

    fn line(&mut self, line: &[u8], events: &mut Vec<Value>) {
        let line = String::from_utf8_lossy(line);
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            return;
        };
        if let Ok(chunk) = serde_json::from_str::<Value>(data) {
            self.chunk(&chunk, events);
        }
    }

    /// One chat chunk's events.
    fn chunk(&mut self, chunk: &Value, events: &mut Vec<Value>) {
        if self.failed {
            return;
        }
        if let Some(error) = chunk.get("error") {
            let message = error["message"].as_str().unwrap_or("the model failed");
            events.push(self.fail(message));
            return;
        }
        if chunk["usage"].is_object() {
            self.usage = usage(&chunk["usage"]);
        }
        let choice = &chunk["choices"][0];
        let delta = &choice["delta"];
        let said = |field: &str| delta[field].as_str().filter(|text| !text.is_empty());
        if let Some(text) = said("reasoning_content") {
            let block = json!({"type": "thinking", "thinking": "", "signature": ""});
            let index = self.open(Open::Thinking, block, events);
            events.push(delta_event(
                index,
                json!({"type": "thinking_delta", "thinking": text}),
            ));
        }
        if let Some(text) = said("content") {
            let index = self.open(Open::Text, json!({"type": "text", "text": ""}), events);
            events.push(delta_event(
                index,
                json!({"type": "text_delta", "text": text}),
            ));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let at = call["index"].as_u64().unwrap_or(0);
            let id = call["id"]
                .as_str()
                .map_or_else(|| format!("toolu_lamp{at}"), str::to_owned);
            let block = json!({"type": "tool_use", "id": id,
                "name": call["function"]["name"].as_str().unwrap_or_default(), "input": {}});
            let index = self.open(Open::Tool(at), block, events);
            self.tools = true;
            if let Some(arguments) = call["function"]["arguments"]
                .as_str()
                .filter(|text| !text.is_empty())
            {
                events.push(delta_event(
                    index,
                    json!({"type": "input_json_delta", "partial_json": arguments}),
                ));
            }
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.stop = Some(match reason {
                "tool_calls" | "function_call" => "tool_use",
                "length" => "max_tokens",
                "content_filter" => "refusal",
                _ => "end_turn",
            });
        }
    }

    /// The block of `kind` being written, else `block` started; its index.
    fn open(&mut self, kind: Open, block: Value, events: &mut Vec<Value>) -> usize {
        if let Some((open, index)) = self.open
            && open == kind
        {
            return index;
        }
        self.close(events);
        let index = self.blocks;
        self.blocks += 1;
        self.open = Some((kind, index));
        events.push(json!({"type": "content_block_start", "index": index, "content_block": block}));
        index
    }

    fn close(&mut self, events: &mut Vec<Value>) {
        if let Some((_, index)) = self.open.take() {
            events.push(json!({"type": "content_block_stop", "index": index}));
        }
    }

    fn message(&self) -> Value {
        json!({"id": self.id, "type": "message", "role": "assistant", "model": self.asked.model,
            "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": {"input_tokens": 0, "output_tokens": 0}})
    }

    /// The kept events as one message, or the error among them.
    fn folded(&self) -> Value {
        if let Some(error) = self.kept.iter().find(|event| event["type"] == "error") {
            return error.clone();
        }
        let mut message = self.message();
        let mut content: Vec<Value> = vec![];
        let mut input = String::new();
        for event in &self.kept {
            match event["type"].as_str() {
                Some("content_block_start") => {
                    content.push(event["content_block"].clone());
                    input.clear();
                }
                Some("content_block_delta") => {
                    let Some(block) = content.last_mut() else {
                        continue;
                    };
                    let delta = &event["delta"];
                    let (field, piece) = match delta["type"].as_str() {
                        Some("text_delta") => ("text", &delta["text"]),
                        Some("thinking_delta") => ("thinking", &delta["thinking"]),
                        _ => {
                            input.push_str(delta["partial_json"].as_str().unwrap_or_default());
                            continue;
                        }
                    };
                    if let Value::String(text) = &mut block[field] {
                        text.push_str(piece.as_str().unwrap_or_default());
                    }
                }
                Some("content_block_stop") => {
                    if let Some(block) = content
                        .last_mut()
                        .filter(|block| block["type"] == "tool_use")
                    {
                        block["input"] = serde_json::from_str(&input).unwrap_or_else(|_| json!({}));
                    }
                }
                Some("message_delta") => {
                    message["stop_reason"] = event["delta"]["stop_reason"].clone();
                    message["usage"] = event["usage"].clone();
                }
                _ => {}
            }
        }
        message["content"] = content.into();
        message
    }
}

/// A whole chat answer as one chunk, its message as the delta.
pub(super) fn whole(answer: Value) -> Value {
    if answer.get("error").is_some() {
        return answer;
    }
    let choice = &answer["choices"][0];
    let mut delta = choice["message"].clone();
    if let Some(calls) = delta["tool_calls"].as_array_mut() {
        for (index, call) in calls.iter_mut().enumerate() {
            call["index"] = index.into();
        }
    }
    json!({"choices": [{"delta": delta, "finish_reason": choice["finish_reason"]}],
        "usage": answer["usage"]})
}

/// A chat `usage` in Anthropic's words, the cache's reads apart.
fn usage(usage: &Value) -> Value {
    let count = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
    let prompt = count("/prompt_tokens").unwrap_or(0);
    let cached = count("/prompt_cache_hit_tokens")
        .or_else(|| count("/prompt_tokens_details/cached_tokens"))
        .unwrap_or(0);
    json!({"input_tokens": prompt.saturating_sub(cached),
        "cache_read_input_tokens": cached,
        "output_tokens": count("/completion_tokens").unwrap_or(0)})
}

fn delta_event(index: usize, delta: Value) -> Value {
    json!({"type": "content_block_delta", "index": index, "delta": delta})
}

fn sse(events: &[Value]) -> Vec<u8> {
    events
        .iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap_or("error")
            )
        })
        .collect::<String>()
        .into_bytes()
}

/// An upstream refusal of `status` as Anthropic's error, its message kept.
fn refusal(status: u16, body: &[u8]) -> Value {
    let kind = match status {
        400 | 422 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        503 | 529 => "overloaded_error",
        _ => "api_error",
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
    json!({"type": "error", "error": {"type": kind, "message": message}})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(stream: bool) -> Asked {
        Asked {
            model: "claude-sonnet-4-5".into(),
            stream,
        }
    }

    /// `pieces` through a reply of `status` and `kind`: its whole answer.
    fn through(reply: &mut Reply, status: u16, kind: &str, pieces: &[&str]) -> String {
        let (_, mut out) = reply.begin(status, kind);
        for piece in pieces {
            out.extend(reply.feed(piece.as_bytes()));
        }
        out.extend(reply.end());
        String::from_utf8(out).unwrap()
    }

    /// The `data:` of each event in `sse`.
    fn events(sse: &str) -> Vec<Value> {
        sse.lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .map(|data| serde_json::from_str(data).unwrap())
            .collect()
    }

    #[test]
    fn a_text_turn_is_one_chat_and_streams_back_as_anthropics_events() {
        let body = r#"{"model":"claude-sonnet-4-5","max_tokens":32000,"stream":true,
            "system":[{"type":"text","text":"You are Claude Code.","cache_control":{"type":"ephemeral"}}],
            "messages":[{"role":"user","content":[{"type":"text","text":"say hi"}]}],
            "thinking":{"type":"enabled","budget_tokens":4000},"temperature":1}"#;
        let (chat, was) = chat_request(body.as_bytes(), "deepseek-flash").unwrap();
        assert_eq!(was, asked(true));
        let chat: Value = serde_json::from_slice(&chat).unwrap();
        assert_eq!(
            chat,
            json!({"model": "deepseek-flash", "stream": true,
                "stream_options": {"include_usage": true}, "max_tokens": 8192, "temperature": 1,
                "messages": [{"role": "system", "content": "You are Claude Code."},
                    {"role": "user", "content": "say hi"}]})
        );
        let mut reply = Reply::new(was);
        let out = through(
            &mut reply,
            200,
            "text/event-stream",
            &[
                "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Hi\"}}]}\n\ndata: {\"choi",
                "ces\":[{\"delta\":{\"content\":\" there\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":2,\"prompt_cache_hit_tokens\":10}}\n\ndata: [DONE]\n\n",
            ],
        );
        let kinds: Vec<_> = events(&out).iter().map(|e| e["type"].clone()).collect();
        assert_eq!(
            kinds,
            [
                "message_start",
                "ping",
                "content_block_start",
                "content_block_delta",
                "content_block_delta",
                "content_block_stop",
                "message_delta",
                "message_stop"
            ]
        );
        assert!(out.starts_with("event: message_start\ndata: "));
        let all = events(&out);
        assert_eq!(all[0]["message"]["model"], "claude-sonnet-4-5");
        assert_eq!(
            all[4]["delta"],
            json!({"type": "text_delta", "text": " there"})
        );
        assert_eq!(
            all[6],
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null},
                "usage": {"input_tokens": 2, "cache_read_input_tokens": 10, "output_tokens": 2}})
        );
    }

    #[test]
    fn a_tool_use_and_its_result_round_trip_as_chat_tool_calls() {
        let body = r#"{"model":"claude-haiku-4-5","max_tokens":100,
            "tools":[{"name":"Bash","description":"Run a command","input_schema":{"type":"object","properties":{"command":{"type":"string"}}}},
                     {"type":"web_search_20250305","name":"web_search"}],
            "tool_choice":{"type":"tool","name":"Bash"},"stop_sequences":["END"],
            "messages":[
              {"role":"user","content":"list files"},
              {"role":"assistant","content":[{"type":"thinking","thinking":"use ls","signature":""},
                {"type":"tool_use","id":"call_1","name":"Bash","input":{"command":"ls"}}]},
              {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1","content":[{"type":"text","text":"a.txt"}]},
                {"type":"text","text":"and now?"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AA=="}}]}]}"#;
        let (chat, was) = chat_request(body.as_bytes(), "deepseek-flash").unwrap();
        assert_eq!(
            was,
            Asked {
                model: "claude-haiku-4-5".into(),
                stream: false
            }
        );
        let chat: Value = serde_json::from_slice(&chat).unwrap();
        assert_eq!(chat["max_tokens"], 100);
        assert_eq!(chat["stop"], json!(["END"]));
        assert_eq!(
            chat["tools"],
            json!([{"type": "function", "function": {"name": "Bash", "description": "Run a command",
                "parameters": {"type": "object", "properties": {"command": {"type": "string"}}}}}])
        );
        assert_eq!(
            chat["tool_choice"],
            json!({"type": "function", "function": {"name": "Bash"}})
        );
        assert_eq!(
            chat["messages"],
            json!([
                {"role": "user", "content": "list files"},
                {"role": "assistant", "content": null, "reasoning_content": "use ls",
                 "tool_calls": [{"id": "call_1", "type": "function",
                    "function": {"name": "Bash", "arguments": "{\"command\":\"ls\"}"}}]},
                {"role": "tool", "tool_call_id": "call_1", "content": "a.txt"},
                {"role": "user", "content": "and now?\n\n[an image was here; this model reads text only]"}
            ])
        );
        // Not streamed: one JSON message, from an upstream that answered one too.
        let mut reply = Reply::new(was);
        let answer = r#"{"choices":[{"message":{"role":"assistant","content":"Reading.",
            "tool_calls":[{"id":"call_2","type":"function","function":{"name":"Bash","arguments":"{\"command\":\"cat a.txt\"}"}}]},
            "finish_reason":"tool_calls"}],"usage":{"prompt_tokens":40,"completion_tokens":9}}"#;
        let out = through(&mut reply, 200, "application/json", &[answer]);
        let message: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(message["type"], "message");
        assert_eq!(message["model"], "claude-haiku-4-5");
        assert_eq!(message["stop_reason"], "tool_use");
        assert_eq!(
            message["content"],
            json!([{"type": "text", "text": "Reading."},
                {"type": "tool_use", "id": "call_2", "name": "Bash", "input": {"command": "cat a.txt"}}])
        );
        assert_eq!(message["usage"]["input_tokens"], 40);
    }

    #[test]
    fn a_streamed_tool_call_split_across_deltas_is_one_tool_use_block() {
        let mut reply = Reply::new(asked(true));
        let out = through(
            &mut reply,
            200,
            "text/event-stream; charset=utf-8",
            &[
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"need ls\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_9\",\"type\":\"function\",\"function\":{\"name\":\"Bash\",\"arguments\":\"\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"comm\"}}]}}]}\n",
                "\ndata: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"and\\\":\\\"ls\\\"}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n",
            ],
        );
        let all = events(&out);
        let starts: Vec<_> = all
            .iter()
            .filter(|e| e["type"] == "content_block_start")
            .map(|e| (e["index"].clone(), e["content_block"]["type"].clone()))
            .collect();
        assert_eq!(
            starts,
            [(json!(0), json!("thinking")), (json!(1), json!("tool_use"))]
        );
        let tool_start = all
            .iter()
            .find(|e| e["content_block"]["type"] == "tool_use")
            .unwrap();
        assert_eq!(
            tool_start["content_block"],
            json!({"type": "tool_use", "id": "call_9", "name": "Bash", "input": {}})
        );
        let input: String = all
            .iter()
            .filter(|e| e["delta"]["type"] == "input_json_delta")
            .map(|e| {
                assert_eq!(e["index"], 1);
                e["delta"]["partial_json"].as_str().unwrap().to_owned()
            })
            .collect();
        assert_eq!(
            serde_json::from_str::<Value>(&input).unwrap(),
            json!({"command": "ls"})
        );
        let stops = all
            .iter()
            .filter(|e| e["type"] == "content_block_stop")
            .count();
        assert_eq!(stops, 2);
        let end = all.iter().find(|e| e["type"] == "message_delta").unwrap();
        assert_eq!(end["delta"]["stop_reason"], "tool_use");
        assert_eq!(all.last().unwrap()["type"], "message_stop");
    }

    #[test]
    fn an_upstream_error_is_anthropics_error_with_its_status_or_an_error_event() {
        let mut reply = Reply::new(asked(true));
        let (kind, first) = reply.begin(429, "application/json");
        assert_eq!((kind, first.len()), ("application/json", 0));
        assert!(
            reply
                .feed(br#"{"error":{"message":"slow down","#)
                .is_empty()
        );
        let out: Value =
            serde_json::from_slice(&[reply.feed(br#""type":"rate"}}"#), reply.end()].concat())
                .unwrap();
        assert_eq!(
            out,
            json!({"type": "error", "error": {"type": "rate_limit_error", "message": "slow down"}})
        );
        // Inside a stream: an error event, and no message_stop.
        let mut reply = Reply::new(asked(true));
        let out = through(
            &mut reply,
            200,
            "text/event-stream",
            &[
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"error\":{\"message\":\"upstream overloaded\"}}\n\n",
            ],
        );
        let all = events(&out);
        assert!(out.contains("event: error\ndata: "));
        assert_eq!(
            all.last().unwrap(),
            &json!({"type": "error", "error": {"type": "api_error", "message": "upstream overloaded"}})
        );
        assert!(all.iter().all(|e| e["type"] != "message_stop"));
    }

    #[test]
    fn count_tokens_is_a_token_per_four_bytes() {
        let body =
            br#"{"model":"claude-sonnet-4-5","messages":[{"role":"user","content":"abcd"}]}"#;
        let messages = r#"[{"role":"user","content":"abcd"}]"#.len();
        let want = json!({"input_tokens": messages.div_ceil(4)}).to_string();
        assert_eq!(count_tokens(body), Some(want));
        assert_eq!(count_tokens(b"not json"), None);
        assert_eq!(chat_request(b"{\"messages\":7}", "m"), None);
    }

    #[test]
    fn an_answer_with_no_finish_reason_or_cut_is_an_error_not_a_turn() {
        let piece = "data: {\"choices\":[{\"delta\":{\"content\":\"Hal\"}}]}\n\ndata: [DONE]\n\n";
        let mut reply = Reply::new(asked(true));
        let out = through(&mut reply, 200, "text/event-stream", &[piece]);
        let last = events(&out).pop().unwrap();
        assert_eq!(last["type"], "error", "{out}");
        assert!(!out.contains("message_stop"));
        // Cut on the way, not streamed: the error as the one JSON.
        let mut reply = Reply::new(asked(false));
        reply.begin(200, "text/event-stream");
        reply.feed(piece.split("data: [DONE]").next().unwrap().as_bytes());
        let out: Value = serde_json::from_slice(&reply.cut()).unwrap();
        assert_eq!(out["type"], "error");
        assert_eq!(
            out["error"]["message"],
            "the model's answer was cut on the way"
        );
    }

    #[test]
    fn any_model_is_asked_as_the_forwarders_and_said_back_and_a_failed_tool_says_so() {
        let body = r#"{"model":"gpt-5-mini","max_tokens":10,"messages":[
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"c1","is_error":true,"content":"no such file"}]}]}"#;
        let (chat, was) = chat_request(body.as_bytes(), "deepseek-flash").unwrap();
        assert_eq!(was.model, "gpt-5-mini");
        let chat: Value = serde_json::from_slice(&chat).unwrap();
        assert_eq!(chat["model"], "deepseek-flash");
        assert_eq!(chat["messages"][0]["content"], "Error: no such file");
        let mut reply = Reply::new(was);
        let (_, first) = reply.begin(200, "text/event-stream");
        assert!(first.is_empty());
        let out = through(
            &mut reply,
            200,
            "text/event-stream",
            &[
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
            ],
        );
        let message: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(message["model"], "gpt-5-mini");
        assert_eq!(message["content"][0]["text"], "ok");
    }
}
