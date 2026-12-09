# ROS 2: your lamp as topics and services

`lm ros2` runs on your computer and shows the lamp to ROS 2: every topic and service of the
[reference](../reference/topics.md) under `/lamp/`. Nothing of ROS runs on the lamp. It is tested
on ROS 2 Jazzy. Turn on **Connect SDK** in the app first, as for the rest of the kit.

**No ROS 2 on this computer, or on a Mac?** Use [Docker](#with-docker): it needs nothing else.

| In ROS 2 | Type | What it is |
|---|---|---|
| `/lamp/<topic>` | `std_msgs/String`, the message as JSON | what the lamp says there |
| `/lamp/camera/jpeg` | `sensor_msgs/CompressedImage` | the camera's pictures |
| `/lamp/body/joint_states` | `sensor_msgs/JointState` | where each joint is (kit 0.1.74; a String before) |
| `/lamp/body/commanded` | `sensor_msgs/JointState` | where each was last asked to be, as `position` |
| `/lamp/pub/<topic>` | `std_msgs/String`, JSON | publish this on the lamp |
| `/lamp/<service>` | `lamp_ros_msgs/srv/Json` | call it: JSON in, JSON out |

Each topic has its `/lamp/pub/` beside it, so `ros2 topic list` shows about twice as many names: what
is under `pub/` only takes messages for the lamp, nothing comes out of it.

All the reference's names are offered; one the lamp you have doesn't say stays silent. The lamp is
listened to only while a ROS subscriber listens. What the lamp allows is the same as
for the rest of the kit; a refusal is printed where `lm ros2` runs.

## Coming from ROS 2

| You know | Here |
|---|---|
| typed messages | the joints (`JointState`) and the camera (`CompressedImage`); the rest is JSON in `std_msgs/String` |
| `ros2 interface show` | `lm info <topic>`: fields, units, an example |
| transient local / volatile | the lamp's *latest* / *event* topics, offered that way |
| tf, URDF | none yet: `body/joint_states` names each joint |
| `sensor_msgs/JointState` | yes, in **radians**; pick joints by `name`. `effort` is 0 to 1 (the share of a servo's strength), not N·m; the stamp is the lamp bridge's time |

**One body, three units.** Check which you are reading:

| Where | Unit | Joints, in order |
|---|---|---|
| `body/joint_states` (`position`, `velocity`) | radians, rad/s, from each encoder's middle | `base_yaw`, `shoulder`, `elbow`, `head_roll`, `head_pitch` (read `name`) |
| `body/limits` (`min`, `max`, `home`) | servo counts, 4096 a turn | the same as `joint_states` |
| `body/mood` with a `move`'s frames (a ROS service call too) | counts from standing; head pitch **up is negative** | head pitch, head roll, base yaw, shoulder, elbow |
| `lm move`, `lamp.move` | degrees from standing; head pitch up is positive | head pitch, head roll, base yaw, shoulder, elbow |

`lm ros2` is newer than the released kit: install it from a checkout, as below.

## With ROS 2 on your computer (Ubuntu 24.04)

From a lampOS checkout ([the light clone](../README.md#cloning-this-repository), about 60 MB, is
enough). Build the one service type once:

```sh
source /opt/ros/jazzy/setup.bash
colcon build --base-paths lampOS/dev/ros2/lamp_ros_msgs
source install/local_setup.bash
```

Install the kit for the Python that ROS uses (`/usr/bin/python3`, not a conda one), and start:

```sh
/usr/bin/python3 -m venv --system-site-packages ~/lamp-ros
~/lamp-ros/bin/pip install ./lampOS/dev/python
~/lamp-ros/bin/lm ros2 --lamp lamp-1a2b.local
```

Without the type built, the topics work and the services are off, saying so.

## With Docker

```sh
cd lampOS/dev
docker build -f ros2/Dockerfile -t lamp-ros2 .
docker run --rm -it --name lamp-ros --network host --ipc host lamp-ros2 lm ros2 --lamp 192.0.2.10
```

On a computer other people use too, add `-e ROS_DOMAIN_ID=42` (a number of your own) to `docker run`,
and `export ROS_DOMAIN_ID=42` where your own ROS nodes run.

Give the lamp's address (`lm find lamp-1a2b` on your computer says it): a container finds no
`.local` names. In another terminal, `docker exec -it lamp-ros bash` has `ros2` ready
(from a script, `docker exec lamp-ros bash -lc 'ros2 topic list'`). `--network
host --ipc host` lets ROS nodes on the same Linux computer use
the lamp too; with Docker Desktop (Mac, Windows) run your nodes inside the container.
No lamp? On Linux, run `lm sim` on your computer and give `--lamp 127.0.0.1:8765` (the address it
prints: with 8765 taken, it picks another port and says so).

## Try it

`ros2 topic list | grep ^/lamp/` shows them. `ros2 service list` also shows the node's own
parameter services (`/lamp_bridge/…`) beside the lamp's.

`body/mood` plays `nod`, `headshake`, `greeting`, `laugh`, `shy` and `stretching`; another name
answers `ok: false`.

How often a real lamp says them (`ros2 topic hz` measures; the [reference](../reference/topics.md)
has every topic's):

| Topic | A second |
|---|---|
| `body/joint_states` | 13 |
| `ears/level` | 10 |
| `room/presence`, `light/state` | about 1 |
| `camera/jpeg`, while its camera is open | about 1.7 (`lm sim`: 2) |

`body/gesture` is an event, not kept: start `ros2 topic echo /lamp/body/gesture` before the
gesture, or it sees nothing (so with `lm echo body/gesture`).

A name is a topic or a service, not both: `body/mood` is a service, `body/limits` a topic (read it
with `ros2 topic echo`). `ros2 service call` on a topic's name just waits for a service that never
comes: Ctrl-C, and look in `ros2 service list`.

```sh
until ros2 topic list | grep '^/lamp/' >/dev/null; do sleep 2; done   # ROS finds them after a moment
ros2 topic list
ros2 topic echo /lamp/room/presence
ros2 service list | grep '^/lamp/'            # call only these: on a topic's name, a call waits for ever
ros2 service call /lamp/apps/list lamp_ros_msgs/srv/Json       # nothing to ask: no request needed
ros2 service call /lamp/voice/say lamp_ros_msgs/srv/Json "{request: '{\"text\": \"Hello\"}'}"
```

The last one speaks aloud. Each service's request and answer are in the
[services reference](../reference/services.md). A gesture or move on `body/mood` answers once
the body has played it, and one it drops is `ok: false`. `ok: false` carries why the call failed in `error`;
with `ok: true`, `response` is the lamp's own answer, which may itself say no (`{"error": ...}`).
`lm ros2` prints `ready: …` once its topics and services are made. ROS then takes a while to find
them, a few seconds, at times up to half a minute, hence the first line above; if `ros2 topic echo` says
a topic is not published yet, run it again. `echo` cuts a long message short
without `--full-length`.

A node you start gets its first message a few seconds late (ROS finds the topic, then `lm ros2`
starts listening to the lamp): in your code wait for it, and don't count on one at once.

To publish on a topic of your own (one the reference doesn't have), name it when starting, so ROS has somewhere to send it:

```sh
lm ros2 --lamp lamp-1a2b.local --publish demo/ros
lm echo demo/ros --once --timeout 60 --lamp lamp-1a2b.local    # in another terminal: it waits
ros2 topic pub -r 1 -t 3 /lamp/pub/demo/ros std_msgs/msg/String "{data: '{\"n\": 1}'}"
```

Three times, not `--once`: a brand-new topic only appears with its first message, which a listener
already waiting therefore misses.

Started without `--publish demo/ros`, nothing takes it: `ros2 topic pub` keeps saying
`Waiting for at least 1 matching subscription(s)...`. Ctrl-C, and start `lm ros2` again with it.

## One camera picture, and a request from a script

Save one picture while `lm ros2` runs (`msg.data` is an `array.array`: `bytes()` it):

```python
import rclpy
from rclpy.wait_for_message import wait_for_message
from sensor_msgs.msg import CompressedImage

rclpy.init()
node = rclpy.create_node("save_picture")
heard, picture = wait_for_message(CompressedImage, node, "/lamp/camera/jpeg", time_to_wait=30)
if heard:
    open("picture.jpg", "wb").write(bytes(picture.data))
print("saved picture.jpg" if heard else "no picture in 30 s")
```

A request is JSON inside the call's own text. In a script, let Python do the quoting:

```sh
request=$(python3 -c 'import json; print(json.dumps({"request": json.dumps({"gesture": "nod"})}))')
ros2 service call /lamp/body/mood lamp_ros_msgs/srv/Json "$request"
```

## A reflex node

A clap or a knock, and the lamp nods. Save as `reflex.py`:

```python
import json

import rclpy
from lamp_ros_msgs.srv import Json
from rclpy.executors import ExternalShutdownException
from std_msgs.msg import String

rclpy.init()
node = rclpy.create_node("reflex")
mood = node.create_client(Json, "/lamp/body/mood")


def answered(call):
    if not call.result().ok:
        node.get_logger().warning(call.result().error)


def on_sound(message):
    if json.loads(message.data)["short"]:  # a clap or a knock
        node.get_logger().info("a clap: nod")
        mood.call_async(Json.Request(request=json.dumps({"gesture": "nod"}))).add_done_callback(answered)


node.create_subscription(String, "/lamp/ears/sudden", on_sound, 10)
try:
    rclpy.spin(node)
except (KeyboardInterrupt, ExternalShutdownException):  # Ctrl-C or a stop: end quietly
    pass
```

With `lm ros2` running, run it where `ros2` works: `/usr/bin/python3 reflex.py`, or in the container
`docker cp reflex.py lamp-ros:/tmp/` and `docker exec -it lamp-ros bash -lc 'python3 /tmp/reflex.py'`.
On `lm sim`, clap with
`lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60, "ago_ms": 0}'`.

## Who can reach it

On a computer other people use too, give your lamp a ROS domain of its own (a number from 1 to 101),
on `lm ros2` and in every terminal that uses it: `export ROS_DOMAIN_ID=42`, and
`docker run -e ROS_DOMAIN_ID=42 …` for the container. It keeps your topics and theirs apart; it is
not a lock.

Whoever reaches these topics and services uses the lamp with your computer's pairing, without
pairing themselves. So by default `lm ros2` keeps them to this computer: its ROS middleware talks
over `127.0.0.1` and shared memory only, whatever your shell's ROS discovery settings say. Your own
`ros2` commands and nodes on the same computer need nothing set.

That works with Fast DDS, ROS's default. With another `RMW_IMPLEMENTATION` set, `lm ros2` refuses to
start without `--lan`.

`lm ros2 --lan` opens it: every ROS node on your network that finds it can read everything the
lamp lets your computer read (the camera and what was heard included), publish to it and call every
service (it can make the lamp speak, move and light). Use it only on a network where you trust
everyone, for a ROS node on another computer.
