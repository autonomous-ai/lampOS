//! OpenAI's Responses API on the forwarder's chat (`POST
//! /v1/deepseek/responses`), for Codex on the lamp: Codex 0.165 has dropped
//! `wire_api = "chat"` and only calls `POST <base_url>/responses`. A request
//! is made a Chat Completions one ([`chat_body`]) and sent the chat's own way
//! (the relay, or the person's own model, #8735); the chat's stream comes
//! back as Responses events ([`Translate`]).
//!
//! Only what Codex sends (`codex-rs/codex-api/src/common.rs`'s
//! `ResponsesApiRequest`, and a request 0.165 sent, captured 7 Dec): `input`
//! items `message` (roles `developer`, `system`, `user`, `assistant`; parts
//! `input_text`, `output_text`), `function_call`, `function_call_output` and
//! `reasoning`; `instructions`; `tools` of type `function` (a `namespace`,
//! `web_search` or `custom` tool is dropped: a chat model can't call it);
//! `tool_choice`; `max_output_tokens`; `stream`. `reasoning`, `include`,
//! `store`, `prompt_cache_key` and `client_metadata` are not sent on. An
//! image is dropped: the relay's DeepSeek reads text only.
//!
//! The events are those Codex reads (`codex-rs/codex-api/src/sse/
//! responses.rs`): `response.created`, `response.output_item.added`,
//! `response.output_text.delta`, `response.function_call_arguments.delta`
//! and `.done`, `response.output_item.done` (Codex keeps each finished item
//! from it) and `response.completed` with the chat's `usage`; an error in the
//! stream, or a cut one, is `response.failed`. With `stream: false` the chat
//! is still streamed, and the whole response is one JSON at its end.
//!
//! DeepSeek's `reasoning_content` comes back as a `reasoning` item whose
//! content is `reasoning_text` (Codex sends that back; `text` it drops), and is
//! sent again as the next assistant message's `reasoning_content`, as Hermes
//! keeps it: DeepSeek's thinking with tools wants it within a turn.
use serde_json::{Value, json};

/// The Chat Completions body for a Responses request `asked`, and whether
/// the Responses answer is a stream. `None`: not a Responses request.
pub fn chat_body(asked: &Value) -> Option<(Value, bool)> {
    let mut messages = Vec::new();
    if let Some(text) = asked["instructions"]
        .as_str()
        .filter(|text| !text.is_empty())
    {
        messages.push(json!({"role": "system", "content": text}));
    }
    match &asked["input"] {
        Value::String(text) => messages.push(json!({"role": "user", "content": text})),
        Value::Array(items) => add_items(&mut messages, items),
        _ => return None,
    }
    let tools: Vec<Value> = asked["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|tool| tool["type"] == "function")
        .map(|tool| {
            json!({"type": "function", "function": {
                "name": tool["name"],
                "description": tool["description"],
                "parameters": tool["parameters"],
            }})
        })
        .collect();
    let mut chat = json!({
        "model": asked["model"],
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if !tools.is_empty() {
        chat["tools"] = Value::Array(tools);
        chat["tool_choice"] = match &asked["tool_choice"] {
            Value::String(choice) => json!(choice),
            Value::Object(choice) if choice.get("type") == Some(&json!("function")) => {
                json!({"type": "function", "function": {"name": choice["name"]}})
            }
            _ => json!("auto"),
        };
    }
    if let Some(most) = asked["max_output_tokens"].as_u64() {
        chat["max_tokens"] = json!(most);
    }
    for kept in ["temperature", "top_p"] {
        if let Some(value) = asked.get(kept).filter(|value| value.is_number()) {
            chat[kept] = value.clone();
        }
    }
    Some((chat, asked["stream"].as_bool().unwrap_or(false)))
}

/// The text of a part list (`input_text`, `output_text`, `text`), or of a
/// plain string.
fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// `input`'s items as chat messages: a `function_call` joins the assistant
/// message just before it (parallel calls are one message), a `reasoning`
/// item goes on the next assistant message.
fn add_items(messages: &mut Vec<Value>, items: &[Value]) {
    let mut reasoning = String::new();
    for item in items {
        let kind = item["type"].as_str().unwrap_or("message");
        match kind {
            "message" => {
                let role = match item["role"].as_str() {
                    Some("developer" | "system") => "system",
                    Some("assistant") => "assistant",
                    _ => "user",
                };
                let mut message = json!({"role": role, "content": text_of(&item["content"])});
                if role == "assistant" && !reasoning.is_empty() {
                    message["reasoning_content"] = json!(std::mem::take(&mut reasoning));
                }
                messages.push(message);
            }
            "reasoning" => reasoning.push_str(&text_of(&item["content"])),
            "function_call" => {
                let call = json!({
                    "id": item["call_id"],
                    "type": "function",
                    "function": {"name": item["name"], "arguments": item["arguments"]},
                });
                let joins = messages
                    .last()
                    .is_some_and(|last| last["role"] == "assistant");
                if !joins {
                    messages.push(json!({"role": "assistant", "content": null}));
                }
                let last = messages.last_mut().expect("pushed above");
                if !reasoning.is_empty() {
                    last["reasoning_content"] = json!(std::mem::take(&mut reasoning));
                }
                match last["tool_calls"].as_array_mut() {
                    Some(calls) => calls.push(call),
                    None => last["tool_calls"] = json!([call]),
                }
            }
            "function_call_output" => {
                let output = &item["output"];
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": item["call_id"],
                    "content": text_of(output),
                }));
            }
            // Codex's other items (a `custom_tool_call`, a `web_search_call`)
            // come only from tools never sent on.
            _ => {}
        }
    }
}

