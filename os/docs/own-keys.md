# A person's own keys (#2094, built, on in the product since #8367)

> The updater `lamp-update` keeps its original program name, paths and settings.

Product lamps answer through the Autonomous relay and hold no provider key of
the company's (the lead on #1711, 20 Oct 07:34). A person may bring their
own instead, as in V1: a **DeepSeek** endpoint and key for the text model,
and a **Deepgram** key for speech to text. Each is optional. With none, the
lamp uses the relay, as before. The design was agreed on #2094 (El 09:42,
the first builder 09:44, Third's privacy read 09:50).

**`PAI_OWN_KEYS=on`, on in the product (#8367)** on three units:
`pai-setup.service`, `pai-cloud.service` and `pai-voice.service`, the
voice's with the keys' folder (`ConfigurationDirectory=pai/voice/own`,
mode 0700, and `LoadCredential=own:/etc/pai/voice/own`, the lines
`deploy/product/own-keys-voice.conf` gave test lamps by hand, which a lamp
no longer needs). `pai-cloud` also needs `PAI_CLOUD=on` and
`PAI_SETTINGS_CHANGE=on`, both on in the product. `install` places the
helper's units (`pai-setup-keys.socket`, enabled, and
`pai-setup-keys@.service`), and a round adds them to a lamp installed
before, starting the socket with the round (`added::to_start`). The helper itself doesn't read the switch (its unit
passes `--enable`): `pai-cloud` answers "not on this lamp" with the switch
off, and only `pai-cloud` may ask. With a unit's switch set off in a
drop-in (`PAI_OWN_KEYS=off`), nothing changes:
setup checks and keeps nothing and says nothing new, the app's kinds are
"not on this lamp", and the voice reads no person's key even if one is
there.

## How a key arrives

- **At setup** (`crates/setup/src/serve.rs`): the setup request's optional
  `deepseek_api_key`, `deepseek_base_url` (an https address; absent:
  `https://api.deepseek.com`) and `deepgram_api_key`, hidden in `Debug`.
  Setup runs as root. It checks each after the home's Wi-Fi is joined and
  before the marker, so the voice's first start takes them. A key that's
  refused, can't be checked or doesn't fit never fails setup: the lamp uses
  the relay, and `GET /api/device/setup/status` says why in `own_keys`, by
  service (absent when none was given). The status's `takes_own_keys` says
  whether this switch is on, true or false, so the app asks for own keys
  only on a lamp that will use them.
- **From the app, after setup** (`docs/cloud.md`, "A person's own keys"):
  `keys.set`, `keys.remove` ("use the lamp's own again") and `keys.get`.
  `pai-cloud` writes nothing: it hands one line to root's helper,
  `pai-setup keys`, on `pai-setup-keys.socket`.
