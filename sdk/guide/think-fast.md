# Developer think/fast endpoint

When Tasks is enabled, `pai-tasks serve` offers `/run/pai-tasks/think.sock`
while the shared `pai_msgs::kit::on()` check allows SDK access. Access is on
by default after setup. The owner can turn **Connect SDK** off or restore it
in the app. The organiser CLI (`pai-setup kit on|off`) changes the same setting.

The shared check reads `/etc/systemd/system/pai-control.service.d/developer.conf`.
An explicit choice uses a root-owned regular file (0644) in a root-owned
directory (0755), containing `[Service]\nEnvironment=PAI_CONTROL=on\n` or the
same line with `off`. Invalid or unreadable choices fail closed. A missing
file means the default only when its parent passes validation and no
`developer.pending` transition remains. With access off, this endpoint
does not read a token, start an HTTP client or runtime thread, or create
its directory or socket.

The socket is a Unix stream, owned by the Tasks service user (`pai`), mode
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
After choosing the actual route, pai-cloud sends `thinking: {"type":"disabled"}`
only to DeepSeek (including its relay fallback). Own-key models on other routes
receive no thinking extension; ordinary agent requests stay unchanged. The
marker never reaches the provider. An older forwarder ignores the marker, so
both Tasks and pai-cloud need this update to disable DeepSeek thinking.

The default persona comes from the same shared character fragments as Voice
(`crates/msgs/src/persona.rs`). Voice's full built-in prompts retain their
existing bytes. Fast omits live-conversation, function, camera, hand-over and
care instructions and ends with “You answer in words only and can't act here.”
It uses the current setup language and owner-chosen character. It never reads
or adds the owner's setup name, even when one is configured: kit programs get
the lamp's character, not the owner's identity. No name credential or runtime
name handoff is added. Voice's arbitrary private `instruction_file` override
is a full live-session prompt and is not imported into this words-only lane.

Each persona request reads the small local `/etc/pai/setup/language` and
`/etc/pai/setup/character` files anew. The existing `PAI_LANGUAGE_FILE`
path can override the first; relative paths are ignored. Reads accept only
regular non-symlink files, at most 1024 bytes each; invalid, missing or
unreadable values are omitted/defaulted using the shared validation. There is
no cached persona. `persona:false` performs neither read. The shared Connect SDK
setting still gates the whole endpoint.

An older Tasks build does not understand an explicit `persona` field and may
return `invalid_request`; omission on that build retains its old bare behavior.
There is no silent retry that changes the requested persona semantics.

Only when enabled, Tasks reads the local forwarder token from
`hermes_config::TOKEN_PATH` (`/var/lib/pai-cloud/hermes-token`) at startup,
with a bounded read, no symlink following, regular-file checking and the
existing plain-token validator. FIFO substitution cannot block the open.
Tasks adds that token as a Bearer header only on this request path. It never
reads a provider credential. pai-cloud retains existing token validation,
relay/own-key routing and provider authentication. Rotate the local token by
restarting this lane after pai-cloud provisioning. No request is silently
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

`cargo test --locked --offline -p pai-tasks --lib think::tests -- --nocapture`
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
