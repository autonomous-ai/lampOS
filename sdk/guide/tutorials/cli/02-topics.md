# Listen

## Background

**Listen** <sub>(topic)</sub> for news that anyone can hear, like someone arriving.
A **latest** topic keeps its newest value. An **event** topic keeps nothing, so listen first.

Read one presence report:

```sh
pai echo room/presence --once --timeout 2 --json
```

It prints:

```text
{"someone": false, "nobody_s": 4410}
```

With `pai sim`, `"someone": true, "by": "face"` is sample data. It tells you nothing about your camera.

To watch every report, run `pai echo room/presence`. Ctrl-C stops it.

Measure how often the joints report, each second for 3 seconds:

```sh
pai hz body/joint_states --seconds 3
```

It prints:

```text
average rate: 12.50 a second (window: 13)
average rate: 12.50 a second (window: 25)
average rate: 12.50 a second (window: 38)
```

Next → [Ask and Do](03-services.md)
