# A look's round trip on npu/look against faces.sock, 17 Dec 2026 (#11196)

The `--nocapture` output of the fake-NPU bench behind the figures in
[npu.md](../../npu.md), "Against faces.sock, with a fake NPU", unedited.
Each file's first line, written by the script that ran it, names the tree:

- [`bench-npu-linux.txt`](bench-npu-linux.txt): Linux, run on ubuntu-4gpu
  (x86, a shared build box) through the build queue.
- [`bench-npu-mac.txt`](bench-npu-mac.txt): the development Mac (M-series),
  while other agents' builds kept its cores busy (the build queue was full).

Each ran `cargo test -q --locked --release -p pai-npu --test faces --
--ignored a_looks_round_trip_with_a_fake_npu --nocapture` on #11196's tree
at 9101b12465 (the review's fixes; the documents after it change no code):
2,000 looks of 245,760 bytes against a fake NPU answering at once, the same
`Faces::ask` behind a stream as faces.sock read it and behind `npu/look`
with attachments, alternating. p50 and p95 are ranks 1,000 and 1,900 of the
2,000 sorted times.

They replace the 16 Dec figures (Linux 1.604 / 3.351 ms against 0.781 /
1.079 ms; Mac 1.095 / 1.781 ms against 1.037 / 1.790 ms), measured before
the call was renamed `npu/look` and declared on its own.
