# Interpret the outcome

| Observation | Next step |
|---|---|
| `pai.NotConnected` | Check the address and `pai doctor`. Reconnect before a new operation. |
| `pai.UnknownTopic` or `pai.UnknownService` | Inspect what this connection advertises. Avoid guessing a replacement. |
| `pai.Timeout` | An event may never arrive. A submitted call may still run. Check state before retrying a write. |
| `pai.ServiceError` | Surface the reason and stop. A held body can reject a gesture. |
| `voice/say` replies with `outcome` other than `spoken` | Report the outcome and any `why`. Do not speak over a refusal. |
| `actions/call` replies with `ok: false` | Check the tool's input schema and report its error. |
| A temporary light has `shown == False` | Inspect `outranked_by`. Release the light when the block ends. |

A successful transport can still carry a refusal. Never infer a physical
result from the exit status of a send. A disconnected caller cannot assume
its partially executed operation was cancelled.
