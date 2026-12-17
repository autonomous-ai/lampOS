# At a glance

## Background

`pai` talks to your robot from the terminal.
**Listen** for news, **Ask** for one answer or let the lamp **Do** a job.

[Install the CLI](../../../../README.md#set-up-your-robot), then check which robots are nearby.

```sh
pai robots
```

**Your own robot** — Match the name on its label. Replace `lamp-1a2b` in
`pai use lamp-1a2b` to save your choice. Run `pai hello lamp-1a2b` with the
same name to ask it to nod.

**No robot** — Run `pai sim --background` to start a virtual lamp.
If you previously selected a robot, run `pai use --clear` first. An existing
`ROBOT` environment variable takes priority over both choices.

Watch the robot in your browser.

```sh
pai mirror
```

Check the connection. In the rc5 checkout, look for `Checking your robot... done`.

```sh
pai doctor
```

List the robot's topics and services:

```sh
pai ls
```

Next → [Listen](02-topics.md)
