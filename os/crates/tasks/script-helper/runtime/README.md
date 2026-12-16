# Script helper runtime

The updater bundles the pure-Python `websockets` files in `os/crates/tasks/script-helper/runtime/` with the [script helper](../README.md). This lets a skill use WebSockets even when the system Python lacks the package.

- **Version:** websockets 15.0.1 (BSD-3-Clause, `websockets/LICENSE`), the `.py` files of the
  wheel as published on PyPI, with no C speedups (they are optional; the module falls back to
  Python). `websockets.SHA256SUMS` lists every file's SHA-256.
- **Where it goes:** `lamp-update` writes it, with the build's own `os/crates/tasks/script-helper/src/lampos`, to
  `/usr/local/lib/lampos/sdk-python/` (root's, read-only to a run); a skill's run has that folder
  on `PYTHONPATH`. See `os/docs/tasks.md`.
- **Changing it:** copy the new wheel's `.py` files here, make `websockets.SHA256SUMS` again and
  `os/crates/update/src/sdk_tree_files.rs` (the test says how).
