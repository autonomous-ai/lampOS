# Connect

## Background

Connect to see where you can **Listen** <sub>(topic)</sub> for news or **Ask** <sub>(service)</sub> for a reply.
This program counts topics and services, then disconnects without moving the robot.

## Before you start

[Set up the simulator or a real robot](../README.md#set-up-your-robot).
Keep that terminal open. Run `pai doctor` to confirm which robot will answer.

## Your first program

In the [Python environment](../../../README.md#write-your-first-program) (`. .venv/bin/activate` in each new terminal),
save as `01-connect.py`; run `python 01-connect.py`.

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

Next → [Listen](02-topics.md)
