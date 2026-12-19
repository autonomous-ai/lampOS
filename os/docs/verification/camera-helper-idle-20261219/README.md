# The camera helper's cost while it waits, 19 Dec 2026 (#10152)

The `--nocapture` output behind the figures in [eyes.md](../../eyes.md),
"The camera's helper", unedited but for the build queue's own lines:

- [`idle-linux.txt`](idle-linux.txt): run on omarchy-4090 (x86, a shared
  build box) through the build queue, 19 Dec 22:03 GMT+7.

It ran `cargo test -q --release --locked -p pai-eyes --test
camera_helper_idle -- --ignored --nocapture`: the built `pai-eyes
camera-helper --usb 01da:5875` on a bus of the test's own, settled 2 s, then
300 s with nothing asked, then 20 asks from the test, which is not
`pai-eyes.service`, so each is refused at the bus and the camera is never
touched. Memory is `/proc/<pid>/status` (`VmRSS`, `VmHWM`); CPU is
`/proc/<pid>/stat`'s user and system ticks over the 300 s, and each thread's
run time (`schedstat`) and context switches over the same span.

The helper's own thread woke 4 times in 300 s (its wait on the call is a
60 s receive). The log relay every lampOS program runs (`pai_ipc::log_relay`)
woke about ten times a second and is most of the CPU. An x86 box says nothing
exact about a lamp's Cortex cores: the lamp's figures come from its lamp
check.
