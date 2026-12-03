# Read topics

## Background

A topic carries JSON messages. A **latest** topic keeps its newest value for late listeners;
an **event** topic keeps no history, so listen before the event happens.

Read one presence report. This is an example; your values will differ:

```sh
lm echo room/presence --once --timeout 2 --json
```

It prints:

```text
{"someone": false, "nobody_s": 4410}
```

A kept value can be old. `--once` ends after one message; a timeout is a failure, not a reading.
To watch continuously, run `lm echo room/presence` and press Ctrl-C to stop.

Measure incoming joint reports:

```sh
lm hz body/joint_states --seconds 3
```

It prints:

```text
average rate: 12.50 a second (window: 13)
```

Expected: rate lines about once a second. Rates and window sizes vary; `no new messages`
means none arrived during that interval, not that the lamp is disconnected.

Next → [Call services](03-services.md)
