# Bridge name compatibility

For one release, a WebSocket handshake with `X-PAI-Names: robot` selects
`robot/health`, `robot/socket` and `pai_msgs/…` names. Without it, a client
gets the original spellings. Discovery and the Foxglove subprotocol stay
unchanged. Each connection sees a single channel ID per topic and a single
service ID per service. Clients of an older server can translate the
advertisements locally. Never retry a write to try another spelling.

Run `python3 sdk/reference/bridge_names.py` after changing the installed-name
map. Keep both columns in its generated files through the rename. The bus
uses one native directory per topic, checks the type after translating its
package, and resolves replay headers without editing stored data.
