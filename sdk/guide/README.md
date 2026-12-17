# Developer guide

Make a robot say hello and nod. Pick one setup, then run the same program
from the terminal, Python or JavaScript.

## Set up your robot

[Install the kit](../README.md#1-set-up) to get the `pai` command and the
Python package. Keep the same terminal open for the steps below.

### Use the simulator

Start a simulated desk lamp. The rc5 kit supports macOS, Linux and Windows.

```sh
pai sim --background
```

The kit uses the newest local simulator automatically if you have no saved
robot or `ROBOT` setting. To override either, run `pai sim status --json`
and use the `robot` value for your simulator. For example, if it shows
`127.0.0.1:51234`, run `export ROBOT=127.0.0.1:51234` in a POSIX shell
or `$env:ROBOT = '127.0.0.1:51234'` in PowerShell.

```sh
pai doctor
pai mirror
```

Check that `pai doctor` shows a loopback address (`127.0.0.1`) before
sending commands. Keep Mirror open to see the lamp's words and movements.
When you're done, run `pai sim stop`.

### Connect a real robot

Put the robot and computer on the same trusted network. The SDK bridge is
on by default after setup. Anyone on that network can control the robot
and deploy programs without pairing. On a desk lamp, use **</> → Connect SDK**
in the app to turn access off or back on.

Run `pai robots` to find your robot, then replace the example name with yours.

```sh
export ROBOT=lamp-1a2b.local
pai doctor
```

Check that the bridge answers at the address you chose. On macOS, allow
your terminal under **Privacy & Security → Local Network** if discovery fails.

## Write your first program

Choose one version. Expect a spoken greeting and one nod. If your robot has
no moving head, skip the nod. Use `pai ls --services` to see what it can do.

### CLI

In rc5, `pai hello` nods and says “Hi!”. For your own words, try `pai say "Hello, world"`.

```sh
pai hello
```

Try [a quick answer](tutorials/cli/06-think-fast.md) or
[send the robot's agent a task](tutorials/cli/07-think-slow.md).
The simulator returns sample answers.

### Python

Save this as `hello.py` and run `python hello.py` in the kit's environment.

```python
import pai

with pai.connect() as robot:
    robot.say("Hello, world")
    robot.gesture("nod")
```

### JavaScript

Use Node.js 22 or newer. [Install the JavaScript package](../js/README.md#set-up)
in your project. Save this as `hello.mjs` and run `node hello.mjs` in the
terminal where you set up the robot.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  await robot.call("voice/say", { text: "Hello, world" });
  await robot.call("body/mood", { gesture: "nod" });
} finally {
  robot.close();
}
```

## Next steps

Follow the [tutorials](tutorials/README.md), try the [examples](../examples/README.md)
or look up [Python setup](python-setup.md), [commands](cli.md), [concepts](concepts.md) and
[topics and services](../reference/README.md).
