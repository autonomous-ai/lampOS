# PhysicalAI developer kit

[Set up your robot](../README.md#set-up-your-robot) with a simulator or a real robot.
Then [write your first program](../README.md#write-your-first-program) in the terminal, Python or JavaScript.

<a id="1-set-up"></a>
<a id="set-up-5-minutes"></a>

## Install a specific release

In a [Python 3.10+ virtual environment](guide/python-setup.md), install the [published kit](CHANGELOG.md).
Use a separate environment if you already have another package named `pai`.

```sh
pip install physical-ai-sdk==0.1.113rc6
```

Use a trusted network. The bridge starts automatically after setup, so anyone on that network can control the robot. Replace the example below with your robot’s name.

<!-- checked: read-only -->
```sh
export ROBOT=lamp-1a2b.local
pai find
```

## Build with the kit

- [CLI](guide/cli.md) · [Python](python/README.md) · [JavaScript](js/README.md) · [Coding agents](AGENTS.md)
- [Key concepts](../README.md#key-concepts) · [Tutorials](../README.md#tutorials) · [Project ideas](guide/ideas.md)
- <a id="part-2-physical-skills"></a>[Physical Skills](../README.md#part-2-physical-skills) · <a id="part-4-build-full-programs"></a>[Full programs](../README.md#part-4-build-full-programs) · [Deployment](../README.md#deploy-on-your-robot)
- [Topics and services](reference/) · [Wire protocol](reference/wire.md)
