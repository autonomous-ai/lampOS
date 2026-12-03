# Developer think/fast endpoint

`lamp-tasks serve` offers `/run/lampos-tasks/think.sock` only with
`LAMP_TASKS_THINK=on` exactly. Unset, `off`, `true`, `1`, and other values
leave it off: no token read, HTTP client, runtime thread, directory or socket.
This is a developer endpoint, not a product default. The developer lifecycle
owns installing/removing its enabling drop-in and restarting Tasks. No unit or
product configuration is changed by this module.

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

`prompt` is a required nonblank string. `system` is optional. Unknown fields and
duplicate fields are rejected. One response line is returned, then the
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
only the supplied system/user messages. There are no tools or conversation
history. The local client cannot select an address, model, key or extra model
parameters. Proxies, redirects and HTTP retries are disabled.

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
valid payload and Bearer injection, fixed provider errors/refusals, timeout,
overload, cancellation, socket permissions and replacement-safe cleanup.
It prints first and repeated Unix-connect-to-full-reply timings and the cost
of independent intake during a slow stub request. These are host stub
measurements, not physical-lamp or actual-model latency. About one second is
a target for future device qualification, not an established result.

No live model, real token, lamp or deployment was used for this implementation.
Switch/product/unit census integration belongs to the developer lifecycle
change; this endpoint adds no bus topics or existing Tasks protocol fields.
