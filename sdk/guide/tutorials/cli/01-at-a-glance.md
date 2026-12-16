# At a glance

## Background

`pai` talks to your robot from the terminal.
Topics carry messages. Services answer requests.

In each new terminal, set `ROBOT` again (and activate `.venv` if you installed step by step), as in
[Set up](../../../README.md#1-set-up).

Use the name returned by `pai robots` or the address your simulator prints.
Here `ROBOT` is already set. A lamp named `lamp-1a2b.local` is the example.
With `pai sim`, expect a loopback address instead of a hostname and a separate IP.
Keep the simulator running. In each client terminal, activate the same environment
and copy the exact `export ROBOT=…` line it printed. The port can change if 8765 is busy.

```sh
pai find
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

Check the connection. It ends with `all good: pai ls lists what the robot has`.

```sh
pai doctor
```

List the robot's topics and services:

```sh
pai ls
```

Next → [Read topics](02-topics.md)
