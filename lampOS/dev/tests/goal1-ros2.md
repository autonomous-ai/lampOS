# Goal 1 from ROS 2: every topic and service through `lm ros2` (#9674)

Goal: all of the reference's topics and services are reachable by name from
ROS 2 too. This is the ROS 2 measure, on the team's own test lamp and on the
virtual lamp. The Python and CLI measure is in [goal1-lamp.md](goal1-lamp.md).

## How to read the numbers

- **In ROS 2** only says the bridge (`lm ros2`) advertises the reference's
  catalog: a ROS 2 topic exists under `/lamp/` for each of the 142 topics, and
  a `lamp_ros_msgs/srv/Json` service for each of the 24 services. It is the
  same on any lamp, even a silent one. It is not proof that the lamp does it.
- **Spoke** is the real measure: the topic carried at least one message while a
  plain ROS 2 subscriber listened. Of the 142 topics, 37 are not listened to
  (sound, pictures, and what carries people's words, faces or memory), so
  "spoke" is out of 105.
- A topic that did not speak is not therefore broken: an event topic is quiet
  until its event happens, and a topic of something switched off by the
  product's own switch never speaks.

## What was run

Client: a plain `rclpy` node, no lamp library (`ros2_coverage.py`, this
change), in the same ROS domain as `lm ros2 --lamp <lamp>:8765`. ROS 2 Jazzy,
kit 0.1.87. The run output is committed in
[goal1-ros2-run-2026-12-09/](goal1-ros2-run-2026-12-09/); each figure below
names its file.

| Step | Command | Measured |
|---|---|---|
| 1 | `python3 ros2_coverage.py --groups --list-only --seconds 20` | per group: topics in ROS 2, topics that spoke, topics that can be published to (`/lamp/pub/...`), services in ROS 2 |
| 2 | `python3 ros2_coverage.py --groups --call-all --virtual-lamp --seconds 10` | step 1, plus a publish round trip on a topic of its own (`demo/ros2_check`), and each of the 24 services called once with the example of its catalog entry |

Step 2 acts on the lamp (a sound, a move, an app deployed and removed): only
on the virtual lamp or `lm sim`, never on the team's test lamp. The tool
refuses `--call-all` with `--list-only`, and refuses it without
`--virtual-lamp`, with which the person running it says the target is a
virtual lamp or `lm sim` (a ROS 2 client cannot tell by itself). The app
services are called in the order deploy, start, logs, stop, remove, so that
start and stop find the app; the others follow in alphabetical order. On the
test lamp only step 1 was run.

## Results

### The team's test lamp, step 1

9 Dec 2026, 18:45 to 18:46 (UTC+7), an OrangePi lamp, build 18890. Under the
lamp lock; no face in view for 10 minutes before; the kit door switched on for
the run and off after, as found. Source:
[goal1-ros2-run-2026-12-09/lamp-list-listen.out](goal1-ros2-run-2026-12-09/lamp-list-listen.out).

| Group | Topics (reference) | In ROS 2 | Spoke in 20 s | Of those listened to |
|---|---|---|---|---|
| Body | 15 | 15 | 11 | 15 |
| Brain | 40 | 40 | 8 | 31 |
| Light | 10 | 10 | 4 | 10 |
| People and the room | 13 | 13 | 3 | 4 |
| Privacy | 3 | 3 | 0 | 2 |
| Senses | 20 | 20 | 4 | 15 |
| System | 13 | 13 | 8 | 13 |
| Voice | 28 | 28 | 12 | 15 |
| All | 142 | 142 | 50 | 105 |

- **In ROS 2:** 142 of 142 topics, 24 of 24 services, 142 of 142 topics can be
  published to (same file, first lines). The bridge named 150 topics under
  `/lamp/`: 8 more than the reference lists.
- **Spoke:** 50 of 105 listened to, in 20 seconds. The other 55 were quiet in
  that time. Which ones is not printed by the tool; `goal1-lamp.md` names, for
  the same lamp, those the lamp's bridge does not list.
- **Not measured on this lamp:** the 24 service calls (they act on the lamp)
  and the publish round trip.

### The virtual lamp, step 2

The virtual lamp (the image `lampos-virtual`, built from this repository on
8 Dec), 9 Dec 2026, 21:06 (UTC+7). Source:
[goal1-ros2-run-2026-12-09/virtual-lamp-call-all.out](goal1-ros2-run-2026-12-09/virtual-lamp-call-all.out).

- **In ROS 2:** 142 of 142 topics, 24 of 24 services, 142 of 142 to publish to.
- **Spoke:** 17 of 105 listened to, in 10 seconds (Body 5, Brain 1, Light 2,
  People and the room 2, Senses 2, System 1, Voice 4, Privacy 0): an idle
  virtual lamp.
- **Publish round trip** on `demo/ros2_check`: heard in 0.01 s.
- **Services:** 24 of 24 answered. 20 returned `ok`; 4 were refused with the
  lamp's own words: `memory/call` (memory isn't open to the kit yet),
  `tasks/call` and `think/fast` (no such socket), `think/slow` (tasks refused
  or did not answer). Time to answer: 0.02 to 0.13 s, except `voice/say` 1.46 s
  and `body/mood` 9.81 s (it waits out the mood).
- The 4 refusals are the virtual lamp's missing parts, to be compared with the
  test lamp's when someone may call services there.

## Needs

- ROS 2 Jazzy with `rclpy`, and `lm ros2` running first, in the same ROS domain
  (see `dev/ros2/README.md`, or the container in `dev/ros2/Dockerfile`).
- For the test lamp: the kit on (`sudo lamp-setup kit on`, `kit off` after) and
  the lamp lock (`lampOS/tools/lamp-lock.sh`) for the whole run.