/// One output item being made: its index in `output` is its place here.
enum Item {
    Reasoning(String),
    Message(String),
    Call {
        call_id: String,
        name: String,
        arguments: String,
    },
}

/// A chat stream (Server-Sent Events) made a Responses answer as it passes:
/// [`Self::feed`] each piece, then [`Self::end`] (or [`Self::fail`] when it
/// is cut). Each gives the bytes to send.
pub struct Translate {
    stream: bool,
    id: String,
    model: Value,
    created: bool,
    line: Vec<u8>,
    items: Vec<Item>,
    /// The chat's tool call index to its item's place.
    calls: Vec<(u64, usize)>,
    usage: Value,
    failed: Option<Value>,
}

impl Translate {
    /// For a Responses request on `model`, streamed or one JSON.
    pub fn new(stream: bool, model: Value) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            stream,
            id: format!("resp_{:x}", now.as_nanos()),
            model,
            created: false,
            line: Vec::new(),
            items: Vec::new(),
            calls: Vec::new(),
            usage: Value::Null,
            failed: None,
        }
    }

    /// The `Content-Type` sent.
    pub fn kind(&self) -> &'static str {
        if self.stream {
            "text/event-stream"
        } else {
            "application/json"
        }
    }

    pub fn feed(&mut self, piece: &[u8]) -> Vec<u8> {
        let mut out = self.start();
        for part in piece.split_inclusive(|byte| *byte == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                let line = std::mem::take(&mut self.line);
                out.extend(self.chat_line(&line));
            }
        }
        out
    }

    /// The stream's end: every item done, then `response.completed` (or
    /// the whole response, for one JSON).
    pub fn end(&mut self) -> Vec<u8> {
        let mut out = self.start();
        let line = std::mem::take(&mut self.line);
        out.extend(self.chat_line(&line));
        if self.failed.is_some() {
            return out;
        }
        for place in 0..self.items.len() {
            if let Item::Call { arguments, .. } = &self.items[place] {
                let done = json!({"item_id": item_id(place), "output_index": place, "arguments": arguments});
                out.extend(self.event("response.function_call_arguments.done", done));
            }
            let item = self.item(place, "completed");
            out.extend(self.event(
                "response.output_item.done",
                json!({"output_index": place, "item": item}),
            ));
        }
        let response = self.response("completed");
        if !self.stream {
            return response.to_string().into_bytes();
        }
        out.extend(self.event("response.completed", json!({"response": response})));
        out
    }

    /// The stream cut, or an error in it: `response.failed`.
    pub fn fail(&mut self, message: &str) -> Vec<u8> {
        let mut out = self.start();
        out.extend(self.failed_with(json!({"code": "server_error", "message": message})));
        out
    }

    fn failed_with(&mut self, error: Value) -> Vec<u8> {
        if self.failed.is_some() {
            return Vec::new();
        }
        self.failed = Some(error);
        let response = self.response("failed");
        if !self.stream {
            return response.to_string().into_bytes();
        }
        self.event("response.failed", json!({"response": response}))
    }

    /// `response.created`, once, first.
    fn start(&mut self) -> Vec<u8> {
        if std::mem::replace(&mut self.created, true) {
            return Vec::new();
        }
        let response = self.response("in_progress");
        self.event("response.created", json!({"response": response}))
    }

    /// One line of the chat's stream: its `data:` event's deltas, usage or
    /// error.
    fn chat_line(&mut self, line: &[u8]) -> Vec<u8> {
        let line = String::from_utf8_lossy(line);
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            return Vec::new();
        };
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            return Vec::new();
        };
        if self.failed.is_some() {
            return Vec::new();
        }
        if let Some(error) = event.get("error").filter(|error| !error.is_null()) {
            let message = error["message"]
                .as_str()
                .unwrap_or("the model's stream failed");
            return self.failed_with(json!({"code": "server_error", "message": message}));
        }
        if event["usage"].is_object() {
            self.usage = event["usage"].clone();
        }
        let delta = &event["choices"][0]["delta"];
        let mut out = Vec::new();
        if let Some(text) = delta["reasoning_content"]
            .as_str()
            .filter(|text| !text.is_empty())
        {
            out.extend(self.grow(text, true));
        }
        if let Some(text) = delta["content"].as_str().filter(|text| !text.is_empty()) {
            out.extend(self.grow(text, false));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            out.extend(self.call(call));
        }
        out
    }

    /// Text added to the reasoning or the message, each made when first
    /// needed.
    fn grow(&mut self, text: &str, reasoning: bool) -> Vec<u8> {
        let place = self.items.iter().position(|item| match item {
            Item::Reasoning(_) => reasoning,
            Item::Message(_) => !reasoning,
            Item::Call { .. } => false,
        });
        let mut out = Vec::new();
        let place = place.unwrap_or_else(|| {
            self.items.push(if reasoning {
                Item::Reasoning(String::new())
            } else {
                Item::Message(String::new())
            });
            let place = self.items.len() - 1;
            out.extend(self.added(place));
            place
        });
        match &mut self.items[place] {
            Item::Reasoning(kept) | Item::Message(kept) => kept.push_str(text),
            Item::Call { .. } => {}
        }
        if !reasoning {
            out.extend(self.event(
                "response.output_text.delta",
                json!({"item_id": item_id(place), "output_index": place, "content_index": 0, "delta": text}),
            ));
        }
        out
    }

    /// A tool call's piece: the first carries its id and name, the rest
    /// more of its arguments.
    fn call(&mut self, call: &Value) -> Vec<u8> {
        let index = call["index"].as_u64().unwrap_or(0);
        let mut out = Vec::new();
        let place = match self.calls.iter().find(|(seen, _)| *seen == index) {
            Some((_, place)) => *place,
            None => {
                self.items.push(Item::Call {
                    call_id: call["id"].as_str().unwrap_or_default().to_owned(),
                    name: String::new(),
                    arguments: String::new(),
                });
                let place = self.items.len() - 1;
                self.calls.push((index, place));
                // Added once its name is known, below.
                place
            }
        };
        let piece = call["function"]["arguments"].as_str().unwrap_or_default();
        let mut fresh = false;
        if let Item::Call {
            call_id,
            name,
            arguments,
        } = &mut self.items[place]
        {
            if call_id.is_empty() {
                call_id.push_str(call["id"].as_str().unwrap_or_default());
            }
            let unnamed = name.is_empty();
            name.push_str(call["function"]["name"].as_str().unwrap_or_default());
            fresh = unnamed && !name.is_empty();
            arguments.push_str(piece);
        }
        if fresh {
            out.extend(self.added(place));
        }
        if !piece.is_empty() {
            out.extend(self.event(
                "response.function_call_arguments.delta",
                json!({"item_id": item_id(place), "output_index": place, "delta": piece}),
            ));
        }
        out
    }

    fn added(&self, place: usize) -> Vec<u8> {
        let item = self.item(place, "in_progress");
        self.event(
            "response.output_item.added",
            json!({"output_index": place, "item": item}),
        )
    }

    /// The item at `place` as Codex reads it.
    fn item(&self, place: usize, status: &str) -> Value {
        let id = item_id(place);
        match &self.items[place] {
            Item::Reasoning(text) => json!({
                "type": "reasoning", "id": id, "summary": [],
                "content": [{"type": "reasoning_text", "text": text}], "encrypted_content": null,
            }),
            Item::Message(text) => json!({
                "type": "message", "id": id, "role": "assistant", "status": status,
                "content": [{"type": "output_text", "text": text, "annotations": []}],
            }),
            Item::Call {
                call_id,
                name,
                arguments,
            } => json!({
                "type": "function_call", "id": id, "status": status,
                "call_id": call_id, "name": name, "arguments": arguments,
            }),
        }
    }

    fn response(&self, status: &str) -> Value {
        let output: Vec<Value> = if status == "in_progress" {
            Vec::new()
        } else {
            (0..self.items.len())
                .map(|place| self.item(place, "completed"))
                .collect()
        };
        let mut response = json!({
            "id": self.id, "object": "response", "status": status,
            "model": self.model, "output": output, "usage": usage(&self.usage),
        });
        if let Some(error) = &self.failed {
            response["error"] = error.clone();
        }
        response
    }

    fn event(&self, kind: &str, mut body: Value) -> Vec<u8> {
        if !self.stream {
            return Vec::new();
        }
        body["type"] = json!(kind);
        format!("event: {kind}\ndata: {body}\n\n").into_bytes()
    }
}

