# At a glance

## Background

`lm` talks to your lamp from the terminal.
Topics carry messages. Services answer requests.

In each new terminal, set `LAMP` again (and activate `.venv` if you installed step by step), as in
[Set up](../../README.md#1-set-up).

Find your lamp. Use the name on its label in place of `lamp-1a2b`. Skip this with no lamp.

```sh
lm find lamp-1a2b
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

Check the connection. It ends with `all good: lm ls lists what the lamp has`.

```sh
lm doctor
```

List the lamp's topics and services:

```sh
lm ls
```

Next → [Read topics](02-topics.md)
