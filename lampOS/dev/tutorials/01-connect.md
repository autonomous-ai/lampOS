# Connect

## Background

Your program reaches the lamp through its bridge, as `lm` and Mirror do.
`lamp.connect()` opens the connection; `LAMP` says which lamp.

## Before you start

[Set up](../README.md#1-set-up) as the start page says. Keep that environment active and `LAMP`
set in each terminal. The package is `lampos-kit`; you import it as `lamp`.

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

Counts vary by lamp. `Connected` means the bridge answered, not that every sensor works.

Next → [Topics](02-topics.md)
