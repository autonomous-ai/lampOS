use super::*;

fn asked(model: &str, stream: bool) -> Asked {
    Asked {
        model: model.into(),
        stream,
    }
}

/// `pieces` through a reply of `status` and `kind`: its whole answer.
fn through(reply: &mut Reply, status: u16, kind: &str, pieces: &[&str]) -> String {
    reply.begin(status, kind);
    let mut out = vec![];
    for piece in pieces {
        out.extend(reply.feed(piece.as_bytes()));
    }
    out.extend(reply.end());
    String::from_utf8(out).unwrap()
}

/// The `data:` of each line in `sse`.
fn chunks(sse: &str) -> Vec<Value> {
    sse.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

fn chat_of(body: &str, was: Asked) -> Value {
    let (chat, back) = chat_request(body.as_bytes(), was.clone(), "deepseek-flash").unwrap();
    assert_eq!(back, was);
    serde_json::from_slice(&chat).unwrap()
}

#[test]
fn gemini_paths_are_matched_by_prefix_with_the_model_in_them() {
    let at = asked_path;
    assert_eq!(
        at("/v1/deepseek/v1beta/models/gemini-3.1-pro-preview-customtools:streamGenerateContent"),
        Some(("gemini-3.1-pro-preview-customtools", Method::Stream))
    );
    assert_eq!(
        at("/v1/deepseek/v1beta/models/gemini-3.5-flash-lite:generateContent"),
        Some(("gemini-3.5-flash-lite", Method::Generate))
    );
    assert_eq!(
        at("/v1/deepseek/v1beta/models/gemini-2.5-flash:countTokens"),
        Some(("gemini-2.5-flash", Method::Count))
    );
    for other in [
        "/v1/deepseek/v1beta/models/gemini-2.5-flash:embedContent",
        "/v1/deepseek/v1beta/models/gemini-2.5-flash",
        "/v1/deepseek/v1beta/models/:generateContent",
        "/v1/deepseek/v1beta/models/a/b:generateContent",
        "/v1beta/models/gemini-2.5-flash:generateContent",
        "/v1/deepseek/v1/models/gemini-2.5-flash:generateContent",
    ] {
        assert_eq!(at(other), None, "{other}");
    }
}

#[test]
fn a_text_turn_is_one_chat_and_streams_back_as_gemini_chunks() {
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"say hi"}]}],
        "systemInstruction":{"role":"user","parts":[{"text":"You are Gemini CLI."}]},
        "generationConfig":{"temperature":0.5,"topP":0.9,"topK":64,"maxOutputTokens":65536,
            "stopSequences":["END"],"thinkingConfig":{"includeThoughts":true}}}"#;
    let was = asked("gemini-3.1-pro-preview", true);
    assert_eq!(
        chat_of(body, was.clone()),
        json!({"model": "deepseek-flash", "stream": true,
            "stream_options": {"include_usage": true}, "max_tokens": 8192,
            "temperature": 0.5, "top_p": 0.9, "stop": ["END"],
            "messages": [{"role": "system", "content": "You are Gemini CLI."},
                {"role": "user", "content": "say hi"}]})
    );
    let mut reply = Reply::new(was);
    assert_eq!(reply.begin(200, "text/event-stream"), "text/event-stream");
    let out = through(
        &mut reply,
        200,
        "text/event-stream",
        &[
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"greet\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choi",
            "ces\":[{\"delta\":{\"content\":\" there\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":5,\"prompt_cache_hit_tokens\":10,\"completion_tokens_details\":{\"reasoning_tokens\":2}}}\n\ndata: [DONE]\n\n",
        ],
    );
    let all = chunks(&out);
    assert_eq!(all.len(), 4, "{out}");
    let parts: Vec<_> = all
        .iter()
        .map(|chunk| chunk["candidates"][0]["content"]["parts"].clone())
        .collect();
    assert_eq!(
        parts,
        [
            json!([{"text": "greet", "thought": true}]),
            json!([{"text": "Hi"}]),
            json!([{"text": " there"}]),
            json!([])
        ]
    );
    assert!(
        all.iter()
            .all(|chunk| chunk["modelVersion"] == "gemini-3.1-pro-preview")
    );
    assert_eq!(all[3]["candidates"][0]["finishReason"], "STOP");
    assert_eq!(
        all[3]["usageMetadata"],
        json!({"promptTokenCount": 12, "candidatesTokenCount": 3, "thoughtsTokenCount": 2,
            "cachedContentTokenCount": 10, "totalTokenCount": 17})
    );
    assert!(
        all[..3]
            .iter()
            .all(|chunk| chunk.get("usageMetadata").is_none())
    );
}

