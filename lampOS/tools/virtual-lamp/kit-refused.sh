#!/bin/sh
# In place of `lamp-skills` for the developer kit's skills/push and skills/check when the virtual lamp holds a relay key (entrypoint.sh): it says why.
echo "off on this virtual lamp: it holds a relay key, and a skill of yours could read it. Start one with no key to push skills (LAMPOS_VIRTUAL_HOME=an empty folder)." >&2
exit 1
