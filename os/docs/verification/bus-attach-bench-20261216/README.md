# The bus's attachment bench, 16 Dec 2026 (#11188)

The `--nocapture` output of the bench behind the table in
[bus.md](../../bus.md#attachments), "Attachments", unedited:

- [`bench-bus-linux.txt`](bench-bus-linux.txt): the Linux column, run on
  ubuntu-4gpu (x86, a shared build box) through the build queue, 16 Dec 22:49
  GMT+7.
- [`bench-bus-mac.txt`](bench-bus-mac.txt): the Mac column, run on the
  development Mac (M-series), 16 Dec 22:57 GMT+7.

Each ran `cargo test -q --locked --release -p pai-bus --lib -- --ignored
a_looks_round_trip --nocapture`: 2,000 asks of 245,760 bytes, each answered at
once with 53,760. The first line is the stream and the call with both
attached; the second, the call with nothing attached and the two memory files
alone. p50 and p95 are ranks 1,000 and 1,900 of the 2,000 sorted times.

The bench (`a_looks_round_trip_on_a_stream_and_on_a_private_call` in
`os/crates/bus/src/service/tests.rs`) is unchanged since it ran. The later
check on who a caller sends to (`Client::new_private_from`) runs only for a
caller that names its servers; the bench's caller names none.
