# Launch 1: the claims and their sources

Part of #9945. Every claim the ad and the posts make is one row here. A
claim is used only when both hold at stable 18765 (tag
`lampos-lamp-voice-18765`, commit `d2b0bddb`):

- a page in `lampOS/docs` or `lampOS/README.md` describes it, and
- a unit in `lampOS/deploy/product/` turns it on, or the page itself says the
  product has it.

Links point at the tag, so they keep showing what 18765 ships.

| Id | Claim | Doc | Product setting |
|---|---|---|---|
| C1 | Say "Hey Lamp" to start talking. | [name.md L4](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/name.md#L4) | [lamp-voice.service L171](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-voice.service#L171) `LAMP_NAME_HEY_ONLY=on` |
| C2 | Once you are talking, a follow-up needs no "Hey Lamp". | [switches.md L261](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/switches.md#L261) (the name is needed only out of a conversation), [switches.md L369](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/switches.md#L369) (the conversation window) | [lamp-voice.service L414](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-voice.service#L414) `LAMP_FOLLOW_UPS=on` |
| C3 | Say "stop" and it stops talking. | [switches.md L132](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/switches.md#L132) | [lamp-voice.service L218](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-voice.service#L218) `LAMP_SPOKEN_STOP_ENDS=on` |
| C4 | It remembers what you ask it to keep. | [memory.md L4-L6](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/memory.md#L4-L6) | [lamp-voice.service L601](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-voice.service#L601) `LAMP_MEMORY_KEEP_ASKED=on` |
| C5 | Once it knows your face, what you ask it to keep is yours: never given in answer to someone else. (Before that, it is kept as "said in this room" and told to any asker.) | [memory.md L7-L10](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/memory.md#L7-L10), [memory.md L4544-L4548](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/memory.md#L4544-L4548) | the page states it as how memory works |
| C6 | Ask it to remember your face and it greets you by name. | [eyes.md L1240-L1241](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/eyes.md#L1240-L1241), [eyes.md L1555](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/eyes.md#L1555) | the core skill Welcome back says the hello: [speaking-first.md L7-L8](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/speaking-first.md#L7-L8), [skills/welcome-back/skill.toml](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/skills/welcome-back/skill.toml) (`kind = "core"`), installed as a product skill ([deploy/sync-skills-test.sh L30](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/sync-skills-test.sh#L30)) |
| C7 | Nobody is recognised until they ask to be. | [eyes.md L1241-L1243](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/eyes.md#L1241-L1243) | the page states it as how the eyes work |
| C8 | Timers and reminders by voice, kept through a restart. | [schedule.md L1-L5](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/schedule.md#L1-L5) | [lamp-actions.service L33](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-actions.service#L33) `LAMP_SCHEDULE_TOOLS=on` |
| C9 | Ask the weather for any place, today or the days ahead. | [switches.md L229](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/switches.md#L229) | [lamp-voice.service L280](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-voice.service#L280) `LAMP_SECOND_WEATHER=on` |
| C10 | Its head lifts and tilts when you speak to it, and nods while it speaks. | [body.md L4-L6](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/body.md#L4-L6) | [lamp-body.service L44](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-body.service#L44) `LAMP_EXPRESSION_BODY=on` |
| C11 | Pet its head and it answers with a little wiggle. | [switches.md L1385](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/switches.md#L1385) | [lamp-controls.service L36](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-controls.service#L36) `LAMP_HEAD_PET=on` |
| C12 | It sleeps at night, glows in the evening, hums in the morning, and the first face of the morning wakes it. | [bedtime-morning.md L3-L8](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/bedtime-morning.md#L3-L8) | the page: "on in every product lamp", "on in the product since 9 Nov" |
| C13 | A privacy slide turns off its microphones, camera and speaker. | [hardware.md L22](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/hardware.md#L22) | [privacy-switch.md L15](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/privacy-switch.md#L15): "The product selects it." |
| C14 | You set it up yourself with a phone. | [setup.md L3](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/setup.md#L3) | the page: "set up by its person, with a phone and no engineer" |
| C15 | It updates itself, checks each update's signature, and puts the previous build back if something is not well. | [updates.md L12-L16](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/updates.md#L12-L16) | [lamp-update.service L45](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-update.service#L45) `LAMP_UPDATE_SELF=on` |
| C16 | Pick its voice and describe its character in the app. | [chosen-voice.md L3-L10](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/chosen-voice.md#L3-L10) | [lamp-cloud.service L80](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/deploy/product/lamp-cloud.service#L80) `LAMP_CHOSEN_VOICE=on` |
| C17 | It answers in the language you choose: English, Vietnamese, Japanese, Chinese or Korean (one at a time). | [setup.md L102](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18765/lampOS/docs/setup.md#L102) | the page: "the product unit sets it" |

## Left out on purpose

These are in the docs but are off by default, dev-only, pending, or not
shown clearly enough, so no draft says them: the Python and JavaScript SDK
and the `lamp` CLI (off until the owner turns developer access on; not on
PyPI or npm), add-ons, guard mode, the new tiered memory (shadow only),
the on-device Phonon voice, store apps (the docs disagree), hearing which
way a voice comes from, answers with no internet, forgetting on request
(memory.md still lists its checks as remaining), "what do you see"
(no single line shows it on in the product), web search answers, and any
price, date, stock or comparison with another product.
