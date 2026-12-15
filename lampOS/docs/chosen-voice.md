# The voice and character the owner chooses

Issue #5394. The owner picks the lamp's voice and writes a few words about
its character in the app; the app sends them down to the lamp, and the lamp
speaks in that voice and takes those words into its character. Off unless
`LAMP_CHOSEN_VOICE=on` on both `lamp-cloud` (beside `LAMP_CLOUD=on` and
`LAMP_SETTINGS_CHANGE=on`) and `lamp-voice`. With it off, neither kind is in
`system.info`'s `can`, both are answered "not on this lamp", and the voice
reads neither file: it speaks and answers exactly as before. The product's
units set it in both since 12 November (#6590).

## The messages

Over the same MQTT data path as the other settings kinds ([cloud.md](cloud.md)),
each answered `starting` at once, then `success` or `failure`, as
`language.set` is.

| Kind | Data | `success` data |
|---|---|---|
| `voice.set` | V1's `tts.set` shape: `{"provider"?, "voice", "language"?, "speed"?}`. `provider` absent or `"elevenlabs"`. `voice` is a name from Backend2's `lamp-2-tts-catalog`; every name there is in the lamp's own table (`lamp_msgs::chosen_voice::ELEVENLABS_VOICES`), which is what is checked. `""` goes back to the default. `language` and `speed` are taken and left alone: the language stays `language.set`'s, the speed 1.0 | `{"provider": "elevenlabs", "voice", "speed": 1.0}` |
| `character.set` | `{"text", "energy"?}`: the owner's own words, plain text on one line, at most 200 characters. `""` clears them. `energy` (#6893), a whole number 1 to 5, is how lively the lamp moves; absent or `null`, it is worked out from the words ("Energy" below). **`{"energy"}` alone** (no `text`, or `text: null`, #7566): the kept words stay as they are and the level is kept as chosen, words or none, so the app's picker sets it in one tap. 0, 6 or anything else is refused, and so is neither text nor energy | `{"text", "energy"}`: the level kept, 1 when the words were cleared |
| `voice.get` | `{}`: answered at once, nothing written; `lamp-cloud` reads the files as it reads the language | `{"provider": "elevenlabs", "voice", "text", "energy"}`: `""` for none kept, and for a kept value that does not fit the rules (as the voice takes it: the default voice, no words); `energy` 1 when none is kept |

A voice the lamp lacks, another provider, or words that break the rules get
`failure` with the reason, and nothing is written: the voice in use stays.
The reason never holds the value sent.

`system.info` says `"character_energy_supported": true` whenever
`character.set` is taken, so the app shows the energy picker only to a lamp
that keeps it. With it, `"character": {"energy_alone": true}` (#7566) says
the lamp takes `{"energy"}` alone and keeps the words, so the app sends a
picked level at once; a lamp without the field keeps the app's "save the
words first" path.

## Energy

Issue #6893. One level, 1 to 5, kept with the character words, for the
body's movement only: the voice and what it says do not change with it.
**Level 1 is how the lamp always moved, and the default**: no level kept,
one that does not read, or no `lamp-cloud` is level 1.

The owner may pick it (`"energy"` in `character.set`, kept as `chosen`), and a
pick always wins. **A picked level stays until the owner picks another or clears
the words** (#7566, the first builder's 18:36): a save of new words with no
`energy` keeps a `chosen` level as it is, for every client and app version.
Otherwise root's helper works it out from the words once, when
they are kept (`lamp_msgs::chosen_voice::energy_of`, kept as `derived`), from a
fixed table, no model asked: start at 1, add each word's weight found as a whole
word or phrase (lowercase), hold to 1 to 5. This stored level remains available
when the relay client cannot be constructed (#7314).

| Weight | English | Vietnamese |
|---|---|---|
| +2 (lively) | energetic, lively, excited, hyper, bubbly, playful | năng động, sôi nổi, hào hứng, hiếu động, nghịch ngợm |
| +1 (cheerful) | cheerful, upbeat, fun, curious, friendly | vui vẻ, vui tươi, vui tính, tò mò, thân thiện |
| −2 (calm) | calm, gentle, quiet, sleepy, serene, shy | điềm tĩnh, nhẹ nhàng, trầm lặng, buồn ngủ, thanh thản, nhút nhát |

The Vietnamese words are kept pending the first builder's answer on #6893
(English-only keyword table?): a separate list (`VI_WORDS`) dropped in one
line if the table is English only.

So "energetic, playful and excited" is 5, "cheerful and curious" 3, "calm
and quiet" or "a wise old owl" 1, and "playful but gentle" 1. "funny" is not
"fun": whole words only.

Setup saves an explicit movement choice before replacing the character text.
Clearing removes the text first. Cloud reads the words before checking for a
complete derived record. Missing or damaged records cannot authorize a request.
Cloud checks again before a retry and discards a pending rating when the
owner changes the words, clears them or chooses a level.

When the relay is configured, the level
said on `character/energy` for derived words is the model's instead of the
table's: `lamp-cloud` asks once per saved words (`crate::energy_rate`), the
voice's DeepSeek on the company relay with the voice's key (the same relay,
model and key as `crate::hermes_llm`), one short English prompt ("Rate this
character's energy from 1 (calm) to 5 (very lively). Answer with one digit
only.", the words quoted after it), within 10 s with one retry. An answer that
is not one digit from 1 to 5, or any failure, is level 1. Words already rated
are not asked again, though a restart of `lamp-cloud` asks once more. A failure
is not kept: the same words are asked again after 60 s, the wait doubling after
each failure up to 30 min, and level 1 is said meanwhile.
`voice.get` still answers the kept file's level (the table's for derived
words). No word is logged.

It is kept in `/etc/lampOS/setup/energy` (644 root): the level on the first
line, `chosen` or `derived` on the second; removed when the words are
cleared, wiped by the reset. A change of the energy alone restarts nothing.
`lamp-cloud` reads the file every 0.5 s and says it on `character/energy`
(`lamp_msgs/Energy {level, chosen}`, [msgs.md](msgs.md)) at once when it
changes and every 5 s otherwise, so a level the app sets is said within
half a second and the body, reading once a second, has it within about
1.5 s (#7438); inert data, so no switch of its own: the body, Expression,
lamp-skills and the voice read it as the energy level
([body.md](body.md), "How lively it moves"); at level 5 the body
plays each cut clip for all of its V1 recording, its swing at most V1's
(#8153).

## The character words' rules

The words are refused, never rewritten, when they hold a line break or any
control character, a line or paragraph separator, a mark that turns the
text's direction, or any of `<` `>` `[` `]` `{` `}` `` ` ``,
or are longer than 200 characters (`lamp_msgs::chosen_voice::fit_character`,
checked by `lamp-cloud`, again by root's helper, and again by the voice when
it reads the file). So the words stay one plain sentence and cannot open a
new section, a role or a tag in the prompt. The voice tells them after the
lamp's own character (and after the language's rule), in quotes, as a wish
about its manner that never changes the rules above it
(`lamp_msgs::chosen_voice::told`).

## Asked out loud at the lamp

The person at the lamp can change the language or the voice by asking for
it: "Lamp, speak Spanish from now on", "use Adam's voice". The voice's
function `change_language_or_voice` (`crates/voice/src/language_asked.rs`)
takes `language` (one of the 8 codes) or `voice` (a name in
`ELEVENLABS_VOICES`, matched without case or accents), one of them per call,
and sends the same line the app's change sends, `{"language": code}` or
`{"voice": name}`, to root's helper on `/run/lampos-setup-change/change.sock`.
The helper takes that line from a peer in `lamp-voice.service`'s cgroup
(`keys::VOICE_CGROUP`) and nothing else from it
(`change::voice_asker_may`), checks the value again and restarts the voice
once it rests, as below.

- Declared only where the helper's socket is (a set-up lamp), never as a
  skill. Only for a line heard at the lamp: a typed line or a skill's call
  is told the change is asked out loud or made in the app. Not while
  onboarding is under way.
- Saying a word or a line in another language is not a change: the model
  just says it.
- The same language again, a language the lamp does not speak, or an unknown
  voice name changes nothing: the model says so, and for a name it is told
  the voices to offer. A refusal or no helper is never told as done.

## Where they are kept, and when they take

Root's helper (`lamp-setup change`) keeps them beside the language, one line
each, 644 root: `/etc/lampOS/setup/voice` and `/etc/lampOS/setup/character`
([setup.md](setup.md), "Changed after setup"). Updates leave `/etc/lampOS`
alone, so both are kept across updates. The voice reads them at start, so
after a change that altered a file the helper restarts `lamp-voice` once it
rests between turns (5 s, at most 45 s), under lamp-update's lock, as for a
new language: the next line is in the new voice and the next answer has the
words. The same value again restarts nothing. A change made while the one
before it still holds the lock (until its voice has restarted) waits up to
8 s for it and then applies, so the app hears `success`; past that it is
refused, "the lamp is still applying a change; try again in a moment", and
nothing is written.

The chosen voice wins over the language's voice (`second_config.rs`): a
Vietnamese lamp told "Rachel" speaks Vietnamese in Rachel's voice, with the
language's model. It applies only to ElevenLabs, the product's voice.

## The reset

The 5 s reset's plan wipes both files, and the energy
(`crates/setup/fixtures/reset-plan-product.json`): the lamp is back to the
default voice, no words, and level 1. The language is kept, as before.

## A bad value

A file holding a voice this build lacks, or words that break the rules (a
file written by hand, or a voice taken out of the table by a later build),
is said once in the journal ("the chosen voice is not used …: the default
voice", never the value) and left out: the default voice, or no words.
Nothing is spoken about it and the voice starts as usual.

Each start says the voice it speaks with, once, after the language's and the
chosen voice are applied: `lamp-voice: the voice speaks as Rachel` (the
chosen voice, the language's, or the default). A voice set in `second.json`
by id is said as "a voice id from the configuration", never the id. This is
how a tester tells the chosen voice from the default.

## The voice preview

Issue #7485. The app plays a voice to the owner before they choose it, with
V1's `tts.preview` over the same data path, and the same switch on
`lamp-cloud`:

| Kind | Data | `success` data |
|---|---|---|
| `tts.preview` | `{"text", "provider"?, "voice"?, "language"?, "speed"?}`. `text` is required: one line, at most 200 characters. `voice` is one of the lamp's names, as `voice.set` takes; absent, `null` or `""` is the voice in use. `provider` absent or `"elevenlabs"`. `speed` is checked as V1 does (0.25 to 4.0) and the line is said at the voice's own; `language` is taken and left alone | none |

`lamp-cloud` answers `starting` at once and hands the line to the voice's
say service (`/run/lampos-say/say.sock`) as an exact `text` with `voice`,
skill `voice-preview`. The voice renders that line alone in that voice,
through the speech service it speaks with, never kept in the speech cache,
and plays it as any exact line: it waits while someone is talking with the
lamp and is refused while the lamp is muted or paused. The voice in use,
the files and the next answer are as they were.

The result is `success` once the line has played whole. Otherwise it is
`failure` with why:
- `the lamp is busy; try again in a moment`, when it couldn't begin within
  15 s, or when a second preview comes while one plays;
- `not played: …` or `not played whole: …`, with the voice's reason;
- `the lamp's voice is not running`.

The text is never in the journal or in a failure's reason.

## Not built yet

A preset list (`character.list`) is not in this piece (the lead's scope,
5 Nov). A preset is just words the app sends as `character.set`.

## Lamp check

Not run yet. With the switch on in both units: `voice.set {"voice": "Adam"}`
from the app, then a spoken question is answered in Adam's voice (the
journal's `the chosen voice is now Adam`, then `lamp-voice.service
restarted`, then `lamp-voice: the voice speaks as Adam`); `character.set
{"text": "very short and dry, like a tired butler"}`, then the next answer reads that way; a 5 s reset, then the
default voice and no words.
