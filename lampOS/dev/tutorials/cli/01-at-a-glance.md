# At a glance

## Background

`lm` connects your terminal to the lamp. Topics carry messages; services answer requests.
Start by checking the connection and discovering what your lamp offers.

Install and connect using [the start page](../../README.md#1-set-up). Keep that virtual
environment active and `LAMP` set in each terminal. Commands below use that lamp.

Find the lamp by the name on its label (replace `lamp-1a2b` with yours; on `lm sim`, skip this one):

```sh
lm find lamp-1a2b
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

Expected: its name and address; your address will differ.

```sh
lm doctor
```

Expected: `ok` checks ending in `all good: lm ls lists what the lamp has`.
If a check fails, follow its fix. Passing confirms connectivity; it does not guarantee
that every sensor, model or motor is ready.

```sh
lm ls
```

Expected: `topics:` with topic names and types, then `services:` with service names.
Look for `room/presence`, `body/joint_states`, `voice/say` and `body/mood`.
The list and its size vary with running programs.

Next → [Read topics](02-topics.md)