#[test]
fn a_function_call_and_its_response_round_trip_as_chat_tool_calls() {
    let body = r#"{"contents":[
          {"role":"user","parts":[{"text":"list files"}]},
          {"role":"model","parts":[{"text":"I will look","thought":true},
            {"functionCall":{"name":"run_shell_command","args":{"command":"ls"}},"thoughtSignature":"skip_thought_signature_validator"}]},
          {"role":"user","parts":[{"functionResponse":{"id":"run_shell_command-1765-0","name":"run_shell_command","response":{"output":"a.txt"}}}]},
          {"role":"user","parts":[{"text":"and now?"},{"inlineData":{"mimeType":"image/png","data":"AA=="}}]}],
        "tools":[{"functionDeclarations":[
            {"name":"run_shell_command","description":"Run a command","parametersJsonSchema":{"type":"object","properties":{"command":{"type":"string"}}}},
            {"name":"read_file","parameters":{"type":"OBJECT","properties":{"path":{"type":"STRING"}},"required":["path"]}},
            {"name":"no_args"}]},
          {"googleSearch":{}}],
        "toolConfig":{"functionCallingConfig":{"mode":"ANY","allowedFunctionNames":["read_file"]}}}"#;
    let chat = chat_of(body, asked("gemini-2.5-pro", true));
    assert_eq!(
        chat["tools"],
        json!([
            {"type": "function", "function": {"name": "run_shell_command", "description": "Run a command",
                "parameters": {"type": "object", "properties": {"command": {"type": "string"}}}}},
            {"type": "function", "function": {"name": "read_file", "description": "",
                "parameters": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}}},
            {"type": "function", "function": {"name": "no_args", "description": "",
                "parameters": {"type": "object", "properties": {}}}}
        ])
    );
    assert_eq!(
        chat["tool_choice"],
        json!({"type": "function", "function": {"name": "read_file"}})
    );
    assert_eq!(
        chat["messages"],
        json!([
            {"role": "user", "content": "list files"},
            {"role": "assistant", "content": null, "reasoning_content": "I will look",
             "tool_calls": [{"id": "call_lamp1", "type": "function",
                "function": {"name": "run_shell_command", "arguments": "{\"command\":\"ls\"}"}}]},
            {"role": "tool", "tool_call_id": "call_lamp1", "content": "a.txt"},
            {"role": "user", "content": "and now?\n\n[a file or image was here; this model reads text only]"}
        ])
    );

    // The model calls again: the call comes whole in the last chunk, its
    // reasoning kept in its signature.
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    let out = through(
        &mut reply,
        200,
        "text/event-stream",
        &[
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"read it\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_9\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"pa\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"th\\\":\\\"a.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        ],
    );
    let all = chunks(&out);
    let last = &all.last().unwrap()["candidates"][0];
    assert_eq!(last["finishReason"], "STOP");
    let part = &last["content"]["parts"][0];
    assert_eq!(
        part["functionCall"],
        json!({"id": "call_9", "name": "read_file", "args": {"path": "a.txt"}})
    );

    // Gemini CLI sends that part back in its history, with its answer.
    let history = json!({"contents": [
        {"role": "user", "parts": [{"text": "read a.txt"}]},
        {"role": "model", "parts": [part]},
        {"role": "user", "parts": [{"functionResponse": {"id": "call_9", "name": "read_file",
            "response": {"error": "no such file"}}}]}]});
    let chat = chat_of(&history.to_string(), asked("gemini-2.5-pro", true));
    assert_eq!(
        chat["messages"][1],
        json!({"role": "assistant", "content": null, "reasoning_content": "read it",
            "tool_calls": [{"id": "call_9", "type": "function",
                "function": {"name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}}]})
    );
    assert_eq!(
        chat["messages"][2],
        json!({"role": "tool", "tool_call_id": "call_9", "content": "Error: no such file"})
    );
    assert!(chat.get("tool_choice").is_none());
}

#[test]
fn the_classifiers_json_ask_is_a_json_chat_answered_in_one_response() {
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"fix the bug"}]}],
        "systemInstruction":{"parts":[{"text":"You are a Task Routing AI."}]},
        "generationConfig":{"responseMimeType":"application/json",
            "responseJsonSchema":{"type":"object","properties":{"reasoning":{"type":"string"},
                "model_choice":{"type":"string","enum":["flash","pro"]}},"required":["reasoning","model_choice"]}}}"#;
    let chat = chat_of(body, asked("gemini-3.5-flash-lite", false));
    assert_eq!(chat["response_format"], json!({"type": "json_object"}));
    let system = chat["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.starts_with("You are a Task Routing AI.\n\nAnswer with one JSON object only"),
        "{system}"
    );
    let schema = |system: &str| -> Value {
        serde_json::from_str(system.split_once("JSON schema: ").unwrap().1).unwrap()
    };
    assert_eq!(
        schema(system)["properties"]["model_choice"],
        json!({"type": "string", "enum": ["flash", "pro"]})
    );

    // `responseSchema`, Gemini's own schema, is made JSON Schema's.
    let own = r#"{"contents":[{"role":"user","parts":[{"text":"x"}]}],
        "generationConfig":{"responseMimeType":"application/json","responseSchema":{"type":"OBJECT","properties":{"n":{"type":"NUMBER"}}}}}"#;
    let chat = chat_of(own, asked("gemini-3.5-flash-lite", false));
    let system = chat["messages"][0]["content"].as_str().unwrap();
    assert!(system.starts_with("Answer with one JSON object only, no other text."));
    assert_eq!(
        schema(system),
        json!({"type": "object", "properties": {"n": {"type": "number"}}})
    );

    let answer = r#"{"choices":[{"message":{"role":"assistant","content":"{\"reasoning\":\"one file\",\"model_choice\":\"flash\"}"},"finish_reason":"stop"}],"usage":{"prompt_tokens":40,"completion_tokens":9}}"#;
    let mut reply = Reply::new(asked("gemini-3.5-flash-lite", false));
    assert_eq!(reply.begin(200, "application/json"), "application/json");
    let out: Value = serde_json::from_str(&through(
        &mut reply,
        200,
        "application/json",
        &[&answer[..30], &answer[30..]],
    ))
    .unwrap();
    let candidate = &out["candidates"][0];
    assert_eq!(candidate["finishReason"], "STOP");
    let said: Value =
        serde_json::from_str(candidate["content"]["parts"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        said,
        json!({"reasoning": "one file", "model_choice": "flash"})
    );
    assert_eq!(out["modelVersion"], "gemini-3.5-flash-lite");
    assert_eq!(out["usageMetadata"]["totalTokenCount"], 49);
}

