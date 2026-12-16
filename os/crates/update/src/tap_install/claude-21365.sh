#!/bin/sh
# lampOS: claude in its own namespace for lamp-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (os/docs/install.md, "Codex and Claude Code on the lamp"). Claude Code runs as its
# caller (lampos) only inside /usr/local/lib/lampos/claude-ns, its own user, mount and PID namespace, as Hermes's: it sees
# its own folder, lamp-tasks' work folder and the skills, reaches the lamp only through skill-start and the sockets
# Hermes's gateway shows, and is given only lamp-cloud's forwarder token. It is never run any other way.
unset LAMP_CONTROL_TOKEN LAMP_CONTROL_SOCKET LAMP_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/lampos/claude-ns "$@"
