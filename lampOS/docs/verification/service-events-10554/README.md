# #10554 · request-thread cost on Mac 2, 14 December 2026

Product source `26483d02a2ed933d0a5b74910af95cbb1836b591`. Local debug
Rust harness linked to the test build. Each interval includes two monotonic
reads, decoding the synthetic success reply with the server's own
`call_result` and one nonblocking enqueue. There is a 50 ms sleep between
attempts. Startup, request handling, logging and bus delivery are outside
the measurement. A successful enqueue is not evidence of delivery.

## Repeat with per-attempt output

Each file contains zero-based index, elapsed nanoseconds and accepted flag,
then the original summary line. The first attempt stands alone. The next
100 are sorted for nearest-rank percentiles and maximum.

- [Writable directory](writable.txt) · 101/101 accepted.
- [Regular file in place of the bus directory](blocked.txt) · 101/101
  accepted. The [worker diagnostic](blocked.stderr.txt) confirms failure.

## Original terminal summaries

Copied from the first run's terminal output. The original harness retained
only summaries. The files above are an independent repeat with the extra
print after the timed section. The first two lines below correspond to the
writable and unavailable roots respectively (101 attempts each). The last
line is an earlier stress test on a writable root with 1 ms sleep and
1,001 attempts before the queue loss counter was added. That stress result
does not measure the final revision.

```text
first 22085 ns, p50 22460 ns, p99 50772 ns, max 72095 ns, rejected 0
first 20090 ns, p50 23510 ns, p99 51917 ns, max 53492 ns, rejected 0
first 34300 ns, p50 6905 ns, p99 27943 ns, max 50514 ns, rejected 126
```

## Harness used for the repeat

The second argument to the executable (after its own name) is the bus root.
The two runs used distinct root types as above.

```rust
use lamp_ipc::service_call::ServiceCalls;
use lamp_msgs::ServiceResult;
use std::time::Instant;
fn main() {
    let calls = ServiceCalls::start(
        std::path::Path::new(&std::env::args().nth(1).unwrap()),
        "memory/forget_calls",
        "memory",
    )
    .unwrap();
    let mut samples = Vec::new();
    let mut misses = 0;
    for i in 0..101 {
        let now = Instant::now();
        let start = lamp_ipc::monotonic_us();
        let end = lamp_ipc::monotonic_us();
        let result = call_result(
            true,
            false,
            std::hint::black_box(br#"{"ok":true,"removed":1}"#),
        );
        let accepted = calls.report(start, end, result);
        samples.push(now.elapsed().as_nanos());
        println!("{},{},{}", i, samples[i], u8::from(accepted));
        misses += usize::from(!accepted);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let first = samples.remove(0);
    samples.sort_unstable();
    println!(
        "first {} ns, p50 {} ns, p99 {} ns, max {} ns, rejected {}",
        first, samples[49], samples[98], samples[99], misses
    );
}
fn call_result(sent: bool, storage_fault: bool, line: &[u8]) -> ServiceResult {
    #[derive(serde::Deserialize)]
    struct Reply {
        ok: bool,
    }

    if !sent {
        ServiceResult::WriteFailed
    } else if storage_fault {
        ServiceResult::StorageFault
    } else if serde_json::from_slice::<Reply>(line).is_ok_and(|r| r.ok) {
        ServiceResult::Success
    } else {
        ServiceResult::Refused
    }
}

```

## Failing test

[Original test output](base-test.txt) at base `c95fe7f289`. The only change
in the test file then was the appended test function, before formatting.
It subscribes with literal topic and type names. The existing Lamp::start
fixture was unchanged, so there was no call to report_forget_calls.
To reproduce, append just the last test function from the PR to the base
forget_person integration test file and run
`cargo test -p lamp-memory --test forget_person forget_calls_report`.
