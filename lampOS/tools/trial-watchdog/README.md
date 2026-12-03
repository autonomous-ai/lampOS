# Trial watchdog

See [operator instructions and diagnostic limits](../../docs/trial-watchdog.md).

From the lampOS root:

~~~sh
node tools/trial-watchdog/watch.mjs /path/to/journal-run.txt.gz
node --test tools/trial-watchdog/test.mjs
~~~

Use --follow with an existing journal stream on stdin. JSONL alerts contain
fixed codes and numbers only. No dependencies beyond Node.js 20+; no device
control or network access.
