# Developer think/fast endpoint

`lamp-tasks serve` offers `/run/lampos-tasks/think.sock` only when Tasks is
enabled and the shared `lamp_msgs::kit::on()` validator accepts
`/etc/lampOS/kit/on`: root-owned regular file, mode 0644, exactly `on\n`,
inside a root-owned 0755 kit directory. Missing or invalid flags leave it off:
no token read, HTTP client, runtime thread, directory or socket. The old
`LAMP_TASKS_THINK` environment opt-in no longer enables this product lane.
The independent kit lifecycle owns the flag and restarting Tasks; Connect SDK
is separate. This module changes no unit or product configuration.

The socket is a Unix stream, owned by the Tasks service user (`lampos`), mode
0600 in its private 0700 runtime directory. The developer bridge runs as the
same user. Existing Tasks binding checks preserve foreign files, live sockets
and replacements; a stale owned socket can be reclaimed under the binding
lock. Startup failure leaves this lane unavailable and other Tasks work intact.
The guard cancels and joins the worker on every exit, including startup errors;
its binding removes only the inode it created. The small `.lock` file remains,
as with other Tasks sockets.

## Wire contract

Send one UTF-8 JSON line, terminated by LF, on a fresh connection:

```json
{"prompt":"Answer this short question.","system":"Be concise."}
```

`prompt` is a required nonblank string. `system` is optional. `persona` is an
optional boolean, default `true`; null, strings and numbers are rejected. With
persona on, messages are the lamp persona, then the caller's optional system,
then the prompt. For a bare call use `{"prompt":"…","persona":false}`: only the
caller's system and prompt are sent. The bridge forwards the field unchanged.
Unknown and duplicate fields are rejected. One response line is returned, then the
connection is closed; extra lines are not processed:

```json
{"text":"The answer."}
```

Failures use only fixed codes, never input, tokens, provider bodies or raw
transport errors:

```json
{"error":"backend_timeout"}
```

Codes: `invalid_request`, `request_too_large`, `read_timeout`, `busy`,
`backend_unavailable`, `backend_timeout`, `backend_error`,
`backend_invalid_reply`, `backend_empty_reply`, `backend_refused`, and
`backend_reply_too_large`. An overloaded connection gets a best-effort
nonblocking `busy` reply and closes. Disconnected clients, shutdown, or an
expired overall/write deadline may close without a complete response.

## Fixed model and credentials

Tasks posts to
`http://127.0.0.1:7741/v1/deepseek/chat/completions`, with
`model: "deepseek-flash"` (the shared voice/agent default), `stream: false`, and
the composed persona/system/user messages. There are no tools or conversation
history. The local client cannot select an address, model, key or extra model
parameters. Proxies, redirects and HTTP retries are disabled.

Tasks marks fast requests with the local-only `x-lamp-think-fast: 1` header.
After choosing the actual route, lamp-cloud sends `thinking: {"type":"disabled"}`
only to DeepSeek (including its relay fallback). Own-key models on other routes
receive no thinking extension; ordinary agent requests stay unchanged. The
marker never reaches the provider. An older forwarder ignores the marker, so
both Tasks and lamp-cloud need this update to disable DeepSeek thinking.
This product-17414 backport changes only the Tasks executable: its installed
Cloud at `88c2bbca99` still ignores the marker. Thinking-off and the one-second
latency target therefore remain unqualified on that mixed stack.

The default persona comes from the same shared character fragments as Voice
(`crates/msgs/src/persona.rs`). Voice's full built-in prompts retain their
existing bytes. Fast omits live-conversation, function, camera, hand-over and
care instructions and ends with “You answer in words only and can't act here.”
It uses the current setup language and owner-chosen character. It never reads
or adds the owner's setup name, even when one is configured: kit programs get
the lamp's character, not the owner's identity. No name credential or runtime
name handoff is added. Voice's arbitrary private `instruction_file` override
is a full live-session prompt and is not imported into this words-only lane.

Each persona request reads the small local `/etc/lampOS/setup/language` and
`/etc/lampOS/setup/character` files anew. The existing `LAMP_LANGUAGE_FILE`
path can override the first; relative paths are ignored. Reads accept only
regular non-symlink files, at most 1024 bytes each; invalid, missing or
unreadable values are omitted/defaulted using the shared validation. There is
no cached persona. `persona:false` performs neither read. The shared root-owned
kit flag still gates the whole endpoint.

An older Tasks build does not understand an explicit `persona` field and may
return `invalid_request`; omission on that build retains its old bare behavior.
There is no silent retry that changes the requested persona semantics.

Only when enabled, Tasks reads the local forwarder token from
`hermes_config::TOKEN_PATH` (`/var/lib/lampos-cloud/hermes-token`) at startup,
with a bounded read, no symlink following, regular-file checking and the
existing plain-token validator. FIFO substitution cannot block the open.
Tasks adds that token as a Bearer header only on this request path. It never
reads a provider credential. lamp-cloud retains existing token validation,
relay/own-key routing and provider authentication. Rotate the local token by
restarting this lane after lamp-cloud provisioning. No request is silently
retried after submission; after a timeout, the caller must not assume the
provider did no work.

## Bounds and cancellation

Think fast shares the forwarder's limit with the agent: 4 requests at once and
60 starts per minute. It can therefore return `backend_error` while think slow
runs, even when its own client limit has room.

| Resource | Bound |
| --- | --- |
| Prompt / system UTF-8 bytes | 8,192 / 4,096 |
| Incoming JSON line, including LF | 16 KiB |
| Outgoing HTTP body / incoming HTTP body | 64 KiB each |
| Returned text | 16 KiB |
| Serialized reply, including LF | 100 KiB |
| Concurrent clients | 4, no application waiting queue |
| Whole line read | 300 ms |
| HTTP connect | 300 ms |
| Entire HTTP request and response body | 8 s |
| Whole socket reply write | 300 ms |
| Entire client operation | 9 s |
| Stop polling | 10 ms |

Escaped JSON counts toward the wire bounds. The accept loop, HTTP operations
and client I/O run on one separate current-thread Tokio runtime; model waits
do not occupy the Tasks intake/engine thread. Completed jobs are reaped and
shutdown aborts and drains all in-flight futures before joining. No detached
client threads, unbounded channels or blocking network calls are used.

## Verification scope

`cargo test --locked --offline -p lamp-tasks --lib think::tests -- --nocapture`
uses only local HTTP stubs and synthetic tokens. It checks exact-off behavior,
input and response bounds, malformed/partial input, missing/unsafe tokens,
default/bare message order, exclusion of configured owner names, safe bounded setup reads,
valid payload and Bearer/thinking-marker injection, fixed provider errors/refusals, timeout,
overload, cancellation, socket permissions and replacement-safe cleanup.
It prints first and repeated Unix-connect-to-full-reply timings and the cost
of independent intake during a slow stub request. These are host stub
measurements, not physical-lamp or actual-model latency. About one second is
a target for future device qualification, not an established result.

No live model, real token, lamp or deployment was used for this implementation.
Switch/product/unit census integration belongs to the developer lifecycle
change; this endpoint adds no bus topics or existing Tasks protocol fields.
