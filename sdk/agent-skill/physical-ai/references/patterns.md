# React once when someone returns

Listen to the latest presence values and react to a transition. The first
occupied sample sets the baseline. Repeated occupied samples do nothing.
This example waits up to 30 seconds for an absence of at least a minute
followed by a return. Test it with [the two simulated samples](testing.md).

```python
import time
import pai

with pai.connect():
    away = False
    with pai.listen("room/presence", seconds=30) as samples:
        print("Listening", flush=True)
        for sample in samples:
            if sample.get("someone") is False:
                away = sample.get("nobody_s", 0) >= 60
            elif sample.get("someone") is True and away:
                with pai.light("warm", 3) as glow:
                    print("Shown", glow.shown)
                    if glow.shown:
                        time.sleep(1)
                break
```

For repeated arrivals, reset `away` before the response and continue.
For fast events, pass work to a bounded queue so a busy callback cannot
accumulate stale gestures. Use a separate connection object for each robot
and call its methods directly when more than one connection is open.
