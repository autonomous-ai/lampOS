# Autonomous Lamp

[Autonomous Lamp](https://www.autonomous.ai/lamp) is a desk robot running
[PhysicalAI](../../README.md). It can turn toward you, nod, light your desk
and talk with you.

<p align="center">
  <img src="images/lamp_icon_2.webp" alt="Autonomous Lamp" width="480">
</p>

## Hardware

The lamp measures 7.87 × 7.87 × 18.43 inches and weighs 7 kg.
Five motors move the arm and head. The lamp has a low-light camera,
microphones, a speaker and a 32-pixel light ring.

| Sense | What it tells you | Topic |
| --- | --- | --- |
| Air | Particles, CO₂, humidity, temperature inside the base and how the air feels | `air/state` |
| Touch | A touch on the head or a back-and-forth stroke | `controls/touch`, `controls/pet` |
| Sound | Sound level and sudden peaks | `ears/level`, `ears/sudden` |
| Presence | Whether someone is nearby and how much of the image a face fills | `room/presence`, `eyes/near` |
| Board heat | The computer's temperature | `board/heat` |

## Set up and privacy

**Use a trusted network.** The SDK bridge starts automatically after setup.
Anyone on the same local network can control the lamp and deploy programs
without pairing. Turn off **Connect SDK** in the app to close access.

1. Add the lamp in the Autonomous app and connect it to Wi-Fi.
2. [Install the CLI](../../README.md#set-up-your-robot) on a computer on the same network.
3. Run `pai robots` and replace the example name below with your lamp's name.

```sh
export ROBOT=lamp-1a2b.local
pai doctor
pai ls --topics
```

## For developers

Parts vary by lamp. Try the senses your lamp has in the
[terminal](../../sdk/guide/tutorials/cli/09-senses.md) or
[Python](../../sdk/guide/tutorials/10-senses.md).

[Hackathon quick card](HACKATHON.md) · [Robot profile](robot.toml) · [Write a skill](../../sdk/guide/tutorials/skills/02-first-skill.md) · [Build an image](imager/README.md)

[Earlier design notes and debugging guides](docs/)
