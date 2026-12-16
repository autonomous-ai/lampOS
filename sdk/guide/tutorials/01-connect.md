# Connect

## Background

`pai.connect()` connects your program to the robot's bridge.
`ROBOT` names it, real or simulated.

## Before you start

[Set up](../../README.md#1-set-up). Keep that terminal's environment and `ROBOT`.

## Your first program

Save as `01-connect.py`; run `python 01-connect.py`.

```python
import pai

with pai.connect(timeout=5):
    print("Connected")
    print("Topics:", len(pai.topics()))
    print("Services:", len(pai.services()))
print("Closed")
```

## Check

```text
Connected
Topics: <topic count>
Services: <service count>
Closed
```

Next → [Topics](02-topics.md)
