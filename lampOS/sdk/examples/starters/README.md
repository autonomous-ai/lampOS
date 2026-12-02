# Starter projects

Small programs a team can fork, each in its own folder with a README, a test that runs it on the fake lamp, and the same three ways to run it:

| project | what it does | grants it needs |
|---|---|---|
| [`status-lamp/`](status-lamp/) | an agent's status lamp: glows while the agent thinks, turns to you when it needs an answer | `light`; `body` and `look` for the one glance |

Every starter is plain Python 3.10+ on the SDK (`sdk/python`), shaped like the notes-taker: one small file, one place to change, refusals caught and said in one line, nothing kept that you did not ask for.

## Run it on the fake lamp (no lamp, no pairing)

```sh
pip install -e ./lampOS/sdk/python                       # once, from the lampOS checkout
export LAMPOS_HOME=/tmp/lampos-try                        # its own folder, apart from real pairings
lamp fake --everything                                    # terminal 1: prints each thing it is asked
python lampOS/sdk/examples/starters/status-lamp/status_lamp.py --demo      # terminal 2 (same LAMPOS_HOME)
```

Each starter's test runs the same program against the fake: `PYTHONPATH=lampOS/sdk/python/src python -m pytest lampOS/sdk/examples/starters`.

## Run it on the virtual lamp

The virtual lamp is the real lamp's software on your computer (`tools/virtual-lamp-docker.sh`, `docs/develop.md`). It pairs the way a real lamp does. Start it, then pair with the line it prints (or, in the lampOS folder, `tools/virtual-lamp-docker.sh pair --name my-app --grants light,body,look`: the launcher's own `pair` subcommand, which prints the line), into a folder of its own:

```sh
export LAMPOS_HOME=$HOME/.lampos-starters
lamp pair CODE --pin PIN --host 127.0.0.1 --port PORT --name my-app       # the line the virtual lamp printed, as it is
python lampOS/sdk/examples/starters/status-lamp/status_lamp.py --demo
```

Pair with `--grants` listing what the starter needs. The launcher's `pair` has no camera, microphone or speaker unless you ask for them there (`lamp-sim code` by hand gives every grant unless you list them).

## Run it on a real lamp

Turn developer access on in the lamp's app: it gives a code and a pin. Name only the grants the starter needs:

```sh
export LAMPOS_HOME=$HOME/.lampos-starters
lamp pair CODE --pin PIN --host LAMP_ADDRESS --name my-app
python lampOS/sdk/examples/starters/status-lamp/status_lamp.py --demo
```

The person at the lamp always wins: a hand on the head, "stop", privacy or sleep takes the light and the body back, and the starters say so and carry on rather than fight it.

## Rules every starter keeps

- Ask only for the grants it uses, and say which in its README. Camera, microphone, speaker and `agent` are never assumed.
- Say a refusal (`no_grant`, `private`, `busy`, `rate`) in one line and go on; never retry in a tight loop.
- Keep nothing the person did not ask for: no picture, sound or text goes to a file or a note unless the README says so.
- The lamp acts like a living thing, not a machine: one small glance, a steady light, not a scan of the room.