#[test]
fn count_tokens_is_a_token_per_four_bytes() {
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}"#;
    // `contents` as JSON is 41 bytes, whatever its keys' order.
    assert_eq!(
        count_tokens(body.as_bytes()).unwrap(),
        r#"{"totalTokens":11}"#
    );
    assert_eq!(count_tokens(b"not json"), None);
}

#[test]
fn an_upstream_refusal_is_googles_error_and_a_cut_stream_an_error_chunk() {
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    assert_eq!(reply.begin(429, "application/json"), "application/json");
    let out: Value = serde_json::from_str(&through(
        &mut reply,
        429,
        "application/json",
        &[r#"{"error":{"message":"slow down"}}"#],
    ))
    .unwrap();
    assert_eq!(
        out,
        json!({"error": {"code": 429, "message": "slow down", "status": "RESOURCE_EXHAUSTED"}})
    );

    // Cut on the way: the error is bare JSON, its own bytes exactly.
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    reply.begin(200, "text/event-stream");
    let said = reply.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"Hal\"}}]}\n\n");
    let cut = reply.cut();
    assert_eq!(
        String::from_utf8(cut.clone()).unwrap(),
        r#"{"error":{"code":500,"message":"the model's answer was cut on the way","status":"INTERNAL"}}"#
    );
    // Gemini CLI throws, whether the error is read alone or with the text.
    assert_eq!(sdk_reads(&[&said, &cut]).unwrap_err(), "ApiError 500");
    let together = [said.clone(), cut].concat();
    assert_eq!(
        sdk_reads(&[&together]).unwrap_err(),
        "Incomplete JSON segment at the end"
    );
    assert_eq!(
        sdk_reads(&[&said]).unwrap()[0]["candidates"][0]["content"]["parts"][0]["text"],
        "Hal"
    );

    // Cut after its finish reason: the turn was all received, so it ends.
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    reply.begin(200, "text/event-stream");
    let said = reply.feed(
        b"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}]}\n\n",
    );
    let cut = reply.cut();
    assert!(!String::from_utf8_lossy(&cut).contains("error"));
    let read = sdk_reads(&[&said, &cut]).unwrap();
    assert_eq!(
        read[0]["candidates"][0]["content"]["parts"][0]["text"],
        "Hi"
    );
    assert_eq!(
        read.last().unwrap()["candidates"][0]["finishReason"],
        "STOP"
    );

    // Upstream ending with no finish reason is an error, never a turn.
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    reply.begin(200, "text/event-stream");
    let said = reply.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"Hal\"}}]}\n\n");
    let end = reply.end();
    assert!(!String::from_utf8_lossy(&end).contains("finishReason"));
    assert_eq!(sdk_reads(&[&said, &end]).unwrap_err(), "ApiError 500");

    // A finished stream reads whole, its last chunk finished.
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    reply.begin(200, "text/event-stream");
    let said = reply.feed(
        b"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}]}\n\n",
    );
    let end = reply.end();
    let read = sdk_reads(&[&said, &end]).unwrap();
    assert_eq!(
        read.last().unwrap()["candidates"][0]["finishReason"],
        "STOP"
    );
}

