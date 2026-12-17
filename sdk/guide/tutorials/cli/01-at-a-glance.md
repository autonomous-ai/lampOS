# At a glance

## Background

`pai` talks to your robot from the terminal.
Topics carry messages. Services answer requests.

[Install the CLI](../../../../README.md#set-up-your-robot), then check which robots are nearby.
These examples use rc5. Run `pai --version` to check your kit. In rc4, Mirror
prints just the URL and the connection check and lists have different headings.

Here is what to expect with one robot named `lamp-1a2b` nearby.

```sh
pai robots
```

It prints:

```text
Looking for robots... done

Found lamp-1a2b on your network.

Connect to yours (its name is on the label):
  pai use lamp-1a2b
```

**Your own robot** — Match the name on its label. Replace `lamp-1a2b` in
`pai use lamp-1a2b` to save your choice. In the rc5 checkout, run `pai hello`
to make it nod and say “Hi!”. On rc4, use `pai hello lamp-1a2b`.

**Virtual lamp** — `pai robots` looks on your network. It can find no robots
even when your local simulator is running. If you already started one, keep it.
Otherwise, run `pai sim --background`. On the first run you'll see this.

```text
Starting your virtual lamp... done

Watch it in your browser:
  pai mirror

Stop it:
  pai sim stop
```

Before saying hello, run `pai doctor` and confirm the address starts with `127.0.0.1`.
A saved robot or an existing `ROBOT` setting takes priority over the simulator.
If you see another address, [select the simulator](../../README.md#use-the-simulator) first.

Run `pai hello` on the simulator. The lamp nods and says “Hi!”.
If you use Mirror for sound, open it first and enable its speaker.

```text
Saying hello to your virtual lamp... done

Try your own words:
  pai say "Hello, world"
```

If Mirror is already open for this robot, keep that tab. Otherwise, open it now.

```sh
pai mirror
```

Check the connection. Look for `Checking your robot... done` and confirm the address under
`Connection details:`. A local simulator uses `127.0.0.1`.

```sh
pai doctor
```

Run `pai ls`. The list is long. Find `room/presence` under `Topics:` and `voice/say`
under `Services:`. The next two lessons use them.

```sh
pai ls
```

Next → [Read topics](02-topics.md)