fn item_id(place: usize) -> String {
    format!("item_{place}")
}

/// The chat's `usage` in the Responses' words (`null` without one).
fn usage(chat: &Value) -> Value {
    let Some(input) = chat["prompt_tokens"].as_u64() else {
        return Value::Null;
    };
    let output = chat["completion_tokens"].as_u64().unwrap_or(0);
    let cached = chat["prompt_cache_hit_tokens"]
        .as_u64()
        .or_else(|| chat["prompt_tokens_details"]["cached_tokens"].as_u64())
        .unwrap_or(0);
    let reasoning = chat["completion_tokens_details"]["reasoning_tokens"]
        .as_u64()
        .unwrap_or(0);
    json!({
        "input_tokens": input,
        "input_tokens_details": {"cached_tokens": cached},
        "output_tokens": output,
        "output_tokens_details": {"reasoning_tokens": reasoning},
        "total_tokens": chat["total_tokens"].as_u64().unwrap_or(input + output),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The events in a Responses stream, as (type, data).
    fn events(bytes: &[u8]) -> Vec<(String, Value)> {
        String::from_utf8(bytes.to_vec())
            .unwrap()
            .split("\n\n")
            .filter(|block| !block.trim().is_empty())
            .map(|block| {
                let data = block
                    .lines()
                    .find_map(|line| line.strip_prefix("data: "))
                    .unwrap();
                let data: Value = serde_json::from_str(data).unwrap();
                (data["type"].as_str().unwrap().to_owned(), data)
            })
            .collect()
    }

    fn kinds(events: &[(String, Value)]) -> Vec<&str> {
        events.iter().map(|(kind, _)| kind.as_str()).collect()
    }

    /// The first request Codex 0.165 sent (`codex exec "say hi"`), cut to
    /// its shape: developer messages, no `instructions`, function,
    /// namespace and web search tools.
    const CODEX_FIRST: &str = r#"{"model":"deepseek-flash","stream":true,
        "input":[
          {"type":"message","id":"msg_1","role":"developer","content":[{"type":"input_text","text":"You are Codex."}]},
          {"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context/>"}]},
          {"type":"message","role":"user","content":[{"type":"input_text","text":"say hi"}]}],
        "tools":[
          {"type":"function","name":"exec_command","description":"Runs a command.","strict":false,
           "parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}},
          {"type":"namespace","name":"multi_agent_v1","tools":[]},
          {"type":"web_search","external_web_access":false}],
        "tool_choice":"auto","parallel_tool_calls":true,"reasoning":{"summary":"auto"},
        "store":false,"include":["reasoning.encrypted_content"],"prompt_cache_key":"k",
        "max_output_tokens":2000}"#;

    #[test]
    fn codexs_first_request_is_a_streamed_chat_with_its_function_tools() {
        let (chat, stream) = chat_body(&serde_json::from_str(CODEX_FIRST).unwrap()).unwrap();
        assert!(stream);
        assert_eq!(
            chat,
            json!({
                "model": "deepseek-flash", "stream": true,
                "stream_options": {"include_usage": true},
                "messages": [
                    {"role": "system", "content": "You are Codex."},
                    {"role": "user", "content": "<environment_context/>"},
                    {"role": "user", "content": "say hi"},
                ],
                "tools": [{"type": "function", "function": {
                    "name": "exec_command", "description": "Runs a command.",
                    "parameters": {"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]},
                }}],
                "tool_choice": "auto",
                "max_tokens": 2000,
            })
        );
        assert!(chat_body(&json!({"model": "deepseek-flash"})).is_none());
    }

    #[test]
    fn a_text_turn_streams_as_responses_events_with_usage() {
        let mut translate = Translate::new(true, json!("deepseek-flash"));
        let chat = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n\
            data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Greet.\"}}]}\n\n\
            data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n\
            data: {\"choices\":[{\"delta\":{\"content\":\" there\"},\"finish_reason\":\"stop\"}]}\n\n\
            data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":3,\"total_tokens\":15,\"prompt_cache_hit_tokens\":8}}\n\n\
            data: [DONE]\n\n";
        // Cut mid-line, as the relay's pieces come.
        let (one, two) = chat.split_at(70);
        let mut out = translate.feed(one.as_bytes());
        out.extend(translate.feed(two.as_bytes()));
        out.extend(translate.end());
        let events = events(&out);
        assert_eq!(
            kinds(&events),
            [
                "response.created",
                "response.output_item.added",
                "response.output_item.added",
                "response.output_text.delta",
                "response.output_text.delta",
                "response.output_item.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(events[4].1["delta"], " there");
        assert_eq!(
            events[5].1["item"],
            json!({"type":"reasoning","id":"item_0","summary":[],
                   "content":[{"type":"reasoning_text","text":"Greet."}],"encrypted_content":null})
        );
        assert_eq!(events[6].1["item"]["content"][0]["text"], "Hi there");
        let done = &events[7].1["response"];
        assert_eq!(done["status"], "completed");
        assert_eq!(
            done["usage"],
            json!({"input_tokens":12,"input_tokens_details":{"cached_tokens":8},
                   "output_tokens":3,"output_tokens_details":{"reasoning_tokens":0},"total_tokens":15})
        );
    }

    #[test]
    fn a_tool_call_split_across_deltas_is_one_function_call() {
        let mut translate = Translate::new(true, json!("deepseek-flash"));
        let pieces = [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_7","type":"function","function":{"name":"exec_command","arguments":""}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"cmd\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"ls\"}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            "data: [DONE]",
        ];
        let mut out = Vec::new();
        for piece in pieces {
            out.extend(translate.feed(format!("{piece}\n\n").as_bytes()));
        }
        out.extend(translate.end());
        let events = events(&out);
        assert_eq!(
            kinds(&events),
            [
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(events[1].1["item"]["name"], "exec_command");
        assert_eq!(events[4].1["arguments"], r#"{"cmd":"ls"}"#);
        assert_eq!(
            events[5].1["item"],
            json!({"type":"function_call","id":"item_0","status":"completed",
                   "call_id":"call_7","name":"exec_command","arguments":"{\"cmd\":\"ls\"}"})
        );
    }

    #[test]
    fn a_tool_call_round_trip_is_one_assistant_message_then_its_result() {
        // Codex's second request: the call it was given, and its output.
        let asked = json!({"model": "deepseek-flash", "stream": true, "input": [
            {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "list files"}]},
            {"type": "reasoning", "id": "item_0", "summary": [], "content": [{"type": "reasoning_text", "text": "Use ls."}]},
            {"type": "function_call", "id": "item_1", "call_id": "call_7", "name": "exec_command", "arguments": "{\"cmd\":\"ls\"}"},
            {"type": "function_call", "call_id": "call_8", "name": "exec_command", "arguments": "{\"cmd\":\"pwd\"}"},
            {"type": "function_call_output", "call_id": "call_7", "output": "a.txt"},
            {"type": "function_call_output", "call_id": "call_8", "output": [{"type": "input_text", "text": "/tmp"}]},
        ]});
        let (chat, stream) = chat_body(&asked).unwrap();
        assert!(stream);
        assert_eq!(
            chat["messages"],
            json!([
                {"role": "user", "content": "list files"},
                {"role": "assistant", "content": null, "reasoning_content": "Use ls.", "tool_calls": [
                    {"id": "call_7", "type": "function", "function": {"name": "exec_command", "arguments": "{\"cmd\":\"ls\"}"}},
                    {"id": "call_8", "type": "function", "function": {"name": "exec_command", "arguments": "{\"cmd\":\"pwd\"}"}},
                ]},
                {"role": "tool", "tool_call_id": "call_7", "content": "a.txt"},
                {"role": "tool", "tool_call_id": "call_8", "content": "/tmp"},
            ])
        );
        assert!(chat.get("tools").is_none());
    }

    #[test]
    fn an_error_in_the_stream_or_a_cut_one_is_response_failed() {
        let mut translate = Translate::new(true, json!("deepseek-flash"));
        let mut out = translate.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n");
        out.extend(translate.feed(
            b"data: {\"error\":{\"message\":\"upstream overloaded\",\"type\":\"server_error\"}}\n\n",
        ));
        out.extend(translate.end());
        let failed = events(&out);
        assert_eq!(
            kinds(&failed),
            [
                "response.created",
                "response.output_item.added",
                "response.output_text.delta",
                "response.failed",
            ]
        );
        assert_eq!(
            failed[3].1["response"]["error"],
            json!({"code": "server_error", "message": "upstream overloaded"})
        );

        let mut cut = Translate::new(true, json!("deepseek-flash"));
        let cut = events(&cut.fail("the model's answer was cut"));
        assert_eq!(kinds(&cut), ["response.created", "response.failed"]);
    }

    #[test]
    fn not_streamed_it_is_one_response_json() {
        let mut translate = Translate::new(false, json!("deepseek-flash"));
        assert_eq!(translate.kind(), "application/json");
        let mut out = translate
            .feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n\n");
        out.extend(translate.end());
        let response: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(response["status"], "completed");
        assert_eq!(response["output"][0]["content"][0]["text"], "Hi");
        assert_eq!(response["usage"], Value::Null);
    }
}