- **Who may ask the helper:** every part runs as `pai`, so the socket's
  group can't tell `pai-cloud` from a skill. The helper reads its peer by
  `SO_PEERCRED` and answers only a process whose cgroup
  (`/proc/<pid>/cgroup`) is the system's place for `pai-cloud.service`,
  `/pai.slice/pai-parts.slice/pai-cloud.service` or one under it,
  which only root can move a process into. A `pai-cloud.service` anywhere
  else, such as one a user's own manager made under `user@<uid>.service`, is
  refused (the reviewer's P3 1 on #2167). Any other peer is refused before
  its line is read (Third's P2 on #2094). Peer credentials are read on
  Linux only.
- **What the check can't stop:** a `pai` process that can attach to
  `pai-cloud` (same user, with `kernel.yama.ptrace_scope` at 0) can make
  it ask. The check holds against a part that connects itself, not against
  one that controls `pai-cloud`.

## The messages

The contract posted on #2094 (11:13, with its additions after), which
`pai-cloud` and the helper hold to:

| Kind | Asked | Success `data` |
|---|---|---|
| `keys.set` | `{"service": "deepseek" \| "deepgram" \| "elevenlabs" \| "gemini_voice" \| "gradium" \| "heygen", "key"?, "base_url"?, "voice_id"?, "request_id"?}` (`key` only absent for a voice alone: ElevenLabs', Gemini's, Gradium's or HeyGen's, #8754) | `{"service", "uses": "own", "code": "works" \| "works_no_tools", "answer"}` (#8735, below) |
| `keys.remove` | `{"service", "request_id"?}` | `{"service", "uses": "lamp"}` |
| `keys.get` | `{"request_id"?}` | `{"deepseek": "own" \| "lamp", "deepgram": "own" \| "lamp", "elevenlabs": "own" \| "lamp", "gemini_voice": "own" \| "lamp", "gradium": "own" \| "lamp", "heygen": "own" \| "lamp", "since": {"deepseek": RFC 3339 \| null, "deepgram": …, "elevenlabs": …, "gemini_voice": …, "gradium": …, "heygen": …}, "deepseek_host": host \| null, "voice_id": {"elevenlabs": id \| null, "gemini_voice": name \| null, "gradium": id \| null, "heygen": id \| null}, "in_use": {"model", "agent", "agent_why", "voice"}, "offers": [...]}` (#8367, #8754, below; `in_use`'s `agent` and each offer's `agent`, #8735 below) |

Each is `starting` at once, then one `success` or `failure` of the same kind
within 15 s; `request_id` comes back in `data` on each. A `failure` has the
person's words in `error` and `data.code`: `refused`, `voice_refused`
(ElevenLabs' voice ID not on that account, or a Gemini voice name Google
doesn't have, or a Gradium or HeyGen voice ID they have none by), `unreached`,
`not_kept` (the key worked but couldn't be written: the lamp uses its own),
`bad_field` (the field named), `busy` (one key request at a time),
`not_allowed` (a peer other than `pai-cloud`), `not_on_this_lamp` (Phonon
asked for on a lamp without its service, #8754) or `unavailable` (the helper
not there or not answering). Without the switch: V1's "not on this lamp" at
once, with no `starting`. Setup's status says `own_keys` by service as
`{"code", "answer"}`.

## The check

One request to the service before a key is kept, at most 5 s, no redirect
followed, and the only request setup or the helper makes with the key:

| Service | Request | Key |
|---|---|---|
| DeepSeek | `GET <endpoint>/models` | `Authorization: Bearer <key>` |
| Deepgram | `GET https://api.deepgram.com/v1/auth/token` | `Authorization: Token <key>` |
| OpenRouter (#8420) | `GET https://openrouter.ai/api/v1/key`, then `GET https://openrouter.ai/api/v1/models/<model>/endpoints` | `Authorization: Bearer <key>` on the first alone |
| Gemini (#8420) | `GET https://generativelanguage.googleapis.com/v1beta/openai/models/<model>` | `Authorization: Bearer <key>` |
| Anthropic (#8420) | `GET https://api.anthropic.com/v1/models/<model>` | `x-api-key: <key>` and `anthropic-version: 2023-06-01`, no bearer |

- **2xx:** kept. The answer names where the person's data goes now:
  "that key works: your conversations now go to api.deepseek.com with your
  key: your words, what the lamp remembers that's sent with them, and what
  it sees when asked to look", or for Deepgram, "that key works: your speech
  now goes to Deepgram under your account and its retention terms".
- **401 or 403:** "that key was refused". Not kept, and a key kept before
  stays as it was.
- **Anything else, a redirect, a timeout or no network:** "the lamp couldn't
  reach DeepSeek to check that key; nothing changed". Not kept.
- **2xx but the key can't be written** (a full or failing disk): "the key
  could not be kept; the lamp uses its own now", code `not_kept`. Keeping
  DeepSeek's takes the old key away first, so the person's key for that
  service is removed as far as it can be, and the voice is restarted to
  take the lamp's own (the reviewer's P3 2 on #2167).

## Where it's kept

`/etc/pai/voice/own/`: `deepseek.key`, `deepseek.url` (the endpoint,
the old key removed first, so a key never sits beside another key's endpoint) and
`deepgram.key`. The folder is root's alone, 0700, each file 0600 (no group or other reads it), written whole and
renamed into place. The voice's drop-in loads the folder whole
(`LoadCredential=own:/etc/pai/voice/own`), so each file is the credential
`own_<file>` in its `CREDENTIALS_DIRECTORY`; `ConfigurationDirectory=` makes
the folder if it's missing, so an empty one is no credential, never a failed
start.

A key is never in `provider.json` or `second.json`, a journal line, an
error, a reply, a session file or the bus. The 5 s reset wipes the folder as
one plain path (`reset-plan-product.json`, the rule on #2060), and
`pai-selftest`'s voice route takes a credential's folder as present.

## The route at its next start

`SecondConfig::with_own_keys` (`crates/voice/src/second_config.rs`), with
`PAI_OWN_KEYS=on`:
- `own_deepseek.key` there: DeepSeek's chat, its search and the memory's
  observation pass go to the person's endpoint with their key, over
  `PAI_SECOND_DEEPSEEK_BASE_URL`, `deepseek_base_url` or the voice's own
  default for the company relay; whichever of those it was is kept as the
  relay a refused key falls back to. Replies through this DeepSeek chat send
  `temperature: 0.3`, with either the person's key or the relay's; memory's
  observation pass sends no temperature. A person's own model (#8362) keeps
  its separate configuration and sends no temperature override from this path.
- `own_deepgram.key` there: speech to text goes straight to Deepgram.
- Otherwise the relay. One journal line each, naming whose key and the
  host, never the key or a path: `DeepSeek: the person's own key, at
  api.deepseek.com (PAI_OWN_KEYS)`, `Deepgram: the relay, no key of the
  person's (PAI_OWN_KEYS)`. A key that can't be read (not private, an
  endpoint that isn't https) is passed over for the relay, said by its
  error's kind.

After a change the helper restarts the voice (`systemctl try-restart`) once
the voice has rested 1 s with nobody heard and nothing said
(`change::KEY_CHANGE_QUIET`, the lead's call on #8710: not an update's
45 s, so the person's next words already go the new way; a turn in flight
is waited out, never cut), and no update is at work: it takes lamp-update's lock and holds it
through the restart (`change::quiet_and_unlocked`, as the zone's
`pai-schedule` restart does, which still waits the 45 s), since a round puts its build back when the
voice it restarted changes process in its watch (`updates.md` step 9).
While an update holds the lock it looks again 10 s later, after the quiet
again. It waits at most 30 minutes in all.

What a change owes is kept per unit until that unit's own restart is made
(`keys::settle_restarts`, #9846). Once the change is kept, and before the
reply is written (`keys::publish_then_reply`, so an asker gone mid-reply
still leaves it owed; the reply still goes before any restart), the helper
publishes it as owed in `/run/pai-setup-keys/restart-owed`
(root's, 0600, gone at a reboot, which starts every part on what is kept):
under the file's lock (`restart-owed.lock` beside it) it takes a generation
newer than any before and gives it to each unit the change owes, the voice,
Phonon or `pai-cloud`. Every read-and-write of the file, a request's
publication and a helper's settlement alike, is made under that lock; it is
never held while waiting for quiet or for lamp-update's lock, nor through a
restart. Holding lamp-update's lock, the helper then takes each unit owed in
order: it reads the unit's generation, restarts it, and strikes it out only
if that is still its generation. A change published while the restart was
made was kept after the unit read what was kept, so it stays owed and is
made on the next try: an older restart never pays a newer change. A unit
whose restart fails stays owed, alone; the units restarted are struck out
and not restarted again. A unit that systemd says is not on this lamp (no
such unit, or masked, asked only after its restart failed) is struck out as
nothing to do, and said so; one whose state can't be read counts as failed.
A pass that is blocked (the lock's state unreadable, no quiet moment) or
leaves something owed is tried again after 5 s, then 10 s and so on to
5 minutes between tries, until the 30 minutes are spent. What is still owed
then is paid by the next `keys.*` request, `keys.get` included, which looks
at the file first. A request that owes nothing itself (`keys.get`, or one
refused) gives such a debt one pass: it looks for the quiet moment and
lamp-update's lock for at most 5 s (`keys::ONE_PASS_MOST`), pays what it
can, and leaves; what stays owed is left for the next change or the
unit's next start (Sixth's P3 on #9846). A file that can't be read is
never taken as owing nothing: a change's helper keeps trying it within
the same 30 minutes. When the
file can't be written the helper still makes its own change's restarts. This holds for a removed choice or key as for a
kept one: the voice and Phonon read it only as they start, so a removal is
in force once they have restarted, never before. Each helper that waits holds one of the socket's 4 connections
(`MaxConnections=4`) while it does: in a busy room, a fifth `keys.*` within
that half hour gets `unavailable`, "the lamp's keys are not running",
until one restart is done (the reviewer's P3 4 on #2167). Only changes
wait that long, since a `keys.get` waits at most its one pass: four
changes in half an hour is not a person's use, and handing the restart to
one waiter would need a unit of its own.

The voice's start lines name the host each time, never the path: DeepSeek's
chat, search and observation pass say "with the person's own key, at
api.deepseek.com (PAI_OWN_KEYS)", so a changed endpoint shows in every
session's record, not only the day it was set (Third's P3 on #2167).

**`voice-keys`:** with the switch on, the second route's worker reports the
part to `pai-health` once a second while it runs, `ok` with `uses=own` or
`uses=lamp`, whether or not the person's key is kept. So a key kept and
then removed (the voice restarted without it) leaves a part still reporting,
never one quiet for good, which would keep the lamp `stale` and, after 5
minutes, droop "Not feeling well" (the reviewer's P2 on #2167). Its bus publisher is named `voice_keys`, as the bus takes no `-` in a
publisher's name; before #2167's fix it was `voice-keys`, which the bus
refused, so the part never reported at all. Turning the
switch off, or dropping the second worker (#960), says once that
`voice-keys` is stopping (`state` = `stopping`, #2415's P3): the second
worker says it at its start with the switch off, and the voice says it when
it drops the second worker with the switch on. The voice also says it each
time it goes into its wait (the privacy slide closed, the software mute or a
hand's sleep), where no second worker runs: before this, privacy kept on
more than 5 minutes made the lamp stand for the droop (16:31:59 on, 16:37:03
the droop). The next run's worker reports the part again. `pai-health` forgets the
part instead of counting it quiet, so the lamp doesn't droop "Not feeling
well" for it, and tracks it again when it next reports
([health.md](health.md), "Stopping on purpose").

**A key that later fails** (a rotation): a request the person's endpoint
fails in any way before its first word (refused with 401 or 403, a 429 or a
5xx, #8362, or any other failure: `services::gives_way`, below) goes through
the relay it went
over, with the relay's key, so the person never gets a failed answer. One
journal line names the status, or says no answer came. The `voice-keys` part
tells `pai-health` "your DeepSeek key was refused, using the lamp's own"
for a 401 or 403, and "your own model couldn't answer, using the lamp's own"
for anything else, until the person's own model answers again. That covers
the spoken chat; the search and
the observation pass don't fall back yet. **The person's answer is then out
of date:** they were told "your conversations now go to <host>", while each
refused request goes through Autonomous's relay again. Only `pai-health`'s
`voice-keys` warning says so; the app could show it beside the keys screen
(the reviewer's P3 5 on #2167).

## Your own voice: ElevenLabs (#8367, built, on in the product since #8367)

The person's own ElevenLabs API key and voice ID, set from the app on the
same `keys.*` path, speak the lamp's live speech in their voice. Agreed on
#8367 (Mobile 12:02, the first builder 12:03 and 12:18) on #8362's
contract (the first builder 11:44, Mobile 11:46). The same switch,
`PAI_OWN_KEYS`, and nothing new with it off. Run on lamp-52e6 through the
relay (#8394's row, ROW 7116296452); not yet against ElevenLabs' own
service.

- **The messages:** `keys.get` gains `offers`, one entry per service the
  lamp takes a key for, `kind` `"model"` or `"voice"` and `fields` the
  plain fields beside the key:
  `{"service": "elevenlabs", "name": "ElevenLabs", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"]}`,
  after DeepSeek's (`"kind": "model"`, `"base_url": true`) and Deepgram's.
  It also gains `"elevenlabs": "own" | "lamp"`, `since.elevenlabs` and
  `voice_id: {"elevenlabs": id | null}`. A voice ID isn't a secret and
  comes back; the key never does. `keys.set` takes
  `{"service": "elevenlabs", "key"?, "voice_id"?, "request_id"?}`: a key
  needs a voice ID with it the first time ("ElevenLabs needs a voice ID
  with its key"), and later keeps the voice kept; with no `key` only the
  voice changes, checked with the kept key, and only beside one, otherwise
  `bad_field`, "a voice ID is changed beside a kept ElevenLabs key: give the
  key too". A voice ID is 1 to 64
  letters and digits. `keys.remove` takes `elevenlabs`.
- **Where it's kept:** beside the others, `elevenlabs.key` and
  `elevenlabs.voice` in `/etc/pai/voice/own/`, root's, 0600, so the
  voice reads them as `own_elevenlabs.key` and `own_elevenlabs.voice`. Never
  in a reply, an error, a journal line or a report.
- **The check:** one request, `GET https://api.elevenlabs.io/v1/voices/<voice_id>`
  with `xi-api-key: <key>`, which tries the key and the voice at once. 2xx:
  kept, "that key and voice work: the lamp now speaks in your ElevenLabs
  voice, and what it says goes to ElevenLabs under your account and its
  terms". 401 or 403: "that key was refused". 400 or 404: "that key works,
  but that voice ID isn't on its ElevenLabs account; nothing changed",
  code `voice_refused`. Anything else: unreached, nothing changed.
- **The speech:** at the voice's next start, `with_own_keys` puts the
  person's key and voice ID on the route's ElevenLabs speech, straight at
  `https://api.elevenlabs.io/v1` instead of the relay, over the language's
  and the chosen voice (#5394), when the route speaks with ElevenLabs. It
  is never sent through the relay's near address (`relay_routable`), so the
  person's key goes to ElevenLabs' own API alone, the probes' included. One
  journal line, "ElevenLabs: the person's
  own key and voice (PAI_OWN_KEYS)", never the key or the ID. The helper
  restarts the voice only once the lamp is quiet ("The route at its next
  start"), so the change is heard from the next thing the lamp says, and a
  sentence being spoken is never cut.
- **The cached fixed lines (`say/tts_cache.rs`, the Reviewer-lead's P2 on
  #8394):** the speech cache, in the voice's main process, reads the
  person's key and voice ID the same way (`with_own_keys`, `PAI_OWN_KEYS`
  and the unit's credentials), so the lamp's fixed lines are warmed and
  played in the person's voice, one journal line, "the speech cache keeps
  its lines in the person's own voice, apart from the lamp's". Their key
  names the voice that rendered them: `own:<voice_id>@<address>`, the
  address the person's voice is asked at (ElevenLabs' own API, or a test
  lamp's `PAI_OWN_ELEVENLABS_URL`), so they are never the lamp's lines,
  another voice ID's or another address's; the lamp's own lines keep their
  key as before. A new key with the same voice ID plays the lines kept, the
  same voice. The person's render has no fallback of its own: a refusal
  (401 to 404) is a render that failed, never kept under the person's key.
  The line is said again in the lamp's own voice and kept under the
  lamp's key, and every later line is the lamp's, kept or rendered, until
  the voice starts again; one journal line, "the speech cache: ElevenLabs
  refused the person's own key or voice (HTTP <status>)". A line not kept
  in the person's voice yet plays the lamp's kept one. With the key
  removed, the voice starts again in the lamp's voice and plays the lamp's
  kept lines. The app's voice preview (#7485) always uses the lamp's own
  key, never the person's.
- **The fallback:** the relay's address, key and voice are kept beside the
  person's. A piece ElevenLabs refuses for the person's key or voice (401,
  402, 403 or 404, a bad key, a voice gone, credits run out) is said in the
  lamp's own voice after one line, "Your ElevenLabs voice isn't working
  right now, so I'm back to my own voice.", never silent; every piece after
  goes to the lamp's voice until the voice restarts, and `voice-keys` tells
  `pai-health` "your ElevenLabs key was refused, using the lamp's own".
  Once per process, whichever piece or voice sees the refusal first (one
  shared state, `net::tts::OwnVoiceLost`; #8394's lamp row saw one 401
  journalled three times in 11 ms): one journal line, "ElevenLabs refused
  the person's own key or voice (HTTP <status>); the lamp's own voice from
  now on", and the notice said once, with its own line, "the person's
  ElevenLabs voice isn't working: told once, in the lamp's own voice", with
  the first answer's piece after it, never a line rendered ahead with no
  turn (the Start's, kept for later). A piece asked again over HTTP
  (`speak_fresh`) takes the same path.
- **Any other failure** (#8394's P2, the first builder): a piece the
  person's voice fails to start for another reason, a 400 or 422 (a voice
  the model or the plan won't speak, which the check can't catch), a 429,
  a 5xx, a lost connection, or a first sound later than 4 s
  (`START_WITHIN`), is asked once more, as any piece is (#4338). If that
  fails too, the person's voice gives way: the piece is said in the lamp's
  own voice after the same notice, said once, and every piece after goes
  to the lamp's voice until the voice restarts, with one journal line,
  "the person's own ElevenLabs voice failed a sentence twice (<why>); the
  lamp's own voice from now on", never the key or the ID. Before, the
  piece was left unsaid, and a voice that kept failing left every reply
  silent until the voice restarted. A refusal (401 to 404) still goes to
  the lamp's voice at once, the person's never asked again, and only a
  refusal makes `voice-keys` warn. The lamp's own voice failing a piece
  after that is asked as any voice is, never more
  (`in_one_voice_near` in `second_provider/services.rs`).
- **Off:** the kinds are "not on this lamp", the helper refuses, and the
  voice reads neither file, so the route is as it was.
- **Test lamps only, `PAI_OWN_ELEVENLABS_URL` (#8394's lamp row):** an
  https address that takes the place of ElevenLabs' own API for the
  person's key and voice, read in one place (`pai_msgs::own_voice`) by
  both the keys helper's unit and the voice's. It sends the person's key
  to that address: never set on a customer's lamp. It is read only under
  its gate, `PAI_VOICE_LOOPBACK_SERVICES=on`, the voice's switch for test
  addresses (#8394's P2, the first builder: alone, it could send a
  person's key to any https host, and "what it says goes to ElevenLabs"
  would no longer be true). No product unit or drop-in sets either, which
  the voice's tests read every unit for, and without the gate the switch
  is ignored, so the person's key goes to ElevenLabs' own API alone; a
  test lamp's row sets both, in the voice's and the keys helper's units.
  Set with its gate, the check is one word said in that voice,
  `POST <root>/text-to-speech/<voice_id>/stream`
  (the relay has no `/voices`: a 404 on 23 Nov), where `<root>` is the
  address as the voice speaks to it (`/elevenlabs` added off ElevenLabs'
  own hosts, after the `/v1` the company relay's `/ai` takes), and the
  speech goes to the same address. The voice says one more line, "the
  person's own voice goes to <host>, not ElevenLabs' own API
  (PAI_OWN_ELEVENLABS_URL, test lamps only)", the host alone. Unset,
  empty, not https, or without the gate: ElevenLabs' own API, as above,
  byte for byte. With the relay's address, key and voice it lets the lamp
  row run the person's path through the relay with no key of anyone's.

**Tests:** `crates/setup/src/keys.rs`
(`the_elevenlabs_check_asks_for_the_voice_with_the_key_in_its_header`,
`a_switched_check_asks_the_given_address_for_one_word_with_the_key`),
`crates/msgs/src/own_voice.rs` (the switch, its gate,
`without_its_gate_the_switch_is_ignored`, its check and its root),
`crates/voice/src/second_provider/net/tts.rs`
(`the_own_voice_check_root_is_where_the_voice_speaks`),
`crates/setup/tests/it/keys.rs`
(`elevenlabs_is_offered_beside_the_model_services`,
`an_elevenlabs_key_and_voice_are_checked_kept_and_never_said`,
`a_voice_alone_changes_only_the_voice_beside_a_kept_key`, and the pin
`with_the_switch_off_an_elevenlabs_key_changes_nothing`),
`crates/cloud/src/settings.rs`
(`keys_line_passes_an_elevenlabs_key_and_voice_or_a_voice_alone`),
`crates/voice/src/second_config.rs`
(`the_persons_elevenlabs_key_and_voice_speak_in_place_of_the_lamps`,
`a_test_lamps_switch_sends_the_persons_voice_to_its_address`, and the
pins `without_its_gate_the_switch_leaves_the_persons_voice_at_elevenlabs`
and `no_product_unit_sets_the_own_elevenlabs_url`) and
`crates/voice/src/second_provider/net/tts.rs`
(`a_refused_own_voice_falls_back_to_the_lamps_with_one_line`,
`a_refusal_seen_by_many_pieces_and_voices_is_said_once`),
`crates/voice/src/second_provider/services.rs`
(`the_persons_voice_failing_twice_gives_way_to_the_lamps_own`, for a 422,
a 429, a 503 and a 401;
`the_persons_voice_too_slow_twice_gives_way_to_the_lamps_own`;
`the_lamps_own_voice_failing_too_is_asked_no_more`),
`crates/voice/src/second_provider/probe.rs`
(`an_own_voice_key_is_never_sent_to_the_relay`) and
`crates/voice/src/second_provider/worker.rs`
(`a_refused_own_voice_is_warned_to_lamp_health`). The lamp
test (#8367): a real key and voice ID entered from the app by that lamp's
person, a few turns in that voice, a bad key told plainly, and a remove
giving the lamp's own voice back.

## Your own voice: Gemini (#8754, built, under `PAI_OWN_KEYS`)

The person's own Gemini API key and one of Gemini's prebuilt voices, set
from the app on the same `keys.*` path, speak the lamp's live speech in
that voice, as their ElevenLabs voice does, and the lamp's own voice comes
back when it stops working. A service of its own, `gemini_voice`, apart
from `gemini` (the model, #8420), so a key for one never removes the
other. The same switch, `PAI_OWN_KEYS`, and nothing new with it off. Not
yet run on a lamp.

- **The messages:** `keys.get`'s `offers` gains
  `{"service": "gemini_voice", "name": "Gemini", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "voices": [...]}`,
  `voices` the 30 prebuilt voice names of Google's speech-generation guide
  ("Voice options", read 26 Nov 2026: Zephyr, Puck, Charon, Kore, Fenrir,
  Leda, Orus, Aoede, Callirrhoe, Autonoe, Enceladus, Iapetus, Umbriel,
  Algieba, Despina, Erinome, Algenib, Rasalgethi, Laomedeia, Achernar,
  Alnilam, Schedar, Gacrux, Pulcherrima, Achird, Zubenelgenubi,
  Vindemiatrix, Sadachbia, Sadaltager, Sulafat; `pai_msgs::own_voice::GEMINI_VOICES`).
  ElevenLabs' offer is as it was, with no `voices`. It also gains
  `"gemini_voice": "own" | "lamp"`, `since.gemini_voice`,
  `voice_id.gemini_voice` (the name, not a secret) and `in_use.voice`
  (`"elevenlabs"`, `"gemini_voice"`, `"phonon"` or `null`). `keys.set` takes
  `{"service": "gemini_voice", "key"?, "voice_id"?, "request_id"?}` as
  ElevenLabs' does: a key needs a voice name with it the first time
  ("Gemini's voice needs a voice name with its key"), and later keeps the
  voice kept; with no `key` only the voice changes, checked with the kept
  key, and only beside one, otherwise `bad_field`, "a voice is changed
  beside a kept Gemini voice key: give the key too". A voice name is 1 to
  64 letters and digits; no endpoint and no model are taken. `keys.remove`
  takes `gemini_voice`.
- **One own voice at a time:** keeping Gemini's voice removes ElevenLabs'
  files, and keeping ElevenLabs' removes Gemini's voice's, as one own
  model is kept at a time; so the voice in use is never a guess. Gradium's
  and HeyGen's (below) are two more of them. Phonon on
  the lamp (below) is one of them too: choosing it removes a kept Gemini
  or ElevenLabs voice, and keeping either of those removes Phonon's choice
  and restarts `pai-phonon.service`, which then stays stopped.
- **Where it's kept:** `gemini_voice.key`, `gemini_voice.voice` and
  `gemini_voice.checked` in `/etc/pai/voice/own/`, root's, 0700, each
  file 0600, which only pai-voice loads (`LoadCredential=own:`), as
  `own_gemini_voice.key` and `own_gemini_voice.voice`. No other unit names
  the folder, so neither the agent runtimes nor any other part running as
  `pai` can read the key (the first builder's rule on #7814; test
  `the_own_voice_keys_are_read_by_the_voice_alone`). Never in a reply, an
  error, a journal line or a report.
- **The check:** one request, at most 5 s, no redirect followed:
  `POST https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash-lite-tts:generateContent`
  with `x-goog-api-key: <key>`, "Hi." said in the voice named
  (`generationConfig.speechConfig.voiceConfig.prebuiltVoiceConfig.voiceName`),
  in the speech model the voice speaks in (`pai_msgs::own_voice::GEMINI_SPEECH_MODEL`,
  shared by the helper and the voice). 2xx: kept, "that key and voice work:
  the lamp now speaks in your Gemini voice, and what it says goes to
  Google's Gemini API under your account and its terms"; its audio is
  never read. 401, 403, or a 400 whose body says the key (`API_KEY_INVALID`,
  "valid API key"): "that key was refused". Any other 400: "that key
  works, but Gemini has no voice by that name; nothing changed", code
  `voice_refused`. 404, 429, 5xx, a redirect or a timeout: unreached,
  nothing changed.
- **The speech:** at the voice's next start, `with_own_keys` reads the
  key and the name into `hosted.own_gemini_voice`, with one journal line,
  "Gemini voice: the person's own key and voice, the lamp's own voice kept
  for when it fails (PAI_OWN_KEYS)", never the key or the name; no line
  without the key. The configured voice is not touched, so it stays the
  lamp's own, for the fallback, and a unit's `PAI_SECOND_SPEECH` (which
  clears a configured voice's name) leaves the person's Gemini voice as it
  is. Every piece goes to Google's own API with their key, in
  `gemini-3.8-flash-lite-tts` whatever `PAI_SECOND_SPEECH_MODEL` says
  (that switch names the configured voice's model), over the language's
  and the chosen voice. It is never near (`relay_routable`'s speech is off
  with it), and their key is never the relay's, Live's or the route's own
  Gemini's. Were both own voices' files somehow there, Gemini's speaks and
  ElevenLabs' is not put in the lamp's place (a fixed order).
- **The fallback:** as ElevenLabs', through the same one-per-process state
  (`net::tts::OwnVoiceLost`). A piece Google refuses for the person's key
  (401, 403, or a 400 its body says is the key) is said in the lamp's own
  voice after one line, "Your Gemini voice isn't working right now, so I'm
  back to my own voice.", and every piece after goes to the lamp's voice
  until the voice restarts; the journal says "Gemini refused the person's
  own key or voice (HTTP <status>); the lamp's own voice from now on", and
  `voice-keys` tells `pai-health` "your Gemini voice key was refused,
  using the lamp's own". Any other failure (a plain 400, a 429, a 5xx, a
  first sound later than 4 s) is asked once more, then gives way the same
  way, with "the person's own Gemini voice failed a sentence twice (<why>);
  the lamp's own voice from now on". The lamp's own voice is its one
  voice as configured: Gemini's own (`PAI_SECOND_SPEECH=gemini`) or the
  configured one.
- **Off:** the kinds are "not on this lamp", the helper refuses, and the
  voice reads neither file, so the route is as it was.
- **Every other line the lamp says (#8762's lamp row):** the say
  service's lines (`/run/pai-say/say.sock`: a Store app's or a paired
  computer's exact words, a notice) and the cached fixed lines
  (`say/tts_cache.rs`, the shutdown's, the sleep line, the owner's fixed
  lines, the offline rings' clips) are rendered by the speech cache, which
  reads the person's Gemini key and name the same way (`with_own_keys`),
  so they are said in the person's Gemini voice too, at Google's own API in
  `gemini-3.8-flash-lite-tts`; one journal line, "the speech cache keeps
  its lines in the person's own Gemini voice, apart from the lamp's".
  Before, only the answers were theirs: every such line was the lamp's
  own ElevenLabs voice, on the lamp's account. Their key names the voice
  that rendered them: `own-gemini:<voice>@<address>`, never the lamp's
  lines or an ElevenLabs voice's. A refusal (401, 403, or a 400 its body
  says is the key) is a render that failed, never kept under the person's
  key: that line and every later one is said in the lamp's own voice, kept
  under the lamp's key, until the voice starts again; one journal line,
  "the speech cache: Gemini refused the person's own key or voice (HTTP
  <status>)". The cache runs in the voice's main process, apart from the
  route's worker, so it sees its own refusals, and says no notice line:
  that one goes with an answer only. Any other failure (a 429, a
  5xx, no sound within the render's bound) says that line in the lamp's
  own voice, never left unsaid, and the next line asks the person's voice
  again. As the reply path gives way after a piece fails twice, two lines
  in a row the person's voice fails give way to the lamp's own for 10
  minutes (`GIVE_WAY_FOR`), so a slow Google costs at most two lines their
  whole bound (5 s for a short line), never every line; one journal line,
  "the person's own Gemini voice failed two lines in a row (<why>); the
  lamp's own voice for the next 600 s, then it again". A line kept in
  their voice already still plays theirs in that time, and past it theirs
  is asked again; a line theirs says starts the count over. Unlike the
  reply path, which keeps the lamp's voice until the voice restarts, the
  cache tries again, because the lines it keeps are the fixed ones said
  for days (#8762's review, P3 2). A line said in the lamp's voice in the
  person's place is never kept under their key: a fixed line is kept under
  the lamp's key only, and the warming counts it not done, so it is warmed
  in their voice on a later try (after a minute, then less often, at most
  hourly), never left the lamp's for the run (P3 3); an offline reminder's
  clip (#8708) is not kept at all, and is rendered in their voice again
  after the clips' backoff, so a reminder never rings offline in the
  lamp's voice under their key (P3 1). A line not kept in the person's
  voice yet plays the lamp's kept one, as for ElevenLabs. The app's voice preview in a named voice (#7485)
  always uses the lamp's own key, never the person's.

**Tests:** `crates/setup/src/keys.rs`
(`the_gemini_voice_check_says_one_word_in_the_voice_with_the_key_in_its_header`),
`crates/msgs/src/own_voice.rs`
(`the_gemini_voices_are_thirty_plain_names_once_each`),
`crates/setup/tests/it/keys.rs`
(`elevenlabs_is_offered_beside_the_model_services`,
`a_gemini_voice_key_and_voice_are_checked_kept_and_never_said`,
`a_gemini_voice_alone_changes_only_the_voice_beside_a_kept_key`,
`a_refused_gemini_voice_or_key_is_not_kept`,
`keeping_one_own_voice_removes_the_other`,
`a_gemini_chat_key_and_a_gemini_voice_key_live_side_by_side`,
`the_own_voice_keys_are_read_by_the_voice_alone`, and the pin
`with_the_switch_off_a_gemini_voice_key_changes_nothing`),
`crates/cloud/src/settings.rs`
(`keys_line_passes_a_gemini_voice_key_and_voice_or_a_voice_alone`),
`crates/voice/src/second_config.rs`
(`the_persons_gemini_voice_key_and_voice_are_kept_beside_the_lamps_voice`,
`with_both_own_voices_there_the_gemini_one_speaks`),
`crates/voice/src/second_provider/net/gemini_tts.rs`
(`the_persons_gemini_voice_reads_a_bad_keys_400_as_the_key_refused`),
`crates/voice/src/second_provider/services.rs`
(`the_persons_gemini_voice_failing_twice_or_refused_gives_way_to_the_lamps_own`,
`the_persons_gemini_voice_is_never_near_and_keeps_the_lamps_voice_behind_it`),
`crates/voice/src/say/tts_cache.rs`
(`a_say_line_and_a_fixed_line_are_said_in_the_persons_gemini_voice_while_one_is_kept`,
`a_refused_gemini_voice_says_its_line_in_the_lamps_own_and_keeps_it_as_the_lamps`,
`a_gemini_voice_failing_a_line_says_that_line_in_the_lamps_own_and_asks_theirs_again`,
`two_gemini_failures_in_a_row_give_say_lines_to_the_lamps_own_for_a_while`,
`a_warm_line_gemini_failed_is_kept_as_the_lamps_and_warmed_in_theirs_again`,
`the_persons_gemini_render_asks_google_with_their_key_and_voice_and_reads_a_refusal`, and the pin
`the_lamps_voice_and_the_persons_elevenlabs_voice_render_as_before`),
`crates/voice/src/ring_clips.rs`
(`a_clip_the_persons_gemini_voice_failed_is_not_kept_as_theirs`),
`crates/voice/src/second_provider/probe.rs`
(`an_own_gemini_voice_key_is_never_sent_to_the_relay`) and
`crates/voice/src/second_provider/worker.rs`
(`the_persons_gemini_voice_survives_the_units_speech_route`,
`a_refused_own_gemini_voice_is_warned_to_lamp_health`).

## Your own voice: Gradium and HeyGen (built, under `PAI_OWN_KEYS`)

Two more voices a person may bring their own key for, on the same
`keys.*` path and the same switch, `PAI_OWN_KEYS`, as ElevenLabs' and
Gemini's: **Gradium** (`gradium`) and **HeyGen** (`heygen`). Each speaks
the lamp's live speech in the person's voice, straight at the service's own
API with their key, and the lamp's own voice comes back when it stops
working. Not yet run on a lamp.

- **The offers:** `keys.get`'s `offers` gains
  `{"service": "gradium", "name": "Gradium", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "languages": [...], "agent": false}`
  and the same for `heygen` with a `note`. `languages` is the codes each
  service speaks (`pai_msgs::own_voice::GRADIUM_LANGUAGES`, 15: en, fr, de,
  es, pt, ar, nl, fi, hi, it, ja, ko, no, pl, sv; `HEYGEN_LANGUAGES`, 39,
  among them vi and zh), so the app can say a lamp that speaks another
  language keeps its own voice. **Gradium has no Vietnamese, Chinese or
  Danish**, which are three of the lamp's eight languages. `note` is an
  optional field of any offer: one plain sentence for the app to show under
  the key field. Only HeyGen's sets it, "The key needs the voices:write
  permission and HeyGen API credit, bought separately."; every other offer
  has no `note` at all, never `null`, and an app that does not know the
  field ignores it. `keys.get` also gains `"gradium"` and `"heygen"` (`"own"`
  or `"lamp"`), `since.<service>`, `voice_id.<service>` (an ID is not a
  secret) and `in_use.voice` of `"gradium"` or `"heygen"`. `keys.set` takes
  `{"service": "gradium" | "heygen", "key"?, "voice_id"?, "request_id"?}`
  as ElevenLabs' does: a key needs a voice ID the first time ("Gradium needs
  a voice ID with its key"), and with no `key` only the voice changes,
  checked with the kept key, and only beside one ("a voice ID is changed
  beside a kept Gradium key: give the key too"). A voice ID is 1 to 64
  letters and digits, and for Gradium also `-` and `_`, which its library's
  IDs hold; no endpoint and no model are taken. `keys.remove` takes both.
- **One own voice at a time**, across ElevenLabs, Gemini, Phonon, Gradium
  and HeyGen: keeping any one removes every other's key, voice ID and check
  (and Phonon's choice, with `pai-phonon.service` restarted so it stops),
  and choosing Phonon removes all four.
- **Where it's kept:** `gradium.key`, `gradium.voice`, `gradium.checked`
  and `heygen.key`, `heygen.voice`, `heygen.checked` in `/etc/pai/voice/own/`,
  as the others are (root's, 0700, each file 0600, loaded only by the voice
  as `own_gradium.key`, `own_gradium.voice`, `own_heygen.key` and
  `own_heygen.voice`). Never in a reply, an error, a journal line or a
  `Debug`.
- **The check:** one request, at most 5 s, no redirect followed, "Hi." said
  in the voice named, the answer's audio never read.
  - Gradium: `POST https://api.gradium.ai/api/speech/tts`, `x-api-key:
    <key>`, `{"text", "voice_id", "output_format": "pcm_24000",
    "only_audio": true}`. 2xx: kept, "that key and voice work: the lamp now
    speaks in your Gradium voice, and what it says goes to Gradium under
    your account and its terms". 401 and 403: "that key was refused". 408
    and 429, 5xx, a redirect or a timeout: unreached, nothing changed. Any
    other 4xx: "that key works, but Gradium has no voice by that ID; nothing
    changed", code `voice_refused`.
  - HeyGen: `POST https://api.heygen.com/v3/models/audio/tts/stream`,
    `X-Api-Key: <key>`, `{"model": "heygen-voice-1", "voice_id", "text",
    "output_format": {"encoding": "pcm", "sample_rate_hertz": 24000}}`;
    the paid model, never the free trial one, whose three generations a
    workspace has once. 401: "that key was refused". 403: "that HeyGen key
    does not have the voices:write permission; nothing changed". 402: "the
    HeyGen account has no API credit; nothing changed". All three are code
    `refused`, kept nothing. 408, 429, 5xx, a redirect or a timeout:
    unreached. Any other 4xx: "that key works, but HeyGen has no voice by
    that ID; nothing changed", code `voice_refused`.
- **The speech:** at the voice's next start `with_own_keys` reads the key
  and the ID into `hosted.own_pcm_voice`, with one journal line, "Gradium
  voice: the person's own key and voice, the lamp's own voice kept for when
  it fails (PAI_OWN_KEYS)", never the key or the ID. The configured voice
  is not touched, so it stays the lamp's own, for the fallback. Every piece
  goes to the service's own API with their key, one request a sentence
  (`net::pcm_tts`), over the language's and the chosen voice; never near
  (`relay_routable`'s speech is off with it) and never the relay's key. Both
  answer raw 16-bit mono PCM, which is played as it comes in packets. The
  rate is the voice's own 24 kHz, so nothing is resampled: Gradium is asked
  for `pcm_24000`; HeyGen's HTTP page documents its raw PCM as 44.1 kHz by
  default with the rate settable (its WebSocket documents `pcm_24000`), so it
  is asked for 24000 in `sample_rate_hertz`, and an answer whose
  `X-Audio-Sample-Rate` or `X-Audio-Channels` header says another rate or
  more than one channel is refused as the sentence's failure, never played at
  the wrong speed. Text in `[...]` is not spoken. HeyGen is sent no
  `language`: it reads it from the text, so a sentence in another language
  than the lamp's is said in its own. Were more own voices' files there (the
  helper keeps one), Gemini's speaks, then Gradium's, then HeyGen's, and
  ElevenLabs' is not put in the lamp's place.
- **The lamp's language:** Gradium has no Vietnamese, Chinese or Danish.
  As Phonon is left out where the lamp does not speak English, the person's
  Gradium voice is left out where the lamp's language (the file `PAI_LANGUAGE_FILE` names, read
  once as the voice starts) is not in `GRADIUM_LANGUAGES`: `with_own_keys`
  sets no `hosted.own_pcm_voice`, so every piece, every say line and every
  fixed line is the lamp's own voice, with one journal line, "Gradium voice:
  the lamp's own voice, Gradium does not speak the lamp's language (vi)
  (PAI_OWN_KEYS)". The key stays kept, so a lamp set back to a language it
  speaks takes it again at the voice's next start. HeyGen speaks all eight
  of the lamp's languages. A choice made in a language Gradium lacks is not
  refused at `keys.set`: the offer's `languages` is where the app says so.
- **The fallback:** as ElevenLabs' and Gemini's, through the same
  one-per-process state (`net::tts::OwnVoiceLost`). A piece the service
  refuses for the person's key (401 or 403) is said in the lamp's own voice
  after one line, "Your Gradium voice isn't working right now, so I'm back to
  my own voice." (HeyGen's the same with its name), and every piece after
  goes to the lamp's voice until the voice restarts; the journal says
  "Gradium refused the person's own key or voice (HTTP <status>); the
  lamp's own voice from now on", and `voice-keys` tells `pai-health` "your
  Gradium voice key was refused, using the lamp's own". Any other failure (a
  400, HeyGen's 402 for an empty credit, a 429 for its limit of 30 speech
  requests a minute, a 5xx, a first sound later than 4 s) is asked once
  more, then gives way the same way, with "the person's own Gradium voice
  failed a sentence twice (<why>); the lamp's own voice from now on".
- **Every other line the lamp says:** the say service's lines and the
  cached fixed lines are rendered by the speech cache, which reads the same
  key and ID (`with_own_keys`). **Gradium's** are said in its voice as
  Gemini's are, the fixed lines kept under `own-gradium:<voice>@<address>`,
  never the lamp's or another voice's, with the same refusal and two-in-a-row
  give-way rules. **HeyGen's fixed lines stay the lamp's own voice**, kept
  under the lamp's key: its limit is 30 speech requests a minute, and the
  warming would otherwise ask for two dozen of them at once at every start.
  Only a line asked to say (a Store app's or a paired computer's exact
  words) is rendered in the person's HeyGen voice, each when asked and never
  kept, under `own-heygen:<voice>@<address>` for the identity of the cache;
  a line it fails, a 429 included, is said in the lamp's own, and two lines
  in a row give way to the lamp's own for 10 minutes. The app's voice
  preview always uses the lamp's own key.
- **Off:** the kinds are "not on this lamp", the helper refuses, and the
  voice reads none of the files, so the route is as it was.

**Tests:** `crates/msgs/src/own_voice.rs`
(`the_gradium_and_heygen_requests_are_the_documented_ones`,
`gradium_lacks_the_languages_heygen_has`,
`a_voice_id_fits_its_services_shape`), `crates/setup/src/keys.rs`
(`the_gradium_check_says_one_word_in_the_voice_with_the_key_in_its_header`,
`the_heygen_check_says_one_word_and_tells_a_missing_permission_apart`,
`a_gradium_or_heygen_check_with_no_answer_is_not_reached`,
`a_gradium_voice_id_may_hold_a_dash_and_an_underscore`),
`crates/setup/tests/it/keys.rs`
(`a_gradium_or_heygen_key_and_voice_are_checked_kept_and_never_said`,
`the_offers_carry_languages_and_only_heygens_a_note`,
`a_refused_gradium_or_heygen_voice_or_key_is_not_kept_and_says_why`,
`a_gradium_or_heygen_voice_alone_changes_only_the_voice_beside_a_kept_key`,
`keeping_one_own_voice_removes_every_other_of_the_five`,
`a_refused_gradium_or_heygen_change_keeps_the_voice_already_kept`,
`with_the_switch_off_a_gradium_or_heygen_key_changes_nothing`),
`crates/cloud/src/settings.rs`
(`keys_line_passes_a_gradium_or_heygen_key_and_voice_or_a_voice_alone`),
`crates/voice/src/second_config.rs`
(`the_persons_gradium_and_heygen_voices_are_kept_beside_the_lamps_voice`,
`a_language_gradium_lacks_leaves_the_lamps_own_voice`,
`with_more_own_voices_there_one_speaks_in_a_fixed_order`),
`crates/voice/src/second_provider/net/pcm_tts.rs` (the request shape of each
service against a local server, the packets, the rate and format guard, a
refusal and a limit as plain statuses),
`crates/voice/src/second_provider/services.rs`
(`the_persons_gradium_or_heygen_voice_failing_twice_or_refused_gives_way_to_the_lamps_own`,
`the_persons_pcm_voice_is_never_near_and_keeps_the_lamps_voice_behind_it`),
`crates/voice/src/say/tts_cache.rs`
(`a_say_line_and_a_fixed_line_are_said_in_the_persons_gradium_voice_until_it_is_refused`,
`heygen_says_the_say_lines_and_leaves_the_fixed_lines_to_the_lamps_own_voice`,
`the_persons_pcm_render_asks_the_service_with_their_key_and_voice_and_reads_a_refusal`),
`crates/voice/src/second_provider/probe.rs`
(`an_own_gradium_or_heygen_voice_key_is_never_sent_to_the_relay`) and
`crates/voice/src/second_provider/worker.rs`
(`the_persons_gradium_or_heygen_voice_survives_the_units_speech_route`,
`a_refused_own_gradium_or_heygen_voice_is_warned_to_lamp_health`).

## An OpenAI-compatible model (#8362 step 1b, built, on in the product since #8367)

A person's own model at any OpenAI-compatible endpoint (Grok and the like),
on the same `keys.*` path and the same switch, with the contract agreed on
#8362 (the first builder at 11:44, Mobile's shape at 11:46) and #8367's
`kind`. The tests that pin it:
`setup/tests/it/keys.rs` (`an_openai_compatible_*`), `setup/src/keys.rs`
(`an_openai_compatible_check_finds_the_model_in_the_endpoints_list`),
`cloud/src/settings.rs` (`an_openai_compatible_key_goes_to_the_helper_*`),
`voice/src/second_config.rs`
(`the_persons_openai_compatible_model_is_used_only_with_the_switch`) and
`voice/src/second_provider/services.rs`
(`the_persons_endpoint_down_or_spent_falls_back_to_the_lamps_own`),
`voice/src/second_provider/net/chat.rs`
(`an_own_compatible_deepseek_model_is_asked_with_thinking_off_and_no_other`).

- **`offers`** in `keys.get`, #8367's shape: `{"service":
  "openai_compatible", "name": "OpenAI-compatible", "kind": "model",
  "models": [], "base_url": true, "fields": ["model"]}`, after DeepSeek's,
  Deepgram's and ElevenLabs'. `models` is empty because the endpoint's own
  list decides; `fields` tells the app to ask for the model's name.
  `pai-cloud` passes `model` (text, at most 128 characters) to the helper,
  which alone takes it, and only for `openai_compatible`.
- **`keys.set`** `{"service": "openai_compatible", "key", "base_url",
  "model"}`: all three needed. The endpoint is https only, with no user,
  query or fragment (`fit_url`); the model is a slug (letters, digits, `-`,
  `.`, `_`, `/`, `:`). Each refused as `bad_field` in fixed words before any
  check, nothing of the request said back.
- **The check:** one `GET <base_url>/models` with the key as the bearer, as
  DeepSeek's. It works only when the 2xx's `data[].id` lists the model
  (read within the same 5 s and at most 1 MiB); a list without it is "that
  endpoint has no model by that name" (`bad_field`), and the list itself is
  never said back. A list that can't be read is `unreached`, "the lamp
  couldn't reach that endpoint to check that key; nothing changed".
- **Kept:** `openai_compatible.key`, `.url` and `.model`, 0600, as
  DeepSeek's are. **One own model at a time:** keeping one takes the other
  model service's own key away, so `in_use.model` is the one kept and the
  voice never guesses.
- **`keys.get`** adds `openai_compatible` (`own` | `lamp`),
  `openai_compatible_host`, `model` (`{"<service>": id | null}`), `checked`
  (`{"<service>": "works" | "refused" | "unreached" | null}`, the last
  check's code, kept only once the keys' folder is there, so a refused
  first key leaves nothing on the lamp) and `in_use` (`{"model": service | null}`). Never the key.
- **The voice** (`with_own_keys`, `own_openai_compatible.key`, `.url`,
  `.model`): the spoken chat goes to the endpoint with the person's key and
  model, over the relay it falls back to, in one journal line by host and
  model: `OpenAI-compatible: the person's own key, at <host>, model <id>
  (PAI_OWN_KEYS)`, said only when its key is there. It is asked plainly,
  with none of DeepSeek's own fields (`thinking`, `stream_options`), as
  another service may refuse a field it does not know, unless it is
  DeepSeek's (the model named `deepseek...`, the host `api.deepseek.com` or
  the relay's DeepSeek address, `Chat::own_compatible`): that one is asked
  as DeepSeek's own chat, thinking off, as DeepSeek thinks by default and
  refuses a forced `tool_choice` while thinking (a 400, kit-8420 on 24
  Nov). The
  lamp's own chat is kept as `Hosted::lamps_own`: DeepSeek's web search, the
  memory's observation pass and the conversation's summary stay on it, as
  only DeepSeek's API and the relay serve them, and so does the relay a
  refused or failed request goes to. An endpoint that isn't https, or a
  model file missing or malformed, is passed over for the relay, said by its
  error's kind.
- **Mid-use failure:** a 401 or 403 falls back to the relay as today; so
  do a 429 (a usage limit too) and a 5xx before any answer (the endpoint
  down or spent), for DeepSeek's own key too, told once to `pai-health`'s
  `voice-keys` part, "your own model couldn't answer, using the lamp's own",
  and one journal line, never a silent turn. Any other failure before the
  first word gives way too (the first builder's gate on #8393, before the
  switch-on): a 402 for no credit, a 404 for a model gone, any other 400 (a
  picture to a text-only model, an effort it refuses), a link that fails or
  a timeout. One with no HTTP status is told as 1 (`NO_HTTP_ANSWER`), never
  0. A held line's request (`chat_without`) gives way the same. Fifth's
  three P2s on #8543 sharpen it:
  - **The first word, not the head:** the answer is read to its first text
    or call. A 200 whose stream then carries only an error, or ends with no
    word, gives way too.
  - **A hung endpoint:** the person's own model has 4 s for its answer's
    head (`OWN_HEAD_WITHIN`, the same 4 s the person's own voice has for its
    first sound). An endpoint that takes the connection and never answers
    then gives way to the lamp's own model at the relay, told as no answer.
    Before, it held the link until its 30 s read timeout. On a product turn
    with the wait sound the wait is 8.5 s from the words (the 1.5 s cue and
    7 s after it), so the relay has 4.5 s for a first answer
    that comes at about 2 s (p50 1.99 s, p90 3.47 s), so the turn can be
    answered in time (not yet timed on a lamp: #8476's row). With no cue clip the wait is 3 s, and a hung endpoint still
    ends that turn unanswered. Either way it frees the link at 4 s, tells the
    warning, and tries the next turn's own model afresh. A shorter head bound would hand
    healthy but slow own models to the relay, so it stays at 4 s; #8476's
    row times the hung case on the lamp. This is the Reviewer-lead's must-fix
    on #8543, before the switch-on.
    A head that comes in time keeps the answer with the person's model, and
    the wait for its first word is the stream's own.
  - **The warning:** it clears when the person's own model answers again. A
    failure with no HTTP status is told only once the relay has answered, so
    a lamp off its own Wi-Fi never blames the person's model.
  - **A request with a picture or kept calls** that the person's model
    refuses with a 400 now goes to the lamp's own first. The lamp's own
    model takes no picture either, so its text-only retry follows: one more
    round trip on that turn.
- **Off:** nothing new is read or said; today's behaviour as it is.

## Named model providers: OpenRouter, Gemini and Anthropic (#8420, built, on in the product since #8367)

A person's own model by its provider's name, on the same `keys.*` path and
switch as the OpenAI-compatible one, with the plan the first builder agreed
on #8362 (22:02, 23 Nov). OpenRouter is the first, Gemini the second and
Anthropic the third (below). One rule for all three: **the endpoint is
fixed** in the lamp, never taken from the app, so the person's key only ever goes to its
own provider (#2094's rule). The tests that pin it:
`setup/tests/it/keys.rs`
(`an_openrouter_model_is_kept_with_its_model_at_openrouters_own_endpoint`),
`setup/src/keys.rs`
(`an_openrouter_check_asks_for_the_key_then_the_models_endpoints`),
`cloud/src/settings.rs` (`an_openrouter_key_goes_to_the_helper_with_its_model`),
`voice/src/second_config.rs`
(`the_persons_openrouter_model_is_used_only_with_the_switch`) and
`voice/src/second_provider/services.rs`
(`the_persons_openrouter_model_is_asked_as_openrouters_chat_without_search`).

- **`offers`:** `{"service": "openrouter", "name": "OpenRouter", "kind":
  "model", "models": [], "base_url": false, "fields": ["model"],
  "endpoint": "https://openrouter.ai/api/v1"}`, after the OpenAI-compatible
  one. `endpoint` is new and only on a named provider: the app shows it
  filled in and not editable. `base_url` stays `false`, so the app's bool
  still holds.
- **`keys.set`** `{"service": "openrouter", "key", "model"}`: the model is
  needed ("an OpenRouter key needs its model") and is a slug as above
  (`openai/gpt-4o-mini`). Any `base_url` sent with it is refused before any
  check, "OpenRouter takes no endpoint" (`bad_field`), as Deepgram's is.
- **The check** (the table above), both requests within the one 5 s bound,
  no redirect followed. OpenRouter's model list is public and about 1 MiB,
  so it proves nothing about a key: `GET /key` with the bearer tries the
  key, 401 or 403 is "that key was refused" and nothing more is asked. Then
  `GET /models/<model>/endpoints`, a public read sent without the key: 2xx
  works, 404 is "OpenRouter has no model by that name" (`bad_field`),
  anything else "the lamp couldn't reach OpenRouter to check that key;
  nothing changed". Seen live on 24 Nov: a made-up key's `/key` is 401, a
  made-up model's endpoints 404.
- **Kept:** `openrouter.key`, `openrouter.model` and `openrouter.checked`,
  0600, with no endpoint file. It is one of the model services
  (`Service::MODELS`): keeping it takes DeepSeek's own and the
  OpenAI-compatible key away, with their endpoint and model files, and
  keeping either of those takes it away. `keys.get` adds `openrouter`
  (`own` or `lamp`), `since.openrouter`, `model.openrouter`,
  `checked.openrouter`, and `in_use.model` is `"openrouter"` while it is
  kept. Never the key.
- **The voice** (`with_own_keys`, `own_openrouter.key` and `.model`, read
  only with the switch on): the spoken chat goes to OpenRouter's own API
  with the person's key and model, asked as OpenRouter's chat
  (`Chat::openrouter_at`: the fastest provider first and the route's
  `openrouter_effort`), never with its web search, which stays the lamp's
  own. `Hosted::own_chat` says which chat the person's model is asked as.
  One journal line by name and model: `OpenRouter: the person's own key,
  model <id> (PAI_OWN_KEYS)`; the start's line says `the person's own <id>
  with the person's own key, at openrouter.ai (PAI_OWN_KEYS), through
  OpenRouter`. An OpenAI-compatible key, if one were somehow there too, is
  used over it. A model file missing or malformed is passed over for the
  relay, said by its error's kind. The search, the memory's passes and the
  fallback stay on the lamp's own, and any failure before the first word
  falls back to it as the OpenAI-compatible model's does.
- **Off:** nothing new is read or said.
- **Not yet run on a lamp:** a real key and model from the app, a few
  turns, a bad key and a made-up model told plainly, and a remove.

### Gemini (#8420, built, on in the product since #8367)

The second named provider, by the same rule: Google's OpenAI-compatible
endpoint, fixed. The tests that pin it: `setup/tests/it/keys.rs`
(`a_gemini_model_is_kept_with_its_model_at_geminis_own_endpoint`),
`setup/src/keys.rs`
(`a_gemini_check_reads_the_one_model_and_refuses_a_bad_key_by_its_400`),
`cloud/src/settings.rs` (`a_gemini_key_goes_to_the_helper_with_its_model`),
`voice/src/second_config.rs`
(`the_persons_gemini_model_is_used_only_with_the_switch`) and
`voice/src/second_provider/services.rs`
(`the_persons_gemini_model_is_asked_as_geminis_chat`,
`the_persons_gemini_key_refused_by_its_400_falls_back_and_a_plain_400_too`).

- **`offers`:** `{"service": "gemini", "name": "Gemini", "kind": "model",
  "models": [], "base_url": false, "fields": ["model"], "endpoint":
  "https://generativelanguage.googleapis.com/v1beta/openai"}`, after
  OpenRouter's.
- **`keys.set`** `{"service": "gemini", "key", "model"}`: the model is needed
  ("a Gemini key needs its model"), a name as above (`gemini-2.5-flash`).
  Any `base_url` is refused before any check, "Gemini takes no endpoint"
  (`bad_field`).
- **The check** (the table above), one request within 5 s, no redirect
  followed. Gemini answers a bad key with **400, not 401**: seen live on
  24 Nov with a made-up key, the OpenAI-compatible endpoint says `400`
  `{"error": {"message": "Please pass a valid API key", "status":
  "INVALID_ARGUMENT"}}`, with no `API_KEY_INVALID` (the native API's word,
  which is in its `details[].reason`). A 400 whose error message says "valid
  API key", or whose details name `API_KEY_INVALID`, is "that key was
  refused"; so are 401 and 403. Any other 400 is not the key's and is
  "couldn't reach Gemini". 2xx works when the answer's `id` is the model, as
  `models/<id>` or `<id>`; 404 is "Gemini has no model by that name"
  (`bad_field`). Seen live too: a made-up model asked with no key is 404.
  A real key with a made-up model isn't seen yet; the row reads it.
- **Kept:** `gemini.key`, `gemini.model` and `gemini.checked`, 0600, no
  endpoint file. One of the model services: keeping it takes DeepSeek's own,
  the OpenAI-compatible and OpenRouter's away, and keeping any of them takes
  it away. `keys.get` adds `gemini`, `since.gemini`, `model.gemini`,
  `checked.gemini`, and `in_use.model` is `"gemini"` while it is kept.
- **The voice** (`own_gemini.key` and `.model`, read only with the switch
  on): the spoken chat goes to Google's API as Gemini's chat
  (`Chat::gemini_own`, the lamp's `Chat::gemini` with its
  `reasoning_effort: minimal`). The journal's line is `Gemini: the person's
  own key, model <id> (PAI_OWN_KEYS)`, and the start's ends `through
  Gemini`. An OpenAI-compatible or OpenRouter key, if one were somehow
  there too, is used over it.
- **The fallback:** as the other own models': any failure before the first
  word. Only the person's own Gemini chat reads a 400's body for the key
  (`net::Error::KeyInvalid`, told as 400).
- **`reasoning_effort: minimal`** is the lamp's floor for Gemini 3. A
  2.5-series model may answer 400 to it, which then falls back to the
  lamp's own, so that model would never answer: the row
  with the person's own 2.5 model reads it, and if it does, the field is
  dropped for models other than 3.
- **Not yet run on a lamp:** a real key and model from the app, as for
  OpenRouter.

### Anthropic (#8420, built, on in the product since #8367)

The third named provider, by the same rule: Anthropic's API, fixed. The
tests that pin it: `setup/tests/it/keys.rs`
(`an_anthropic_model_is_kept_with_its_model_at_anthropics_own_endpoint`),
`setup/src/keys.rs`
(`an_anthropic_check_reads_the_one_model_with_its_own_headers`),
`cloud/src/settings.rs` (`an_anthropic_key_goes_to_the_helper_with_its_model`),
`voice/src/second_config.rs`
(`the_persons_anthropic_model_is_used_only_with_the_switch`) and
`voice/src/second_provider/services.rs`
(`the_persons_anthropic_model_is_asked_with_its_max_tokens`,
`the_persons_anthropic_chat_warms_with_its_own_headers`,
`the_persons_anthropic_key_refused_falls_back_to_the_lamps_own`).

- **`offers`:** `{"service": "anthropic", "name": "Anthropic", "kind":
  "model", "models": [], "base_url": false, "fields": ["model"], "endpoint":
  "https://api.anthropic.com/v1"}`, after Gemini's.
- **`keys.set`** `{"service": "anthropic", "key", "model"}`: the model is
  needed ("an Anthropic key needs its model"), a name as above
  (`claude-sonnet-4-5`). Any `base_url` is refused before any check,
  "Anthropic takes no endpoint" (`bad_field`).
- **The check** (the table above), one request within 5 s, no redirect
  followed: the one model read with Anthropic's own headers, never a bearer.
  Seen live on 24 Nov with a made-up key: `401` `{"type": "error", "error":
  {"type": "authentication_error", "message": "invalid x-api-key"}}`; with
  a bearer instead, the same 401. Any 2xx works: Anthropic answers an alias
  (`claude-sonnet-4-5`) with its dated id, so the id isn't matched. 404 is
  "Anthropic has no model by that name" (`bad_field`); 401 and 403 are
  "that key was refused"; anything else is "couldn't reach Anthropic". A
  real key with a made-up model isn't seen yet; the row reads it.
- **Kept:** `anthropic.key`, `anthropic.model` and `anthropic.checked`,
  0600, no endpoint file. One of the model services: keeping it takes
  DeepSeek's own, the OpenAI-compatible, OpenRouter's and Gemini's away,
  and keeping any of them takes it away. `keys.get` adds `anthropic`,
  `since.anthropic`, `model.anthropic`, `checked.anthropic`, and
  `in_use.model` is `"anthropic"` while it is kept.
- **The voice** (`own_anthropic.key` and `.model`, read only with the
  switch on): the spoken chat goes to Anthropic's OpenAI-compatible
  endpoint, `https://api.anthropic.com/v1/chat/completions`, with the key
  as a bearer (a made-up one is answered there `401` `{"error": {"code":
  "authentication_error", "message": "Invalid Anthropic API Key"}}`, seen
  live on 24 Nov), as `Chat::anthropic`: plain OpenAI chat with
  `max_tokens: 4096`, which every Claude model takes. Its warm asks
  `GET /v1/models` with `x-api-key` and `anthropic-version`, never a
  bearer, and a warm's status is only the journal's: it never stands for
  a refused key. The journal's line is `Anthropic: the person's own key,
  model <id> (PAI_OWN_KEYS)`, and the start's ends `through Anthropic`.
  Any other own model's key, if one were somehow there too, is used over
  it.
- **The fallback:** as the other own models': any failure before the first
  word (529, overloaded, and a 400 for a key with no credit among them)
  goes to the lamp's own model through the relay with one line.
- **Limits of the OpenAI-compatible endpoint** (Anthropic's docs call it a
  way to test, not for production): no prompt caching, so every turn pays
  for its whole prompt; `system` messages anywhere in the conversation are
  hoisted to the top and joined; an answer longer than 4096 tokens is cut.
  Streaming, tools, `tool_choice` and images as data URLs work. The native
  Messages API is for later, for subscriptions or if a row shows bad tool
  calls.
- **Not yet run on a lamp:** a real key and model from the app, as for
  OpenRouter.

## The lamp's agent (#8735, built)

With `PAI_OWN_KEYS=on`, the lamp's agent (OpenClaw, Hermes, or Codex
through `POST /v1/deepseek/responses`, made a chat first) chats with the
person's own model too, through pai-cloud's forwarder (docs/cloud.md,
"The person's own model" and "Codex"):

- **The same model as the voice:** the first kept model key in
  `pai_msgs::own_model::PRECEDENCE`, the one order the keys helper, the
  voice and the forwarder all read: OpenAI-compatible, OpenRouter, Gemini,
  Anthropic, then DeepSeek. Each named service's endpoint is kept there
  once, too.
- **Only with tools:** only when that key's check at `keys.set` saw the
  model make a tool call, the second line of its `.checked` record `tools`
  (#8735's setup part). Kept before that check, or no tool call: the agent
  stays on the relay. A Deepgram or ElevenLabs key alone leaves the agent
  on the relay.
- **Not the relay's day:** these chats are not counted in the relay's day
  used, which bounds skills' runs (the lead on #8735).
- **A refused key:** 401 or 403 from the person's endpoint before anything
  is passed back sends that chat to the relay, said once in the journal.
- **How pai-cloud gets the key:** by credential, as it gets the relay's
  key. Its unit hands in only each model service's `.key`, `.url`,
  `.model` and `.checked` from this folder, each as `own_<file>` with a
  blank fallback, so pai-cloud starts on a lamp with none. The folder
  stays root's, 0700.
- **When a change takes effect:** pai-cloud reads them at its start. After
  a person changes their model key, the helper restarts pai-cloud (#8741),
  so **the cloud link drops for a few seconds on purpose**, and the agent
  uses the new route from then. An agent chat in flight is drained first,
  for up to 10 s; one still running then is cut, said in the journal.
- **An agent task across that restart:** a task is many chat rounds. The
  round in flight at the stop ends within the drain, or is cut, said. A
  round the agent sends in the few seconds before pai-cloud listens again
  is refused by the system (the port is closed), and pai-cloud can't count
  it. Then the task depends on the runtime. The settings lampOS writes for
  OpenClaw and Hermes (`crates/tasks/src/openclaw_config.rs`,
  `hermes_config.rs`) set no model retry. Whether OpenClaw or Hermes
  retries a refused model request is their own code's, not verified here.
  If it doesn't retry, the task fails, and pai-tasks ends the run as
  failed with the runtime's reason (`direct.rs`, `after_wait`), which the
  person hears. At the stop, the journal says `the Hermes forwarder:
  stopped, N chats in flight ended, M cut; a chat sent before pai-cloud is
  back is refused`.
- **Who can read the key:** pai-cloud's credentials are readable by its
  user, `pai`, as the relay's key is. The agent runtimes run as
  `pai` too, so they can read the person's model key, as they can read
  the relay's key today.

## The agent's tool check (#8735, PR2: setup side)

The lamp's agent (OpenClaw, Hermes) breaks on a model that makes no tool
calls, so a model key is checked for them once, at `keys.set` and at setup
(the lead's answer to Q3 on #8735). pai-cloud's forwarder (#8742) gets the
person's model key by `LoadCredential=`, which systemd copies only at its
start; the folder stays root's alone, 0700, each file 0600.

- **When:** after a model service's key check works (DeepSeek,
  OpenAI-compatible, OpenRouter, Gemini, Anthropic; never Deepgram or
  ElevenLabs), one more request within 6 s of its own (`TOOLS_WITHIN`, so
  both stay under `pai-cloud`'s 15 s): `POST <base>/chat/completions` at
  the endpoint and model just checked, the key as the bearer, as the voice
  chats. Body: one user line, one tool `ping` with no arguments,
  `tool_choice: "required"`, `max_tokens: 256`, `stream: false`; DeepSeek's
  with `thinking: {"type": "disabled"}` (a forced `tool_choice` is refused
  while it thinks), Gemini's with `reasoning_effort: "minimal"`.
- **Works:** a 2xx whose `choices[0].message.tool_calls` is a non-empty
  list. Anything else (no tool call, an error status, a body that isn't
  JSON, no answer in 6 s) is `works_no_tools`.
- **`works_no_tools`:** the key is kept and the voice uses it as with
  `works`; the reply is `success` `{"service", "uses": "own", "code":
  "works_no_tools", "answer"}`, the answer "that key works for the lamp's
  voice: <where the data goes>. It made no tool call, so the lamp's agent
  stays on the lamp's own model".
- **Kept:** in the key's `<service>.checked`, a second line beside its
  code: `works` then `tools` or `no_tools`. `checked.<service>` still says
  the first line alone. A key kept before #8735 has no second line.
- **`keys.get`:** `in_use` is `{"model": service | null, "agent": "own" |
  "relay", "agent_why": code | null, "voice": service | null}`, `voice` the
  own voice kept, one at a time: `phonon` while Phonon is chosen on a lamp
  where it speaks (installed, in English), else `null` for it. `own` only when the in-use model key's
  tool check passed; otherwise `relay`, `agent_why` one of `no_model_key`,
  `tts_only` (an own voice and no model key), `no_tool_calls`, `refused`
  (the last `keys.set` for that service was refused) or `unchecked` (kept
  before the tool check: set it again). Each `offers[]` entry adds `agent`:
  `false` for Deepgram and ElevenLabs and for a kept model key whose tool
  check failed, `true` otherwise. Never a key.
- **pai-cloud restarted:** after a person sets or removes a model key, the
  helper restarts pai-voice and pai-cloud, so the cloud link drops for a
  few seconds on purpose; an ElevenLabs or Deepgram change restarts only the
  voice. #8742's forwarder finishes an agent turn in flight before it stops.
  In detail: after a `keys.set` that kept a model key, or a
  `keys.remove` of one, the helper restarts pai-cloud
  (`systemctl try-restart pai-cloud.service`) after the voice, under the
  same update lock (`keys::restart_after`), so the forwarder loads the
  change. The voice restarts once it has rested 1 s
  (`change::KEY_CHANGE_QUIET`, #8710), the reply already written and
  flushed to pai-cloud before the wait starts. pai-cloud restarts a fixed
  5 s (`keys::CLOUD_AFTER_REPLY`) after the voice's restart returns, under
  the same lock, with no rest waited for: a room with sound (a TV, an
  office's faint sound giving a 0-word line every ~40 s) never gives an
  update's 45 s of rest, and pai-cloud must still load the key (option (b)
  on #8741). pai-cloud publishes the reply on its 50 ms online tick while
  connected, so a connected link has it out well before. With the link down
  at the change, the reply held only in pai-cloud's memory is lost at its
  restart: the app says the lamp didn't answer, though the key was kept, and
  `keys.get` then tells the truth. That harms only the person who set their
  own key, so it doesn't block (the own-keys rule); a publish-acked restart
  (#8742's `Changes::acked` as the signal) is the later step. Its journal
  line: "pai-cloud
  restarted to load the person's model key for the agent (its
  LoadCredential= is copied only at its start, #8742)". Never for an
  ElevenLabs or Deepgram key. Restarting pai-cloud drops the app's link
  until it reconnects. Tested in `tests/update_lock.rs`
  (`a_model_key_change_restarts_the_voice_then_lamp_cloud_once_quiet`,
  `lamp_cloud_restarts_5_s_after_the_voice_even_while_the_room_keeps_sounding`).
- **`pai-cloud`** passes the helper's `done` through as it is
  (`settings::ask_keys`), under its 4096-byte read of a reply.
- **Tests:** `src/keys.rs` (`a_model_check_asks_once_for_a_tool_call`) and
  `tests/it/keys.rs`
  (`the_agent_uses_an_own_model_key_only_once_it_made_a_tool_call`). Not yet
  run against a real service.

## The reasoning agents' own model (#10758 part 1, built, under `PAI_OWN_KEYS`)

The app's `agents.model.set`, `agents.model.remove` and `agents.model.get`
(docs/cloud.md, the contract on #10762) reach this helper as its own lines:
`{"for": "agents", "set": <model service>, "key", "base_url"?, "model"?}`,
`{"for": "agents", "remove": true}` and `{"for": "agents", "which": true}`.
An older helper refuses the `for` field (`bad_field`), so an agents key can
never land on the fast brain's.

- **Where:** `/etc/pai/voice/agents/` (`keys::AGENTS_FOLDER`), beside
  `/etc/pai/voice/own/`, never inside it: the voice loads `own/` whole by
  `LoadCredential=`, and never sees this folder. Root's, 0700, the same file
  names, each file 0600, written whole and renamed; the helper's unit makes
  it (`ConfigurationDirectory=pai/voice/agents`); setup sweeps its
  `*.lamp-setup-tmp` files at start, as `own/`'s; the 5 s reset wipes it
  (`reset-plan-product.json`).
- **Check:** as `keys.set`'s for a model service, but a model that makes no
  tool call is refused (`no_tool_calls`) and nothing is kept.
- **Restart:** a set or remove that changed a file restarts pai-cloud
  alone, whose forwarder reads the folder's files as `own_agents_<file>`
  credentials at its start; not the voice. A remove with nothing kept
  restarts nothing. The restart still waits for the quiet moment and
  lamp-update's lock, as a key change's (`keys::settle_restarts_within`);
  not made in time, the journal says the restart owed was not made and
  stays owed, and the next request or pai-cloud's next start takes it.
- **Nothing set** (the default): every chat routes exactly as before.
- **Tests:** `tests/it/keys.rs`
  (`the_agents_own_model_is_kept_apart_and_never_said`,
  `a_model_with_no_tool_calls_is_refused_for_the_agents`).

### One engine's own model (#10758 part 2, built, under `PAI_OWN_KEYS`)

`for` may name one task engine instead of `agents`: `codex`, `claude`,
`openclaw`, `gemini`, `opencode` or `grok` (`pai_msgs::own_model::ENGINES`,
read by the helper and pai-cloud alike through `own_model::level`). The
lines are the agents' (`set`, `remove`, `which`), answered by the same code
in its own folder.

- **Where:** `/etc/pai/voice/agents/<engine>/` (`Store::level`), inside the
  agents' folder, never in the voice's `own/`. Root's, 0700 (made by the
  helper as it keeps the first key), the same file names, each file 0600,
  written whole and renamed; setup sweeps its `*.lamp-setup-tmp` files at
  start; the 5 s reset wipes it with `/etc/pai/voice/agents`.
- **Installed only:** a set for an engine whose install record
  `/var/lib/lampos-update/<engine>-install.json` does not say
  `"install": "installed"` is refused `engine_not_installed` before its key
  is checked; nothing is kept or restarted. Only read: the helper never
  writes lamp-update's records. Remove is always taken.
  On this build only codex, claude and openclaw have an install record;
  gemini, opencode and grok have none yet, so their rows say
  `installed: false` and a set is refused until an installer writes one.
- **Restart:** as the agents' model's: pai-cloud alone, only when a file
  changed. Its forwarder reads the folder as `own_engine_<engine>_<file>`
  credentials and routes a chat on that engine's token
  (`engine-token-<engine>`, docs/cloud.md) to it, else to the agents' model,
  else the fast brain's, else the relay.
- **`agents.model.get`:** an `engines` list, one row per engine, with
  `installed` from the same record and its own model when kept, else the
  agents' route as `mode: shared`. Never a key.
- **Nothing set** (the default): every chat, on every token, routes exactly
  as before.
- **Tests:** `tests/it/keys.rs`
  (`an_engines_own_model_is_kept_in_its_folder_and_never_said`,
  `an_engine_not_installed_is_refused_before_its_key_is_checked`,
  `the_agents_models_list_each_engine_installed_and_its_model`);
  pai-cloud's `hermes_llm/tests.rs`
  (`an_engines_token_takes_its_own_model_else_the_agents_then_the_fast_brains`,
  `each_engines_token_is_made_private_distinct_and_kept`,
  `with_no_agents_model_every_chat_routes_as_before`).

## Phonon on the lamp (#8754, built, off until a person chooses it)

A voice with no key: `{"service":"phonon","voice_id":"<name>"}` keeps only
the voice's name, as `phonon.voice` in this folder. It is offered and
taken only while the lamp speaks English and only where
`pai-phonon.service` is installed (`/etc/systemd/system`,
`/usr/lib/systemd/system` or `/lib/systemd/system`); without the unit,
`keys.get` has no Phonon offer and `keys.set` is refused with code
`not_on_this_lamp`, nothing removed. Choosing it removes a person's own
ElevenLabs, Gemini, Gradium or HeyGen voice (key, voice and check), and
keeping any of those removes it and restarts `pai-phonon.service` so it stops: one own
voice at a time. Choosing it removes the other voices first and writes its
choice last, so a removal that fails leaves the old voice, never both. `in_use.voice` is `"phonon"` while it is chosen and
speaks, with `agent_why` `tts_only` when no model key is kept. While it is chosen, the answers and every other line the lamp
says itself (the say service's lines and the cached fixed lines, rendered
by the speech cache in the voice's main process) are said by
`pai-phonon`, kept under `phonon:<voice>`; a say line plays as Phonon
makes it, its first sound within 1.5 s, never made whole first. A line it can't say is
the lamp's own voice: a reply's piece when `pai-phonon` is busy or slow
past what the sentences ahead of it should take, or the piece has a letter of another script,
a say line in another script or asked while `pai-phonon` is busy with
another sentence, and, for 10 minutes after Phonon answers and then fails
two say lines in a row, every say line not already kept in its voice. Its `offers[]` entry has `"runs": "lamp"`, its
`voices`, and `"agent": false`. Choosing or removing it restarts
`pai-phonon.service` before the voice, in the same quiet moment and under
the same update lock (`keys::restart_after`, `Done::restart_phonon`):
pai-phonon starts only while the choice exists, so a removed choice stops
it. A lamp without the unit says so in the journal and the voice still
restarts. Never restarts pai-cloud. Tested in `tests/update_lock.rs`
(`a_phonon_choice_restarts_lamp_phonon_then_the_voice_once_quiet`). The
model, the service and the fallback are in [phonon.md](phonon.md).

## Updates

Read one version ahead (#1680): `serve.json`'s `own_keys` field (the
folder, default `/etc/pai/voice/own`) is dropped and named by an older
setup. A build rolled back to before #2094 has no reader for `PAI_OWN_KEYS`
or the `own_*` credentials and uses the relay; the drop-in's
`LoadCredential=` is systemd's alone and changes nothing it reads. An older
`pai-selftest`, though, says a credential's folder "is not a file".

## What the app's repo must do (not built here)

- Send the three setup fields when the person gives them, and show
  `own_keys`' answers from the setup status.
- A keys screen with `keys.set`, `keys.remove` and `keys.get`, showing the
  `starting` ack at once and the answer after, word for word, including
  where the person's data goes.
- Never store or log a key; the backend passes it through to the lamp and
  never stores or logs it.

## Tests

`cargo test -p pai-setup` (`tests/it/keys.rs`, `tests/it/serve.rs`,
`tests/it/reset.rs`, `src/keys.rs`), `-p pai-voice` (`second_config`,
`second_provider::worker`), `-p pai-cloud` (`settings`, `online`) and
`-p pai-selftest`: a key absent, present and removed (relay, own, relay);
a refused or unreachable key not kept; a key that worked but couldn't be
written said as `not_kept`, the old one gone and the voice restarted;
`voice-keys` still reporting after a key is removed; the check one request, the key in
its header alone, no redirect followed; only `pai-cloud`'s cgroup, at the system's place for it, asks; a
planted `sk-…` key in no reply, error, status or journal line; the reset
wiping the folder; a later 401 answered through the relay with the warning;
the switch off changing nothing. Not yet run on a lamp: systemd 252's
folder credential names (`own_<file>`), the cgroup check under the real
socket, and the checks against DeepSeek's and Deepgram's own services.
