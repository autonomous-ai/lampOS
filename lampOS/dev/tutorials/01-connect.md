# Connect

## Background

`lamp.connect()` connects your program to the lamp's bridge.
`LAMP` names the lamp.

## Before you start

[Set up](../README.md#1-set-up). Keep its environment active and `LAMP` set in this terminal.

## Your first program

Save as `01-connect.py`; run `python 01-connect.py`.

```python
import lamp

with lamp.connect(timeout=5):
    print("Connected")
    print("Topics:", len(lamp.topics()))
    print("Services:", len(lamp.services()))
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