/// `@google/genai` 1.30.0's `processStreamResponse` (Gemini CLI 0.73.0's
/// bundle), replayed over `reads`, each one `reader.read()`'s value: a read
/// that is error JSON alone throws an API error; `data:` lines are the
/// responses; anything left in the buffer at the end throws.
fn sdk_reads(reads: &[&[u8]]) -> Result<Vec<Value>, String> {
    let mut buffer = String::new();
    let mut responses = vec![];
    for read in reads {
        let read = String::from_utf8(read.to_vec()).unwrap();
        if let Ok(alone) = serde_json::from_str::<Value>(&read)
            && let Some(code) = alone["error"]["code"].as_u64()
            && (400..600).contains(&code)
        {
            return Err(format!("ApiError {code}"));
        }
        buffer.push_str(&read);
        // /^\s*data: (.*)(?:\n\n|\r\r|\r\n\r\n)/, where JS `.` stops at
        // \n, \r, U+2028 and U+2029: a line holding one raw never matches.
        while let Some(rest) = buffer.trim_start().strip_prefix("data: ") {
            let line = rest
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .unwrap_or(rest.len());
            let Some(end) = ["\n\n", "\r\r", "\r\n\r\n"]
                .iter()
                .find(|end| rest[line..].starts_with(**end))
            else {
                break;
            };
            responses.push(serde_json::from_str(&rest[..line]).map_err(|e| e.to_string())?);
            buffer = rest[line + end.len()..].to_owned();
        }
    }
    if !buffer.trim().is_empty() {
        return Err("Incomplete JSON segment at the end".into());
    }
    Ok(responses)
}

#[test]
fn a_body_that_isnt_a_generate_request_is_refused() {
    for body in [
        "not json",
        r#"{"contents":"hi"}"#,
        r#"{"contents":[{"role":"user"}]}"#,
        "{}",
    ] {
        assert!(
            chat_request(body.as_bytes(), asked("m", false), "deepseek-flash").is_none(),
            "{body}"
        );
    }
}

#[test]
fn line_and_paragraph_separators_go_out_escaped_so_the_sdk_reads_the_line() {
    let mut reply = Reply::new(asked("gemini-2.5-pro", true));
    reply.begin(200, "text/event-stream");
    let said = reply.feed(
        "data: {\"choices\":[{\"delta\":{\"content\":\"a\u{2028}b\u{2029}c\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"write\",\"arguments\":\"{\\\"t\\\":\\\"a\u{2028}b\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n"
            .as_bytes(),
    );
    let end = reply.end();
    for sent in [&said, &end] {
        let sent = String::from_utf8_lossy(sent);
        assert!(!sent.contains(['\u{2028}', '\u{2029}']), "{sent}");
    }
    let read = sdk_reads(&[&said, &end]).unwrap();
    assert_eq!(
        read[0]["candidates"][0]["content"]["parts"][0]["text"],
        "a\u{2028}b\u{2029}c"
    );
    assert_eq!(
        read.last().unwrap()["candidates"][0]["content"]["parts"][0]["functionCall"]["args"],
        json!({"t": "a\u{2028}b"})
    );

    // Raw, the SDK never matches the line and the stream stalls.
    let raw = "data: {\"t\":\"a\u{2028}b\"}\n\n";
    assert_eq!(
        sdk_reads(&[raw.as_bytes()]).unwrap_err(),
        "Incomplete JSON segment at the end"
    );
}
