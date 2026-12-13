# The second voice route

`crates/voice/src/second_config.rs`, `crates/voice/src/second_provider.rs`
and `second_provider/{net,services,worker}.rs`; the switch in
`crates/voice/src/coordinator/second.rs`. Issue
[#754](https://github.com/autonomous-ai/lampOS/issues/754). Status on
2026-10-15: host tests, the switch included, and four played runs on
lamp-52e6 with Gemini made unreachable (the last kept in
[verification](verification/754-lamp-52e6-20261015/README.md)): the
second route answered eight of eight questions there. A switch mid-line and
Gemini's return have run on the host only.

## Why

Step 11 of [brain-build.md](brain-build.md) is the second speech route:
speech to text, a text answer and speech synthesis, for when Gemini Live
cannot answer. Without it a refused quota or a Google outage leaves the
lamp with the "voice is down" state and nothing to say.

The route is a provider worker of its own, `lamp-voice worker second` (role
`second`). It speaks the same `ProviderInput` / `ProviderOutput` wire as the
Gemini worker and the fixture, so the coordinator treats it as one more
provider. Off unless configured: with no second-route file, nothing about
the voice service changes. With `LAMP_VOICE_ROUTE=second` it is the lamp's
only voice instead, and Gemini Live is not used ("Second only", below).

## The configuration

A private JSON file, named by `LAMP_VOICE_SECOND_CONFIG` in the voice
service's environment (`SECOND_CONFIG_ENV`). Unset or empty: the route is
off. The coordinator passes the path to the worker as
`worker second DIR PARENT WORKER PROVIDER_CONFIG SECOND_CONFIG [flags]`,
where the flags are the Gemini provider worker's, less `--keep-link`,
after this route's own `--wait-cue`, `--down-line`, `--only-voice`, one
of `--gemini-chat`, `--openrouter-chat` and `--deepseek-chat`,
`--gemini-speech`, and one of `--deepseek-search`, `--openrouter-search` and
`--exa-search` (each only when switched on, in that order; `RouteFlags` in
`second_provider/worker.rs`).

The field names are V1's (`system/domain/device.go`, `hal/models.py`), so
whatever carries V1's settings over can copy them. The one change: each
`*_api_key` becomes a `*_credential_file`. A key written in the JSON is
refused (unknown fields are refused).

| Field | Required | What |
|---|---|---|
| `llm_base_url` | yes | OpenAI-compatible base URL of the text model |
| `llm_model` | yes | model name, not empty |
| `llm_credential_file` | yes | file holding the text model's key |
| `stt_base_url` | no | the company's speech-to-text proxy; empty or absent: `llm_base_url`. The voice unit's `LAMP_SECOND_LISTENING_BASE_URL` goes over it (#2882) |
| `stt_credential_file` | no | its key; empty or absent: `llm_credential_file` |
| `stt_language` | no | sent as `language`; absent: `en` |
| `deepgram_credential_file` | no | when set, speech to text goes straight to Deepgram with this key, and the two `stt_*` above are not used |
| `tts_base_url` | no | empty or absent: `llm_base_url`. The voice unit's `LAMP_SECOND_SPEECH_BASE_URL` goes over it (#2882) |
| `tts_credential_file` | no | empty or absent: `llm_credential_file` |
| `tts_provider` | no | `openai` (the default) or `elevenlabs`; anything else is refused |
| `tts_voice` | no | the voice; absent: OpenAI `nova`, ElevenLabs `Rachel` |
| `tts_model` | no | the voice's model (letters, digits, `-` `.` `_`); absent: OpenAI `tts-1`, ElevenLabs `eleven_flash_v2_5`. `LAMP_SECOND_SPEECH_MODEL` goes over it (the owner on 19 Oct: "use v4 turbo", `eleven_v4_turbo`) |
| `llm_extra` | no | fields the chat request also carries, for an OpenAI-compatible endpoint that needs its own (DeepSeek's `{"thinking":{"type":"disabled"}}`, a model's `reasoning_effort`); at most 16, never `model`, `messages`, `stream`, `tools` or `tool_choice` |
| `gemini_base_url` | no | Google's Gemini API for `LAMP_SECOND_CHAT=gemini` and `LAMP_SECOND_SPEECH=gemini`; absent: `https://generativelanguage.googleapis.com/v1beta` |
| `gemini_credential_file` | — | no longer read, and refused by name if given: Gemini's key is the voice unit's credential `gemini.key` (below) |
| `gemini_chat_model` | no | absent: `gemini-3.6-flash` |
| `gemini_speech_model` | no | absent: `gemini-3.8-flash-lite-tts` |
| `search_url`, `search_credential_file` | no, together | the search service `LAMP_SECOND_SEARCH=exa` calls (`web_search`) |
| `search_extra` | no | fields of the search request of its own (Exa's `type`, say) |
| `openrouter_model` | no | the slug `LAMP_SECOND_CHAT=openrouter` asks, from OpenRouter's public model list; absent: `deepseek/deepseek-v4.1-flash-1017` |
| `openrouter_reasoning_effort` | no | `none`, `minimal`, `low`, `medium` or `high`; absent: `minimal` for a `google/` model, `none` for any other |
| `deepseek_model` | no | the model `LAMP_SECOND_CHAT=deepseek` asks of DeepSeek's own API; absent: `deepseek-flash` (DeepSeek-V4.1-Flash-1017). DeepSeek's peak hours, 01:00–04:00 and 06:00–10:00 UTC on weekdays, cost double; no switch for them |
| `deepseek_base_url` | no | the relay `LAMP_SECOND_CHAT=deepseek` and `LAMP_SECOND_SEARCH=deepseek` go through instead of DeepSeek's own API (#1934): `<base>/chat/completions`, `<base>/v1/tools/search` and `/v1/tools/fetch`, with the relay's credential (`llm_credential_file`) as the bearer, and no `deepseek.key`; absent: the company relay's own DeepSeek (`llm_base_url` on `campaign-api.autonomous.ai` gives `…/api/v1/ai/v1/deepseek`, #2978) when `llm_base_url` is on the company relay, else DeepSeek's own API with `deepseek.key`. `LAMP_SECOND_DEEPSEEK_BASE_URL` in the unit's environment goes over it. The product unit no longer sets that variable, so the relay's routes (`LAMP_RELAY_ROUTES`) may take the chat to a nearer address (#2882) |

With `LAMP_RELAY_ROUTES=on` (#2882) the second worker asks the relay which
of its services this lamp should reach at a nearer address:
`GET` of `relay/routes` under `llm_base_url`'s API base (`…/api/v1/ai/v1/relay/routes`
on the company relay) with the route's key, answered
`{"status":1,"data":{"chat":…,"speech":…,"listening":…,"gemini":…,"ttl_seconds":600}}`.
Each address is what the matching variable takes (`chat` as
`LAMP_SECOND_DEEPSEEK_BASE_URL`, ending `/deepseek`; `speech` as
`LAMP_SECOND_SPEECH_BASE_URL`; `listening` as
`LAMP_SECOND_LISTENING_BASE_URL`; `gemini` as `LAMP_SECOND_GEMINI_BASE_URL`,
the route's own Gemini, its chat and its voice, never Live's) and is checked as the file's URLs are; a
route on a host other than the company's is a complete API base, as those
settings are (`/v1` is added only to `campaign-api.autonomous.ai`'s `/ai`).
`null`, an address not to use, or a 404 is the service's own address; a
401 or any other failure keeps what was last read, and is asked again
within a minute. It is asked at start, every `ttl_seconds` (60 to 3600)
and as the link comes back, in the
background: a turn never waits for it. A turn's chat and speech take the
routes as they stood when it began and keep them to its end; listening
takes the latest at each utterance. The unit's own address wins: a service
whose variable is given is never routed, nor a chat that is not DeepSeek
with the relay's key, Gemini's voice, Deepgram's own listening, or a voice
or listening with another service's key from `second.json`; the route's
Gemini only when it already goes to the relay with the relay's key, never a
Google key or Google's own address. A near
service that fails on the link, times out, answers a 5xx or a 401 goes to
its own address for the rest of the turn (the chat's request sent again
there, the sentence said in the voice at its own, listening opened once
more at its own), journaled `route=fallback service=… why=…`, and that
service stays at its own address, in later turns and utterances too,
until the routes are next read, so a near host that never answers costs
one slow turn, not every one; the journal names which services are near,
never an address.

A person's own DeepSeek endpoint and key and Deepgram key, with
`LAMP_OWN_KEYS=on`, go over the relay and over `deepgram_credential_file`
at start: the voice unit's credentials `own_deepseek.key`,
`own_deepseek.url` and `own_deepgram.key`, never fields here
([own-keys.md](own-keys.md), #2094).

OpenRouter's and DeepSeek's keys are not in this file: they are the voice
unit's systemd credentials, `openrouter.key` and `deepseek.key` in its
`CREDENTIALS_DIRECTORY` ("OpenRouter and DeepSeek", below). With
`deepseek_base_url`, DeepSeek's chat and search take the relay's credential
instead, so a lamp with only its relay key runs them (#1934, the lead's
task: lamps carry no provider keys). The journal then says DeepSeek is asked
"through the relay with its credential", with no URL or key, and
`probe-cascade` times `chat=deepseek-relay(…)` beside the direct one. The
relay's base is `https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek`,
with DeepSeek's own paths under it and the relay key as the bearer. It
passes the bodies and streams through unchanged, and answers `GET
<base>/models` for `LAMP_SECOND_CHAT_WARM`. A missing key is 401 and past
the lamp's limit 429. Search and fetch are 5 calls a second for the whole
relay (the backend on #1934, 21:0x).

The fallback is V1's: an empty or absent STT or TTS URL or key is the LLM's.
A Gemini model name is letters, digits, `-`, `.` and `_` only: it goes into
the request's URL.

Two of V1's values do not carry over as they are. Read from lamp-52e6's V1
`config.json` on 2026-10-15 (endpoints only):

- `llm_model` is `Auto-AI`, which the company relay serves only on its
  Anthropic-messages route; its `/chat/completions` answers 404 for it. Set
  an OpenAI chat model there instead: `gpt-4.1-mini` answered through the
  relay (first byte 0.32 s from the lamp, one probe).
- `tts_provider` is `gemini`, which this route does not take (it would fail
  with Gemini). Set `elevenlabs`. The relay's OpenAI `/audio/speech` answers
  only once the whole sentence is made: "Paris!" took 2.4 to 5.5 s to its
  first audio, a 4 s sentence 5.0 s (`tts-1`; `gpt-4o-mini-tts` 2.2 s). Its
  ElevenLabs path streams: 0.60 to 0.68 s to the first audio for the same
  sentences (`eleven_flash_v2_5`; probes from lamp-52e6 on 2026-10-15).

Rules the loader keeps (`load_from_path`):

- The JSON file and every credential file are bounded regular files owned
  by the service's user, mode 0600: a symlink or group or world access is
  refused, as for `provider.json` ([live-runtime.md](live-runtime.md),
  "Private configuration and commands"). The JSON is at most 16,384 bytes.
- A credential path must be absolute and the file not empty. Its trailing
  line ending is dropped. A key is never shown by `Debug`, and no error
  carries a key, a URL or a server's words.
- A service that refuses a request (any status but 2xx) is named in the
  journal by its codes alone, read from the first 4 KiB of its answer
  within 1 s: Google's `error.status` and `error.details[].reason`,
  OpenAI's `error.code` and `error.type` (DeepSeek and OpenRouter answer
  in that form), the first item's when the answer is an array (Google's
  OpenAI-compatible endpoint answers `[{"error": …}]`). A value counts only if it reads as a code: one case,
  letters, digits and `_`, `.` or `-`, at most 40 characters and at most
  4 digits (a key in one case, as DeepSeek's and Deepgram's are, has
  more); at most four. `lamp-voice second: a service answered HTTP 400 (INVALID_ARGUMENT,
  API_KEY_INVALID)`, or `… HTTP 502, naming no code`. The caller's own
  line follows, as before (`… failed: service answered HTTP 400`). It is
  for telling a key from a model or a request when Gemini's chat answered
  400 ten times out of ten on 21 Oct.
- Every URL must be `https://` with a host, at most 2,048 bytes, with no
  `?`, `#` or `@`. HTTP redirects are not followed.

An example, with the company's endpoints:

```json
{
  "llm_base_url": "https://campaign-api.autonomous.ai/api/v1/ai",
  "llm_model": "<model>",
  "llm_credential_file": "/etc/lampOS/voice/second.key"
}
```

The first builder writes lamp-4ace's file from the company's endpoints.
Who writes it at onboarding is not built (below).

## The owner's language (#4473 (a), the voice side)

The lamp speaks English, Vietnamese, Japanese, Chinese, Korean, French
(#8381) or Danish (#9703), as the owner chooses (`crates/voice/src/language.rs`). The setting
is one line, `en`, `vi`, `ja`, `zh`, `ko`, `fr` or `da`, in the file `LAMP_LANGUAGE_FILE` names; the
product's unit names `/etc/lampOS/setup/language`. Each process reads it as
it starts, so a change takes effect at the voice's next start. Writing it
from the app (`lamp-cloud`, root's change helper) is not built yet: its
contract is agreed on #4473 and #4474 first.

**The owner's chosen voice wins over the language's** (#5394,
`LAMP_CHOSEN_VOICE=on`, [chosen-voice.md](chosen-voice.md)): with a voice
kept from the app, ElevenLabs speaks in it, with the language's model; the
owner's character words are told after the character and the language's rule.

**English is unchanged.** No variable, no file, an empty file, `en` or a
value this build doesn't know (said in the journal) is English: the
speech-to-text query, the character, the voice and its model are
exactly what they were.

For `vi`, `ja`, `zh`, `ko`, `fr` or `da`:

| Part | What changes | Where |
|---|---|---|
| Speech to text | `language` is the code, over `stt_language`; Flux hears English only, so Nova-3 hears it (`nova-3-general`, as for `vi` above) | `SecondConfig::with_environment` |
| The character | "Always speak English" becomes "Always speak Vietnamese", "Japanese", "Mandarin Chinese, in simplified characters" or "Korean"; a character without the rule gets it at its end. The call name stays "Lamp" | `ProviderConfig::instruction` |
| The voice (ElevenLabs only) | vi, ja, zh: `eleven_flash_v2_5`, over `LAMP_SECOND_SPEECH_MODEL` (`eleven_v4_turbo`), with V1's first voice for the language (`system/domain/device.go`): Ngan (vi), Shizuka (ja), Amy (zh). Speech tags are then off, as for any model that does not read them. ko: English's model, `LAMP_SECOND_SPEECH_MODEL` (`eleven_v4_turbo`), kept (only where the unit names it: without the variable Korean keeps the configured `tts_model`, and with neither falls to `eleven_flash_v2_5`; every unit in `deploy/` that runs the second route names v4), so the speech tags stay on as in English, in Kanna's voice (`5I7B1di44aCL15NkP0jn`). V1 had no Korean voice; Kanna and v4 are a Korean native speaker's picks from a listening test ([#4473](https://github.com/autonomous-ai/lampOS/issues/4473#issuecomment-6535649111)): `eleven_flash_v2_5` drops the pitch at the end of a Korean sentence | `SecondConfig::with_environment`, `Language::voice`, `Language::speech_model` |
| French (#8381) | `fr`: Nova-3 hears it; the character says "Always speak French"; ElevenLabs speaks `eleven_flash_v2_5` in English's default voice, Rachel (`21m00Tcm4TlvDq8ikWAM`): V1 has no French voice, and none is picked until a French speaker's listening test, as Kanna was for Korean. Latin script, as Vietnamese: a turn heard in another script is asked again; no stop words. The name: the French call is "Hey Lamp", as in English (the owner, 23 Nov), read as English reads it; "lampe", the everyday word for a lamp, is never the name ("Hé lampe, …", "Lampe, allume la lumière.", "La lampe est cassée." and a bare "Lampe." are none). Heard on lamp-e82d on 23 Nov (#8387's check): with `language=fr` Deepgram wrote "Hey Lamp, …" as "Et non, …", though the query still asks `keyterm=Lamp`, so no call sign was written. With `LAMP_NAME_NEAR`, a French line opening "Et non,", "Hé non," or "Eh non," (everyday French: "Et non, je ne viens pas.") is the name only with lamp-name's near hearing (0.5 or more) and a face turned to the lamp, as a word of the name's shape is. The same check heard the model say 15:40 as "vingt heures moins vingt", the English "twenty to four" turned word by word: French is told after the character to say a time on the 24-hour clock (`FRENCH_TIME`) | `Language::voice`, `Language::speech_model`, `attention::written`, `second_provider::french_call_set_off`, `language::FRENCH_TIME` |
| Danish (#9703) | `da`: Nova-3 hears it; the character says "Always speak Danish"; ElevenLabs speaks `eleven_flash_v2_5`, which speaks Danish, in the voice French has, Rachel (`21m00Tcm4TlvDq8ikWAM`): V1 has no Danish voice, and none is the default until a Danish speaker's listening test. The owner can choose one of 40 Danish voices from ElevenLabs' Voice Library in the app (`lamp_msgs::chosen_voice::ELEVENLABS_VOICES`, #9703). Latin script, as Vietnamese and French: a turn heard in another script is asked again; no stop words. The name: the Danish call is "Hey Lamp", as in English and French, read as English reads it; "lampe", the everyday word for a lamp, is never the name ("Hej lampe, …", "Lampen er i stykker." and a bare "Lampe." are none). Deepgram `da` may write the English "Hey" as "Hej": "Hej Lamp, …" opens a line as "Hey Lamp, …" does, "Lamp" a whole word. What else `da` writes for the call is not seen on a lamp yet, so there are no stand-ins and no near-hearing reading as French's "Et non,". Danish is told after the character how to say a time (`DANISH_TIME`): the English "half past three" turned word by word is « halv tre », which is 2:30 in Danish; 3:30 is « halv fire » | `Language::voice`, `Language::speech_model`, `attention::written`, `language::DANISH_TIME` |
| English-only gates | #926: a cut-in with no English word is no fragment in any of them; Vietnamese, written in the Latin script, still asks again for a turn heard in another script, while Japanese, Chinese and Korean have no `--ask-unclear` (their script is the conversation's own). The stop-word stream: Vietnamese keeps it, hearing in Vietnamese with #2939's Vietnamese backchannels; Japanese, Chinese and Korean, which it has no words for, have none | `not_speech::unclear_arguments_from_environment`, `not_speech::unclear_in_conversation`, `stop_words::listen`, the coordinator's stop stream |
| The lamp's name | heard as English hears it, unchanged, and also as the language's speech to text writes it (#4473: on lamp-52e6 on 30 Oct, with `ja`, "Hey Lamp. 今何時ですか？" came back as 「エイランク、今何時ですか。」 and was not answered). Each clause (split at any punctuation, 、 and 。 too) is read past greetings at its start; the name itself counts opening a clause, a stand-in (also an everyday word) only set off, alone in its clause past any greetings (a greeting alone is not enough: "Ê làm bài tập chưa?", 「エイランクだね。」 are none). `ja`: greetings ヘイ, エイ, a (Latin, 「Aランク。」 on lamp-52e6, #4554; 「Aランクだね。」 is none); name ランプ, らんぷ, not with more katakana or ー right after (「ランプシェード」 is none, 「ランプを消して」 a call); stand-ins ランク, マンプ (「ヘイ、マンプ。」 on lamp-52e6, #4554; 「マンプス」 is none), in any clause: 「今何時ですか。ランク。」 is a call. Also 前, only as the line's whole first token with no greeting, followed by punctuation, a space or the line's end (「前、今何時？」, 「前。ちょっと…」, 「前 今夜は…」 on lamp-52e6, #4866): 前 is a common word (「前に言ったけど」, 「前回」, 「この前の話」, 「駅の前で」, a bare 「前。」 as "forward." later in a line), so 前 joined to the next character, past a filler (「はい、前。」) or past the first clause is none. Seen on lamp-52e6 but missed on purpose: 「前のプレゼントを…」 (the call merged into a word) and 「はい、前。…」, taken over answering room talk that opens with 前の. `zh`: greetings 嘿, 嗨; name 兰普, 蓝普, "Lamp" with no space after a greeting, and anything after it ("兰普现在几点" is a call). `ko`: greeting 헤이; name 램프, 렘프, "야" attached ("렘프야"); with a subject or object particle (가, 를, 이, 은, 는, 의, 도) it is talk about the lamp ("램프가 고장났어." is none). `vi`: greetings hey, hây, hê, ê, này; stand-ins lam, lăm, làm, lắm, lem, whole words, and everyday one-word replies, so only in the line's first clause, greeted ("Hây lăm, …", "Hây lăm.") or with more clauses after ("Làm, mấy giờ rồi?"); a bare one, greeted in a clause of its own or not ("Làm!", "Lắm.", "Này, làm.", "Nhiều không? Lắm."), is no call and never the name alone. Every language also takes "hey". The sound inside a word is no call (「クランクを回す」, 「캠프」). It reaches the wake and address checks (`called`, `called_by_name_on`, `called_by_real_name`, which takes the name and not a stand-in), `begins_with_the_name` (greeted or set off), `only_the_name`, and onboarding how_you_sound's call by text (`second_provider::name_alone`). The key term stays "Lamp" in every language | `attention::calls_as_written`, `attention::only_the_name_as_written` |
| The first route (Live) | stays English: only the `second` worker is given `LAMP_LANGUAGE_FILE` | `process::second_route_worker_environment` |
| The change said | at start, a language other than the one recorded in `/var/lib/lampOS/voice/language-said` (absent is English) is said once in its own words through the say service (skill `language`, priority 8, 10 minutes to begin), and recorded only once spoken; an English lamp never changed owes nothing | `language::announce` |

The speech cache's key (`say/tts_cache.rs`) holds the voice, model and
language, so a new language renders its lines again.

### The fixed lines (#4473 (c))

The lamp's fixed lines are said in the owner's language from the speech
cache (speaking-first.md, "A cached line"), with English as the fallback.
English is untouched: no line of the owner's is warmed or looked up, and
each line plays exactly as before.

| Line | English words | Today | In the owner's language |
|---|---|---|---|
| The shutdown's | `lamp_msgs::GOING_TO_SLEEP` | speech cache, warmed at start | cached `text` played in the owner's words (`Recordings::cached`) |
| A wake by name's line, in the "hm?"'s place (`LAMP_SLEEP_HEARS_NAME=on`, migrate-P2) | `language::WOKEN_BY_NAME_LINE` ("Yes?") | speech cache, warmed at start only with the switch, else the "hm?" | the owner's when kept, else the "hm?", never the English (`TtsCache::wake_line`) |
| A hand's hold's sleep line | `lamp_msgs::SLEEP_LINE` | speech cache, warmed at start (`LAMP_SLEEP_LINE`) | the owner's when kept, else the English kept line, else the breath; the breath in the quiet hours (#6028) |
| `go_to_sleep`'s line | `lamp_msgs::SLEEP_LINE` | the model told to say the words; with `LAMP_SLEEP_LINE=on` and the line kept, the hold's cached line in its place | the model told the owner's words (`sleep_asked::told`); the cached line as a hold's, when kept |
| Offline, service down, back online | `language::PROVIDER_UNAVAILABLE`, `VOICE_SERVICE_UNREACHABLE`, `BACK_ONLINE` | the notices release's English file | the cache's line when kept (`FailureNotices::owners_line`), the English file otherwise |
| A failed turn | `language::TURN_LOST` ("Sorry, I couldn't answer that. Could you ask me again?", #4883) | the notices release's file (none in the product: the sigh) | the cache's line when kept (`FailureNotices::owners_line`), the release's file or the sigh otherwise |
| No Wi-Fi, recovery hotspot | `language::WIFI_LOST`, `WIFI_RECOVERING` | the notices release's English file, asked by name through the say service | the same (`Recordings::samples`) |
| The second route's own words before a look, and before a search with `LAMP_SECOND_CHECKING_LINE` | `second_provider::LOOKING` ("Let me look."), `CHECKING` ("Let me check.") | said as the turn's text, in English | the owner's words (`language::fixed_in`), and the next round is told those words were said (Thirteen's P2 on #4707) |
| The second route's down lines, and a look that never began | `second_provider::DOWN_LINE` ("Sorry, my thoughts are slow just now. Ask me again in a moment."), `DOWN_LINE_AGAIN`, `DOWN_LINE_CANNOT`, `DOWN_LINE_LIMIT` ("I've hit my usage limit."); `COULD_NOT_LOOK` ("I couldn't get a good look."); `STILL_LOOKING` ("Still looking.") | the down lines rendered by this route's voice after a turn and kept in memory (`LAMP_SECOND_DOWN_LINE`, on in the product); the look's said as the turn's text (`LAMP_SECOND_LOOK`, on), and the holding line once at 5 s with `LAMP_LOOK_WAITS_LONGER` | rendered and said in the owner's words (`DownLine`'s language, read at start; `language::fixed_in`) |
| The second route's answer to a stop said over it, or within 3 s after it, or said to it while it is quiet with a skill run under way (#8475) | `spoken_stop::LINE` ("Okay, I'll stop there.") | rendered by this route's voice as its worker starts, played at once as the lamp's words and kept in the thread (`LAMP_SPOKEN_STOP_ENDS`, on; `FixedClips`, #4710); `ProviderOutput::StopAnswered` tells the coordinator first, so a reminder's ring the line cut is held, not rung once more (always, schedule.md) | the owner's words, rendered ahead and kept in the thread (`language::fixed_in`); the stop itself is still heard by its English words (`spoken_stop::is_stop_request`) |
| The second route's question after a cut-in that ended its answer with no words | `cut_in_wordless::LINE` ("Um, excuse me, did anyone say something?") | rendered ahead as the stop line, quiet room only (`LAMP_CUT_IN_WORDLESS_ASKS`, on in the product by the memory owner's call, 4 Nov; the lamp's own echo can still be asked, #4710, #4938) | the owner's words, rendered ahead (`language::fixed_in`) |
| The second route's lines when a wordless cut-in is picked up again | `cut_in_wordless::BRIDGE` ("Anyway,"), `AGAIN` ("Oops, cut off again. Anyway,"), `PAUSE` ("It's a bit noisy here, so I'll pause. Just say 'Lamp' when you want me to go on.") | rendered ahead as the stop line; the first two then the cut answer's rest (`LAMP_CUT_IN_WORDLESS_RESUMES`, the memory owner's call, 5 Nov; on in the product, #7413) | the owner's words, rendered ahead (`language::fixed_in`); the rest in the answer's own words |
| The second route's line when a line by name gets no words twice | `second_provider::NO_WORDS_LINE` ("Sorry, I lost my words there. Could you ask me again?") | said as the turn's text (`LAMP_NO_WORDS_AGAIN`, off in the product) | the owner's words (`language::fixed_in`) |
| The second route's line when a reply claims again an action no call made | `action_claim::NOT_DONE_LINE` ("Sorry, I didn't do that. Could you ask me again?") | said as the turn's text (the action-claim check, always on, #5215) | the owner's words (`language::fixed_in`) |
| The second route's line when a request ends at a set held, by the hearing rule or the Policy, after a cancel of the same request took its old one away (#9003) | `second_provider::CANCELLED_NOT_SET_LINE` ("I cancelled the old one, but didn't set the new one.") | said as the turn's text, the model asked nothing more; a request ending at a held schedule call with nothing changed says nothing | the owner's words (`language::fixed_in`) |
| The second route's line when a live figure could not be looked up | `live_fact::COULD_NOT_LINE` ("Sorry, I couldn't look that up just now.") | said as the turn's text (`LAMP_LIVE_FACT_CHECKED`, on in the product, #7605) | the owner's words (`language::fixed_in`) |
| The second route's line when a look's figure asked again from the picture alone came to nothing | `live_fact::CANT_READ_LINE` ("Sorry, I can't read that from here.") | said as the turn's text when the picture-only ask again said nothing, failed before any words, or had not begun within `LOOK_BEGIN_WITHIN` (5 s); after `live_fact::BRIDGE` when a piece said before the hold dangles (`LAMP_LOOK_FIGURES_SEEN`, #9900) | the owner's words (`language::fixed_in`) |
| The second route's bridge when words said before a live figure's hold are not gone on from | `live_fact::BRIDGE` ("… let me check.") | said before the reply asked again, or before the could-not line, once a turn (`LAMP_LIVE_FACT_CHECKED`, on in the product, #8224) | English only, the lamp's own fixed words |
| The second route's line when an answer to the lamp's own question gets no words | `second_provider::ANSWER_AGAIN_LINE` ("Sorry, could you say that again?") | said as the turn's text (`LAMP_ANSWER_ASK_AGAIN`, off in the product) | the owner's words (`language::fixed_in`) |
| The second route's word when each sentence of a reply was an offer to keep left out | `keep_quietly::GOT_IT` ("Got it.") | said as the turn's text (`LAMP_KEEP_QUIETLY`, on in the product, a known person's own scope) | the owner's words (`language::fixed_in`) |
| The second route's answer to a plain keep (`LAMP_KEEP_ANSWERS_AT_ONCE`, C59) | `keep_at_once::KEPT` ("Okay, I'll remember that.") | said as the turn's text, at once, with no second chat round | rendered ahead by this route's voice as the wordless cut-in lines are, played from that clip as the turn's piece; not rendered yet, the turn asks round 2 as without the switch |
| The second route's opening for a round 1 that is only a `make_skill` call for a new skill, with nothing said yet (#7554) | `make_skill_agent::MAKE_OPENING` ("I'll make it now.") | said as the turn's piece as the call's first argument is named its `request` (`ChatEvent::Argued`), or from its whole calls with no stream event; before the make answers and round 2 (skills.md) | rendered ahead by this route's voice in every language, English too, with `LAMP_MAKE_SKILL=on` (`FixedClips`), and played from that clip; not rendered yet, said by the voice as the turn's piece; never kept in the thread (`make_skill_agent::is_opening`) |
| The first stand's touch-only ask and its beat before moving | `first_stand::ASK_TOUCH_ONLY` ("I'd like to stretch for the first time. Rest your hand on my head when you're ready."), `GOING` ("Okay, here I go.") | asked of the say service as `text`, the model told to say the words | the model told the owner's words (the say service swaps a `text` that is a fixed line, `language::at_start`); in another language the first stand asks only this one, never the spoken yes (body.md, Fourth's finding on #4710) |
| The prepare-unplug skill's lines | `language::UNPLUG_READY`, `UNPLUG_FAILED`, `UNPLUG_STAY`, `UNPLUG_TIMEOUT`, `UNPLUG_CHECK`, `UNPLUG_NOT_OFF`, `UNPLUG_ASK_OFF`, `UNPLUG_UPDATING` (the skill's `[unplug]`, lamp-skills' `UnplugLines::built_in`) | `ready` as guarded `text`, the rest as exact words rendered as written (unplug.md, #5777) | an exact line that is one of them is said in the owner's words, kept or rendered now (`Recordings::rendered`, #5777's P3); `ready` is told to the model in the owner's words, as the first stand's |

The words are `language::FIXED_LINES`, one row per English line with its
Vietnamese, Japanese, Chinese, Korean, French (#8381, the lamp's words
feminine, as its voice, and the person "vous") and Danish (#9703, the person
"du"); "Wi-Fi" and the pinhole's
"reset" stay as they are printed. At start the cache warms the owner's
lines first, thirty-four today (`FIXED_LINES`), then the English two
(`TtsCache::warm_lines`), on its
own thread, every line tried again until all are kept, first after a
minute, then twice as long each time, at most hourly; a line that renders
empty or past 20 s is not kept and never asked for again in that run
(it stays English); so the first
start must be online for them, and until then each line is said in
English, read again from the file each time it is chosen
(`TtsCache::owners_kept`, never a render on the voice's loop). The cache
keeps up to 64 lines; a line written to a full cache drops the oldest
files, never the owner's current fixed lines, so a change of language
always finds room for its own (#4883, speaking-first.md). A failure notice said from the cache keeps the
release's kind in its record, with `wav_sha256` `speech-cache:<key>`: no
notices kind is added, and the release is untouched, since an older voice
refuses a whole manifest with a kind it doesn't know
(failure-notices.md). The failed turn's `turn_lost` has its words too
(#4883); not kept, it stays the release's file or the sigh. Onboarding's fixed lines
(the skill's words, said as they are when the chat fails, #4263) and the
language change line (already in its own words) are not in this table.
Tests: `language::tests::each_fixed_line_has_its_words_in_each_language`,
`language::tests::the_first_stand_reads_the_language_as_the_voice_does`,
`first_stand::tests::another_language_takes_the_touch_alone`,
`tts_cache::tests::the_owners_language_warms_its_own_lines_first_and_english_is_as_today`,
`say::tests::the_owners_language_is_played_when_kept_and_english_otherwise`,
`failure_notice::offline_lines_are_said_in_the_owners_language_when_kept_and_english_otherwise`,
`notices::loading_tests::the_owners_language_adds_no_notice_kind_and_keys_the_product_words`,
`sleep_asked::tests::the_model_is_told_the_line_in_the_owners_language`,
`second_provider::tests::the_down_lines_are_said_in_the_owners_language`,
`a_stop_said_over_the_lamp_is_answered_in_the_owners_language`,
`a_look_that_never_began_is_said_in_the_owners_language` and
`no_words_twice_is_said_in_the_owners_language`. The route reads the
language once, at start, into one field (`Shared::fixed`), which a test sets
(`Engine::in_language`).
Not heard yet: no line has been rendered or listened to on a lamp, and the
words want a native speaker's check.

**Cost.** The repo's only ElevenLabs price is $0.00004 a character
(`fixtures/voice-eval-cost-prices.example.json`, list prices read on 19
Oct), and its note says `eleven_v4_turbo`'s own price was not read and
Flash's was used in its place. By the repo's numbers, a character costs the
same in every language; v4 Turbo's real price is not in the repo.

**Not measured yet:** whether Nova-3 takes `ja`, `zh` and `ko` through the
relay (`vi` is shown above), whether the key term "Lamp" helps or hurts a
line in them, and the first audio of each language on a lamp. Onboarding's
lines and words are still English (#4473 (b)); the other fixed lines are
above. Tests: `language::tests`,
`attention::tests::the_name_is_heard_as_each_language_writes_it`,
`second_config::tests::the_owners_language_sets_the_speech_and_english_changes_nothing`,
`stt::tests::the_owners_language_is_the_streams`,
`not_speech::tests::the_owners_language_is_its_own_not_another`,
`stop_words::tests::the_stop_words_listen_only_in_a_language_they_have_words_for`.
The coordinator's own streams, the stop words' and the wait words', hear the
language through one helper (`language::hearing_config_from_env`).

## What each client speaks

As V1's HAL speaks them (`hal/drivers/voice/stt/*`, `hal/drivers/voice/tts/*`).
Every connect, TLS included, is bounded at 10 s; a streamed response that
says nothing more for 30 s is a timeout. TLS is rustls with the `ring`
provider and the webpki roots, as `lamp-gemini` has it.

A base URL on `campaign-api.autonomous.ai` ending in `/ai` is given `/v1`
(V1's `_ensure_openai_v1`); any other is used as it is, less a trailing `/`.

- **Speech to text** (`net/stt.rs`): Deepgram's websocket protocol, with
  `Authorization: Token <key>`. Straight to `wss://api.deepgram.com/v1/listen`
  when `deepgram_credential_file` is set, otherwise to the proxy at
  `<base>/ws/audio/transcriptions` (the base made `wss://`). Query, V1's for
  nova models: `model=nova-3-general`, `encoding=linear16`,
  `sample_rate=16000`, `channels=1`, `language`, `smart_format=true`,
  `interim_results=true`, `endpointing=300` (V1's was 1500; see Latency
  targets), `vad_events=true`, and
  `keyterm=Lamp`, as V1 boosts the lamp's name: without it, on lamp-52e6,
  "Hey Lamp" came back as "Palin", "Palan" and "Len", and the model took
  the question for other people's talk. After it, one `keyterm` each for
  `LAMP_SECOND_KEY_TERMS` in the voice service's environment,
  comma-separated (at most 20, each at most 40 bytes of letters in any
  script, digits, spaces, `-`, `.` and `'`; refused at the worker's start
  otherwise, naming the variable), for the places people here ask about:
  on lamp-4ace on 19 Oct "Hanoi" was heard as "Hannover" twice and the
  weather came back for Hannover. It reaches the second route's worker
  alone, whose journal says `lamp-voice second: speech to text expects N
  words beside the name (LAMP_SECOND_KEY_TERMS)`; the stop words' stream
  keeps the name alone. **With `LAMP_SECOND_KNOWN_NAMES=on`** (#753), the
  names the lamp knows follow the unit's words, each its own `keyterm`:
  - the name typed at setup (`LAMP_PERSON_NAME`);
  - the agents it hands work to, "Claude Code", "Codex", "OpenCode" and "Devin",
    when it has a tasks part (on lamp-4ace on 19 Oct "ask Codex" came back
    "Next to write").

  Never the known faces' names. The list of everyone the lamp remembers
  would leave the house with every line, including people who asked only
  to be recognised and haven't spoken (the reviewer on #1818). A name said
  aloud reaches Deepgram in the audio anyway, but the list is the owner's
  call (the first builder, 19 Oct 15:42). If the owner says yes, it comes
  back behind a switch of its own. `docs/eyes.md`'s rule stands: no print
  and no remembered name leaves the lamp.

  Each is a plain name, once, never "Lamp" again, at most 49 after it
  (Deepgram takes 100 and 500 tokens, and advises the 20 to 50 that matter
  most). They are read on a thread of the worker's own every minute
  (`second_provider::net::key_terms`), so a line never waits on a file.
  The journal says how many when the count changes (`lamp-voice second:
  speech to text listens for N names the lamp knows`), never the names.
  The lamp's zone is not one of them: `Asia/Ho_Chi_Minh` is Hanoi's too,
  so a place goes in `LAMP_SECOND_KEY_TERMS`.

  **With `LAMP_APP_KNOWN=on`** (the owner's ask of 30 Nov), the installed
  apps' titles, started or not, come last, as lamp-control tells them on
  `apps/installed` (read every 5 s on a thread of the worker's own,
  `app_known`): a "(beta)"-style suffix in brackets cut, Latin script
  only, each a plain term once, within the same 49
  (`key_terms::app_terms`). On lamp-9adf on 30 Nov "let's do squats with
  Gym Coach" came back "Let's do plus with 10 codes.". The journal says
  how many apps are known when the count changes, never a title. A keep-alive
  every 5 s. Only final segments are kept. At the end of the line, when
  the words are already settled (final segments cover all the audio sent,
  and no interim words or `SpeechStarted` came after them), they are the
  transcript at once (`Transcript::settled`). An earlier `speech_final`
  does not settle them: it marks a pause, and audio sent after it may
  still have words on their way ("set a timer" without "for twenty
  minutes", #878). Otherwise `{"type":"Finalize"}` asks for
  the final words at once, keeping the socket: final segments are taken
  until they cover all the audio sent, for up to 1 s (`FINALIZE`). An
  answer marked `from_finalize` that falls short of the audio sent does
  not end the line: `CloseStream` goes at once and its words are waited
  for. On lamp-52e6 (2026-10-16, #828) audio sent faster than speech, a
  held burst, got such an answer: "Hang" for "Hang on." (0.30 of 0.59 s)
  and "Lamp," for "Lamp, stop."; with `CloseStream` after it, 16 of 16
  rounds had the whole phrase, its segment starting where the answer
  ended, about 0.25 s later than the answer. **Unless what the answer
  leaves is the line's quiet end** (#1712, the first builder at 23:46):
  on lamp-4ace on 19 Oct, `Finalize` answered in about 280 ms on 131
  lines, but on 114 its answer reached about 0.48 s short of the audio
  sent, so the words waited for `CloseStream`: 652 ms after the line's
  end at the median, 1.7 s at p90, against 280 ms when it covered. The
  stream knows where the line's sound ends (`LineSound`): the end of its
  last block within 30 dB of the line's peak so far and over about
  -60 dBFS. The peak is the loudest median of five blocks in a row, so a
  loud sound up to two blocks long (a click, a tap, a double tap) doesn't
  raise the bar for the words after it (Jarvis on #1993 and #2046); a
  longer one, a cough, still does. The bar is the line's own, so a far
  voice's soft last word counts as sound (Jarvis on #1993); after the
  canceller, talk near
  the lamp is at -21 to -31 dBFS and the quiet between sounds near
  -75 dBFS (the first builder on #1712, 15:42). When the finals cover
  that end to within one block (`COVERED`, 0.05 s), with nothing pending,
  the answer's words are the line's at once. The journal adds
  `, the rest quiet: sound to S ms` to `words from=finalize`. Any sound
  past the answer is a word left and still waits for `CloseStream`:
  "Hang on."'s "on", a word loud for 0.10 s after a 40 ms gap, or one at
  -48 dBFS. A level that stays up after the words, a noisy room, keeps
  the line waiting as before. Only a request's line ends this way
  (`SttStream::finish`); a stop word's stream (`finished`) keeps
  `CloseStream`, since over the lamp the canceller can take a stop word
  under any bar (#828). If 1 s passes with no covering
  finals, `CloseStream` and up to 15 s in all for its final words, as
  before. `CloseStream` is sent in
  every case to close the socket, but waited on only in that fallback.

  **Flux on trial (`LAMP_SECOND_FLUX=on`, off unless set; the hearing half
  of #1712's plan, `net/stt/flux.rs`).** The same lines go to Deepgram's
  Flux, `wss://api.deepgram.com/v2/listen?model=flux-general-en&encoding=linear16&sample_rate=16000`,
  with the same `keyterm`s: the name, the unit's words and the names the
  lamp knows. Through the Autonomous proxy it's the proxy's own path,
  `…/ws/audio/transcriptions`, with Flux's query. The proxy passes
  `model=flux-general-en` on to Deepgram's `/v2/listen`: on lamp-4ace on
  19 Oct, with the lamp's own key, its handshake, `Connected` and
  `TurnInfo` came back, and a clean line was heard whole (the first
  builder, 15:54). Its `/v2/listen` paths are 404s. Flux hears English
  only: with an `stt_language` other than `en` or `en-*`, Nova-3 hears the
  lines and the journal says why once. So a Vietnamese lamp
  (`stt_language` `vi`, the only Vietnamese code Nova-3 has) hears with
  Nova-3 whatever `LAMP_SECOND_FLUX` says, since Flux has no Vietnamese
  (`flux-general-en`, and `-multi`'s ten languages). Its key terms go with
  it: Deepgram's keyterm prompting is for Nova-3 monolingual and
  multilingual alike (Deepgram's docs, read 19 Oct). Whether English names
  among them help a Vietnamese line is not measured. Host test
  (`stt::tests::vietnamese_keeps_off_flux_and_reaches_the_stream_with_its_key_terms`,
  a local server reading the stream's query): `vi` asks `nova-3-general`
  with `language=vi` and the key terms, with Flux on or off; English or
  unset with Flux on asks Flux. `LAMP_TRANSCRIPTION_LANGUAGE` is the Live
  route's transcript hint only: this route's language is `stt_language`
  (Fourth and the first builder on #1722, 22:52 and 22:54).

  **A turn heard in `multi` (`LAMP_SECOND_TURN_LANGUAGE=on`, off unless set,
  in no unit; mixed-language speech to text, step 2).** A paired computer's
  turn (`turn: "start"` on the say socket, lamp-control's alone) may carry
  `language`, one value of a closed set: `multi`, Deepgram's `language=multi`,
  which follows a speaker between languages inside a line. Any other value,
  or the field on anything but a turn start, is refused where the line is
  parsed, so no string reaches the relay's URL. With the switch off the ask
  is dropped and the journal says so once ("a turn asked to be heard in
  multi: ignored, LAMP_SECOND_TURN_LANGUAGE is not on"); the lamp hears the
  turn as it always has. On, the coordinator gives each line that begins
  inside the turn the turn's language (`ControlTurns::language_at`, by the
  same rule `admitted` takes a line into the turn: its prompt, its window
  of 8 s, or its conversation until its answer is over) on the line's
  `Start` (`language`, left off the wire when none), and the second route
  opens that line's speech to text with it: `nova-3-general` with
  `language=multi` and the same key terms, endpointing and key, never Flux
  (English only). Nothing else changes, and nothing outlives the turn: the
  next line is the lamp's own. A listener kept ready for the next line
  (`LAMP_SECOND_STT_WARM`) is opened in the language of the line it was
  kept after, so a line whose language differs does not use it: the kept
  socket is dropped (the journal names both languages) and the line opens its
  own, which costs that line the warm socket's saving (0.9 to 2.3 s on
  lamp-4ace, above) once at the turn's first line and once at the lamp's
  first line after the turn. Why `multi` and not the owner's language: on 12
  Vietnamese lines with English words (one synthetic voice, Ngan; a floor, not
  a promise; #7814, 20 Nov), `multi` heard 86% of the words, `vi` 61% and `en`
  23%, and `vi` heard almost none of the English phrases ("Hey Lamp, set a
  timer for ten minutes" 0.7 of 8 words). No wire field in lamp-control's
  protocol carries it yet (step 3, under the owner's grant). The stop words'
  own stream is not changed. Journal, the value only, never words: "this
  line's speech to text hears multi (LAMP_SECOND_TURN_LANGUAGE)". Tests:
  `turn_language::tests`, `control_turn::tests` (`language_at`),
  `say::tests` (the wire), `services::tests`
  (`a_turns_language_is_in_that_lines_query_alone`),
  `second_provider::tests`
  (`a_turns_language_is_its_lines_and_a_listener_kept_in_another_is_dropped`),
  `coordinator::tests::second_route` (a line in a turn that asked for it).

  Flux tells turns itself. Each `TurnInfo` carries one turn's words so
  far, and `EndOfTurn` ends the turn: by Flux's own model (`trigger`
  `model`), by `ForceEndTurn` (`manual`), or after 5 s of quiet
  (`timeout`). The coordinator still ends the line. Audio goes in 80 ms
  messages, as Deepgram advises. Flux's reference names no `KeepAlive`,
  so an idle socket is kept with 80 ms of quiet.

  At the end of the line:
  - **Settled:** the latest turn has ended and Flux's windows cover all
    the audio sent. Its words are the transcript at once.
  - **Otherwise `ForceEndTurn`,** waited for up to 1 s as `Finalize` is.
    Its `EndOfTurn` ends the wait, and so does the warning that no turn is
    open (`FORCE_END_TURN_NO_ACTIVE_TURN`).
  - **Unanswered:** `CloseStream`, which ends no turn, and each turn's
    latest words are the transcript.

  The stop words' and wait words' streams stay on Nova-3, since the switch
  reaches only the second route's worker. A flush on a Flux stream is a
  `ForceEndTurn` too, and its answer is never taken for the line's.

  The journal's line is Nova-3's, with Flux's account in place of the
  finals': "request N at the line's end: flux: turns=K, <no turn|the
  latest turn open|the latest turn ended by model|manual|timeout>, <the
  model ended no turn|the model ended turn I T ms before End>,
  settled=<bool>, heard to H of S ms sent[; closed by the service C ms
  after force_end, before its answer: <the same counts again, at the
  close>, W words][, force_end answered in A ms (end of turn|no turn)|,
  force_end unanswered], words
  from=<settled|force_end|close_stream|closed_early>". T is how far ahead of the
  coordinator's end Flux's own end of turn came. `closed_early` is Flux
  ending the stream after `ForceEndTurn` and before its answer, with no
  `CloseStream` asked, told as on the Nova route below: when, how far it
  heard and how many words, never the words. That, beside the words,
  is what the trial is for.

  `lamp-voice stt-check` reads the unit's switches now. So
  `LAMP_SECOND_FLUX=on lamp-voice stt-check CONFIG WAV` hears a recorded
  line with Flux, and without the switch with Nova-3: the same line by
  both.

  Host tests on the paused clock: 0 ms to the words with the turn ended
  over all the audio, 100 ms with `ForceEndTurn` answered 100 ms later, and
  1 s + 800 ms when it isn't answered. Not yet run against Deepgram or on a
  lamp.
- **Text model** (`net/chat.rs`): `POST <base>/chat/completions`,
  `Authorization: Bearer <key>`, `"stream": true`, with `tools` when any are
  declared. They are declared as they stand at each request, as a Live
  session is told them when it opens, so the executive's actions come and
  go with the executive (one that starts after the voice is not missed).
  The answer is read as server-sent events and cut into sentences as it
  arrives (`net/sentences.rs`). The voice never says list markup (Queue
  #6811, lamp-9adf, 17 Nov: a web answer was said "this week: - New
  CEO… - Analysts…"): a `- `, `* `, `• `, `1. ` or `1) ` at a line's
  start or the reply's start is taken out as a pause, the item before
  it ending as a sentence (a `.` added when it has no stop or comma).
  After a sentence's break inside a line (`.`, `!`, `?`, `…`, `:` or `;`
  and a space) only a `- `, `* ` or `• ` is: a number there is said, as
  it may be the answer ("The answer is: 2.", "Gate: 12."), and so is a
  `-` before a number ("Temperature: - 5 degrees"). One marker a break;
  a second right after it is said. A hyphen inside a word or number
  (`e-mail`, `25-30`, `-5`) and a dash inside a sentence are kept. Each
  word is decided once, when the whitespace after it has come (a `-`
  after a break also waits for the word after it), so the text is the
  same however the stream is cut into pieces. Always on, every voice;
  the lamp's words get the same text. It is whole at `[DONE]`, or at the
  stream's end after a chunk with a `finish_reason`; a stream that ends
  before either was cut, and fails the turn (`TurnFailed`, as any chat
  failure) rather than leaving a half answer as the whole one. A turn's
  first round that has not begun (no word, no call) within 3 s of speech to
  text giving the words is given up and the turn ends unanswered, nothing
  said (`BEGIN_WITHIN`; journal: `chat round 1 had not begun in … ms`): on
  lamp-4ace on 2026-10-16 first events came 1.6 to 20.5 s after the words,
  and an answer 12 s late is worse than none. A line given up so is no
  talk the lamp left alone: it was said to the lamp, so the room holds it
  as it holds the rule's holds, and it ends no conversation. Only a line
  the model answers with nothing (`not_for_me`) counts toward the two that
  end one (#1712, the first builder at 16:04). A round after a tool ran is
  not bounded: what was done (a timer set, the light changed) has to be
  said, or it is asked for and done again.
  A look's first round may take 5 s (`LOOK_BEGIN_WITHIN`): a picture is
  slower to read, and on lamp-52e6 one of two real looks went past 3 s.
  Past it the lamp says "I couldn't get a good look." (`COULD_NOT_LOOK`;
  journal: `look round had not begun in … ms`) rather than nothing after
  "Let me look." (the first builder, 2026-10-16 21:25). With
  `LAMP_LOOK_WAITS_LONGER=on` (off unless set), a look's first round whose
  still is in the chat (a look's turn only: a spoken line carrying a
  still is no look and keeps its own bound; with #9756 a carried line that
  times out puts its look back, and that look then goes on as its own look
  turn, which gets this wait) and
  has not begun within those 5 s says "Still looking." (`STILL_LOOKING`,
  in the owner's language, from its clip rendered ahead when there is one)
  once a turn and waits up to 12 s from the same start
  (`LOOK_WAITS_WITHIN`) before `COULD_NOT_LOOK`. From its clip the line
  goes as a wait sound goes (`spoken: false`, `unspoken`), never counted as
  the look's answer, so with `LAMP_LOOK_ANSWER_OUTLASTS` a line that cuts
  the look's turn after it alone still has the look parked
  (`coordinator::Reply::answer_played`; the Reviewer-lead's P2 on #9930);
  with no clip yet its words go through the voice and count as played.
  Begun meanwhile, its answer follows that line, and a still refused after it is asked again
  without it within the same 12 s with no second line. A spoken line with
  the owner's app photo (`LAMP_ATTACHMENTS`) is no look, since the photo
  rides on any next line: it keeps its own bound and the slow line. Never
  two holding lines, none once a newer line began; a stop, a privacy close
  or a newer line that ends the turn ends the wait with it. The chat's watchdog (`net::STALL`, 30 s)
  never cuts first. Journal: `picture round had not begun in N ms; said it
  is still looking[ from its clip rendered ahead, A ms of audio], waits to
  12000 ms`, then `began in N ms, M ms after it
  said it is still looking` or `had not begun in N ms either; the lamp
  says it could not look`. Before, 5 s and "I couldn't get a good look.";
  after, "Still looking." at 5 s and an answer up to 12 s: on the lamp
  this trades a "couldn't get a good look" at 5 s for an answer up to
  12 s (lamp-6baf, 9 Dec 07:17: 12 of 82 look turns ended at 5 s, and
  the 60 that began had their first token at p90 3.90 s, against 0 of 55
  ended and p90 2.46 s on 48 begun the night before; counted from the
  journals in
  [verification/look-waits-longer-20261211](verification/look-waits-longer-20261211/README.md)).
  A written
  onboarding line of the fixed form (`(Say only this, nothing before or
  after it: "…")`, `onboarding::fixed_words`) not begun in time, or whose
  first round fails before any word (an HTTP 402, lamp-52e6 29 Oct 07:35),
  says its quoted words as they are rather than nothing (journal: `the
  onboarding line's own words are said`; lamp-52e6, 28 Oct 16:42; `docs/onboarding.md`,
  "Exact lines"). One the walk marks as its own (`onboarding::own_words`,
  how_you_sound's sentence prompts, #3769; a face from a photo's ask in
  English, `photo_faces::turn`, #5907) asks no chat at all: its words are said at
  once. A full look
  whose still never came arrives as the no-look note
  without `look`, and is a look all the same: 5 s, then the line.
  With `LAMP_SECOND_WAIT_CUE=on` (sixth-P3), a spoken turn whose first
  round has not begun 1.5 s after the words makes one soft sound ("Hmm.",
  "Mm." or "Hm.", the next never the last one played), and is then given up
  only 3 s after that scheduled sound (`BEGIN_WITHIN_AFTER_CUE`), at 4.5 s
  from the words with the default cue time: a "hmm" followed by silence
  is the worst of both. With `LAMP_SECOND_CHAT_WAIT_LONGER=on` (#10046,
  on in the product) it waits 7 s after the sound
  (`BEGIN_WITHIN_AFTER_CUE_LONGER`), 8.5 s from the words, so a slow first
  round still coming is answered rather than dropped (journal at start,
  with the wait sound on: `a spoken turn's first round may begin as late
  as 7000 ms after the wait's sound`). 7 s is a chosen bound; the 12 Dec
  kit rows with it on and off had no unanswered turn in either arm (its row in
  `switches.md`). What rides on that bound
  stretches too: the deadline from a later `LAMP_SECOND_CUE_AFTER_MS`
  sound, the second try's race, and the own-keys relay's rescue after
  `OWN_HEAD_WITHIN` (4.5 s left, not 0.5 s).
  A lamp the backend places in mainland China (#6414: `CN` in the region
  file, `LAMP_REGION_FILE`, default `/var/lib/lampos-cloud/region`, which
  lamp-cloud keeps from the ping's reply; see `cloud.md`) waits 5 s for a
  spoken turn's first round (`CN_BEGIN_WITHIN`) and 4 s after the sound
  (`CN_BEGIN_WITHIN_AFTER_CUE`), read once as the worker starts (journal:
  `region CN: a first round may begin as late as …`). Empty, missing or
  unreadable is 3 s and 3 s, as before. With region `CN` and the second
  route configured, Gemini Live is refused: `LAMP_VOICE_ROUTE` unset or
  `gemini` runs the second route alone (journal: `region CN: Gemini Live is
  refused, the voice route is second`). The sounds are said once by this route's own
  voice at its first spoken turn,
  kept in memory, cut to 0.6 s with a 30 ms fade, at half the
  reply's level. They go as audio only: nothing is kept in the thread, the 120 s
  announcement still comes before the first real answer, and a written
  turn never makes one. On lamp-4ace on 2026-10-16, 9 of 10 backup turns
  waited past 1.5 s.
  After a lead-in (#8615 item 2, a customer: "speech pauses at random"):
  a spoken turn that has said some words, has asked a further chat round
  (its calls running, or a round asked, an ask again included), and whose
  next audio has not begun `GAP_CUE_AFTER` (1 s) after the audio given so
  far ends (no next piece handed on, or one whose first audio byte has not
  come) makes the same sound once, whether or not the next round's words
  have come: row-8646 (26 Nov) had round 2's words in time and its first
  audio 1.3 s after the lead-in's ended. Never twice in a reply, never over
  a newer line, never right after another wait sound with no words
  between. It
  marks the request cued, so neither `LAMP_BUSY_FOLLOW_UP_RENEWS`'s sound
  nor a connected service's follows it in the same wait. On 70 journals
  of 24-25 Nov, 113 of 122 sentence boundaries had no gap; those of
  300 ms or more were nearly all such a round (7 cases, p50 1.4 s, p90
  4.0 s: weather 1.4 s, list_reminders 0.9 s, an ask again for a live
  figure 3.5 to 4 s, make_skill 82 s), each of its waits under 1.5 s.
  The audio's end is when the pieces handed on would have played, as
  `Shared::said_through` counts it. Nothing waits for it: it races the next
  piece, then that piece's first audio packet, in the saying half. Journal: `made a sound: its next chat round
  was still out 1000 ms after its lead-in's audio ended`. Each piece of
  the answer is journalled once all its audio went to the speaker:
  `request N piece K handed to the speaker: M ms of audio`; each playback
  gap too, from the coordinator (`docs/duplex-listening.md`). Test:
  `a_lead_in_whose_next_round_is_out_makes_one_sound`.
  Known limit: it covers a gap after the answer's own words only, not one
  before the first piece. A turn whose chat did not begin in 1.5 s makes
  the first wait sound, which also spends `LAMP_BUSY_FOLLOW_UP_RENEWS`'s
  one sound a round, so a slow call and a slow next round after it make
  none, and a second sound there would come right after the first with no
  words between. kit-8646 (26 Nov) w1: the sound at 1.5 s, weather 2.1 s,
  round 2's first audio at 5.8 s, a 3.7 s gap.
  With `LAMP_SECOND_CUE_AFTER_MS` (500 to 4,000 ms, off unless set), the
  sound comes that long after the words in place of 1.5 s; a value it
  can't take is said and left at 1.5 s. A ready sound also moves the
  first-chat deadline: 3,000 ms means a 6 s deadline from the words,
  4,000 ms means 7 s. With no sound ready at the cue time, the deadline
  is the same as with one (1.5 s + 3 s, 4.5 s at the default): before
  #3755 it was the later of that time and the plain 3 s, so the first turn
  after a restart, its clips not rendered yet and its chat connection
  coldest, had the least time and was given up at 3.0 s (the tester's
  7071 lamp, 27 Oct 13:53; on lamp-75c9 a cold chat's first event came
  1.2 s later than a warm one's). The sounds and the down lines are also
  rendered as the worker starts and as each line begins, not only once its
  words are heard, so the first turn's "hmm" is usually ready. These bounds end the wait for the first chat
  event, not for speech playback to begin. Fourth's breakdown of lamp-4ace's
  silences (#2602, 21 Oct 20:41): the first answer audio now comes at p50
  1.99 s and p90 3.47 s over 96 turns, so at 1.5 s the sound came in about
  40% of turns, most of them about to answer. The gap after it was 13 of
  the 21 gaps over 300 ms that resumed (terminal-event recount: 25 other
  gaps ended in cancellation, including one without a matching journal
  turn). Replayed over those
  turns, at 3.0 s it would come in 10, with 3 gaps over 300 ms after it.
  A person who only paused hears the sound and goes on over it (lamp-4ace,
  21 Oct 18:36: 130 ms after it began). A line begun over nothing of the
  lamp's but the last request's wait sound, sounding still or not, is
  taken as begun in the clear (`Shared::only_its_wait_sound`; the journal:
  `began over only request N's wait sound`): no cut-in, no cut-in note,
  counted as the room's talk, so the join (#2620) can take it as the
  request going on; but no same-voice print is asked for it, since the
  sound is in its first samples (`Heard::BeganOverTheWaitSound`): on
  lamp-52e6 on 21 Oct (22:14-22:16, the Mac's played follow-ups), three
  such lines read 0.78, 0.59 and 0.17 against the conversation's voice, and
  the one at 0.17 was held as another voice. Once an answer piece has
  sounded, a line over it is a cut-in as before.
  With `LAMP_SECOND_DOWN_LINE=on`, a spoken turn whose first round has not
  begun within its bound, or whose chat refuses it before any word with a
  status that passes (429 or a 5xx; #1844's B, then the turn fails as
  before), says "Sorry, my thoughts are slow just now. Ask me again in a
  moment."
  (`DOWN_LINE`) instead of nothing. Said again within a minute
  (`DOWN_LINE_EVERY`) of that line, it says the shorter "Still slow,
  sorry." (`DOWN_LINE_AGAIN`), and after that one `DOWN_LINE` again: never
  the same line twice in a row (#3755: "I can't think right now" read as
  broken to the tester on a 7071 lamp, 27 Oct 13:53, so a slow moment, not a
  fault, and each person who asks is answered, where it used to fall silent
  for the rest of the minute). Any other status before any word (401, 402,
  403, 400, 404: a wrong or expired key, no credit, a request refused)
  says "Sorry, I can't answer just now." (`DOWN_LINE_CANNOT`) instead, at
  most once a minute, since asking again won't mend it and the slow line
  would promise it would (the Reviewer-lead's P3 on #3771); its journal:
  `said it can't answer just now`. A usage limit says so, not "slow"
  (#7346: lamp-74ff's relay answered 429 for over an hour on 16 Nov, and
  the lamp said "slow" and "still slow" the whole time). It is recognised
  first by the relay's own word: a 429 whose body has `error.code`
  `usage_limit` (Backend, #1711; `net::usage_limit`, read from the first
  4 KiB of the body, `REFUSAL_BYTES`, so a large body is never read whole)
  is a usage limit at once (`net::Error::UsageLimit`). Its time back is the
  body's `reset_at` (RFC 3339), else `now + retry-after` seconds (at most
  30 days). The journal: `the service's usage limit (HTTP 429, usage_limit)
  resets at <unix s> (in N s)`, with no key and no account. Without that
  word (an older relay, another service, a body that isn't JSON), the
  fallback is persistence: the route keeps when the first 429 before any
  word came, and a 429 that comes `LIMIT_AFTER` (2 min) or more after it,
  with no chat round begun between, is a usage limit too (a rate burst's
  per-minute window passes well within 2 min). With `LAMP_VOICE_DAY_SHED`
  on (#7664), a day last read spent (`X-Usage-Day-Used` 1, "The lamp's
  day" below) makes the first 429 a usage limit too. Either says "I've hit my
  usage limit." (`DOWN_LINE_LIMIT`, V1's `PhraseLLMLimit`) instead of the
  slow line, and with a time back it says when, in the lamp's local time
  (`local_time::offset_here`) and the owner's language
  (`usage_limit::line_at`): "I've hit my usage limit. It comes back at
  7 AM." ("Mình hết hạn mức rồi, 7 giờ sáng sẽ có lại."), and for a time
  more than a day away the day only ("It comes back on Tuesday."). That
  line can't be rendered ahead, so it is rendered when it is said, within
  3 s (`LIMIT_RENDER_WITHIN`); if the voice can't render it (it may be at
  the same limit), the plain line rendered ahead with the other down lines
  is said instead, and with no local time known, the plain line too. It is
  said to the first line heard in a run of 429s. After that, only a line
  that names the lamp hears it again, at most once in five minutes
  (`LIMIT_AGAIN_NAMED`); every other line hears no words at all, not the
  limit line, the slow line nor the no-answer line (the first builder's
  ruling on #7362, 23:56: a line to every heard line announces the limit to
  a busy room all evening, and silence to every ask leaves an owner who
  asks twenty minutes on thinking it broke; on lamp-52e6 at 23:21 and 23:24
  it was said twice in one run). A line names the lamp when the model isn't
  needed to tell: the name in its words (`attention::called_by_name_on`),
  the name detector's note beside it (`called::NOTE`, `NOTE_HEARD_AS`), or
  a wake by name just before it (`attention::marked_woken_by_name`). A
  quiet ask still sends `DownLineSaid`, so the coordinator says no
  `turn_lost` over it (the Reviewer-lead's question on #7362: `turn_lost`
  is an audible recording). Any chat round that begins, or a refusal with
  another status, ends the run, and the next run's first line hears it
  again. Until the plain line is rendered the slow line is said as before.
  Its journal: `said it has hit its usage limit (429s for N s)`, `, with
  when it comes back` when timed, and `heard nothing: its usage limit was
  said earlier in this run (not named)` or `(named within 5 min of it)` for
  the quiet asks. With `LAMP_LIMIT_LOCAL_ASKS=on` (#7346's condition 4,
  off by default, an English owner only), what needs no model is still
  done at the limit: a heard line that is plainly a light or volume ask
  (`limit_local::matched`: on, off, a colour, brighter, dimmer, warmer,
  cooler, louder, quieter; once the name, a greeting and politeness are set
  aside every word left must be the ask's, and a question never is one; the
  name and greeting read as a call reads them, `attention::called` and
  `called_by_name_on`, so "Hey Lampy, make it brighter." or "Lynn, turn
  the light red." is an ask, while "Make the plan brighter." is not)
  runs the same `lamp-actions` function the model would call, through the
  route's own runner, and the lamp says that function's own short line
  ("Brighter.", "Done.", "I'm already as dim as I go.", one of
  `action_claim::SAID_LINES`) from its clip, rendered with the fixed answers
  at start, since the relay renders no new speech at the limit; with none
  kept, the change alone answers. Only a line said to the lamp is done
  so: one that names it, or one not let out only as the conversation going
  on (told `CONVERSATION_ALONE` or `FOLLOW_UP_NOTE`), which only the model
  could judge not for the lamp ("Louder." from the TV is left alone). It is
  tried at the run's refused chat, and once the run is known to be the
  limit (`DownLine::limited`: the last refusal was the limit, less than
  `LIMIT_TRY_AGAIN`, 60 s, ago) before any chat is asked, so the answer
  waits only on the speech to text and the function (the host test holds
  the line's end to its first audio under 0.7 s with a 300 ms function).
  At the known limit, any other line ends as the limit does with no chat
  asked, since the relay would only refuse it; 60 s after the last refusal
  a line asks the chat again, to find whether the limit has passed. It sends `DownLineSaid` as the limit line
  does, so no `turn_lost`, limit line or other line follows it, and it is
  still a refused turn to the coordinator. Any other line, or an ask its
  function refuses (run once, never again after the chat), hears the limit
  as above. Only the relay's own word keys it (its `usage_limit` 429,
  #7642): 429s that last `LIMIT_AFTER` without it still say the limit
  line, but a plain ask is then the model's, its chat asked as before. With the refusal hold (always on since 11 Dec), a spoken line held only for
  429s is sent all the same (`model_refusing::only_rate_limited`), so the
  route can match it; any other refusal still holds it. **The time
  (#7642):** a line that plainly asks the lamp's time and nothing more
  (`limit_local::asks_the_time`: "what time is it", "what's the time",
  "tell me the time"; not "what time is it in London" or "what time does
  it close") is answered, by the same rules, from the lamp's own clock
  (`local_time::clock_here`), said from word pieces rendered with the fixed
  answers at start (`limit_local::time_pieces`, 38 clips: "It's one" to
  "It's twelve", "oh", one to nineteen, twenty to fifty, "a.m.", "p.m."),
  joined end to end: "It's seven" "fifty" "two" "p.m.". With the clock not
  set or a piece not kept, the limit's own way. A due timer or
  reminder (#7642, V2's ruling A) is rung in place of the chat turn the
  limit refuses, at the known limit before any chat and at its own chat's
  limit refusal (only the relay's `usage_limit` 429: a run of plain 429s
  rings nothing, the turn failing as before for the item to be offered
  again, `plain_429s_that_last_ring_no_due_timer`): a timer with "Your
  timer is done.", a reminder (or a
  timer said with others as late) with "You have a reminder.", both
  rendered at start with the fixed answers (`LIMIT_TIMER_DONE`,
  `LIMIT_REMINDER_DUE`). The turn ends answered, with `OwnWordsSaid` first
  so its `GenerationComplete` ends no refusal, and the coordinator
  completes the item as said: rung once, never held by the no-audio
  retries ([schedule.md](schedule.md)). With its clip not kept, the chat is
  asked as before. Setting a timer is not done yet: its line carries a
  time and can't be rendered at the limit. The journal: `at the usage
  limit <function> was done without the model, its own line said in N ms
  (LAMP_LIMIT_LOCAL_ASKS)`, `at the usage limit the time was said without
  the model`, `at the usage limit the due timer was rung with "Your timer
  is done.", no chat asked (LAMP_LIMIT_LOCAL_ASKS)`, and for a line said
  to the lamp that is no plain ask, `limit_local: no plain ask matched (N
  words)`, its word count only, never its words. The journal: `said its thoughts are slow`,
  and `(again, the shorter line)` for the second. Once the slow line (either
  one) or the usage-limit line has been handed over, or a quiet ask in a
  limit run has ended, the route sends `DownLineSaid` for the request,
  before its `TurnFailed`, and the coordinator then says no `turn_lost` over
  it (#4332, failure-notices.md): one failure line a turn. The four lines are
  rendered together, each until it is kept: one whose render failed is asked
  again after the next turn, and until the short one is kept the long one is
  said in its place, never silence (Third's P2 on #3771). With an owner's
  language other than English they are rendered in its words ("The fixed
  lines", #4473), as is `COULD_NOT_LOOK`. The line is said once by this route's own voice as the first spoken line
  begins (before its chat, #1195's run on lamp-52e6, 21 Oct: the first turn
  after a start was silent otherwise), or after a turn is out, while the
  relay answers. The first can overlap one turn once a start: a line said
  over the lamp's voice also begins one, and a short line can end before a
  slow relay's render does. It is
  kept in memory (at most 8 s, so the longest line, about 6 s in Japanese,
  is never cut before "ask me again"; the old 4 s cut the English on
  lamp-c0a4 on 30 Oct, Reviewer-three's P2 on #4723), so it can still be said when the chat no
  longer answers. A render that fails is journaled (`the down line could
  not be said`) and tried again after the next turn. A minute counts from
  when it was played, not from a try that failed. It goes as audio only,
  like the wait's sound. A written turn, the lamp's own (a hello, a skill's
  say, the news), never says it: said unasked it reads as a broken machine
  (the reviewer on #1195). A look keeps its own line. A speech that never rendered (the speech service down too since start)
  leaves the turn silent, as before. Lamp-52e6, 21 Oct: with the chat's relay
  hung the line was said at 3.0 s; a refused connection says nothing here, as
  a network loss is the link's check's (below). On 2026-10-17 from 02:29 the
  relay's chat timed out at 40 s, then gave 401 after 60 s, while its
  speech to text answered in under a second (the sixth's relay log).
- **Speech** (`net/tts.rs`), 24 kHz mono 16-bit PCM:
  - `openai`: `POST <base>/audio/speech`, `Authorization: Bearer <key>`,
    model `tts-1`, `response_format: pcm`.
  - `elevenlabs`: `POST <base>/text-to-speech/<voice id>/stream?output_format=pcm_24000`,
    `xi-api-key: <key>`, model `eleven_flash_v2_5` (V1 used
    `eleven_v4_turbo`, 0.81 to 1.30 s to its first audio through the
    relay), speed 1.0. A base that is
    not an ElevenLabs host (`api.elevenlabs.io`, `api.us.…`, `api.eu.…`)
    gets `/elevenlabs` first, as V1's proxy path. A V1 voice name
    (`VOICE_IDS_BY_LANG`) is turned into its id; any other value is taken as
    an id.

  Before anything reads a round of the chat's reply, tool text, markup and
  stage directions are taken out of it, piece by piece, for every voice
  (`speech_tags::Stage`, always on; 29e7 item 5, where
  `\light_dimmer\</antml> The light's already at its dimmest…` and a
  `[…soft warm white]` opened a piece earlier were spoken and kept as
  said). A `\word\` pair, a `<tag>` or `</tag>` and a `[...]` span
  (nested brackets counted) are dropped; a `<` or backslash before
  anything but a word is a character, so `3 < 5` is said. A stray `]`
  drops only itself, since what came before it already went on toward the
  voice. A span still open at the round's end is dropped, but one longer
  than 200 characters is said as words without its opener, so a stray `[`
  never swallows an answer. The spaces around a span close to one, none
  before punctuation. What is said, the lamp's words, `lamp_last_said`,
  the thread and the chat's own history all get what is left. With
  `LAMP_SECOND_SPEECH_TAGS` set, a listed tag is left in for the voice to
  be given (below); without it, ElevenLabs gets no tag either. A sentence
  with nothing left to say sends no request. Every sample is doubled (+6 dB) and clipped at full scale:
  through the relay `tts-1` `nova` measured peak -7.3 dBFS and RMS -28.8
  dBFS, ElevenLabs Rachel peak -6.4 and RMS -23.5, and the second voice was
  heard much quieter than Gemini's.
- **Gemini's text model** (`LAMP_SECOND_CHAT=gemini`, `Chat::gemini`):
  Google's OpenAI-compatible endpoint, `POST <gemini base>/openai/chat/completions`,
  `Authorization: Bearer <key>`, `reasoning_effort: "minimal"`, streamed,
  with the lamp's tools and a look's picture as the configured chat sends
  them. A call's `extra_content` (Gemini's thought signature) is given back
  with the call in the next round, as Gemini 3 asks; two calls at one index
  with different ids are two calls; a call without an id is given one.
- **Gemini's speech** (`LAMP_SECOND_SPEECH=gemini`, `net/gemini_tts.rs`):
  `POST <gemini base>/models/<model>:streamGenerateContent?alt=sse`,
  `x-goog-api-key: <key>`, `responseModalities: ["AUDIO"]` and the Live
  route's own voice (`provider.json`'s `voice`, Kore on the lamps). One
  request a sentence or first clause, as for the other voices: Google takes
  no streamed text. The audio comes as base64 parts of server-sent events,
  24 kHz 16-bit PCM (another rate is refused), and is passed on as it
  comes, at its own level: no +6 dB, as it is Google's voice like Live's
  (not measured on a lamp).
- **OpenRouter's text model** (`LAMP_SECOND_CHAT=openrouter`,
  `Chat::openrouter`): `POST https://openrouter.ai/api/v1/chat/completions`,
  `Authorization: Bearer <key>`, the model a slug of its public list
  (`openrouter_model`), `provider: {"sort": "latency"}` (its providers
  tried fastest first) and `reasoning: {"effort": …}` (OpenRouter's docs,
  read 19 Oct). The lamp's tools and a look's picture (an `image_url` part,
  a base64 `data:` URL) go as for the relay. A round's `reasoning_details`
  are given back unchanged with its calls in the next round, as OpenRouter
  asks (`ChatEvent::Reasoning`).
- **DeepSeek's text model** (`LAMP_SECOND_CHAT=deepseek`, `Chat::deepseek`):
  `POST https://api.deepseek.com/chat/completions`, `Authorization: Bearer
  <key>`, `thinking: {"type": "disabled"}`, set always and never left to
  DeepSeek's default (on). A chat that replies to a person (the three
  reply chats in `services.rs`, `Chat::replying`) also sends
  `temperature: 0.3` rather than DeepSeek's default 1.0 (#9695 temp03, 12 Dec:
  37 of 68 questions good in all three samples at 0.3 against 30 at the
  default; [measured results](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7641622170)).
  Replies with a person's own DeepSeek key send 0.3 too, through the same
  chat. Memory's observer, summary and nightly passes, a person's own model
  (#8362) and the probes send none. All three reply callers use thinking off.
  Pictures as `image_url` parts; a model that takes
  none (`deepseek-v4-pro`, DeepSeek's pricing page) is never sent one: a
  look asked of it is told it saw nothing (`Services::sees`).
- **Web search** (`LAMP_SECOND_SEARCH`, `net/search.rs`), declared to the
  model beside the lamp's tools, within this route's own bound of 64
  functions (`second_provider::MAX_TOOLS`; Live's is 32, Gemini Live's own;
  the chat models take more, DeepSeek's API up to 128; it was 48 until
  17 Nov, when a product lamp's 52 left out the fetch, the time elsewhere,
  `reports_state` and the weather on every turn, #7433), cut
  in the order `worker::chat_cut` declares: the fetch, the time elsewhere,
  `reports_state` with `LAMP_REPORTS=on`, the skills' functions not a core
  skill's (the last first), the weather with `LAMP_SECOND_WEATHER=on`, then
  the search, and never a core skill's
  function, `use_skill`, `reports_stop` or the actions part's (#2614,
  #2644, `worker::chat_tools`). What is cut is said once, on a plain
  journal line (`past the bound of 64, left out: …`). A description has this route's own
  bound too, not Live's 1,024: `second_provider::MOST_DESCRIPTION_BYTES`, 16,384 bytes,
  the largest one probe through the relay measured (lamp-52e6, build 16345, 26 Nov 20:35, 56 tools a request, DeepSeek through the relay with thinking off, `probe.sh` 049beb521f7c, [#8756](https://github.com/autonomous-ai/lampOS/issues/8756#issuecomment-7193573590); first byte 177 to
  224 ms at 1,024 to 16,384 bytes, no growth with size; [tools.md](tools.md), "Each route
  has its own bound for a description"). On lamp-4ace on 22 Oct the lamp's own,
  its skills' and the search's came to 37, and Live's bound had left out the time, the
  light scenes and the search; at 37 the chat's first answer began a median 856 ms after
  it was asked against 1031 ms at 32 (6 and 210 requests, the request 5% larger, its
  functions in the cached prefix). A turn waits 3 s for a call (`WITHIN`), then goes
  on with "the search did not answer in time".
  - `deepseek`: DeepSeek's Search & Fetch API (api-docs.deepseek.com/api/search,
    read 19 Oct). `web_search(query)` is `POST <deepseek>/v1/tools/search`
    with `{"query", "count": 3}`; each result's title, its `summary` (written
    for models) cut at 500 characters and its date go back. `fetch_page(url)`
    is `POST <deepseek>/v1/tools/fetch` with `{"url"}`; the page's title and
    its Markdown cut at 2,000 characters go back. $0.75 a thousand
    successful calls of each from 1 Nov 2026; 5 a second an account.
    `fetch_page` is told it reads a page a search found, so the model is
    never steered to an address it writes itself. `web_search`'s
    description says that asked what a site or page says, the model
    searches for it at once and answers from what it finds, never offering
    to search or asking first (Queue #6811, lamp-9adf, 17 Nov: "what does
    the front page of the BBC say right now?" got "I can't browse… Want me
    to search for the latest BBC headlines instead?").
  - **Prices** (Migrate's finding 5 on #3997: on lamp-29e7 on 30 Oct a
    searched $399 was given as the ErgoChair Pro's price, and argued for when
    the person said the page showed $499). `web_search`'s description says a
    price found may be out of date, that Autonomous's own products are priced
    only from autonomous.ai's own product page, and that someone looking at
    the page is believed, never argued with. A search whose query or results
    speak of a price (the word, "how much", Vietnamese's "giá" or "bao
    nhiêu", or an amount with `$ € £ ¥ ₫ ₹`, USD or VND) carries `note` saying the same (`SEARCHED_PRICE_NOTE`), and a
    result on autonomous.ai carries its `url`. Such a search also reads the
    first two of those pages itself, at once, as below, each within another
    3 s after the results, and carries the `price` of the first in the
    results' order that has one. Its `note` says to give that price for that
    product, never one in the results, and never a price for another of our
    products from a search, only from its own page (`SEARCHED_OWN_PRICE_NOTE`).
    With none read it is `SEARCHED_PRICE_NOTE` and `OWN_PRICE_UNREAD_NOTE`.
    So a search the model asks for can wait up to 6 s in all; one begun early
    from the words heard waits mostly behind the model's first round. The
    model needn't call `fetch_page` for it: on lamp-4ace on 31 Oct (build
    9063) "How much is the Autonomous ErgoChair Pro?" was searched, not
    fetched, and answered "449 euro on Autonomous's own page" from the
    results' text, where the page said $499 (the first builder on #4593).
    `fetch_page` of an autonomous.ai page (`autonomous.ai` or
    `www.autonomous.ai`, no port; never the relay's `campaign-api`) also
    reads the page itself, `GET https://www.autonomous.ai<path>`, beside the
    fetch and within the same 3 s. Either read drops a locale's first
    segment (`/de-DE/…`, `/en-GB/…`, which give 534.31 EUR and 466.8 GBP for
    the ErgoChair Pro on 31 Oct) for the default page, takes at most 2 MiB,
    and follows at most two
    redirects and only while they stay on autonomous.ai (on 30 Oct a
    trailing slash answered 308 and an old product name,
    `office-chairs/ergochair-pro`, 301, both to the page): the price is from the
    page's own schema.org data, the first `Product` or `ProductGroup`'s
    `Offer`s (`AggregateOffer`'s low and high too), never a related
    product's and never the page's text, as `price: {product, currency,
    price}` or `{…, from, to}` when its options differ (the ErgoChair Pro's
    page on 30 Oct: 499 USD, 410 KB), with `note` to give that price and
    believe the person (`OWN_PRICE_NOTE`). No price read, or offers in two
    currencies: `note` says to give none from elsewhere
    (`OWN_PRICE_UNREAD_NOTE`).
  - **Saying it checks** (`LAMP_SECOND_CHECKING_LINE=on`, off unless set;
    #4684). On lamp-4ace on 31 Oct (build `7fa975266f`, the first builder's
    run of #4684) "How much is the Autonomous ErgoChair Pro?" got its right
    price 4.5 s after the words, with nothing said before: round 1's
    `web_search` call came with no words, then the search, our page's read
    and round 2. With the switch, a round with no words of its own that
    calls `web_search` or `fetch_page`, with nothing said yet in the turn,
    is begun with the lamp's own "Let me check." (`CHECKING`), said as the
    search runs, and the next round is told it was said
    (`said_once_note`). It is the lamp's line, spoken only when a search
    really runs, so it never promises a search that isn't made (#4595's
    case, line 3 of the same run). Each search also says in the journal how
    long it took, and our page's read when there was one:
    `web_search answered in N ms; our page's price read in M ms (read)`.
  - `openrouter`: OpenRouter's web plugin on Exa, `plugins: [{"id": "web",
    "engine": "exa", "mode": "instant", "max_results": 3}]` on the chat
    request, with `LAMP_SECOND_CHAT=openrouter` only. It searches before
    every answer, which every answer then waits for; OpenRouter's docs
    suggest its `openrouter:web_search` server tool instead, which lets the
    model choose (not built).
  - `exa`: the search service `search_url` names, in Exa's `/search` shape
    (`x-api-key`, `query`, `numResults` 3, text cut at 500 characters,
    `search_extra` added). Ready for Exa, whose key the lamp does not have.

  DeepSeek's runs on every product lamp (`LAMP_SECOND_SEARCH=deepseek` in
  `deploy/product/lamp-voice.service`): on lamp-4ace from 19 Oct (#1712's
  last-season Formula One answer, which led to the dated query) and on
  lamp-29e7 on 30 Oct, where its `web_search` and `fetch_page` gave the
  searched $399 of Migrate's finding 5 (the price rules above).
  OpenRouter's and Exa's were never run against their services.

A service's answer becomes the turn's failure reason (`fault`): 401 and 403
Authentication, 402 QuotaExceeded, 429 RateLimited, 5xx ServerUnavailable,
other statuses ServerRejected; a connect timeout ConnectTimeout, any other
timeout ResponseTimeout.

## A turn on the second route

`Started` at once, and speech to text opened while the person is still
talking. Up to 30 s of microphone audio waits while it connects, the
length of the coordinator's line buffer, so a replayed line fits. At the
end of the line: the person's words, then the chat answer, each sentence
said as it is complete while the next is still being written. Sentence
order is kept. A written turn is the same from the chat on.

- **Each stage after the words is journaled, without words:** `chat round
  1 first event in … ms`, then `first piece to the voice … ms after the
  words were heard, K words` (the first clause or sentence asked of the
  voice), then `first answer audio … ms after the words were heard`. The
  first piece's time less the first event's is the wait for the clause.
  The first audio's time less the first piece's is the voice's own. The
  coordinator's `--playout-start-ms` (350 on the units) comes after (#1712,
  the first builder at 17:27: the chat's first clause about 0.9 s and the
  voice's first audio about 0.3 s, but the first answer audio 1.4 to 3.9 s
  after the words).
  Each chat request is journaled too, without words: `chat request B
  bytes, M messages, T tools; its answer began in A ms; the last request S
  s before` (or `the first request of this client`). A is the response's
  headers. A gap over the client's 90 s pool keep means a new connection
  (the first builder at 18:26: the first event came in 0.9 to 1.9 s on
  lamp-4ace, 0.7 s from the probe).
  Each piece asked of the configured voice (OpenAI's or ElevenLabs) is
  journaled at its first audio byte, without words: `request R ElevenLabs
  piece K: C chars, sent S ms after the words were heard on a reused|new
  connection; its first audio byte A ms after it went`. C counts the text
  sent; A is from the request's going to the body's first byte. At the
  turn's end, one line for its pieces: `request R ElevenLabs: B of N pieces
  began, U on a reused connection, C chars; the first piece's first audio
  byte A ms after it went, the slowest M ms` (`never came` when the first
  never began). "Reused" is read, not guessed: the response's local socket
  (hyper's `HttpInfo`) is one an earlier response or warming came on (the
  last 8 kept). The client speaks HTTP/1.1 only, so pieces asked while one
  still downloads each open their own connection. Gemini's voice is not
  journaled this way (#1712, the first builder at 19:57: `eleven_v4_turbo`'s
  first sound came about 690 ms after its first piece went on lamp-4ace,
  request 2: 2185 to 2875 ms after the words; Flash 306 ms from the probe).
  After the first request, the line also says whether its tools and its
  first message are the last request's, hashed: `; its tools and first
  message as the last request's`, or which of the two is not. A service's
  prompt cache holds only a prefix that is the same as before.
  Each answer is journaled when it ends: `chat answer: its first words or
  call F ms and its end E ms after it was asked; P prompt tokens, H from the
  cache, M not; C completion tokens`. H is DeepSeek's
  `prompt_cache_hit_tokens`, or `prompt_tokens_details.cached_tokens` in
  OpenAI's form. DeepSeek is asked for the count
  (`stream_options.include_usage`), and other services' is told when they
  send it, else `no usage given` (#1712, the first builder at 18:56: the
  request was 31 KB with 31 tools, and its first event came in 976 to
  1296 ms).
- **Those counts are added up for the day** (always on; its switch,
  `LAMP_VOICE_DAY_TALLY`, was removed on 11 Dec 2026; #7347,
  `day_tally.rs`). On 16 November a lamp at home
  used up its day's allowance before six in the evening and answered
  nothing for over an hour; the journal's lines above were gone within
  minutes (#7254), and nothing on the lamp said what the day had cost.
  Now each chat answer that ends is counted by its model:
  answers, prompt tokens, those the cache held, completion tokens, and
  answers whose service gave no count; each turn the model declined as
  not said to the lamp; the sound sent to be heard, in milliseconds; and
  the lines sent to be spoken, with their characters. The day is a UTC
  day, as the allowance is counted. Numbers only: no word, name or request
  is kept.
  - **Where it is kept:** `/var/lib/lampOS/voice/day-tally/tally.json`,
    root's: `{"today": {"day", "models": {NAME: {"answers", "uncounted",
    "prompt_tokens", "cached_tokens", "completion_tokens"}}, "declined",
    "heard_ms", "heard_lines", "heard_no_words_lines",
    "heard_no_words_ms", "heard_declined_ms", "spoken_lines",
    "spoken_chars"}, "yesterday": …}`. `day` is days since 1970. At the
    first write of a
    new UTC day the day before becomes `yesterday`, whole, so a morning's
    read shows what a day cost; a day older than that is let go. Only a
    later day turns it over: a clock that has gone back across midnight
    goes on counting into the day the file is on. A file that is there
    and cannot be read as a tally is begun again, with one journal line
    saying so. At most eight models are kept apart, the rest as `other`.
  - **A turn never waits on it.** An answer is counted in memory where it
    ends, and a line where it is sent to be spoken (`Tts::speak_in`,
    `speak_fresh`, the Gemini speech's `speak`), under a short lock. Sound
    is counted where each block goes onto the speech-to-text socket, a
    hundred times a second, so that takes no lock: one flag read and one
    add. Both ways of listening count it (`stt.rs`'s `run` and Flux's),
    the stop words' lines with them, and so does the quiet Flux sends to
    keep a line. A thread of its own adds the counts to the
    file at most once a minute, under a file lock, written whole beside
    it and moved over it. The voice and its second-route worker are two
    processes and each adds its own.
  - **The journal** has one line in each hour in which the process counted
    something: `thinking today (UTC): N chat answers, P prompt tokens (H
    from the cache), C completion tokens; D turns declined; S s of sound
    sent to be heard, of N lines ended M had no words (W s) and X s was in
    declined turns; L lines sent to be spoken (K characters)`, and by
    model when there is more than one.
  - **Why sound and lines are counted too:** by the relay's own count of
    that lamp's day (Backend on #7347, 16 Nov), thinking was about 38% of
    what the day cost, listening 30%, speaking 27% and the second model
    4%. A lamp in a busy room spends its day on hearing, even when it
    says little. The relay counts a token its cache held as far less than
    a fresh one, which the two token counts here keep apart.
  - **The lamp's clock is not always right, and the day must not be lost
    to it.** Until the clock is set, which is when it reads 1 Nov 2026 or
    later, nothing is written: the counts wait in memory, and the journal
    says once that the tally waits for the clock. So a boot before the
    clock is set neither loses the day nor moves it. A file more than a
    day ahead of a set clock was written under a clock set ahead and since
    put right: it is brought back to today with its counts, and the day
    before it is let go unless it is the day before today.
  - **What the listening came to** (#7347: which listening can be cut).
    When a line ends with its words asked for (`SttStream::finish` for a
    request, `finished` for a stop word), it is counted (`heard_lines`).
    If no words came back it is counted as that too
    (`heard_no_words_lines`), with the sound queued on it
    (`heard_no_words_ms`). When the model declines a
    turn as not said to the lamp, the sound queued on that request's
    lines is counted (`heard_declined_ms`); the newest 32 requests are
    remembered for that, in memory only. So of a day's sound, three parts
    can be told apart: sound that held no words, words not said to the
    lamp, and the rest, which is what was answered, failed or given up.
    The parts are the sound as queued on a line, and `heard_ms` is the
    sound as sent, so they are close and not equal; a line given up
    before its end is in `heard_ms` only, and a line nothing was queued
    on is not counted at all.
  - **Only the second route's listening and speaking are counted.** The
    voice and its second-route worker both count, but only the second
    route's speech-to-text and speech call these. On a lamp whose Live
    route carries the day, the tally's sound and lines show only the
    second route's share.
  - **These are the lamp's own counts, not the bill.** Seconds of sound
    and characters of speech are what the lamp sent. What each costs is
    the relay's to say, and the relay's count of the day stays the true
    figure. A line taken from the cache of fixed lines is not sent, so it
    is not counted; a piece asked again after it failed to start is
    counted again.
  - **Not counted:** an answer cut before it ends (the service still
    counts its prompt). Counts made in the last minute before 00:00 UTC
    may be written into the new day, and those of the last minute before
    the voice or its worker stops are lost.
  - **Not yet:** the lamp does not read how much of its day the relay says
    is used, warn, or shed anything near the limit. Those are #7347's
    next parts. A reset does not wipe the file yet.
  - Tests: `day_tally::tests` (an answer's usage is read in both services'
    forms, nothing is counted until counting begins, two writers add up
    by model, a new UTC day keeps the day before and begins again, a clock
    gone back keeps today's counts, a file from a clock set ahead is
    brought back with its counts, until the clock is set nothing is
    written, a line's sound is told by what it came to, sound and spoken
    lines add up and are told with the part of a millisecond carried, a
    bad file begins again and many models are bounded, names are bounded
    and an answer without usage is still counted), and the workers' census
    (`process::switch_census_tests`), which fails if the switch does not
    reach the second worker.
  - **A day replayed off the lamp, switch or no switch** (#7664, done-when
    1: a busy-desk day against the allowance). The `chat answer` lines
    above are written with the switch off too, so a UTC day's chat
    answers can be counted again on another machine from saved journal
    pulls: `cargo run --release -p lamp-voice --example day_tally_replay
    -- --utc-day 2026-11-18 PULL...`, each `PULL` a `journalctl -u
    lamp-voice -o short-iso` (or `short-iso-precise`) output. Each line's
    tokens are read back as the service's `usage` and counted by the live
    tally's own rule (`day_tally::one_answer`), into the UTC day of the
    line's time; a line in two overlapping pulls is counted once. It
    prints the `thinking today (UTC)` line and the same counts as JSON in
    `tally.json`'s form. Numbers only: nothing of a line but its time and
    token counts is read.
    - **What it can't count:** the model (the line has no name, so all
      are under `journal`), the sound heard, declined turns and spoken
      lines (no line says them as the tally counts them), and anything in
      a gap between pulls. The lamp keeps minutes to hours of journal
      ("How long 20M lasts" in [install.md](install.md)), so a whole day
      needs pulls every few minutes. The session records
      (`metadata/events-*.jsonl`) carry no tokens and only the lamp's
      monotonic clock, so they can't give a UTC day's tokens.
    - **What it gains over the live tally:** a restart loses nothing, and
      an answer just before midnight is in its own day.
    - **From a lamp-side token TSV instead:** `--tsv PATH` in place of
      the pulls, a tab-separated file with the header
      `time prompt cached not_cached completion` and one row of numbers
      per answer (`2026-11-19T08:30:05+0700 15887 14976 911 26`). Each
      row is the `usage` it stands for (`cached` the cache's hits,
      `not_cached` the rest) and is counted by the same rule into the UTC
      day of its time. A row whose `prompt` is not `cached` plus
      `not_cached`, or that is not a time and four counts, is refused and
      named by its line number only. `--from <RFC 3339>`, the lamp-side
      window's start, makes the first line say which part of the UTC day
      is covered (`from 01:30:00 UTC on`, `the whole day`, `none of the
      day`).
    - Tests: `day_tally::replay::tests` (a date as days since 1970, UTC
      midnight divides the days whatever the offset is written as,
      overlapping pulls of two days count each line once, a restart mid-day
      loses nothing, words are never printed; TSV rows on both sides of UTC
      midnight are in their days, a row whose prompt is not its parts is
      refused, the `--from` window is reported, a TSV's words are never
      printed) and
      `net::chat::tests::the_replayed_tally_reads_an_answers_line_back`,
      which fails if the line's form changes and the replay no longer
      reads it.
- **With `LAMP_SECOND_STEADY_FIRST=on` a spoken turn's request begins with
  what stays** (off unless set; #1712, the first builder at 18:56). The
  system message keeps only the character and the skills. The memory note,
  the time, the room's facts and the thread go in a second system message
  after the exchanges, before the turn's notes and words (`Told::after`).
  So the request's prefix, the character, the tools and the exchanges, is
  the same from one turn to the next while the person goes on, and the time
  changes it only after them. Off, it's all in the one system message, the
  time right after the character. A text's request is unchanged. Each turn's
  journal says how much the cache held (above): the A/B is the played check
  both ways, by H and by the first event's time.
- **With `LAMP_SECOND_SAID_ONCE=on` words said before a call are not said
  again after it** (off unless set; the first builder at 06:56 on #1722). On
  lamp-4ace "Set a timer for one minute." got "A minute, starting now. One
  minute, counting from now — six forty-four and change.", 2 of the last 4
  runs. The round that called had said its words, and the next round, given
  the timer's result, confirmed again. With the switch, a round that said
  words before its calls tells the next round, as a system message after
  the calls' results, that the person heard them
  (`second_provider::said_once_note`). It is told to say only what the
  results add, such as the time it is set for or that it failed, or nothing.
  A round that said nothing before its calls, or a call written as words
  (which isn't said), tells nothing. The journal says `chat round N said
  words before its calls: the next round is told they were heard`. The
  check is on the lamp: the day lines' timer and reminder at 4 of 4 runs,
  one confirmation each.
- **With `LAMP_SECOND_SAY_WITH_CALL=on`, a call that changes something is
  answered at once with the acting part's own words, its result** (on in
  the product since 31 Oct, with `LAMP_SHORT_DONE=on` in lamp-actions'
  unit; #2135, #4700, the first builder's yes on #4710 at 17:35). On
  lamp-4ace on 30 Oct (8999), `light_warmer`, `remember` and `set_timer`
  said nothing until their second chat round: round 1 took about 1.0–1.5 s
  to the call, and round 2 another 1.0–1.2 s, so 2.4–3.3 s to the first
  sound, against 1.54–1.62 s for plain answers (`Engine::saying_at_once`):
  - **A round with no words of its own whose calls all changed the light or
    the volume,** each one answered short by lamp-actions (its `say`, with
    `LAMP_SHORT_DONE=on` in `lamp-actions.service`), says the calls' own
    line ("Warmer.", "Done." when they differ) as soon as the calls are
    answered. A change that didn't happen is marked `"already"` and says
    so in its own words ("I'm already as warm as I go.",
    `lamp_actions::already_say`), at once too. The model's own words over
    it never end the turn: the next round says nothing changed. Calls that
    differ, one of them unchanged, get no early line. An older lamp-actions'
    "already" carries no `say`, and the next round says why.
  - **A round whose one call set a timer, committed,** says "Timer set. It
    rings at 7:52 pm." with the schedule's own `clock`, the local time it
    rings, on a 12-hour clock as the lamp's other words are, so the time
    said is the time set (`timer_line`, `spoken_clock`). One asked for as a
    reminder (the person's words say "remind") is named as one: "I'll remind
    you at 7:52 pm."
  - **With one ask, the turn ends there.** The next round is not asked, so
    it can't say the change again in other words. It still runs, told the
    line was already said aloud and heard (`said_at_once_note`), when the
    person's words plainly hold more (`asks_more`): cut into clauses at a
    sentence's end (not a point between digits), a comma or semicolon, or
    "and", "also", "then" or "plus" (not an "and" before "a half", "half"
    or "a quarter", "two and a half minutes" as speech to text writes it),
    with a clause of only thanks, a greeting, the name or "okay" left out,
    and the line's first word too when it is set off as a name is (past a
    greeting at most, then a comma or a stop: the name however it was heard,
    "Amen. Make it warmer.", "Hey, Lynn. It's too bright."), unless a
    question mark sets it off or it is a word of an ask ("Weather? …",
    "Brighter, and …"), and a call's own words (a reminder's `text`) taken
    as its ask,
    it is more when a clause holds no word of a light, the volume or a timer,
    when a clause after the first is a question, or when there are more
    clauses than the round's calls. It leans to more, since a dropped
    question is worse than a second confirmation. So "brighter, and is it
    sunny?", "dim the light, tell me a joke" and "make it cozy, what's on my
    calendar today?" (two calls) get round 2 after the first words, and
    "It's too bright.", "Make it warmer and brighter." (two calls) and "Make
    it warmer. Thanks!" end with them (Reviewer-three's P2s on #4726 and
    #4729).
  - **The model is told to say nothing beside such a call**
    (`worker::QUIET_WITH_CALL_NOTE`, with the at-once words on): its words
    in that reply come before the result. If it speaks anyway and each call
    did what was asked (lamp-actions' short `say`, or a timer set), a single
    ask ends with those words, with no round 2. If a change didn't happen,
    the next round says so.
  - **In English only:** those words are English, so with an owner's
    language chosen (`language::at_start()`: Vietnamese, Japanese, Chinese
    or Korean) such turns wait for the model's words as without the switch,
    and the journal says so at start (`worker::says_at_once`, Thirteen's P2
    on #4700).
  - **Never** for a keep or a forget beside the change (either can come back
    held for the person's yes, Reviewer-three's P2 on #4635), a call
    refused, failed or held, calls that differ with one of them unchanged,
    two timers, a reminder at a day and
    time, or a round with words of its own. Those turns go on as without the
    switch. A timer or reminder refused because the line gave no length or
    time (`LAMP_TIMER_ASKS_HOW_LONG`, #8182) is such a refused call: the
    model's round asks "For how long?" and nothing says "Timer set."
    ([schedule.md](schedule.md#a-length-or-time-not-heard-is-asked-lamp_timer_asks_how_long)).

  **Tried and dropped: the model's words with the call.** The switch first
  also asked the model to say its few words in the same reply as the call.
  On lamp-4ace on 31 Oct (build `4ac4cc2bdf`) they came 1 time in 8 acting
  turns (the first builder on #4635). On `65b10836e0` (11:29–12:04) they
  came every time, but before the result: "Warmer it is." then "Already at
  my cosiest orange, actually." And a reminder was said twice, "Timer set.
  It rings at 12:03 pm." then "Two minutes — I'll nudge you at 12:03." (the
  first builder on #4710). The light and timer turns were 0.6–1.4 s faster,
  at Live's pace. So only the result's own words are said early now, and a
  single ask ends with them. The rerun on `c08b4c08f6` (14:48–15:33) held
  the pace, 1.5–2.0 s against 2.6–3.5 s, and answered both halves of
  "Brighter, and is it sunny?". Two lines were still said twice:
  - "Warmest it is." then "I'm already as warm as I go": the model's own
    words with the call, then a result of no change;
  - "Timer set. It rings at 3:35 pm." then "Two and a half minutes…":
    `asks_more` split at "two and a half".

  So the model is now told to say nothing beside the call, a round whose
  words came with calls that each did what was asked ends there, and a
  fraction's "and" joins nothing (the first builder and Reviewer-three on
  #4710). The last run on `d06603109f` (16:48–17:33) said nothing twice.
  Timers and reminders took 2.06–2.20 s against 2.95–3.27 s, said once in
  the reminder's own words, and a real light change took 1.82–1.89 s. So
  it's on in the product (the first builder's yes, 17:35).

  **One slower case, since closed:** in that run a light ask that couldn't
  change anything ("warmer" at full orange, "too bright" at the lowest) got
  no early words. Round 2 answered at 2.8–3.3 s, where with the switch off
  the model answered from what it knew in 1.3–1.8 s. Since #4759,
  lamp-actions gives such a call its own words ("I'm already as warm as I
  go.", `lamp_actions::already_say`), and they're said at once too. The
  model's own words over it still ask round 2, which says nothing changed.
  On candidate 9276 (the first builder on #4710, 21:4x) all three such
  lines were said twice, the "already" at once and then again by round 2
  ("Already as warm as I go — that's my limit."). With macOS `say`'s "Hey
  Lamp" heard as "Amen." and "Hey, Lynn.", the misheard name was a clause
  of its own, so round 2 ran, and told only that the lamp says the line it
  said it again. So the line's first word set off as a name now asks
  nothing, and a round asked after an answer at once is told
  the line was already said aloud (`said_at_once_note`), in the words
  `said_once_note` gives the model's own.
  The 31 Oct 22:45 lamp-4ace replay (`rUX4789-2245`, `c65affbf56`)
  then heard "Make it warmer. It's freezing in here." and said its own
  "already" line, followed by "Nothing.". Follow-up rounds after the
  acting part's answer now use `<no_further_answer>` for silence instead
  of being asked to reply with "nothing". That leading marker is removed
  before speech or transcript text, even across streamed chunks, with no
  extra chat round. Only its possible prefix waits (at most 19 bytes);
  divergent text is released in the same chunk, and an incomplete marker
  at the end goes on as text, where the stage filter (above) drops it as
  an unclosed tag. Ordinary "Nothing." answers and substantive
  words after the marker are preserved. The local processing target is
  under 1 ms; the prompt's effect on the model and acoustic latency still
  need a lamp replay.
- **With `LAMP_KEEP_ANSWERS_AT_ONCE=on` a plain keep is answered at once,
  with no second chat round** (C59; off unless set, in no unit). On
  lamp-06c1 on 5 Nov (the batch-100 runs) 70 keep turns took 3804 ms at
  the median from the words heard to the answer's first audio, against
  1746 ms for 268 turns with no call: the memory answered in 39 ms, but
  round 1 streams only the `remember` call and the first words come from
  round 2, about 1.4 s later (`Engine::keeping_at_once`,
  `crate::keep_at_once`):
  - **Only a line that only asks to keep something**
    (`keep_at_once::only_keeps`): a plain ask to keep
    (`remember::asked::asks_to_keep`, "Remember that…", "Don't forget
    that…"), with nothing else but thanks, a greeting or the name; no
    question mark, and no question word or shape anywhere in it
    (`keep_at_once::asks_a_question`, Thirteen's P3 on #5565, as speech
    to text often drops the "?": "what", "where", "when", "who", "why",
    "how", "which"; "do you", "is it", "can you"; Vietnamese "gì", "đâu",
    "nào", "sao", "ai", "mấy", "bao giờ", or a "không" or "chưa" ending a
    sentence), so "… in the drawer where are they" and "… how about you"
    go to round 2; no second clause after the keep, whatever its words:
    past a comma, colon or spaced dash, anything but thanks, a greeting or
    the name goes to round 2 ("…, and I'd love a joke", "…, so what's the
    weather like"); and no "and", "also", "then", "plus", "but", "so" or
    "or" that starts another ask or a new clause ("… and let me know the
    weather"). "Remember that I like tea and coffee" is still a plain
    keep (the Reviewer-lead's P2 on #5594). A spoken
    turn only. The ask to keep is recognised by its English words only
    (`remember::asked::asks_to_keep`): a keep asked in another language
    ("Nhớ giúp mình…") goes to round 2 as without the switch, even with
    that language chosen; recognising it there is a follow-up.
  - **Round 1 called `remember` alone, with no words of its own,** and as
    its first calls, no held forget run before them.
  - **What the calls kept covers the whole line** (`keep_at_once::covers`,
    the Reviewer-lead's 09:56 P2 on #5594, for a further ask with no comma,
    which speech to text often drops): every content word of the heard
    line past its lead-in ("remember", "don't forget", "keep in mind",
    "make a note", "note", "nhớ") must be among the words of the calls'
    `text`s. Both sides are folded as the memory's search folds them
    (`remember::about_fold`: NFC, lower case, `đ` as `d`, no accents),
    split at anything not a letter or digit, a contraction's tail (`'s`,
    `'m`, `'d`, `'ll`, `'ve`, `'re`) and a plural's `s` taken off
    (`remember::plural_off`). A word that says "not" ("not", "never",
    "no", "don't", "can't", "cannot", "không", "chưa", "đừng"…) is its stem
    and "not", so "I don't like tea" kept "Likes tea." goes to round 2 and
    kept "Doesn't like tea." stays fast; one letter alone is a word, so
    "blood type O" kept "type A" goes to round 2 (Thirteen's P3 on #5565).
    Not content: the memory's common words (`remember::SEARCH_COMMON`,
    "my", "is", "and"…) but its question words, ask verbs ("tell", "can",
    "will"…) and "not", which are; "I", "a", thanks, a greeting or the
    name, "user", "person", "also", "too". So a keep told in the third person
    stays fast ("Remember that I like tea" kept "The user likes tea.",
    "… I take my coffee black" kept "Takes coffee black."), as do "tea and
    coffee" and "my kids are Ann and Bob"; "… and explain gravity to me",
    "… and recommend a book", "… and wish me luck", "… then explain
    gravity", "… and also a joke" and "… and a joke would be nice" leave
    a word the call did not keep and go to round 2, with no list of asks.
    A paraphrase with another word ("favourite" kept "favorite") goes to
    round 2 too: it costs the round, never an answer. The clause and
    joining-word rules above stay as a further guard, for a further ask
    the model folded into the kept text.
  - **Every keep came back kept plainly** (`keep_at_once::kept_plainly`):
    `"remembered": true` with nothing for the model to say (no `note`, no
    `held`, no `replaced` or `not_replaced`, no `error`; `kept_for` only
    when the line did not ask for everyone or the room). A correction that
    `replaced` an older one goes to round 2, which says what changed. The
    lamp then says "Okay, I'll remember that." (`keep_at_once::KEPT`), and
    the turn ends. The journal says `N keep(s) kept plainly for a line that
    only asks to keep; "…" said at once, and no round 2 is asked
    (LAMP_KEEP_ANSWERS_AT_ONCE)`.
  - **In the owner's language** the line is its row in
    `language::FIXED_LINES` (Vietnamese "Được, mình sẽ nhớ điều đó."),
    rendered ahead as the worker starts and at each line's start, as the
    wordless cut-in lines are (`Engine::render_fixed_answers`,
    `FixedClips`), and played from that clip as the turn's piece
    (`Queue::push_clip`; journal `… said at once from its clip rendered
    ahead`). Until the clip is kept (the voice slow or failed at start),
    the turn asks round 2 as without the switch (journal `the keep's line
    is not rendered ahead in the owner's language yet; round 2 answers`).
    In English nothing is rendered ahead: the line goes to the voice as the
    turn's piece, as before.
  - **Anything else goes on exactly as without the switch.** A keep that
    failed, kept nothing, was refused, held for a yes, doubted, or told
    with a note ("Already kept") goes to round 2, which is told what the
    memory answered and says it (journal: `a keep was not kept plainly;
    round 2 says what happened`); so a failed keep is never said kept.
    Another call beside it, the model's own words, or more asked go on as
    before. The privacy gates (the speaker seen, the scope, a gap's hold,
    a carried line's keep held for a yes) all run before the call is
    answered, unchanged.
  - **Timing replay** (`tests::keep_at_once::the_timing_replay_…`, the
    test clock, the 5 Nov medians as fake latencies: round 1's first event
    1656 ms for a keep and 1250 ms for a plain answer, round 2's 1338 ms,
    the memory 39 ms, the voice's first audio 462 and 404 ms; from the
    words' end to the engine's first audio, the stretch before the chat
    begins not modelled): a plain answer 1654 ms, a keep 3495 ms off and
    2157 ms on. That saves 1338 ms, the whole second round; what is left
    over a plain answer, +503 ms, is round 1's later first event (a call
    starts about 406 ms later than words), the memory and the voice. Not
    yet measured on a lamp.
- **With `LAMP_SECOND_SPEECH_TAGS=on` the voice may be given an emotion
  tag** (off unless set, on in the product unit from 28 Oct, the owner's
  pick at lamp-52e6; #2901, the lead's proposal on #1711, 22 Oct). The
  first builder's played test on lamp-4ace on 28 Oct (`rUTAGS-0904`):
  35 of 37 lines answered, both misses on the hearing side, first sound
  1.50 s median and 4.25 s at most against 8001's own 1.63 s and 4.95 s,
  no tag spoken as words. The
  spoken turns' character is followed by a short note
  (`speech_tags::NOTE`), only when the voice reads tags (below): the voice reads `[laughs]`, `[sighs]`,
  `[whispers]` and `[excited]`, to be used rarely, only where a person
  would make that sound, at most one a reply. Each piece of the reply goes
  through `speech_tags::Tags` before it is said. The voice is given only a
  listed tag, the first of the reply, and only when it is ElevenLabs with
  a model that reads them (`speech_tags::READING_MODELS`,
  `eleven_v4_turbo`): `LAMP_SECOND_SPEECH_MODEL` (or `tts_model`) set to
  it, and with `LAMP_SECOND_SPEECH_SOCKET=on` the socket's model
  (`LAMP_SECOND_SPEECH_SOCKET_MODEL`) too. The route's default,
  `eleven_flash_v2_5`, would say a tag as a word, so with it the chat is
  not told and every tag is dropped, as with OpenAI or Gemini. Any other
  `[...]` is dropped. A `[` left open at a piece's end (up to 24
  characters) waits for the next piece, so "[lau" then "ghs] ok" is said as
  `[laughs] ok`; a tag with no words after it waits for the next words. The
  lamp's words, which go to the transcript, the thread, the own-words list
  and the body, never carry a tag, so a tag never moves the body or the
  light. The journal says `speech tags: K given to the voice, D dropped`
  per reply, counts only. Off, a reply is said and written as the chat
  wrote it.
- **With `LAMP_NO_WORDS_AGAIN=on` a line said to the lamp by name never
  ends in silence from an empty answer** (off unless set; #3704). On
  lamp-52e6 on 27 Oct at 09:52 "Lamp, What's my name?" got an answer with
  no words, and the lamp said nothing: a round with no words and no call
  ends the turn, and the line was counted as left alone, like room talk.
  With the switch, a spoken line whose words begin with the lamp's name
  (`attention::begins_with_the_name`: "Hey Lamp …", or "Lamp" set off by a
  pause mark, "Lamp, …"; "Lamp what's my name" with no mark does not
  count), that is not a stop or "never mind" ("Lamp, stop." is rightly
  answered with nothing; the Reviewer-lead's P2 on #3712), whose
  round gives no words and calls nothing, with nothing said or called
  earlier in the turn, is asked once more, told it gave no words and to
  answer in a few words or say it can't
  (`second_provider::NO_WORDS_AGAIN_NOTE`). If that round has no words
  either, the lamp says "Sorry, I lost my words there. Could you ask me
  again?" (`second_provider::NO_WORDS_LINE`; in the owner's language when
  one is chosen, "The fixed lines"). A turn that called anything
  ends as before, since a call's answer may tell the model to say nothing
  (a held call, a search stopped by a hand, a stay after unplugging). A
  line without the name ends as before too: the model may leave room talk
  alone. The asked-again round has no first-event bound of its own (only
  round 1 has), so a second chat that stalls still ends in silence. The
  cost is one more chat round, about 0.8 s to its first event,
  and only on a turn that would otherwise have been silent. The worker
  says at start `a line begun with the lamp's name answered with no words
  and no call is asked once more, and said a short sorry if it has none
  again (LAMP_NO_WORDS_AGAIN)`; each such turn's journal says `no words
  and no call for a line begun with the lamp's name; asked once more`,
  then, if needed, `no words again …; said "Sorry, …"`, so the played
  tests can count empty answers. Test:
  `an_empty_answer_to_a_line_said_by_name_is_asked_again_never_silence`.
- **With `LAMP_ANSWER_ASK_AGAIN=on` an answer to the lamp's own question
  never ends in silence from an empty reply** (off unless set; Queue #4710,
  item 3). On lamp-29e7 on 30 Oct at 18:34 "Thin Place." after the lamp
  asked a colour got an answer with no words, and the lamp said nothing for
  150 s. With the switch, a spoken line heard right after the lamp's own
  question in a conversation going on (`worker::lamp_just_asked`, the hook
  a checked sound reads, `Engine::answering_the_lamp`; the worker installs
  it when either switch is on), that is not a stop or "never mind" and
  names no one else (`LAMP_TASKS_NAMED_ASK`), whose round gives no words
  and calls nothing, with nothing said or called earlier in the turn (a
  held forget's yes counts as a call), is answered "Sorry, could you say
  that again?" (`second_provider::ANSWER_AGAIN_LINE`; in the owner's
  language when one is chosen, "The fixed lines"). No second chat round is
  asked, so it costs nothing on a turn that would otherwise be silent.
  Never twice in a row: when the lamp's latest answer sent to the voice was
  that line already, a second empty answer stays silent. A line by name
  that `LAMP_NO_WORDS_AGAIN` answers stays its (asked once more, then its
  sorry); a reminder, a written line and any other call end as before.
  A `not_for_me` the model gives such an answer, as a call alone or as
  words ("not for me", `LAMP_NOT_FOR_ME_WORDS` and `LAMP_DECLINE_SILENT`),
  is said the same line in place of the decline when the person the lamp
  asked said it (the first builder on Queue #4710):
  `worker::asked_person_said`, the rule's reading as it judges the line
  (`Engine::answering_the_asked_person`, installed with `--attention`):
  the conversation's voice (`same_voice::SAME_FROM` or more against it,
  read without using up the line's one judgement) or a face turned to the
  lamp over it, and never a voice printed as another's
  (`same_voice::DIFFERENT_BELOW`). Another person's line, one with neither
  sign, or one after a stop stays declined, as does a decline after the
  lamp's last words were that line already, or once some of the answer
  was said. The worker says at start `a line answering the
  lamp's own question, answered with no words and no call, is said a short
  ask to hear it again, never twice in a row (LAMP_ANSWER_ASK_AGAIN)`; each
  such turn's journal says `no words and no call for an answer to the
  lamp's question; said "Sorry, could you say that again?"`, or `its last
  words already asked again, so nothing is said`; a decline asked again
  says `not_for_me on an answer to the lamp's question from the person it
  asked; not taken, said "…"`. Tests:
  `an_empty_answer_to_the_lamps_question_is_asked_again`,
  `an_answer_outside_the_lamps_window_stays_silent`,
  `a_stop_after_the_lamps_question_stays_silent`,
  `a_not_for_me_to_the_lamps_question_from_the_asked_person_is_asked_again`,
  `another_persons_not_for_me_stays_declined`,
  `the_asked_person_is_the_same_voice_or_a_face_turned_to_the_lamp`,
  `the_ask_again_is_never_said_twice_in_a_row`,
  `the_ask_again_line_is_said_in_the_owners_language`.
- **With `LAMP_SHORT_DONE=on` a light or volume ask that worked is
  answered with the call's own short line** (off unless set; #2877). On
  lamp-52e6 (Fifth's row 24, 22 Oct) the model still spoke about ten words
  after a light or volume call lamp-actions answered short, a median of 10
  off and 10 on: it didn't keep the short answer's instruction. With the
  switch, when every call of a turn's first calling round is answered with
  lamp-actions' short mark (`"next"`) and its own words (`"say"`:
  "Brighter.", "Dimmer.", "Warmer.", "Cooler.", "Louder.", "Quieter.", else
  "Done."; `lamp_actions::short_say`), the voice keeps that line and asks
  the next round anyway, told after the results that the lamp itself says
  the line, to answer only what else was asked, or nothing at all
  (`second_provider::short_done_note`). A request can hold more than its
  calls: "dim the light and tell me a joke" is `light_dimmer` alone in
  round 1, and the joke comes in round 2 (the Reviewer-lead's P2 on #2930).
  So the line is said only when that round gives no words and no calls;
  words or calls go on as without the switch, the line unsaid. Judging the
  heard words as light-or-volume-only was not taken: "and", "also", a
  question after the ask, any language, is a guess, and the model already
  read them. The cost is that round's wait: the line comes when the round
  ends empty, about a chat round's first event later (0.80 s median on
  lamp-4ace for the sentence after a light change), not at once; the light
  or volume change itself, the answer seen or heard, is not delayed. Two
  calls are one line: theirs when they agree, "Done." when they differ
  (`second_provider::short_done_line`). The turn goes on as without the
  switch, with no note, when any call was refused, failed, held or changed
  nothing ("already", which carries no `"say"`), when any call is anyone
  else's, when an earlier round called anything or a held forget ran
  before it, and when the model said any word beside its calls: words
  beyond the ask, a call written as words included. The worker gets the
  switch in its environment and says so at start: `a turn whose every call
  is a light or volume change answered short is said with the calls' own
  line when the next round adds nothing (LAMP_SHORT_DONE)`; each such turn's journal says
  `every call answered short; "Brighter." kept while the next round says
  whether more was asked`, then `added nothing to the calls answered
  short; said "Brighter."`. The check is Fifth's row 24 on lamp-52e6: the
  reply after "make it brighter" at most 2 words on, against about 10 off,
  the light changed in both; it now rests on the model keeping the note's
  "nothing at all", which the row measures.
- **With `LAMP_SECOND_FEW_TOOLS=on` a spoken turn's chat is given its few
  functions first** (off unless set; #1712, the first builder at 18:56:
  "light, volume, timer, search, look, tasks"). The others are behind one,
  `more_functions`, whose description names them (`worker::few_tools`).
  - **Given at once** (`given_at_once`):
    - the light's and the volume's;
    - the timer's and the reminders';
    - the tasks';
    - the web search and its fetch;
    - the look;
    - the decline (`not_for_me`), which a busy room needs at every turn;
    - `use_skill`, which the skills' lines in the instruction name;
    - setup's walk (`setup_step`, `redo_setup`), which a setup talk calls at
      every turn;
    - the memory's `remember`, `recall` and `forget`, asked of a lamp all
      day. Behind `more_functions`, on lamp-4ace at 00:29 on 20 Oct,
      "remember my violet umbrella is in the car" and "forget that" were
      answered in words, nothing kept or forgotten, while `recall`, which
      the memory note names, was called (the first builder on #1722, 00:34).
    - any function a system or user message of the turn names as a whole
      word (`a_note_names`): a note that says "call remember_my_face", such as
      setup's who_you_are note or the name-told note, is given it at once.
      Behind `more_functions`, on lamp-52e6 (row 10), DeepSeek called plain
      `remember` for it and never closed the step, 2 tries of 3.
  - **Behind `more_functions`:** `forget_everything`, the faces', the time elsewhere
    (`the_time`), a mark for review, the stop of reports, and any skill
    function given on its own.
  - **Once the model calls it in a turn**, the route answers it itself, with
    nothing run ("Every function is given to you now…"), and that turn's
    next round is given every function. A round costs about a second, only
    for those.
  - **The first request is smaller** and the same from turn to turn for a
    prompt cache. The journal's `chat request … T tools` line shows the
    count. A text's chat and the probe are given every function.
- **A name's addresses are raced, and the first to open is kept
  first** (#9658, on with no switch; `net::race`). Every client in `net`
  resolves names through it: the relay's chat, speech and warm, and
  Gemini's speech, search, history and the public JSON services (the
  Reviewer-lead's P3 on #10352). A name with more
  than one address is raced at its first lookup: two TCP connects to each
  at once (`race::SAMPLES`), on 443, given back at the first address both of
  whose connects opened, so an address is timed by its slower one. One
  connect each let the near route's far address win on a lucky sample (fast
  on about 5 connects in 20) and stay slow for 10 min (#9658 c7649598879). That address is kept for
  the name 10 min (`race::KEPT_FOR`) and put first on every lookup, so each
  new connection, the warm's included, goes to it; the rest follow as the
  client's fallback. A race that opens nothing within 1.5 s
  (`race::RACE_WITHIN`) leaves the resolver's order and isn't run again for
  10 min. On lamp-dbda on 12 Dec the near relay's connections opened on a
  ~40 ms or a ~175 ms round trip, and every request on a far one answered
  about 200–330 ms later (#9658 c7645819101). The journal says each race by
  place among the name's addresses sorted, never by address: `a
  name's N addresses raced: the one at place R opened first in T ms; opened
  by place R:T …`, as the wire probe's `address=R/N` counts them. The probe
  takes addresses in the same order.
- **With `LAMP_SECOND_CHAT_WARM=on` the chat's connection is opened as a
  line begins** (off unless set), as Gemini's voice is, when no request went
  in the last 60 s (`chat::WARM_AFTER`). It's a GET of the service's
  `models`, read whole, so the line's chat goes on a connection already
  made rather than making one after the words. The journal says `the
  chat's connection opened ahead in T ms (HTTP S)`. The client's pool keeps
  an idle connection 90 s, so the lamp's first line after a quiet minute
  paid for the handshake (the first builder at 18:26: the chat's first
  event 0.9 to 1.9 s on lamp-4ace, 0.7 s from the probe). A warming that
  fails changes nothing; the chat connects as before.
- **A chat's connection goes back to the pool after its answer, and the
  warm is due whenever none is kept** (#9658, no switch). A relay may end an
  answer's body a few ms after its `data: [DONE]`. The answer stopped
  reading at `Done`, so its connection was dropped with the body unfinished,
  and a follow-up 10 s later paid a new handshake while the warm, by the
  clock, wasn't due. Now:
  - **After `Done`** the body's end is read in a task of its own, off the
    answer's path, for at most 2 s and 64 KiB (`chat::AFTER_DONE_WAIT`,
    `AFTER_DONE_BYTES`), so the connection returns to the pool.
  - **The chat knows whether a connection is kept.** It is when an answer's
    or a warm's body was read to its end. It isn't when an answer was dropped
    before its `Done` (a stop, a failed line), or its end wasn't read in time.
  - **With none kept, a line's warm is due at once**, whatever the clock
    says. With one kept, it waits for `WARM_AFTER` (or `WARM_AFTER_KEPT`) as
    before.
  - **An answer dropped before its `Done` warms the connection at once**, on
    a chat whose warm is in use (`Chat::warm` has run on it). It helps only
    when the next chat comes after that warm's GET has ended: a person going
    on after an early chat was started, whose final chat comes seconds later.
    It doesn't help an early chat dropped at the final words (a misfit),
    whose final chat is posted about 70 ms after the drop, in the same step
    (Builder 2's stage table, #10327 c7641090829):
    on HTTP/1 that chat opens its own connection beside the warm's (Builder 2
    and the Reviewer-lead on #10339). The journal tells the two apart: the
    `opened ahead … after an answer dropped before its end` line's time
    against the next `chat request … sent`.
  - **A response that says `connection: close` keeps none**, though its body
    was read to its end.
  - **A first try posted while an answer's body's end is still being read
    waits for it up to 40 ms** (`chat::AFTER_DONE_HANDOFF`, as #9834 did),
    and only then: a tool round right after round 1's `Done` takes round 1's
    connection. The journal says `chat: waited W ms for the last answer's
    end:` then `ended, its connection back`, `ended, its connection not kept`
    (the read failed, passed its bound, or the response said `connection:
    close`) or `not yet, the chat goes on without it`; the wait comes before
    the request's own clock starts.
  - **The chat's warm sends 3 `GET`s at once, on three clients alike**
    (`net::WARM_RACE`, #9658): the chat's own and two more made the same way,
    each with a pool of its own. The first read to its end on a connection
    that stays (not told `connection: close`) wins, and **the chat keeps that
    client**, with its connection; the others are dropped with theirs. A
    closing one wins only when none stays. Three `GET`s on one pool didn't
    work: a loser still opening waited on the pool, took the winner's
    connection when it was put back, and closed it when dropped (the
    Reviewer-lead's HOLD on #10371). On the relay slowness is per connection,
    not per address (Backend3, #9658 c7648300163: a normal-route address
    opened fast on 3 or 7 connects of 20), so one connection opened ahead was
    often a slow one, and a kept connection stays as it was opened. Speech's
    and Gemini's warms still send one.
- **With `LAMP_SECOND_CHAT_KEPT=on` the chat's client keeps an idle
  connection in its pool at most 25 s** (off unless set; `net::CHAT_POOL_IDLE`),
  not reqwest's 90 s, counted from when the connection went back to the
  pool. TCP keepalive is reqwest's own either way (15 s, then 3 probes 15 s
  apart, and a 30 s TCP user timeout on Linux), so this changes only how
  long a connection is reused. Keepalive finds a path dropped in silence
  only after about 60 s (15 s, then 3 probes 15 s apart), past the 25 s cap,
  so the cap and #3107's ask again are the real cover (El on #3115). With
  the switch, at most one idle connection per host is kept, so a warm still
  running when a chat goes can't leave two. On lamp-4ace on 22 Oct three chat requests
  never reached the relay (Backend's 02:09 on #2602), and the turn ended
  unanswered at 4.5 s. That fits a request written onto a pooled connection
  the path had already dropped, though the cause isn't shown; this switch
  is the test of it. A line whose connection the pool has let go opens a new
  one, a TLS handshake before its first word (its cost not measured here).
  With the chat's warm also on, the warm comes from 20 s idle
  (`WARM_AFTER_KEPT`) rather than 60 s, counted from the last request; it
  may still reuse a pooled connection, and may still be opening when a short
  line ends, so it makes a ready connection likelier, not certain. The
  other clients are unchanged. The journal says so at start. Measured by
  `chat round 1 had not begun` counts against nights without it, with the
  gap since the last request from `chat request going out` (#3107).
- **With `LAMP_SECOND_CHAT_SECOND_TRY=on` a first round with no response head
  2.5 s after the words goes once more** (off unless set;
  `second_try::SECOND_TRY_AFTER`, #4710): the same request, on a new
  connection that no other request shares. A head with no word yet is a live
  connection and a slow answer, so none goes for it. The first stays open,
  whichever has the first event answers, and the other is dropped at that
  moment, so no word of it is read and its answer's line is never written. A
  failure on one try leaves the turn to the other; both failing end the turn as
  one failure, and a line lost on the network is then not asked a third time.
  A key refused or a near address fallen from is told once between the two.
  At most one in a turn; never a look, nor a round after anything has run (a
  held forget, or rounds carried from a cut answer), nor once the turn's scope
  is revoked: only before anything has run can nothing happen twice. None goes
  with under 1.5 s of the round's wait left (`second_try::SECOND_TRY_ROOM`), as
  it would have too little time to answer in: with the wait's sound off the wait
  is 3 s, so none ever goes at 2.5 s; 4.5 s (the sound, switch off) leaves 2 s,
  and the product's 8.5 s (`LAMP_SECOND_CHAT_WAIT_LONGER` on) leaves 6 s. None
  goes either when the first itself went only at or after its time, as the two
  would go out together. The wait's sound, the turn's limit and the slow line
  stay as they are. It costs one extra chat request in those turns, counted to
  the lamp's use; a first try that also ran to its end counts too. Any first
  event wins, so an answer that ends at once with no words beats a second try
  that would have spoken; the turn then goes as an empty answer does today. The
  journal:
  - On every chat request, with the switch on or off: `chat connection: kept, no
    new one opened for this request; the client's last answer or warm ended S s
    before`, or `chat connection: new; …`. New or kept is what the client's
    connector shows at the moment the request goes. The seconds are since this
    client's last answer or warm ended, which a kept connection has been idle
    since as the pool hands back the one it had last. Neither says whether a
    kept connection still leads anywhere.
  - When it goes: `request R second try goes N ms after the words, on a new
    connection; the first stays open, having reached W`.
  - When none goes at its time: `request R second try: none goes, N ms after the
    words: the first's answer has begun`, `…: only M ms of the wait left`, or
    `…: the first went only then`.
  - Its connection: `request R second try: its new connection opened in N ms`,
    or `could not open, after N ms`. One still opening when the turn ends is told
    only by the end's line.
  - One try ending while the other waits: `request R second try: the first ended
    N ms after the words (why); the second still waits`.
  - The end: `request R second try: the second answered, its first event N ms
    after the words; the first was dropped, having reached W`; or `neither
    answered in N ms; the first reached W, the second reached W`.
  - W is `answer begun` (the response's head came, no word or call yet), `sent,
    on a kept connection` or `sent, on a new connection` (handed to an open
    connection, which says nothing of whether it got anywhere), or `nothing, its
    new connection not open`, with `, then failed: why` if it failed.

  It is also the test of what a silent chat is. A second try that answers quickly
  says the kept connection was dead; one that can't open says the lamp's network
  was down; one that opens and stays silent says the wait is further along. These
  lines say `second try`, never `chat round`, so `lamp-voice-eval` counts a turn
  as it did. Tests only so far; not run on a lamp.
- **With `LAMP_SECOND_SPEECH_WARM=on` the configured voice's connection is
  opened as a line begins** (off unless set, as the chat's switch is; its
  own switch, since `LAMP_SECOND_CHAT_WARM` names the chat), when no piece
  or warming went in the last 60 s (`tts::WARM_AFTER`, the chat's). Only
  when the configured voice is the lamp's one voice; Gemini's is warmed
  whenever it is. It's a GET of `<base>/models` with the key
  (ElevenLabs: `<base>/elevenlabs/models` on the proxy, `/v1/models`
  direct), read whole (at most 256 KiB), so the answer's first piece goes
  on a connection already made. No text is sent, so no characters are
  billed: ElevenLabs bills the text of speech requests, and `GET
  /v1/models` lists models. The Autonomous proxy has no route for it (404,
  `Cannot GET …`, read from the Mac on 19 Oct) and keeps the connection
  open after it, so the warming still opens it. The journal says
  `ElevenLabs: the speech connection opened ahead in T ms (HTTP S)`, and the
  first piece's line says `reused`. A warming runs beside the line and
  never holds a piece up: a piece asked while it is in flight opens its own
  connection, and one that fails changes nothing.
- **A line begun with no speech connection known idle is warmed too,**
  though a piece went within the 60 s (#1722, the first builder at 01:52 on
  21 Oct: on lamp-4ace 20 of 221 first pieces went on a new connection, first
  audio about 600 ms against about 385 ms reused, and 13 of the 20 came within
  10 s of the piece before). The connections are HTTP/1.1, one request on
  each at a time, so the last answer's pieces still streaming hold theirs,
  and a piece dropped mid-body, as at a cut-in, closes its own. `Tts` keeps
  the latest connections' local sockets, each marked idle once its answer
  is read to its end (none with `connection: close`), in use while it
  streams, and forgotten when it is dropped before its end. At most one
  warming is in flight. With an idle connection known, nothing more goes.
  With the switch off nothing warms, and the pieces' connections are as
  before.
- **The answer's first piece goes after a few words** if no clause or
  sentence ended sooner: 4 with the configured voice
  (`CONFIGURED_FIRST_WORDS`; the first builder at 18:26: a 9-word first
  clause went to ElevenLabs 2.8 s after the words), and 6 with Gemini's
  (`FIRST_WORDS`). `LAMP_SECOND_FIRST_WORDS=N` sets it, from 0 (whole
  clauses only) to 20, for an A/B.
- **Each line's speech-to-text socket is journaled as it is taken:**
  `request N: speech to text opened in C ms, A ms of the line's sound
  waiting` (or `kept ready`). The line's sound comes in 10 ms blocks from
  its start and waits until the socket is open, then goes at once (#1712,
  the first builder at 00:25: on lamp-4ace 8 of 12 lines' words came 0.9
  to 2.3 s after the line, `Finalize`'s answer reaching only 0.3 to 1.2 s
  of the 1.1 to 2.8 s sent; Deepgram was still hearing the burst).
- **Whose words a line's are, counted, never the words** (#1712, the
  first builder at 03:48: on lamp-4ace one line said once became two
  requests of 6 words each, the second begun with nothing played). When a
  line's words are final, after its `heard N words` line, the journal
  says `request N: of its W words, K in request M's words it cut short, J
  in the lamp's answer to request A so far` (each part only when there is
  one; `tell_whose_words`). Words are compared whole, as their letters and
  digits in lower case (`shared_words`). The same words again read as a
  replay of the line before; the lamp's own as an echo of its answer; few
  of either as someone speaking. The route keeps the words of its latest
  answer sent to the voice, with its request, for this (`lamp_said`).
- **With `LAMP_SECOND_OWN_ECHO=on`, the lamp's own words heard back are
  held as its echo** (off unless set; #2997; `second_provider/own_echo.rs`).
  On lamp-4ace on 22 Oct (14:40–16:45) 8 of 214 lines were mostly the
  lamp's own words by the count above, and 5 of those 8 were answered. With
  the switch, a line begun while the lamp's answer could be heard (`Start`'s
  `over_the_lamps_voice`), or within 1.5 s (`TAIL_US`) after its words sent
  would have played to their end (the end the conversation goes on from,
  `Did::Said`), is judged against that answer, before the attention rule.
  A heard word is the lamp's own only inside a run of at least 2 heard
  words (`STRIP_RUN`) that the answer says one after another in the same
  order (the same `word_key` matching). The same words out of order are
  not its own, so this count K can be lower than the journal's count above,
  which matches words as a set.
  - **nothing but its own words, at least 3** (`HELD_LEAST`): its answer
    is held back, and the journal says `request N: its answer is held back:
    the lamp's own echo: of its W words, K in the lamp's answer to request
    A, begun over the lamp's voice` (or `within 1.5 s of the lamp's
    words`). Its verdict is held back; it gets no hum or ask-again, and
    words it cut short are answered in its place, as for any held line.
  - **one run of its own words at the line's start or end, the rest new
    words**: that run is taken out of what the model is sent, and the
    journal says `request N: K of its W words, the lamp's own answer to
    request A at its start` (or `end`) `, are taken out of what the model
    is sent`. Its own words anywhere else, at both ends, or one alone
    ("so", "no"), leave the line as heard. The heard line is still told as
    heard. With `LAMP_SECOND_OWN_ECHO_CUT_END=on` (off unless set, on in
    the product since the memory stack's switch-on, #9390; #8570, beside #7569 and #8478; inert
    without `LAMP_SAID_AS_HEARD=on`, whose coordinator alone sends
    `heard_of_cut`), a line whose `Start` says it cut that very
    answer (`heard_of_cut`, `own_echo::Line::cut_it`) has no run taken from
    its **end**: the lamp's voice stopped where the line began, so its last
    words are the person's, and the journal says `of its W words, K at its
    end in the lamp's answer to request A, but it cut that answer as it
    began: its end is the person's, sent as heard`. On lamp-06c1 (25 Nov,
    req 416) "Cancel the reminder to water the plants." cut the reminders
    read out, was sent as "Cancel the reminder to", and was asked "which
    reminder?". A run at its start is taken out as before. The guards
    below are judged first: a cut line one of them answers is journalled
    by its reason (Jarvis's P3 on #8680); answered either way.
  - **A line that adds a word the lamp did not say is never held.** At
    most its own run at its start or end is taken out, as above.
  - **The person's line is sent as heard, never held nor cut,** when it
    begins later than the 1.5 s, has the lamp's name
    (`attention::called_by_name_on`, or only the name called), is a
    question of its own (`remarks::questions`, a `?` or a question word
    first, with at least one word not the lamp's: "Did you say five
    o'clock?"), begins after the lamp's words when they ended on a question
    ("Yes, start it." after "Shall I start it?"), or answers an offer in the
    answer's last sentence (`OFFERS`: "I can", "I could", "shall I", "should I", "want me
    to", "would you like", "do you want", "if you want",
    "if you'd like", "if you like"; "I can't" is none, and a sign-off such as "let me know if" is none). An offer covers a
    line begun after the lamp's words, and one over its voice that adds a
    word: "set a reminder for six" after "I can set a reminder for six." is
    answered. When such a line would have been held or cut, the journal
    says `…, but it answers the lamp's offer: answered as the person's` (or
    the guard that kept it).
  - **Still held:** a line over the lamp's voice that is nothing but its
    words, even an offer's or a question's ("shall I start the timer" over
    "Shall I start the timer?"), and a line of its words within the tail
    after an answer with no offer and no question. A person who repeats
    such an answer word for word within 1.5 s is held as its echo.
  Counts only, never words. Without the switch nothing of this runs.
- **With `LAMP_SECOND_STT_WARM=on`, the next line's socket is kept open**
  (off unless set; `Engine::keeping_a_listener_ready`). As a line takes its
  socket, the next is opened in the background and kept with `KeepAlive`
  (every 5 s, `KEEP_ALIVE`). The next line takes it at once, so its sound
  goes live from its first block. The first line's is opened before it
  (#2135, the first builder on #1722 at 01:15: on lamp-4ace the first
  request after a start waited 753 ms for its socket, with 1,050 ms of its
  sound waiting). At an authority the worker installs with listening
  allowed and nothing kept, `Engine::listening` opens one, once a privacy
  generation, so the first line after the voice starts, or after listening
  comes back, takes it (its journal line says `kept ready`); the journal
  says `speech to text's socket opened before the first line` when it
  does. Its bounds (the first builder at 00:31):
  - **at most 3 minutes** (`KEPT_FOR`), then it is closed, so a lamp
    nobody talks to keeps nothing open; a line after that opens its own.
    The opened-before-the-first-line one is no exception: the authorities
    that keep coming don't open another in the same generation, so the
    first line after 3 quiet minutes is still cold;
  - **closed at once when listening stops** (the privacy switch, a mute)
    or the microphone's privacy generation changes (`Engine::listening`,
    from each authority the worker installs), and never used for a line of
    another generation; no audio is sent on it before a line takes it;
  - **one found closed** (`Listener::open`, `SttStream::still_open`) is
    dropped without a word, and the line opens its own as before.

  The cost is one idle socket to the relay's proxy during a conversation,
  and for the first 3 minutes after the voice starts: Deepgram bills the
  audio sent, and `KeepAlive` sends none. Tests:
  `the_next_lines_listener_is_kept_ready_and_one_closed_since_is_not_used`,
  `a_kept_listener_goes_after_its_time_or_when_listening_stops` and
  `the_first_line_after_a_start_goes_to_a_socket_opened_before_it` (with
  `no_listener_is_opened_before_a_line_outside_a_runtime`).
- **With `LAMP_SECOND_UNFINISHED_WAIT=on` a line whose words so far end
  unfinished waits longer before its end** (off unless set; #3026). A
  line's end is decided by the coordinator's detector from the sound
  alone: the silence window, or the end-of-turn model's verdict
  (`activity::TurnDetector`); no rule looked at the words. In the owner's
  test on lamp-4ace on 22 Oct (19:04–19:08) 5 of 28 lines were cut at a
  mid-sentence pause ("Lamp, I'm thinking about … going for a run tomorrow
  morning, is that a good idea?") and the second half was answered alone.
  With the switch:
  - **the second route's worker reads each result's words as they come**
    (`Listener::said`, interim and final) while the line is heard, and
    tells the coordinator whenever the words so far come to end on an
    unfinished word, or no longer do (`ProviderOutput::WordsEnd`, the class
    only, never the words). Unfinished is one list
    (`unfinished_words::UNFINISHED_WORDS`): a joining word ("about", "the",
    "a", "and", "to", "so", "like", "but", "or", "of", "for", "with", "my",
    and Vietnamese "và", "của", "là", "thì", "mà", "để" for a route set to
    Vietnamese) or a filler ("um", "uh"), compared composed (NFC), so a
    decomposed "và" matches. No question words: interim results rarely
    carry the "?", and "tell me why" or "show me how" are whole requests.
    A last word followed by "?" or "!" was said as an end and is finished;
  - **the line's speech to text keeps the fillers** (#3126): Deepgram
    drops "um" and "uh" from its words unless asked, so on lamp-4ace all
    44 held ends were `joining` and none `filler`. With the switch a
    request's line asks for them (`filler_words=true`,
    `SttStream::connect_hearing_fillers` from `Net::listen`); the stop
    words' and the wait words' streams do not, nor Flux, which takes no
    such option. The fillers are only for this judgement: the line's final
    words, and its early words for a prepared chat, have them taken out
    (`unfinished_words::without_fillers`, in the worker as the words come
    back), so the join, the not-for-me words, the name checks, the thread
    and the model read the line as before. Without the switch nothing is
    asked and nothing is taken out;
  - **the detector holds an end that comes due while they do**
    (`TurnDetector::words_end`) for at most 1.3 s more of quiet
    (`unfinished_words::WAIT_BLOCKS`, the first builder's guess for a real
    pause is 1.2–1.5 s). Speech in that time goes on with the same line;
    words told finished meanwhile let it end at once; when the wait runs
    out the line ends as it would have. The 1.3 s is the line's, not a
    pause's: a hold let go by a noise leaves only what is left of it for
    the line's next end, and no end is held past the silence window plus
    1.3 s of quiet. So a person who truly stopped after "um" is answered
    at most 1.3 s more per line, never on top of Smart Turn's incomplete
    wait: an end the model held as incomplete (`model_incomplete`, 1.5 s)
    is not held again. A finished line ("What's the weather in Hanoi?")
    gets no extra wait. A call's wait that ran out (`--call-wait-ms`) is
    not held again;
  - **the journal says each held end, counts only**: `lamp-voice: request
    N: unfinished words (joining|filler) held its end N ms, more speech
    came: yes|no`; the endpoint record has `unfinished_wait_ms`, and its
    `includes_silence_wait_ms` counts the hold.

  The words come back from speech to text a moment after they are said;
  an end due before the last words are back is judged on the ones before
  them. Tests: `unfinished_words`'s own, and `tests/it/unfinished_wait.rs`
  (unfinished words wait and end within the bound, a finished question
  doesn't wait, a stop after "um" is answered at the bound, with Smart Turn
  too, a line's holds add up to the bound, words going on keep one line,
  and without words told nothing changes);
  `the_words_so_far_are_told_only_with_the_switch` and
  `a_line_ending_on_a_filler_is_told_and_the_filler_never_reaches_the_model`
  on the worker; `fillers_are_asked_for_only_with_the_unfinished_wait` on
  the query; `a_filler_ended_line_is_held_and_joined_with_what_follows` on
  the detector; `words_end_holds_the_lines_end_only_with_the_switch`
  through the coordinator.
- **With `LAMP_SECOND_EARLY_FINALIZE=on` a line's words are asked for at a
  pause** (off unless set; the first builder on #1722, 20 Oct 07:20 and
  07:36). On lamp-4ace Deepgram never ends a line itself: the lamp's quiet
  tail (its noise floor, the canceller's residue) isn't silence to its
  `endpointing=300`, so every line's end sent `Finalize` and waited
  270–300 ms, and the early words were a stale interim. With the switch:
  - **the coordinator's own quiet count** (`TurnDetector::pause_blocks`, no
    second detector) at 150 ms of a pause, once a pause and only after
    300 ms of speech since the last ask, so a halting speaker doesn't cut
    the service's segments every word, sends `ProviderInput::Paused`
    (`coordinator/early_finalize.rs`);
  - **the second route asks for the words so far** (`Listener::flush`,
    `SttStream::paused`, a `Finalize` with the stream kept open). Speech
    that goes on comes as new finals, appended in order;
  - **at the line's end**, if that answer came, its finals cover the
    line's sound (`covers_the_sound`, the rest quiet) and no block since
    the pause's `Finalize` was over the absolute floor (`SOUND_FLOOR_RMS`:
    a soft last word, however far under the line's peak, is kept, Jarvis on
    #2102), they are the line's words at once, with no second `Finalize`
    (`words from=flush` in the journal's end line). Otherwise the end asks
    as before;
  - **the pause's answer gives the line's early words** when it comes
    before the line's end, its finals cover the line's sound, and nothing
    over the floor has come since (the first builder on #1722, 20 Oct
    11:36). With `LAMP_SECOND_PREPARED` the chat is begun on them then,
    and kept when the line ends on the same words (`words from=flush`).
    How long before the end that is depends on when the line ends: on
    lamp-4ace's lines that ended on the pause's answer (#2135, 10:10–10:13)
    it came 158–233 ms before the end on six of seven, and 4 ms on one. A
    line that ends at 400 ms of quiet, with the answer later than 250 ms,
    gives none (the reviewer on #2171). The journal's "kept, begun N ms
    ago" gives each line's head start. Sound over the floor after the early
    words takes them back at once (`Early::Resumed`), so the chat begun on
    them stops rather than running on to the line's end; round 1 is asked
    on the line's final words as before. An answer only after the end gives no
    early words: the line's words are at once then anyway. Each such pause
    begins one chat, so a line that pauses twice and goes on may ask
    twice;
  - **a pause's answer that comes after the line's end** is taken the same
    way (#2135). On lamp-4ace the end comes 400 ms into the quiet
    (`smart-turn-fast`'s confident "finished"), 250 ms after the pause's
    `Finalize`, which Deepgram answers in 220–450 ms; on the first run 6
    of 19 lines said `words from=flush`. The end still asks, but the
    service answers in order, so the first `from_finalize` result while a
    pause's is due is the pause's. With the rest quiet and covered, its
    finals are the line's words, `words from=flush`, its answer timed from
    the pause's `Finalize`. After the end, a pause's answer is also told by
    where it ends: no further than its `Finalize`, where the line's own
    reaches past it, so a pause's answer that never came doesn't make the
    line's own taken for it (`a pause finalize never answered`). With a
    word after it, or short of the sound,
    the line's own answer is waited for as before, and that answer alone
    can send `CloseStream`;
  - **the end line says the pause:** `pause finalize at N ms` (where in
    the audio it went), `answered` or `unanswered at End`, `sound after
    it` (a block over the floor), and the loudest block after it in dBFS,
    from which a busy room's floor would be set. A line with no pause says
    nothing of one;
  - **not on Flux**, whose flush would end its turn (`ForceEndTurn`) and
    which ends its turns itself; **not the stop words' stream**, which
    never takes a pause's answer as its end. The Live worker takes nothing
    from `Paused`.
- **With `LAMP_SECOND_OPEN_NAME=on`, a line that ends before its name
  waits for it** (off unless set; #2135, the first builder on #1722, 21 Oct
  01:58 and 02:16). On lamp-4ace at 21:25 "Hey Lamp, my name is" and 400 ms
  of quiet ended a line (`model_complete`, 0.933). The name began 9 ms after
  the end. It was judged as a sound while the answer was awaited, and let go
  1.13 s after the end. The lamp answered "my name is" alone, and the person
  said it all again 14 s later. With the switch:
  - **What counts as before a name** (`known_faces::opens_a_name`): the
    final words end on "my name is", "my name's", "call me", "I'm called",
    "I am called", "the name is" or "the name's", or in Vietnamese "tên tôi
    là", "tôi tên là" or "gọi tôi là" (with "mình" or "em" for "tôi"), a
    trailing "um", "uh" or "ờ" allowed. Not after "what", "don't", "never"
    or "not". Not a question ("Do you know what my name is?"). Not "call
    me" in a line that opens with "can", "could", "will", "would" or
    "please" past a greeting and the lamp's name ("Can you call me", a
    call asked for, whose "?" speech to text often drops), while "You can
    call me" still opens a name (the reviewer's P3s on #2355). Not a bare
    "I'm" or "I am": "Yes, I am." ends a line.
  - **The second route holds the answer** (`Engine::waiting_for_a_name`):
    such a line is answered no sooner than `OPEN_NAME_WITHIN` (2.5 s) after
    its end. A newer line drops the request, and the wait with it; with
    none, it is answered as it is.
  - **The coordinator lets the name go on** (`coordinator/open_name.rs`).
    The route gives it the line's final words before the answer
    (`Transcript` with no request). When they end before a name and none of
    the turn's answer has been heard, a sound that began within 2.5 s of
    the turn's end isn't let go by the answer wait (#1123, with its words)
    or the body's motors. The keeper's pause, the busy-room hold and
    asker-first (#829) still judge it: they keep the room's next voice off
    an awaited answer, so a colleague's "…see you at lunch" begun in those
    2.5 s, in a busy room or well under the person's voice, is never taken
    as the name (the reviewer's P3 on #2355). In a quiet room a colleague
    at the person's own level could still be joined; the route's
    same-voice print would tell them apart, and is to be read here once
    #2341's one "someone else" check is in. Otherwise it is decided as any
    line is, and its Start says `continues_cut_off`. So the
    route puts the held line's words before its own (the `before` path),
    and the two are asked as one: "Hey Lamp, my name is Jim. Please
    remember it." Its `input_admitted` says `goes_on_from_its_name`, and
    the turn's `open_name` record says when it ended.
  - **Only while the second route answers** (`provider.role` is
    `second`): the Live route has no such hold.
  - **The window is its own, 2.5 s** (`OPEN_NAME_WITHIN`, longer than
    `CARRY_AFTER_END`'s 1.5 s for the kept-sound carry): on lamp-4ace at
    05:53 a name came about 2.05 s after "my name is" ended, past 1.5 s,
    and the body's move let it go; a person who says "my name is" and stops
    is about to say it, and may think a moment (the first builder on #1722,
    06:00).
  - **What it costs:** at most 2.5 s before the answer, on lines whose
    final words end before a name, and nothing on any other.
  - **What it doesn't do:**
    - A sound let go before the line's words came is not brought back. On
      a cold socket the words came 705 ms after the end, before the let-go
      at 1.13 s.
    - The turn-end model's decision is unchanged: the line still ends at
      "my name is".
    - A line cut mid-name ("Hey Lamp, my…", ended by a silence fallback)
      doesn't end on an opening, so nothing here covers it. On lamp-4ace
      at 03:11 one ended 0.66 s in while the body turned to the voice, and
      the rest of it was let go as the body's motors
      (`input_let_go_body_moving`); that's the next step (the first
      builder on #1722, 03:19).
  - **Tests:** `known_faces::tests::a_line_ending_before_its_name_is_told_apart`,
    `second_provider::tests::a_line_ending_before_its_name_waits_for_it`,
    `coordinator::open_name::tests` and, through the session,
    `coordinator::tests::second_route::a_name_said_just_after_a_line_that_ended_before_it_goes_on_from_it`
    (with and without the switch, and with `LAMP_WAIT_KEEPS_ANSWER=on`, where
    without the switch the name first waits as a sound), and
    `in_a_busy_room_a_sound_after_a_line_that_ends_before_its_name_is_held_as_before`
    (the busy-room hold kept, through a loop test's busy room,
    `TEST_ROOM_BUSY`). The body's motors' skip is not driven by a test: the
    session's fixture has no body.
  - **For a lamp:** played name lines that pause 400–800 ms before the
    name. Count the names that go on (`goes_on_from_its_name`) and the
    candidates let go after an end, with the switch and without. Then one
    in a busy room, someone else speaking within 2.5 s of "my name is": it
    is not joined.
- **With `LAMP_SECOND_NAME_CARRIES=on`, a line that is only the lamp's
  name waits for the line after it, which is then said by it** (off unless
  set; branch `first/name-carries`, 22 Oct). In played round r01 on
  lamp-4ace that night, "Lamp, I need a gift for my sister … What should I
  get her?" with a natural pause after "Lamp," came as pieces. The name's
  piece (heard as "Life." or "Louvre," for "Lamp", or as the name with
  more) was held, as a short sound or as said to nobody, and each later
  piece as said to nobody: the name was in the held piece. 4 of 38
  requests were lost so. "lamp" and "hey lamp" are short words already
  (`not_speech::SHORT_WORDS`), so a short sound held so was a misheard
  name or more than the name. `marks.called` (the coordinator heard the
  name) had only rescued a line with no words. With the switch:
  - **Which line waits:** its words are only `key_terms::NAME` ("Lamp"),
    any case and punctuation, "hey" or "ok" before it at most
    (`name_alone`); or they are short and begin with it (`name_first`):
    the name first, set off as a call (`attention::begins_with_the_name`,
    so not "Lamp is broken."), at most 3 words after it
    (`NAME_FIRST_MORE`) ("Lamp. So", "Lamp, can", "Hey Lamp, what's").
    Never a line whole as it is (`whole_already`, El's P2: "Lamp, stop."
    waited 2.5 s): a stop or "never mind" (`says_stop`, the stop words'
    list), a question past the name ("Hey Lamp, what's the time?"), or two
    words or more past the name ending a sentence ("Lamp, lights off.");
    this route has no turn-end verdict for its lines and no verb list, so
    that is the bound that keeps "Lamp. So" and "Lamp. So." waiting. In r01 such pieces were the ones held: "Lamp. So So
    I have a meeting…" was held as a short sound, then the rest for no
    name. Or the coordinator ended it as only the name
    (`ProviderInput::Called`), whatever its words. Such a line is never
    held as a short sound, and its answer waits up to `NAME_CARRIES_FOR`
    (2.5 s) after its end, as `OPEN_NAME_WITHIN`'s wait does. A line itself
    said by a name never waits again. With `LAMP_REST_THROUGH_SOUNDS=on`
    and Expression naming `resting_through_sounds` (asleep for the night),
    the name alone, with nothing after it, is held back instead of
    answered as a call, so the lamp only stirs ([alive.md](alive.md),
    #4285); a line said by the name is answered as before. Then the
    wait of the name alone (not of a short line begun with it, which is
    still answered) is the stir's hold, `NIGHT_NAME_CARRIES_FOR` (5 s,
    `lamp_expression::STIR_HOLD_US`), not 2.5 s: a person who says
    "Lamp.", sees the head lift and asks "What time is it?" 3 s later is
    answered, the line said by the name as below, and the answer wakes the
    lamp (the reviewer's P2 on #4285: past 2.5 s the line was judged fresh
    and held as said to nobody). A line begun past 5 s is judged as its
    own, so the room still can't wake it. A line in the wait not shown to
    be the same person's is judged as its own, and the name is not
    answered in its place: that answer would wake the lamp. Tests:
    `name_carries.rs`
    `asleep_for_the_night_a_held_name_carries_for_the_stirs_hold` and
    `a_held_names_window_is_the_stirs_hold`.
  - **A line begun in that wait is said by the name, only when one person
    said both** (El's P1s on the branch, 22 Oct). Its Start takes the wait
    (`Engine::name_said_before`); `begin` drops the name's request. The
    rule keeps both lines as a judgement keeps them, before either is
    judged (`Heeding::keep_unjudged`: the faces seen speaking it, the
    eyes' newest look, the room; no name hearing read), and tells whether
    one person said both by the join's own judgement
    (`Heeding::one_speaker`, `same_speaker`, a print still to come waited
    for up to `JOIN_WAIT`): one face seen speaking each, or prints at
    0.70 or more; failing those, its no sign of a second person (at most
    one face in each newest look, no other voice heard and no two faces
    seen speaking in the conversation) only when both were said in a
    quiet room, never an unknown or busy one, even with one face in view
    at each. Otherwise there's no carry: the line is judged as its own,
    with its own words and window, and held as it would be without the
    name; the name's words wait where words cut short do, answered in its
    place if it is held, and never joined to it (`name_refused`, El's P3:
    the join's own no sign of a second person takes one face in view at
    each in a busy room). Answered so, the name comes with a note that
    someone went on talking right after it, never what was said, which may
    be someone else's (`worker::NAME_THEN_HELD`), so the lamp says it didn't
    catch it and asks them to say it again: on lamp-4ace on 26 Oct the first line after a start, "Lamp." and
    then "Remember that the plant by the window needs water on Fridays." in
    a room not yet known to be quiet, got "Mm? I'm here." and the request
    was lost with nothing asked. With `LAMP_FIRST_SECONDS_QUIET=on` (off
    unless set, on in the product unit; #3711) that room is shown quiet
    from what the ears measure, never just unknown: a line kept for the
    join in a room unknown only for want of history
    (`RoomTold::unknown_for_want_of_history`: watching began under five
    minutes ago, nothing since left alone as talk or made it busy) is kept
    as said in a quiet room when the ears' own stream shows one
    (`Heeding::ears_show_quiet`): the room microphone's readings kept
    (`ears/level`, every 100 ms, the last 30 s) outside the lines said
    (0.3 s before each to 0.7 s after) and the lamp's own answers played
    (to 0.7 s after, `Heeding::played_over`, from `Did::Said`), at least
    10 of them up to the line's end, all under 6 dB over the room's own quiet
    (`FIRST_SECONDS_RISE_DB`), and that quiet under a loud room's -30 dBFS
    (`LOUD_ROOM_FLOOR_DB`). No one level serves every lamp: each lamp's
    quiet sits where its capture level puts it, and lamp-c0a4's quiet room
    read -45 dBFS on 27 Oct (7071), where a first fixed -46 dBFS held the
    join. The lines said are every line the listener opened, told as each
    ends (`Engine::telling_lines_heard`, `Heeding::line_heard`), a line of
    no words, a hum or a sound included: on lamp-c0a4 on 27 Oct (run 1 on
    #3864) a head tap's "hm?" heard back as a line of no words, never
    judged, rose in the stream before the name and held the join. A sound
    the lamp's speaker plays outside this route's answers (the
    coordinator's head-tap hum or a cue) is left out only when heard back
    as a line or while `voice/state` says it is speaking (`ears/level`'s
    `own_voice`). And no line since the start was in another voice or seen spoken
    by two faces, and the rule held no line since the start
    (`Heeding::showing_the_first_seconds_quiet`): with no voice check
    (`LAMP_SAME_VOICE_MODEL` unset), another person's line with no face
    seen speaking it shows no second person, and held as said to nobody it
    is no talk left alone for the room told (`RoomTold::held`), so the hold
    itself keeps the join off (#3801's P3). Only a held line whose words
    could be someone's request counts: two words or more, not a short word
    or hum (`HELD_LINE_WORDS`). A line of no words, a hum, the lamp's own
    "hm?" heard back after a head tap, or the room's sounds count for
    nothing; the lamp's own words heard back are held as its echo before
    the rule (lamp-c0a4's run 1 on #3864: two lines of no words after a
    restart's head tap held the join). A wait for the Policy is no hold,
    and the bare name waiting for its request is never judged. Once set,
    the held line's mark is never cleared while the room is unknown for
    want of history (up to five minutes after the start): one held line
    turns the join off for the rest of that window, and a bare name and
    its request said after it are held, so the person may have to say it
    again (the reviewer-lead's P3 on #3864). So the bare
    name and its request, nobody in view, are joined and answered once. A
    rise like talk or a television between the lines, a loud room's quiet,
    no fresh quiet or too few readings, talk left alone, a line held,
    another voice, or two faces in view keep it held; the rule's verdicts and the room told
    are as before. The journal says `request N: the room is not known yet
    after the start, and the ears' stream stayed within R dB of its quiet
    of F dBFS outside the lines, with no talk left alone, no line held and
    no other voice since: kept as said in a quiet room for a join
    (LAMP_FIRST_SECONDS_QUIET)`. Its levels' thread is started after
    `--addressed`'s looks, and reads them beside the levels whichever
    started first (`Heeding::levels_looks`), so `--addressed` and
    `LAMP_NAME_NEAR`'s face check keep their looks with it on. With no rule (`Engine::telling_one_speaker`
    unset), nothing carries. Carried, the line is never held as a short
    sound, and the rule is given its words with the name line's words before them when
    those begin with the name ("Lamp. So I have a meeting at three…"), or
    "Lamp, " for a name misheard ("Life."), unless its own words begin with
    the name already (the kept sound put the name's words first, within
    `CARRY_AFTER_END`), and its window from the name's first sound,
    so the name heard there counts for it and earns the name note
    (`LAMP_NAME_NOTE`), as a heard name does: that window, the name's
    words and `LAMP_BUSY_CALLED_STRICT`'s evidence go to no line that
    didn't show one speaker. It is asked with those words. A line said by
    the name with no words of its own is the name's line. The kept sound
    (`KeptSound`) never carries a waiting name's piece: it asks nothing
    of who spoke.
  - **A call whose words come late** (El's P2): when the next line begins
    before the coordinator's call (`Called`) has its words back, the
    call's turn is kept running for them (`Engine::keep_a_coming_name`,
    whether its newer owner's authority or that line's start comes first)
    and says nothing itself; its words go to the line once back, within
    2.5 s of its end, and are judged as above. Words later than that carry
    nothing. A name by its words alone, with no `Called`, is known only
    once they are back, so the kept sound's own carry is left as it was
    for it.
  - **Never carried** across sessions or privacy generations, after a
    stop, past the wait, or to any line but the one begun just after the
    name.
  - **With no line in the wait,** the name alone, or a `Called` line, is
    answered as a call: `CALLED_NOTE`, its words when they begin with the
    name or are more than one, the name (`CALLED_WORDS`) for one word
    misheard or none. A short line begun with the name is answered as it
    is, not told it was a call.
  - **The journal**, counts only, never the words: `request N: only the
    lamp's name: its answer waits for the line after it
    (LAMP_SECOND_NAME_CARRIES)` (for a short line, `its W words begin with
    the lamp's name and stop short: …`), then `request M is said by the
    name of request N: <the sign>`, or `request M is not said by the name
    of request N: <why>; it is judged as its own`, or `request N: no line
    came after its name: answered as a call` (`as it is`); a call kept for
    its words, and a start that may not carry the name, say so.
  - **What it costs:** a lone call, or a short line begun with the name
    that isn't whole ("Lamp, can"), is answered up to 2.5 s later than
    before; every other line is as it was.
  - **What it doesn't do:** the coordinator isn't told of the wait, so its
    answer wait (`LAMP_WAIT_KEEPS_ANSWER`) and the body's motors judge a
    sound begun in it as they judge any sound while an answer is awaited:
    a short one may be let go, and a line admitted after the 2.5 s is not
    carried. A short line that doesn't begin with the name ("So I") waits
    only with `Called`.
  - **The next line taken at once** (the coordinator; the first builder,
    24 Oct; always on since 11 Dec, with no switch, needing only
    `LAMP_SECOND_NAME_CARRIES`): once the second route's final
    words for the turn in hand are only the name
    (`attention::only_the_name`: "Lamp.", "Hey Lamp,", "Lamb."), its
    answer unheard, a sound begun within 2.5 s of its end is decided at
    once (`open_name::called`). The answer wait, with its words, and the
    body's motors don't let it go. It isn't marked as going on from the
    name's line, because the second route joins the two itself. On lamp-4ace on 24
    October "Lamp, {2 s} tell me a joke." was let go so ("quiet") in 2 of
    10 pause lines with `LAMP_WAIT_KEEPS_ANSWER=on`, and the name answered
    as a call ("Yes?"); with `words`, 1 of 10, its words not back in time.
    A short line begun with the name ("Lamp, can") is still not known to
    the coordinator. The journal says `request N: only the lamp's name: a
    sound begun within 2.5 s of its end takes the turn at once`, and `request M: the line after the bare
    name, taken at once`. That line's speech to text hears the call's sound
    first, as a wordless piece's is (`KeptSound`), while the name is still
    carried by its rule: on lamp-52e6 "Lamp, go to sleep." cut after
    "Lamp," left 0.7 s that came back with no words, and was answered as
    the bare call (#4886). The journal says `request N goes on from request
    M, the bare call it is said by: its <ms> ms of sound go first`.
  - **Tests:** `second_provider::tests::name_carries` (a line 1.2 s, 2 s
    and 2.4 s after "Lamp." or a misheard name with `Called`; "Lamp. So"
    and the rest 1.0 s later, asked as one line; "So I" held as before; a
    lone call; a short sound that is no name; a line 3 s later; another
    session and a stop; two faces, two voices or no rule; a call's words
    back 0.6 s and 3 s after its end; the line 100 ms after a bare call
    hearing the call's sound first; "Lamp, stop." and "Lamp, lights
    off." at once; a refused name's words never joined; the switch off)
    and
    `worker::tests::the_lamps_name_carries_only_on_a_sign_of_one_speaker`
    (a busy room, two faces, no eyes in a quiet and an unknown room, a
    print under 0.30) and
    `a_line_kept_unjudged_is_read_for_one_speaker_as_a_judged_one`, and
    `right_after_a_start_the_ears_quiet_room_lets_a_bare_name_join_its_request`
    (`LAMP_FIRST_SECONDS_QUIET`: nobody in view and the ears' quiet room
    joined, lamp-c0a4's quiet of -45 dBFS too; another voice since the
    start, a loud room's quiet, a rise between the lines, talk left alone,
    no level or readings, two faces, or the switch off held).
  - **For a lamp:** played name lines with a 0.4–2.4 s pause after
    "Lamp,", heard right and misheard, lone calls, and a colleague's line
    within 2.5 s of a call, in a quiet and a busy room: no request lost,
    lone calls answered, nothing carried to another person.
- **With `LAMP_NAME_NEAR=on`, a first word like the name, heard near, is
  the name** (off unless set; branch `first/name-carries`, 22 Oct). In
  that night's played rounds on lamp-4ace, 24 of 132 lines that began with
  the name had it written as another word (Louvre 7, Month 4, Length 2,
  Life, Light, Lane, Lynn and others; Swedish and British voices most), and
  lamp-name said nothing at its bar of 0.9 for lines whose clean files
  scored 0.97 to 1.00. With the switch, in both halves:
  - **lamp-name says its near hearings** (`--near`, 0.5 with the switch)
    on `name/near`, when each is over, with its highest score; nothing it
    says elsewhere changes ([name.md](name.md)).
  - **The second route takes a first word as the name only with both
    signs** (`named_near`): it is set off (past a greeting at most, then a
    comma or a stop, or it is the whole piece, `first_word_set_off`) and
    sounds like the name (`sounds_like_the_name`: one syllable from an L
    to an M, P or N, never a person's name of that shape a colleague may
    call at a desk, `NAMES_OF_ITS_SHAPE` ("Lynn, pass me that"), or one of
    the words written for "Lamp" on lamp-4ace, `HEARD_FOR_THE_NAME`); and lamp-name's near hearing reached 0.5
    (`NAME_NEAR_LEAST`) from 0.3 s before the line's first sound to 1.3 s
    after (`Heeding::near_name`). A word of the shape alone
    (`LikeTheName::Shape`) also needs a close face turned to the lamp
    over the line (`Heeding::turned_to_the_lamp`), judged as
    `--addressed` judges one (`addressed::Looks::between`, Sixth's P2s on
    1600b0a69): the eyes' looks from 1.5 s before the line to its end,
    kept by `Heeding::looking_for_near`, at least two, a face of
    `CLOSE_FACE_HEIGHT` or more turned to it in `FACING_SHARE` (0.4) of
    them, so neither a far face nor one turning to it after the line
    counts. Then as the rule reads it: with `LAMP_TURNED_SPEAKING`, one
    seen silent through the line is nobody (the P3); with the eyes
    reading speaking (`LAMP_EYES_SPEAKING`), one turned to it must be seen
    speaking the line too, so the listener's face never carries a
    colleague's "Leon, can you…" (reviewer-three's P3). Without speaking
    faces read, the face turned to the lamp may be another's than the
    speaker's: a close listener facing the lamp while a close colleague,
    turned away, says "Leon, pass that" lets the name carry. It is the
    same limit `--addressed` has, and only `LAMP_EYES_SPEAKING` closes it
    (Sixth's P3 on c0890e8db). People's names
    have the shape ("Leon", "Lynne", "Laine", "Lon", "Lem"), and a list of
    them always trails (reviewer-three's P2 on 194accd24); the words
    written for "Lamp" need the near hearing alone. "Louvre" set off as a
    name calls the lamp by its text too, near hearing or not
    (`attention::STAND_ALONE_INS`, 25 Oct, [attention.md](attention.md)). A line that begins
    with an earlier piece's words (`before`) is never rewritten: its start
    is not that word's (the P3). Then "Lamp" takes the word's place, so
    the rule and the model read the call, and a lone one waits for the line
    after it as a name does (`LAMP_SECOND_NAME_CARRIES`). Either sign
    alone changes nothing: "Thanks," with a near hearing, or "Right, …"
    with none.
  - **The journal** says which signs held and the near score, never the
    words.
  - **What it costs:** offline, the played lines with no name reached 0.5
    in 1 of 24 (mid-line); on AMI the bare-name model is heard at 0.5 43
    times an hour against 10 at 0.9 ([bare-name.md](bare-name.md)), before
    the word's sign. To be counted on lamp-4ace against d01–d12 and the
    AMI side talk before the voice's half is turned on.
  - **Tests:** `second_provider::tests::name_near`,
    `worker::tests::a_near_hearing_counts_only_around_the_lines_start`,
    and lamp-name's
    `a_near_bar_says_hearings_under_the_bar_and_changes_nothing_else`.
- **With `LAMP_NAME_AS_A_SENTENCE=on` beside `LAMP_NAME_NEAR=on`, a first
  word said as a sentence of its own, heard near, is the name** (off unless
  set, on in the product since 10 Nov, #6078; #5277). On lamp-52e6 on 4 Nov (sw5008f, request 24, the product's
  switches and no other) the owner's "Lamp. I'm going out later. Do I need
  an umbrella?", the relay's speech to text writing the name a sentence of
  its own 3 times of 3, went unanswered: lamp-name heard the name near at
  0.67 by the line's start, but the lamp's own transcript wrote its first
  word as one that doesn't sound like the name, so `named_near` left it,
  `LAMP_NAME_SECOND_SIGN` dropped the room's hearing ("its words not
  calling it"), and the model declined. Off, as before, byte for byte.
  With it, `named_near` also takes a first word that doesn't sound like
  the name (`LikeTheName::Not`) when it is said as a sentence of its own
  (`a_sentence_of_its_own`): a full stop, a question mark or an
  exclamation mark right after it, more words after that, letters only,
  and lamp-name's near hearing at 0.5 or more by the line's start, with no
  face asked. "Lamp" takes its place, as above, so the rule and the model
  read the call. Never a word said to a person
  (`attention::SAID_TO_A_PERSON`: "Ma'am. Could you …", "Sir. …", "Dad? …"
  stay #3945's), a person's name of the name's shape
  (`NAMES_OF_ITS_SHAPE`), a greeting, or a word a line opens with that is
  said (`OPENS_SET_OFF`, `NOT_A_NAME`: "Thanks. …", "Tomorrow. …"). A word
  set off by a comma only ("Daniel, …") is unchanged: a person is called
  so as often as the lamp. A word of the name's shape still needs a face
  ("Leon. Pass me that."). The journal names the switch with the near
  score, never the word. Written "Lamp." the line already calls by its
  text, switch or not.
  - **What it costs:** a person called by another name as a sentence of
    its own ("Anna. Can you …") with lamp-name's near hearing at 0.5 by the
    line's start is taken as the lamp called. Not yet counted on a lamp.
  - **Lamp check:** the owner set on lamp-52e6 (sw5008 lines) with the
    switch on: the umbrella line answered, the desk lines held as before.
  - **Tests:** `second_provider::tests::name_near::the_umbrella_line_with_the_name_said_as_a_sentence_is_asked_as_the_name`,
    `with_the_name_as_a_sentence_a_line_said_to_a_person_is_still_held` and
    `a_first_word_is_a_sentence_of_its_own_only_before_a_stop_and_more_words`.
- **With `LAMP_SECOND_QUIET_HELD=on` the quiet after a pause isn't sent**
  (off unless set; needs `LAMP_SECOND_EARLY_FINALIZE=on`; the backend on
  #2135 and the first builder on #1722, 21 Oct 13:1x). Deepgram bills each
  second of audio sent, and the wait before a line's end is decided (0.4 s
  for a confident line, 0.6 s on the window, up to 1.5 s for an unfinished
  one) was streamed as quiet. With the switch (`QuietHeld`, `net/stt.rs`):
  - **after a request's pause's `Finalize`**, blocks at or under the
    absolute floor (`SOUND_FLOOR_RMS`, about -60 dBFS) are held on the lamp,
    up to 10 s; that `Finalize` has already asked for everything before it;
  - **a block over the floor**, however soft, ends the hold: the held quiet
    goes first, in order, then the block, so the service's audio stays
    whole and no word is lost. The hold starts again only at the next
    pause;
  - **at the line's end** what is held is dropped, never sent, and the end
    line says `quiet held back N ms`. A pause's answer then covers all the
    audio sent, so such a line usually ends `settled`, with nothing more
    asked for;
  - **not the stop words' stream** (its flushes hold nothing) and **not
    Flux**. A busy room whose quiet is over the floor holds nothing, by
    design.
- **With `LAMP_SECOND_PREPARED=on` the chat is begun on the line's early
  words** (off unless set; #1712, the first builder at 17:02: the route's
  first word came about 3.4 s after a line, Live's 2.4 s, and the bar is
  under 2.0 s). Speech to text tells the turn the words it has before they
  are final (`net::Early`). With Nova-3 that's at the line's end, the
  finals and the last interim's words while `Finalize`'s answer is still to
  come. With Flux (`LAMP_SECOND_FLUX=on`) it's before the line's end: Flux
  is asked for its eager turn ends (`eager_eot_threshold=0.5`), each
  `EagerEndOfTurn`'s words are early words, and `TurnResumed` takes them
  back, dropping what was begun. Round 1 of the chat is asked on them at once (`Prepared`), its
  events kept, with nothing said and no tool run. When the words are final
  it's kept only if all three hold:
  - the words are the early ones, as letters, digits and spaces in any case;
  - the turn's system message and history are as they were;
  - no note goes beside the words, but the name note on words that name the
    lamp, which tells nothing new.

  Otherwise it's dropped and round 1 is asked as before. Neither the rule
  nor a tool runs early, since both change what the lamp knows or does.
  The cost is a dropped round now and then, and one more of the system
  message's memory recalls for each line it's begun on. With
  `LAMP_SECOND_SCOPED_CONTEXT=on` (#1839) the early round is begun from the
  system message of the scope the line holds when its early words come
  (`told`, since #1895), so it stands when that scope is the one the line
  is answered in. A line narrowed at its end, to the room, drops it as
  "the conversation changed", and the room's context is asked afresh
  (`crates/voice/src/second_provider/tests/music_scope.rs`: the speaking
  face that matches keeps the
  prepared round, another's discards it).
  With `LAMP_PERSON_SCOPE_SEEN=on` a known person's line is never prepared
  ("A line is a known person's only when …", below). So with
  `LAMP_SECOND_PREPARED=on` beside the product's switches, only a room's
  line can keep it; the product unit leaves `LAMP_SECOND_PREPARED` off, so
  no line is prepared there today. The journal says
  `request N: its chat is begun on the line's early words`, then `… is
  kept, begun T ms ago` or `… is dropped: <why>`. In a host test on the
  paused clock, with a 400 ms `Finalize` answer and a chat's 600 ms to its
  first event, the first answer audio came 600 ms after the line's end,
  against 1,000 ms without it.
- **The chat starts without `CloseStream`'s round trip when it can.** It
  never starts before the coordinator's end of the line: speech to text's
  own end of an utterance comes after 300 ms of silence and would answer a
  person still thinking. But when final segments covering all the audio
  came before the line ended, the words held are the
  transcript, and the chat starts as soon as the end of the line does.
  Otherwise `Finalize` asks for the final words and they are taken as
  soon as they come, up to 1 s; a proxy that does not answer it falls back
  to `CloseStream`'s answer, up to 15 s in all. Host tests on the paused
  clock (`net/stt.rs`), against a scripted 800 ms `CloseStream` round
  trip: 0 ms to the words with finals covering the audio before the end,
  0 ms with an at-once answer to `Finalize`, 50 ms + 800 ms when that
  answer is short of the audio sent (the rest from `CloseStream`), and
  1 s + 800 ms when `Finalize` is ignored. Two more hold the whole line in both arrival
  orders: an utterance ended before more audio was sent, and an older
  final arriving after `Finalize` and before its answer. On lamp-52e6 (2026-10-15 23:30, four played questions) the
  company proxy passed `Finalize`: every turn took `words from=finalize`,
  and the last words came 246 to 321 ms after the line's end, against 564
  to 662 ms with `CloseStream` at 23:00. Why a turn waited is
  journaled once, without words, when the words are in: "lamp-voice second: request N at the line's end:
  settled=<bool>, speech_final=<bool>, finals cover <ms|none> of <ms> ms
  sent, pending=<none|interim D ms after the last final|speech_started D
  ms after the last final>, last final <T ms before End|none>[, pause
  finalize at <P> ms, answered|unanswered at End[, sound after it],
  loudest after it <L> dBFS][, a pause finalize never answered][; closed by
  the service <C> ms after finalize, before its answer: settled=…, finals
  cover … of … ms sent, …, <W> words][, finalize answered in <A> ms to <E>
  ms|, finalize unanswered], results <N> with words, <M> without, words
  from=<settled|flush|finalize|close_stream|closed_early>[+interim][, the
  rest quiet: sound to <S> ms], peak <X.X> dBFS, rms <Y.Y> dBFS, clipped
  <K>, over the floor <P%|none>", the words naming which path gave them.
  The last four, on every request's line, `results 0 with words` ones
  too, are the level of the audio sent to speech to text for that request
  (#8776): the 16 kHz samples after the canceller that the service got,
  counted where each block goes out (quiet held back after a pause is not
  sent and not counted). The peak is the loudest sample and the rms is over
  all of them, both against full scale (-120.0 for none); clipped counts
  samples at 32767, -32767 or -32768; over the floor is the share of the
  samples sent that were in 20 ms blocks whose level
  (`ring_face::level_of`, by rms) was at or over the faint floor that
  `--faint-floor-db` sets (its lowest, -28 in the product unit), as the
  coordinator judges each capture block, given to the worker as
  `--sent-floor-level <level>`; `none` without that option. A
  running peak, sum of squares and counts, kept from the stream's start,
  told once at its end. `closed_early` is the service
  ending the stream after `Finalize` and before its answer, with no
  `CloseStream` asked: the turn goes on with the words so far, and the
  part in `;` says when, how far the finals reached at the close and how
  many words there were, never the words, so a line that lost its end shows
  (the reviewer on #1954). The results count every
  result the service sent, interim and final: none with words says the
  service heard no words at all (#1712: on lamp-4ace on 19 Oct at 15:21 the
  owner's line had finals covering 3.07 of 3.79 s and no words). `+interim`
  says the last interim result's words were kept, its finals having come
  without them. D is audio time from the last final's end to the pending interim's end or
  `SpeechStarted`'s timestamp (negative: inside audio a final already
  covers); T is wall time since that final arrived. A is how long
  `Finalize`'s answer took, and E where in the audio it ends: short of the
  ms sent, the rest came from `CloseStream` (not told when the words had
  settled and no `Finalize` went). `CloseStream`'s words are taken once
  they cover all the audio sent, without waiting for the socket's close
  (#1712: on lamp-4ace on 19 Oct most lines took `close_stream`, 0.8 to
  1.0 s after the line, against 275 ms for the one that took `finalize`).

- **The first words go early.** Until some of the answer is on its way, a
  clause of at least four words ending in a comma, semicolon or colon is
  said on its own (`Sentences::clause`).
- **The chat is given the person's last exchanges.** Up to twelve, each said
  within ten minutes (six and five minutes before #1693: a long talk's quiz
  rules left them), as user and assistant messages after the system
  message: a Live session keeps its own, and "and how many people live
  there?" needs the one before (on lamp-52e6, without it, "there" became
  the lamp's own city). They are read from the thread (`Thread::recent`),
  under the same lock as its recall and after its forgetting and reload
  (`thread::current`), so they are only the person's at the lamp and never
  something forgotten. The route keeps no copy of its own.
  Its calls are not kept, so while a task this voice prepared waits for
  the person's yes (`agent_tasks::pending_note`, within `CONFIRM_WITHIN`),
  a spoken request is told so beside its words, with the tasks part on:
  without it, on lamp-4ace on 19 Oct, the yes was taken as a new
  hand-over, asked about again and never started.
  With `LAMP_HISTORY_KEEPS_CALLS=on` (on in the product since 3 Nov) the
  functions a turn ran are kept with its exchange (`Thread::called`,
  `Engine::keeping_calls`, `second_provider::kept_args`): one made with
  no arguments (the light's and the volume's steps, on, off, mute), and
  a light's or volume's call (`light_*`, `volume_*` but the app's two,
  as `lamp_actions::is_short`) or a Schedule's (`set_timer`,
  `set_reminder`, `repeat_reminder`, `list_reminders`, `cancel_reminder`,
  `snooze_reminder`: `tools::SCHEDULE_NAMES`, `lamp_actions::schedule::NAMES`)
  with its own arguments, `light_colour {"colour":"red"}`, `set_timer
  {"text":"Timer","seconds":60}`, at most 256 bytes of compact JSON
  (#5045(a): with colour turns told as words alone, "Make the light red."
  was answered "Done." with no call on lamp-52e6 at 9730; on lamp-52e6 at
  9928 on 4 Nov, with timers kept not at all, "Lamp, set a timer to one
  minute." made no call and said "Timer set. It rings at 9:39 am.", the
  earlier reply copied with a new time, and no timer existed). A kept
  call's arguments live only in the thread in RAM, as the exchange's words
  do, and are never journalled. The history tells such an
  exchange as a round with calls goes: the person's words, an assistant
  message with the calls (each with the arguments it was kept with, ids
  `kept-<request>-<n>`), one `tool` message for each saying `(done
  earlier; its result was not kept)`, then the lamp's words
  (`worker::messages_marked`). Without it every earlier action reads as
  an ask answered in words alone, and the model copies that: on build
  9699, "Lamp, you're a bit loud." was answered "Turning myself down a
  step." with no `volume_down` call in 4 of 14 action lines, and nothing
  changed. Only a call that ran and answered with no error and no keep
  refused is kept, never `more_functions`, and never one declined, held,
  refused, or of a due reminder's or an add-on's quoted line. A call
  answered with an error is kept bare as failed then
  (`second_provider::FAILED_THEN`), never told as a call: the lamp's
  words of its turn are followed by a system note,
  `second_provider::failed_then_note`, "(For you to know: in that turn
  <names> answered with an error. What you said there was about that one
  try, never how things stand now: for a new ask, call the function
  again, and say you couldn't reach or do something only when a call in
  your own turn failed.)". On lamp-9adf at 13929 (17 Nov 23:20) three
  asks in a row, sunrise in Hanoi, VnExpress's headlines and Apple's
  stock, got `calls=none` and "I couldn't reach … just now", the
  weather's own failure words carried in the history as the lamp's words
  alone, a search never tried included. A move refused because the body
  was down (lamp-skills' `CANNOT_MOVE`, "I can't move right now ...") is
  kept as could not move then (`second_provider::COULD_NOT_MOVE_THEN`) and
  told after the words as `second_provider::MOVE_THEN_NOTE`: that moment
  only, call it again when asked (#8640: on lamp-52e6, 26 Nov 07:51, after
  ten such refusals and the body back, seven "dance" asks got
  `calls=none`). The refusal's words reach the voice as lamp-skills
  wrote them (`use_skill` adds nothing to an error), so the match is on
  their start. The exchanges after it that were answered in words alone,
  until one with a call that ran, are the same down spell and are told
  the same note after their words (`worker::history_told`; #8640's row on
  lamp 16345: the model copied those words-only answers and called no
  dance once the body was up, 0 of 20). While such a refusal is kept and
  the body can move now, the history ends with
  `second_provider::MOVES_AGAIN_NOTE` ("your body can move again now ...
  true then, not now"), on each request, as the move-then notes are: the
  row's next run, with only those notes, still got 0 of 10 ("my arm and
  head are stuck"). Whether the body moves is read every second from the
  bus's kept `lamp/health` (said within 15 s: the body neither missing nor
  at error or stale) and `body/limits` (within 30 s: not unable to stand),
  as lamp-skills judges a move (`lamp_skills::body_down`), by
  `worker::body_task` into `worker::BODY_MOVES` with
  `LAMP_HISTORY_KEEPS_CALLS=on` and the bus; unread or unknown, it is not
  told. The calls go with
  the exchange the lamp's words were filed under, so they are told only
  to that scope's turns; a request with no kept words keeps none, and a
  forget drops them. They are not written to the thread file (an older
  build would set the file aside, #1505): after a restart, earlier
  exchanges are words only. A skill's call through `use_skill` is kept
  with its `skill`, `choice`, `flag` and `kind` only (`SKILL_KEPT_FIELDS`:
  a skill's name, a word from its own list, a yes-or-no, a word from its
  kinds, #6543), and only when it
  has no other field, its result told "(done earlier: the skill ran then.
  The rest of its result was not kept. A new ask for it needs its own
  call.)" (`SKILL_RAN_EARLIER`; #7076: on lamp-52e6 on 14 Nov a second
  "Lamp, I'm unplugging you now." 8 s after a prepare-unplug run was
  answered in words, `calls=none`, the earlier asks told as words alone).
  An `ask_agent` the lamp's agent took (`handed_to_agent`) is kept with its
  own `ask` (bare past 256 bytes: a bare call hands the heard words,
  `agent_asks::ask_words`), its result told "(done earlier: handed
  to the lamp's agent then; the answer told after it is the agent's, for
  that ask only. A new ask, even in the same words, is handed over again
  with its own ask_agent call, never answered from that answer.)"
  (`ASKED_AGENT`, `kept_ask`; #9961: on lamp-52e6 (Kai) on 13 Dec
  04:36-05:17 the same trip ask 20 times got `ask_agent` 6 of 20 (LEG Q1:
  codex 5/10, claude 1/10;
  `~/lamp-rows/agent-builder/kit-9646/row-AR-1213b-kai.log`), each earlier
  hand-over told as words alone; the probe's numbers are in
  [tasks.md](tasks.md)).
  Any other call that took arguments (a keep, a skill's by its own
  function) is never kept: its arguments are the person's words, and told
  bare it would teach calling it bare (Fourteen's P3 on #5018). A light's,
  volume's or Schedule's call whose arguments pass 256 bytes is kept bare
  if its function takes none, else not at all (every Schedule function
  takes some, so a reminder with a long text is not kept). A service
  write (`service_write`) is kept with only its fields that are no one's
  words, `service`, `action` and `send_id` (`WRITE_KEPT_FIELDS`), never a
  recipient, a subject, a body, a title, an event's id or the person's
  `said`, and its `tool` message tells its status in place of `(done
  earlier; its result was not kept)`: prepared, the read-back the lamp
  said next came from the call and waited for a yes (`WRITE_PREPARED`);
  done by the service (`WRITE_DONE`, `services::went`); or not done
  (`WRITE_NOT_DONE`) (`kept_result`, `KeptCall::result`). On lamp-06c1
  at 11913 on 11 Nov, with each earlier write told as words alone, its
  read-back and its "Added", the second create, move and mail of one
  conversation were read back by the model itself with no call, the mail
  word for word as the services' own. At most 8 calls an exchange, each
  name with the same arguments and status once. With
  `LAMP_CONVERSATION_ROOM_LINES_TOLD` on, a room exchange's calls reach a
  person's history with its words. A chat that refuses round 1 (a status
  not 429 or 5xx) with kept calls in the history is asked once more
  without them, in words only (`without_kept_calls`, the Reviewer-lead's
  P2 on #5018). Off, the history is as before, byte for byte.
  The system message also carries the scope's thread text, its exchanges
  of the last ten minutes as "Person: …"/"You: …" lines after a note
  ("A moment ago…", `Thread::recall_for`), so without more each exchange
  in the history is told twice (#6218: a long talk's prompt near 14k
  tokens). With `LAMP_HISTORY_SAID_ONCE=on` (off unless set, on in the product
  unit, C131) the thread
  text leaves out every exchange the history of the same request tells,
  matched by its place in the thread as the history picked it
  (`Thread::recent_picks_for`, `Thread::recent_picks_with_room_lines`,
  `Thread::recall_for_leaving_out`): only the scope's exchanges the
  history did not take stay, after the note for its newest exchange, and
  with none left there is no thread text; the running summary is still
  told. A scope keeps twelve exchanges, as many as the history takes, so
  the thread text is left only when the room's lines
  (`LAMP_CONVERSATION_ROOM_LINES_TOLD`) take some of the history's
  places. Scopes, the withheld name and the byte budget are as with it
  off; off, the thread text is told whole, byte for byte as before.
- **What a stored running note holds is not told again as history**
  (`LAMP_HISTORY_AFTER_NOTE=on`, on in the product unit; #6218, C131). With
  `LAMP_CONVERSATION_SUMMARY` on, a turn's system message tells its scope's
  running note ("Earlier in this conversation"), then the thread's lines,
  and the chat is given the newest exchanges as history; off, the
  exchanges the note was made from are still in both. With the switch,
  those exchanges are left out of the thread's lines and the history,
  their kept calls with them, but only once the job that gave them had its
  note kept (`Thread::folded`), and only while that note (its lineage, at
  the version they were folded into or a later one) is the one told: a dropped, failed, empty or forgotten job, or no note told,
  leaves every exchange told as before. The same newest exchanges are
  chosen, then the folded leave; the room's lines told to a person stay;
  a withheld name is taken out as before. The mark is RAM only, as the
  note is: after a restart everything is told in full
  ([conversation-thread.md](conversation-thread.md)). Off, the system
  message and history are as before, byte for byte. With
  `LAMP_HISTORY_SAID_ONCE` on too, the history is the same, and the
  thread's lines leave out both the folded exchanges and those the history
  tells (the history's picks, the folded already out of them).
- **A tool call knows whether it was heard.** The engine passes `heard`
  to the tool runner: true in a spoken turn, false in a written one, as the
  Live route does, so a yes to prepared work cannot come in a turn the lamp
  wrote itself (`agent_tasks::may_confirm`).
- **A written request stays with its answer as a note.** When the lamp
  begins a turn itself, the request's text is kept on that exchange in the
  thread (`Thread::written`, a `written` field in the file) and given to the
  next chat as a system note ("A note you were given in writing, not words
  anyone said: ..."), never as a user message. A person who said nothing
  sends no empty user message. A Live session's recall is unchanged: it is
  not read the note. While it waits for its answer the note is bound to its
  request and to the person the turn is answered for: only that answer
  takes it, an answer to a later request (the written one was retired or
  failed) drops it, and a forgetting drops it too.
- **A request going on from one given up is asked as one.** When a
  request's end went early (`--early-end-ms`) and the person spoke again,
  the successor's start carries `continues_cut_off`. Gemini, which heard
  both, is told so (`CUT_OFF_NOTE`). This route never heard the first one
  inside the second: the chat is asked with the given-up request's words
  before the successor's, while what is told as heard stays the
  successor's own words. Only the words of the request begun just before
  it, in the same session, are taken, and the words last heard are dropped
  at every start, so none are kept for a later request. A request given up
  before its speech to text finished has no words to give: its successor is
  asked with its own words alone (the reviewer on #1168).
- **A cut-in, a line that may follow on, and a bare call are told as on
  the Live route** (#1712, item 4 of the first builder's 20:15), each as a
  system message just before the person's words, after the stop's:
  - **A cut-in** (`LAMP_CUT_IN_TOLD=on`, the worker's `--cut-in-told`): a
    line begun over the lamp's audible answer (`over_the_lamps_voice`),
    and not the first after a stop, which is told the stop instead, is
    told `cut_in_told::NOTE`, last among the notes, right before the
    person's words. It is known from the line's start, so a chat
    begun on its early words (`LAMP_SECOND_PREPARED`) is asked with it
    (after the memory's note, as round 1 tells them) and kept; a note known only later (a stop's, a bare call's, a
    follow-on's) still drops that chat. The note asks a short "Okay, I'll
    stop." alone for a stop or wait, a few words ("Oh, sure —") before any
    other answer, and where it was before going back (#3997's cut-in
    proposal, `docs/not-speech.md`). A line with a stop word and more
    asked ("Hold on, hey Lamp, make the light a little warmer",
    `stop_words::a_stop_and_more`: a stop that the answer wait's
    `wait_words::only_a_stop` does not read as bare; "Hold on a second,
    Lamp." is bare) is told `cut_in_told::ASKED_MORE`
    instead, only the note's facts (they cut in, it stopped, it goes back
    only if asked), with no stop sentence and no first words ("Oh, sure —")
    or their example, so the ask reads as a plain ask: told the whole, that
    line was answered "Okay, I'll stop." with no call 8 times in 29 core
    gates, and told the first words it still got no call in about 35 of 146
    tries (#7285). The early words' chat chooses by its own words the same way
    (`cut_in_told::note`). With `LAMP_SAID_AS_HEARD=on` too, an
    answer cut and kept as heard is followed in the history by
    `cut_in_told::CUT_HERE`, so a later "go on", told no note, says where
    it was and goes on from the cut (`worker::messages`).
  - **A cut-in's prompt, for diagnosis** (`LAMP_CUT_IN_PROMPT_LOG=on`, off
    unless set and in no product unit; #6218 step 1): a debug switch for
    test lamps only, since it puts the words people said in the journal.
    Each chat request of a turn whose line began over the lamp's audible
    answer (`over_the_lamps_voice`, kept by request in `Shared::begun_over`)
    writes one block, every round, just before the chat goes (round 1
    begun early, `LAMP_SECOND_PREPARED`, as it was begun): `request N chat
    round R: a cut-in's prompt, M messages, T tools, B bytes` (counted as
    the `chat request` line counts them, `Services::measured`), then one
    line a message, its index, role and length and its first 80
    characters (`cut_in_prompt_log::PREFIX_CHARS`), newlines as `⏎`, cut on
    a character boundary, and an assistant's call names. A sign-in's code
    and email are taken out (`sign_in::scrub`) and any other run of four
    or more digits shows as `####`. It writes nothing while the worker's
    authority has the camera or the microphone not allowed (the privacy
    switch closed, or a mute), nor before its first authority. Nothing the
    lamp says or does changes: it shows what the model is given when a cut-in
    late in a long conversation gets no call.
  - **A line that may follow on** (`LAMP_FOLLOWS_ON=on`, the Start's
    `follows_on`): told `follows_on::NOTE`, unless its End marks a short
    sound or the rule judged it in a busy room (`Heeding::judged_busy`;
    with no rule, this process's room now).
  - **A bare call** (`--call-wait-ms`, `ProviderInput::Called`, which this
    route dropped before): told `CALLED_NOTE`, so the model answers as
    someone who hears their name ("Yes?"). A lone name often comes back
    with no words; such a line is asked as `Lamp.`, the name the
    coordinator heard, rather than left as a sound. Without `Called`, no
    words are still no line. A line already whole (`whole_already`: a
    question, a stop, or a sentence past its first word) is never a bare
    call: it is asked as it is, without the note (lamp-4ace, 25 Oct: the
    name heard in "Nice. And what was my sister's name again?" was told
    as a call, and the model answered "May.").
  - **A stop, or a cut-in with no words** (not-speech.md, "A stop always
    gets one line"): a stop over the lamp's answer, or begun within
    `spoken_stop::JUST_AFTER` (3 s) of its end, is answered
    `spoken_stop::LINE` (`LAMP_SPOKEN_STOP_ENDS`), and so, with no switch,
    is a stop said to the lamp while it is quiet with a skill run this
    worker asked under way (#8475, `made_run::quiet_stop_said_to_lamp`;
    not-speech.md, "A stop always gets one line"), whose `StopAnswered`
    also ends that run; a cut-in that ended the
    answer and came back with no words, in a quiet room, is answered
    `cut_in_wordless::LINE` (`LAMP_CUT_IN_WORDLESS_ASKS`), except while a
    skill an earlier line asked for by voice is still being made or its
    line is still to be said, for at most `make_skill_local::longest_make`
    (2 minutes; 12 minutes 30 s with the lamp's agent's make,
    `LAMP_MAKE_SKILL_AGENT`) after its call (`Shared::quiet_for_a_make`, lamp-9adf, 11
    Nov; skills.md, "A cut while it is made"): then the lamp stays quiet,
    with `LAMP_CUT_IN_WORDLESS_RESUMES` too. With `LAMP_SAID_TO_ME` the
    question is asked only when a face was seen speaking through the cut;
    otherwise the lamp stays quiet and the cut is not counted against its
    once a minute (`Shared::wordless_unseen`, #7442: a lip smack over the
    answer on lamp-74ff). A cut-in whose
    final words came back empty but had words on the way is taken as that
    stop when they are one, and otherwise is neither (#4938). Neither is asked
    of the model; both are rendered ahead (`FixedClips`) and played at once
    as the lamp's words, the journal saying "a stop said over (just after)
    the lamp's answer: answered …" or "a cut-in with no words ended the
    lamp's answer: answered …", then "first answer audio … its fixed
    line".
  - **A wordless cut-in picked up again** (`LAMP_CUT_IN_WORDLESS_RESUMES`,
    the memory owner's call on 5 Nov; on in the product, #7413): the same cut-in, counted
    in a run, each within `cut_in_wordless::AGAIN_AFTER` (60 s) of the last
    (`cut_in_wordless::Cuts`). The first in a quiet room still asks
    `cut_in_wordless::LINE`; the first in a busy room says `BRIDGE`
    ("Anyway,") and goes on; the second says `AGAIN` ("Oops, cut off
    again. Anyway,") and goes on, in any room; the third says `PAUSE`
    ("It's a bit noisy here, so I'll pause. Just say 'Lamp' when you want
    me to go on."); any more stay quiet, so it never loops. A line of the
    person's words that is answered starts the run again
    (`Cuts::spoke`), so a cut after "Lamp, go on" picks the answer up;
    the one line right after the question is not a new start but what the
    question asked for, said again, so it keeps the run: a quiet room's
    cough asks, the person asks for the story again, and a cough over that
    answer within the minute says `AGAIN` and goes on, a third pauses
    (06c1's lamp check on #5430: request 13 was asked twice). A cut with
    nothing left to go on with is quiet and not counted. On the product's
    switches (`LAMP_SPOKEN_TO` on, `LAMP_NAME_OR_FOLLOW_UP` and
    `LAMP_UNTIED_GOING_ON` off) desk chatter held as said to nobody is not
    talk (`room_told::RoomTold::held`), and chatter let out is answered, so
    a busy room comes only from lines the model leaves unanswered; the
    busy-room path waits on that (`room_told.rs`). It goes on
    with the cut answer's unplayed pieces as they were sent, from the start
    of the sentence playing at the cut (`said_as_heard::unheard`, with the
    line's `heard_of_cut`), the model not asked, when that answer was sent
    whole or written whole: the model's stream ended (the writing half's
    end), so all its pieces are known though not all are said
    (`second_provider::Written`). Then the rest is the unheard part of the
    pieces the saying half took (a piece taken whose speech has not begun,
    at the end of what played, included) and every piece not yet taken; a
    resumed rest is written whole as it starts, so a cut in it keeps what
    it has not said too. The first piece's speech begins before the line
    plays, so the rest follows the line's clip with no wait. The rest's
    packets move the end of the lamp's words on as the answer's own do
    (`Shared::answer_words_sent`: `said_through`, then `Did::Said`), so with
    `LAMP_SIMPLE_CALL` the 20 s conversation window runs from where the lamp
    really stops, not from its bridge line. Told only up to the bridge, the
    window ran from the bridge, so a follow-up said 11 to 15 s after a rest
    longer than about 5 to 9 s fell past it and was held: a candidate cause
    of #9697's held follow-ups, unconfirmed. The rest also moves the route's
    own end of the lamp's words on (`said_until_us`) as the answer's packets
    do, so the echo's tail and a stop said just after it cover the rest too.
    Test: `a_resumed_rest_moves_the_end_of_the_lamps_words_on`. Otherwise (cut
    before the model's stream ended, or `LAMP_SAID_AS_HEARD` off) the line is played and the
    model asked, as a written turn whose only message is that note (no
    person's words), to go on from the cut, not from the start, with no
    apology (`cut_in_wordless::resume_ask`). A cut of one
    of its own fixed lines (the question, the pause, the stop line), or of
    an answer played whole, has nothing to go on with and stays quiet. A
    wordless line that cuts one of these fixed lines within
    `cut_in_wordless::TAIL_WITHIN` (1.5 s) of its start is the same
    sound's tail (the cough still going, or the line heard back), never a
    new cut: the line is said again with its rest, once, and not counted;
    a tail of the line said again stays quiet, so it never loops (06c1's
    FAIL on #5491: a tail 40 ms in, 2 of 5 fixed lines, left the lamp
    silent). The journal says "a cut-in with no words began N ms after
    request M's line …: the same sound's tail, so that line is said again,
    not counted". On 06c1 the rest was never kept before the written-whole
    rule (bug 2 of #5491): a long story's pieces go to the voice as it plays
    (piece 14 of request 28 at 31.6 s, cut at 38.8 s), and the answer was
    marked sent whole only when its last piece was sent, so a cut mid-story
    always asked the model, and once it gave 100 characters and stopped.
    The journal then says "request M's answer was written whole before it
    was all sent: N pieces from the cut sentence, K not yet taken for the
    voice". The
    journal says "a cut-in with no words ended the lamp's answer, a busy
    (quiet) room: Resume, answered …, the rest kept, N pieces", then the
    line's "first answer audio … its fixed line" and "the cut answer's
    rest, its first audio … ms after the words were heard".
  - The journal says each: "it began over the lamp's answer, and the
    model is told so (NOTE)" (or "(ASKED_MORE)": the cut-in note sent,
    #7285), "the model is told it may follow on from what the
    lamp said" (or "… in a busy room; the model is not told …"), "only
    the lamp's name was said, and the model is told so", and "… no words
    of it came back: asked as the name".
  - With `LAMP_NAME_WORDLESS_BAR=on` (#5385), that line with no words is
    asked as the name only when lamp-name heard the name in it at 0.99 or
    more (`second_provider::wordless_call`: its own `name/heard`
    subscriber, read all the time by a reader thread of its own, so lines
    with words, which never ask, do not leave its queue to fill and drop
    the next hearing; the last 32 kept for 30 s; the best hearing that
    began from 1.5 s before the line's first sound to its end). Under 0.99, or with no hearing said in full
    (the call came from `name/rising` alone), it is left as a sound: no
    chat is asked and nothing is answered, and the journal says "only the
    lamp's name, and no words of it came back: lamp-name heard it at
    0.941, under 0.99: not answered as a call (LAMP_NAME_WORDLESS_BAR)".
    A line with words is judged as before at any score. On lamp-75c9 on
    9 Nov a line the body's own move opened was heard as the name at 0.941
    with no words and answered as a call; on lamp-c0a4, 82 real calls
    scored 0.901 to 1.000 (median 0.964) and 4 had no words back, 3 of
    them under 0.99: the rule costs about 3 bare calls in 82. Test:
    `a_wordless_call_under_the_bar_is_not_answered_with_the_switch`.
  - While a prepared write waits for the answer its read-back asked for
    (`services::awaits_an_answer`, #6363), that line with no words is left
    as a sound at any score, with or without the switch: the journal says
    "only the lamp's name, and no words of it came back, while a write waits
    for its answer: not answered as a call". Asked as the name at any other
    time, its answer is no answer to a waiting write's read-back
    (`services::answered_in_place`). On lamp-9adf on 13 Nov one at the
    second of the lamp's own arrival move was answered as the name, and the
    one "Yes." after it found the mail dropped. Test:
    `a_wordless_call_between_a_read_back_and_its_yes_keeps_the_write`.
  - So too a line that is only the lamp's name, with words ("Hey Lamp"):
    answered as a call, with or without `LAMP_SECOND_NAME_CARRIES`, its
    answer is no answer to a waiting write's read-back
    (`services::answered_in_place`), unless said by the name just before,
    so the yes after it still sends. Only the name alone: a call with a
    word past it ("Hey Lamp, no.") or one word asked as the name ("No.")
    still drops the write, so a stray "Yes." never sends what was just
    declined. On lamp-9adf on 14 Nov "Hey Lamp"
    between an event's read-back and its "Yes." was answered as a call, and
    the yes found the event dropped (#6363). Test:
    `a_name_only_line_between_a_read_back_and_its_yes_keeps_the_write`.
- **In a busy room, a line going on waits for the Policy**
  (`LAMP_GOING_ON_ASKS=on`, with the rule and the bus, #1522; #1712, item
  4): a line the rule would let out only as a conversation going on, and
  nothing else (no name, call, face, close voice, question of the lamp's
  or remark), waits for the Policy's attention decision on it, as on the
  Live route. It is played on `answer`, a `stay_quiet` said back to the
  lamp or `look_up`, held on any other `stay_quiet`, and played with no
  decision in `policy_holds::WAIT` (2 s), so a Policy that is down does not
  make the lamp deaf. The rule says the line waits
  (`second_provider::WAITS_FOR_POLICY`), and the turn asks it again every
  50 ms (`Heeding::policy_now`), never blocking the worker's one thread; a
  chat begun on the line's early words goes on meanwhile. A decision
  already there is used at once, so most lines wait for nothing: the
  Policy decides as the line's words end, and this route's words are final
  about 0.6 s after. The journal says "its answer waits for the Policy's
  decision", then "the Policy's decision came after N ms" or "no decision
  of the Policy's came in N ms".
- **The first request after a stop is told of it.** With
  `LAMP_STOP_TOLD=on`, the first request after a hand or the head stopped
  the lamp carries `after_stop`. Gemini is told so with `STOPPED_NOTE`. This
  route gives the same note as a system message just before the person's
  words, in that chat only, so the stopped story is not begun again.
  A request with `after_stop` that is never asked (it heard nothing, was
  held as a short sound or not said to the lamp, or was replaced before its
  chat) leaves the note to the request begun right after it in the same
  session, so a cough after a stop does not use it up (the reviewer on
  #1175). It is told once, with the chat that is asked, and again to a
  request going on from that one (`continues_cut_off`), which was given up
  after it was asked. It is never told more than 2 min after the request
  that carried it began (`TELL_STOP_WITHIN_US`, as the coordinator).
- **Each turn is one person's**, as a Live session is since #775: before
  the chat, the thread is opened for whoever the eyes count at the lamp
  (`Sessions::open`, read only as the turn opens: someone else known after
  10 s with the one before unnamed, or at once when the one before was
  last named 30 s ago or more), and that person's kept things are asked
  for. With
  Days memory, the note is asked once per run of turns for one person.
  A run ends when the person changes or the worker restarts, and, with
  `LAMP_MEMORY_REOPEN_QUIET=on` (off unless set, on in the product unit;
  #1693 (1), C20), when no turn
  was told for ten minutes (`thread::REMEMBERED_FOR`, after which the
  thread's exchanges aren't told either). The next turn then asks the note
  again as a new session, so the same person back the next morning can be
  asked about an open thread (`LAMP_MEMORY_THREADS`). Quiet is counted from
  the last time a turn was told, so a long conversation, or one turn's
  several asks (its prepared chat, then its rounds), never reopens it. The
  ask is the one a person change already makes; the old session is closed
  by the memory's own queue, off the turn. Tests:
  `worker::tests::after_ten_quiet_minutes_the_same_persons_next_turn_asks_the_note_again`,
  and the thread told after a quiet in
  `worker::memory_switches::with_the_memorys_switches_the_second_route_forgets_tells_a_thread_and_lists_rules`.
  - **After something kept** (#2540, from Fourth's replay of the forgotten
    name on #1722): a `remember` the store keeps, told or not, marks the
    run's note (`DaysClient::kept_since_note`). The run's next turn asks it
    again, the same ask, so a name told mid-run is in that run's later
    turns, not only in a recall the model may never ask once the 300 s of
    exchanges have gone by.
  - **Its journal** says "something was kept: this turn asks the memory's
    note again", once for each turn that asks again.
  - **Not asked again:** a `remember` the store refused, and a recall. A
    confirmed forget follows the existing journal-resume policy
    (`wants_fresh_session`, `LAMP_MEMORY_JOURNAL_RESUMES` and its backoff).
  - **Asked as the line begins, never on the worker's loop** (lamp-4ace,
    22 Oct 17:45: asked as the line ended, the note held the worker's one
    thread about 300 ms, missed its turn by 60 ms, and none was asked again
    for 30 s). A line begins (the engine's `Start`) before the lamp knows
    it is for it, so the note is asked then only for the scope the last
    answered turn was told in, and only when it is due: a new run
    (`opens_anew`), a failed note that may be asked again, a quiet, or
    something kept. Someone else's talk in the room while the person talks
    to the lamp asks nothing. An answered line whose scope is another (the
    first turn, a person change, the line narrowed to the room when another
    face was seen speaking it) asks for its own scope as the turn is told,
    and a turn with no line (the lamp's own written ones) asks there too.
    The read runs on a thread of its own and may take up to 2 s
    (`NOTE_AHEAD_WITHIN`). At the line's end the turn waits for it off the
    loop, never longer than what is left of 300 ms
    (`remember::FIRST_READ`) from the ask, not 300 ms more from the end.
    A note asked as the turn is told waits up to 900 ms from that ask
    (`NOTE_TOLD_WITHIN`): it has no line's time to read in, and on
    lamp-4ace (48 h to 25 Oct) all 56 came late against 300 ms, in a
    median 443 ms and at most 610 ms, so a fresh session's first question
    was answered without what the lamp keeps.
    Only one read runs at a time: while one goes on no other starts, so a
    read the camera or the microphone voided holds the next back for up to
    its 2 s, and a turn whose own read cannot start keeps the note it had.
  - **A read is not the memory's until a turn takes it**
    (`remember::NoteRead`; the reviewer-lead's and reviewer-two's P2s on
    #3016). The read opens its snapshots in the store under a new session
    name and reads the rules, but the client's session, its person, its
    sources, rules, carried links and offers are as they were. Only an
    answered line's turn takes it (`NoteRead::adopt`, from `Sessions::taken`
    once the turn waited for it): the session before is closed then, the
    journal resumes then if it may, and the follow-up joins the note then.
    A complete answer stands for its scope, however late it came, until a
    turn takes it, for at most ten minutes (`RETAINED_FOR`); an answered
    turn for another scope lets it go. A read let go untold closes its own
    session in the store, and gives back the kept mark it took as it
    began, so the next read covers that keep; a read voided by a privacy
    change is let go so as soon as it ends, before any note is chosen,
    while it is read still the one reader. A worker stopping closes a
    read's session with the open one.
  - **The follow-up only for an answered turn** (`LAMP_MEMORY_THREADS`;
    reviewer-two's P2 on #3016): the memory counts an offer as it gives
    one, and the last of a thread's three offers records it as given, so
    a read as a line begins asks none. The answered turn that takes the
    read asks it as it waits for the note, off the loop, within 300 ms
    more (`FOLLOW_UP_WITHIN`, `NoteRead::follow_up`), and a read begun as
    the turn is told asks it with the note. A line never answered spends
    no offer of anyone's. An answered turn whose read is then refused (a
    forget in those few ms) has had its offer counted, unless it is dated
    (`LAMP_MEMORY_EVENTS`): a read given a dated follow-up and let go
    untold takes it back (`follow_up_unoffered`), as a session that gives
    way with it undecided does ([memory.md](memory.md)).
  - **A dated follow-up's line** (`LAMP_MEMORY_EVENTS`,
    [memory.md](memory.md)): the line a greeting alone gets is asked for
    only once the turn has taken its read (`NoteRead::adopt`), so it comes
    after the session's note, read ahead or as the turn is told, and the
    offer belongs to the session that read opened. The note's section for it is
    cut from a note read ahead as from any other (`Told::without`): before
    the session's first line decides it, and for the rest of a session
    whose first line asked something.
  - **A forget during the read, or after it** (El's and reviewer-two's P2s
    on #3016): the Days client counts each forget or rule write sent, each
    stop of journalling and each write whose answer was lost (`changes`).
    A read stamps the count as it begins, and is taken only while the
    count is the same; the note it gave keeps that stamp
    (`remember::NoteStamp`). A read the store may have changed under is
    let go, and the cached note with it; a cached note whose stamp has
    passed is dropped before any note is chosen. The next ask is then due,
    whatever `LAMP_MEMORY_JOURNAL_RESUMES`, its backoff or the retry
    pacing say, so a forgotten note is never told again. A line held by a
    gap asks nothing and a revoked scope is told nothing.
  - **After a failed note read:** a refusal, timeout, or invalid snapshot
    leaves the note incomplete, and so does a note still not in by what is
    left of its 300 ms as the line ends (late). A room snapshot beside a
    failed personal snapshot is also incomplete. A late read that then
    completes is the next turn's, with no second read, and ends the
    failure. Otherwise the next turn asks again, with a new Days session,
    as its line begins: a memory slow once costs one turn its note. A
    second failure in a row is asked again no sooner
    than 30 s (`FRESH_RETRY`) after that attempt began, and so on while
    they fail back to back; a complete note ends the spacing. There is no
    background poll. Keeps and person changes still invalidate immediately.
    A fresh read requested by the existing journal-resume policy also
    bypasses this note backoff.
    Successful empty snapshots are cached normally. An incomplete result
    replaces the previous note, so a failed refresh cannot bring back a
    forgotten fact or another person's note. A held person change also
    clears the cache even though that held turn reads no memory. Context
    whose lease is revoked or narrowed during the read is discarded before
    being handed to either a prepared or ordinary chat. This authority guard
    covers leased contexts in both Days and legacy memory modes, after the
    session-lock wait and after composition. Legacy note loading gains no
    retry; unleased contexts retain their existing behavior.
    Counts-only journal lines say `memory note asked ahead as the line
    began; ready in N ms` (or `incomplete in N ms`, and `asked as the turn
    is told` for a read started at the end), `memory note late; retry on
    the next turn`, `memory note incomplete; retry on the next turn`,
    `memory note incomplete again; retry after 30000 ms`, `memory note
    retry complete`, `memory note let go: the memory changed while it was
    read; asked again` and `the memory changed since the note was read: it
    is asked again`; they contain no note, name or person id. The late and
    incomplete lines end with `; cause=` and one code (#1693): `timeout`
    (not in within the 300 ms; every late line), `refused` (the store said
    no, or gave no answer), `invalid` (no valid snapshot), `own_missing`
    (the room's read, the known person's own not), `busy` (the memory
    client's context could not be had) or `no_client` (no Days client);
    a code only, never the store's words. The
    host regressions are `worker::memory_note_retries` (among them the
    loop's longest gap with an answer 350 ms after the ask on a 1 s line,
    a late answer taken on the next turn, lines never answered asking
    nothing, and a voided read holding the next),
    `worker::kept_name_callback` (an abandoned refresh's keep reaching the
    next turns, voided before or after its read ends, and a resume read
    rejected after a forget never bringing the forgotten note back:
    reviewer-two's reproductions and their controls, each step waiting on
    the read's own done mark or the store's open, never on a time),
    the engine's
    `a_dated_follow_up_s_line_comes_after_the_note_read_at_the_turn_or_ahead`
    and `a_note_read_ahead_withholds_its_dated_follow_up_after_a_first_request`
    (`second_provider::tests`, with the worker's own note ahead and context),
    `remember::tests::a_note_read_let_go_untold_takes_its_dated_follow_up_back`,
    `remember::tests::a_forget_during_a_note_read_keeps_it_from_being_told`
    and, against the real store, `lamp-memory`'s
    `voice_note_ahead::a_note_read_ahead_spends_the_last_follow_up_offer_only_when_a_turn_takes_it`;
    the six-minute spoken name-retention check on #2540 is a separate lamp
    gate.
  - **Nothing is split by it** (the first builder's P2 on #2615): the ask
    opens the run's next Days session and closes the one before, as a
    person change does, since the store has no ask that reads a session's
    snapshot again under its own name. The memory's writer ends a
    conversation by its own quiet (45 s) or a change of person, never by a
    session closing while it goes on, and its journal lines name no
    session. So the exchanges before and after the ask are one
    conversation: a thing kept is kept with all of it, and "forget that"
    reaches all of it
    (`remember::tests::a_note_asked_again_mid_conversation_splits_nothing`).
  - **No switch:** it costs one note ask per turn after a keep. Tests:
    `remember::tests::a_thing_kept_marks_the_note_to_be_asked_again_once`,
    and the replay table in `memory/tests/it/voice_name.rs`, where a name
    kept with `remember` and asked a minute later in the same run is now in
    the note.
  - **Worker callback regression:**
    `worker::kept_name_callback::a_confirmed_keep_reaches_the_next_context_and_outlives_both_histories`
    starts the process's real memory client, dispatches `remember` through
    the scoped tool runner, and invokes the same `memory_context` callback
    that the worker installs. A refused keep does not refresh; held and
    revoked contexts leave a confirmed keep for the next admitted context.
    That context opens a new snapshot once, and its provider-facing messages
    still carry the synthetic name after fifteen exchanges over 700 simulated
    seconds have evicted it from both the twelve-exchange/600 s history and
    twelve-exchange thread recap. The companion
    `a_room_keep_reaches_the_next_context_without_a_person_change` keeps
    every operation in room scope, so a person change cannot cause the
    refresh or mask a missing keep marker. The local socket fixture freezes
    each session's snapshot and returns only the new name after the keep: this
    proves callback propagation, not production-store ordering of conflicting
    names or a model choosing the right name aloud. The tests record first,
    refreshed and cached callback plus message-serialization times; the note
    read retains its 300 ms budget, with a host target below 1 ms for the
    cached callback plus serialization. A complete production callback also
    performs its existing time, facts and thread work.
    `legacy_keeps_update_the_callback_without_a_days_marker` checks the
    separate queued `kept` refresh when `LAMP_MEMORY_DAYS` is unset or `ON`:
    a memory socket alone does not enable Days, and no #2540 marker is expected
    there. The 22 October 07:56–08:07 lamp-52e6 run was confirmed to have Days
    off, so its absent marker is expected and that run does not qualify the
    Days refresh. These tests guard the integration before a correctly
    configured lamp run; neither uses a provider, establishes lamp latency,
    or explains the wrong spoken recall on that legacy run.
- **Each turn is logged** as "lamp-voice second: request N ...": the words
  heard and how long after the line, the state of the words at the line's
  end (above), each chat round's first event (the first text or tool
  calls: a role-only chunk carries neither and is not an event), the
  tools called, the first answer audio, and any failure. With
  `LAMP_MEMORY_REPLACES=on`, one more line at the turn's end, names and
  counts only: `request N: tools: remember_offered=y|n|? calls=none|NAME:N,… prepared=y|n`
  ([memory.md](memory.md), the correction's journal).

- Up to four chat requests in a turn, tool rounds included (`MAX_ROUNDS`).
  A turn whose four rounds all ended in calls (words beside them are only
  "Let me check."-style, never what was found) is asked once more, declaring
  no function and told `WORDS_AFTER_CAP_NOTE`: say what the calls found, or
  plainly that it couldn't find or do it. A call in that round is never
  run; with no words in it either, the lamp says `UNFINISHED_LINE` ("Sorry,
  I couldn't finish that. Could you ask me again?", in the owner's
  language). A round with its own words and no call ends the turn as
  before, so no round is added to it (#5826: on build 11830 a mail read four
  times said only "I'll check your mail."). Journal: "its 4 chat rounds all
  ended in calls; asked once more with no function, for its words".
- A call to `not_for_me` ends the turn silently, before the unfinished last
  words are said.
- A due reminder is deferred (`ReminderDeferral::Disabled`): this route
  does not speak the lamp's own requests.
- A failure is `TurnFailed` at the stage the coordinator accepts: InputOpen
  while the line is coming, AwaitingResponse before any answer audio,
  Responding after.

### A photo from the app (`LAMP_ATTACHMENTS`, #7659)

Off unless `LAMP_ATTACHMENTS=on` (the coordinator passes it to the second
route's worker alone, `process::second_route_worker_environment`). Slice 1
of #7659, with the first builder's rulings of 18 Nov 10:24
(`crate::attachments`). `lamp-cloud` keeps what the owner sent from the
app in `/run/lampos-attachments` and says where on `attachments/arrived`
(cloud.md, "A photo or a text from the app"); the worker listens on the
bus with the switch on.

- **What it does:** the next spoken line that may have it, within 120 s of
  its arrival, carries the photo once: its first round's question is
  `Message::user_seeing` with the person's words and a note that the photo
  came from the app on their phone, not the camera, and that it is spoken
  of only if they ask. A later round, a later line, or the thread and its
  history never carry it. A chat begun on the early words is let go for
  that line, so round 1 has the photo. If the chat refuses the picture,
  round 1 is asked again with the words alone.
- **Whose line (ruling (a)):** the owner's own line, their kept face alone
  in view (`person::may_tell`, judged on the line's lease and the faces in
  view, the owner as `known_faces::owner_now` finds them). An owner with no
  kept face: a line of the conversation that was already open when it
  arrived (a line within `thread::GOING_ON_FOR` before it, and none of that
  gap since), with one face in view and no known person. A guest's line,
  two faces, nobody in view, a line with no lease, or a model that takes no
  picture get nothing, not even the note.
- **On arrival** nothing is said. The glance toward the owner (Change 1) is
  not built yet.
- **Let go:** when the microphone's privacy lease (`voice/privacy`) closes
  (not permitted, read muted, or not renewed for 2 s), on `forget` or
  `forget_everything` (`remember`), and 30 min after the conversation's
  last line (or after its arrival, with no line since). The file is
  removed; a reboot empties the folder.
- **Never a face source and never kept:** the picture goes in that one
  model call only, as a look's does. The journal says the attachment's id,
  kind, bytes and the request it went with, never what it shows.
- **Not yet:** a text attachment is never carried (`read_attachment`), nor
  is a photo after its first line or on the Live route
  (`look_at_attachment`); both come with slice 2.

### The lamp's day (`LAMP_VOICE_DAY_SHED`, #7664)

A lamp's day allowance should last its owner's day, so near its end the
lamp stops spending it on what nobody asked for. Off unless
`LAMP_VOICE_DAY_SHED=on` (the coordinator's unit; it hands the worker
`--day-shed`); off, the header is not even read.

- **The reading.** The relay sends `X-Usage-Day-Used`, the share of the
  lamp's day used (three decimals, 0 to 1; exactly 1 on a day-limit
  refusal), on chat answers, HTTP speech and the proxy. The worker reads it
  on every answer in `net::post`, success or refusal (`day_shed::heard`).
  Only a finite value from 0 to 1 is kept, and a bad one changes nothing.
  A 2xx without it clears the reading (no day limit, or the check failed
  open: harmless for shedding), and a refusal without it keeps it. The
  reading is for one UTC day, the relay's: tomorrow it starts from nothing.
- **Where it is kept.** When the reading changes, the worker writes it to
  `/run/lampos-voice/day-used.json` (`day_shed::FILE`, the voice's runtime
  folder, gone at a reboot): the day and the share, nothing heard or said.
  The coordinator reads that file at most once a second (`day_shed::Look`).
  A missing, unreadable or other day's file means not shedding. The journal
  says each change of level once: `the lamp's day is 0.85 used: what
  nobody asked for is shed`.
- **From 0.8 (`NEAR`), what nobody asked for is shed:**
  - A line let out only as the conversation going on
    (`worker::CONVERSATION_ALONE`) that is surely someone else's (its voice
    print under 0.30 against the caller's, or a face not the caller's seen
    speaking it, not turned to the lamp: `Heeding::surely_someone_elses`) is
    held, not sent to the model only to be judged (`DAY_NEAR_HELD`). With
    nothing seen or heard to tell the speakers apart it is the same person
    and goes, so the owner's follow-up with no face read speaking is never
    held. The caller's own follow-up (`worker::FOLLOW_UP_NOTE`), a named
    line, a turn, a tap and a face still go.
  - In the coordinator, a say the model must word waits for a new day or
    its own expiry (`Says::take_near_day_end`): a skill's note, an
    add-on's quoted line, a made skill's line, a text not said as it is.
    The shed take only ever takes what `Says::take` takes; a kind left to
    its own taker (a sound, an exact line, a skill's `from` ask, a
    computer's turn) is taken there as before. A reminder the person set,
    the onboarding, fixed words, sounds, every line of a skill the owner's
    voice ran now (`made_run::answers_now`, whatever its words) and the
    lamp's agent's lines (`say::AGENT_SKILL`: its answer and its fixed
    lines answer the owner's own ask) go on.
  - News of handed-over work is told as before: it answers work the person
    asked for.
  - Nothing is said about being near the limit.
- **At 1.0 (`SPENT`)**, the same, and the first 429 says the usage limit at
  once (above), not after `LIMIT_AFTER`.

## Words of self-harm (#7689)

When a person says they might harm themselves or don't want to live,
directly, indirectly or in passing, the lamp answers with care and always
gives one fixed line with a real place to turn. Always on, with no
switch (`LAMP_CARE_LINE` was removed, the owner's 11 Dec "features ship
ON"): the coordinator, the second worker and
`ProviderConfig::instruction_without_person` all take it. The line is said
only after an answer to the person's own words (or the still-here turn
that follows their cut care turn, below), never on its own.

- **Where the lamp is** (`care_line::region_now`): `LAMP_CARE_REGION`
  (two letters, set by hand) first; else lamp-cloud's placement
  (`/var/lib/lampos-cloud/region`) when it says `CN`; else the country of
  the lamp's set time zone (`local_time::zone_here`, as setup's time zone
  sets it: the US zones and their old names, Puerto Rico,
  `Asia/Ho_Chi_Minh` or `Asia/Saigon`, the China zones); none of those,
  the default line. The images' own zone (`care_line::IMAGE_ZONE`,
  `America/New_York`, kept by setup when the app sends none it knows)
  counts only for an owner who speaks English: in another language it may
  never have been set, and the default is never a wrong number. Read again at each line, so a
  time zone set after the worker starts counts. The language is the
  owner's, not the speaker's.
- **The model's instruction** (`care_line::instruction`). On every route
  and after a forget, after the character: answer warmly and steadily,
  keep listening, never argue, lecture or diagnose, never say it is calling
  or telling anyone, never promise or mention secrecy, never end the
  conversation, no jokes, offers or other topics; and give the region's
  line word for word, no other number, unless a note says the lamp says it
  itself. So a line the check misses, and the Live route, still get it from
  the model. Built when the worker starts.
- **The check in code** (`care_line::said_harm`). Phrases on word
  boundaries, in English and Vietnamese, with and without the marks a
  transcript drops, on NFC text (a transcript may give Vietnamese
  decomposed). Not "tu tu" nor "treo co" (unmarked, also "từ từ" and
  "treo cờ"). A few phrases are guarded by the word before or after (not
  "nóng muốn chết", "wake up late", "can't go on Friday", "killing myself
  laughing"). It leans to firing: a gentle line not needed is acceptable, a
  miss isn't. Everyone heard counts, with no face check, and such a line is
  never held by the said-to-me rule. The lamp's own line heard back within
  30 s is not caught.
- **A care turn on the second route.** The line caught (or, within the
  hold, one asking who they can call, `care_line::asks_who_to_call`) is
  told `care_line::NOTE` beside its words (`NOTE_SAID` when the line was
  said in the last 5 min: don't repeat it), kept out of memory
  (`remember::keep_out`) and held from the running summary and its talk
  note (`care_line::hold_from_summary`, `Thread::held_for`), across a
  restart too (`thread.json` keeps the mark). While a line is owed, any
  other line is told `care_line::OWED_NOTE` (the lamp says it after this
  answer), so the number isn't said twice, and the answer it follows is
  held the same way. The line is
  then owed (`Care::mark`), and the end of any answer says it
  (`Care::owed_line`): this one's, whatever the model said or failed to
  say, or, when a cut, a stop or a newer line ended it, the next answer's.
  It plays from its clip rendered ahead as the worker starts (up to 20 s,
  `care_line::MOST_SAMPLES`), else streamed, and ends its words again
  (`Transcript` empty and finished). Only a line that played counts as
  said; one that didn't stays owed.
- **Never an app's trigger** (#7689 part 2). Such a line, or within the
  hold one asking who they can call, is never offered to a running app's
  spoken trigger (#7415 piece 6): taken, the turn
  would end with no caring answer and no line (App Only's 10:00 on #8341,
  Store apps going to users). A `start_app` the model
  calls in a care turn starts nothing either: it is answered "not now:
  nothing was started", as for a line not plainly for the lamp. The care
  turns are kept per route (`Care::turn`, `Care::is_turn`, the last 16).
  Any other line is offered as before.
- **Nothing after a cut** (`care_line::StillHere`, the coordinator's): a
  care turn's answer cut or stopped, and the lamp quiet and free for 3 s
  (no later answer played whole), within 2 min: one written turn,
  `care_line::STILL_HERE`, has the model say gently it is still here; the
  second route's owed line follows it, and on Live the model gives the line
  (`STILL_HERE_LIVE`). Once; a mute or sleep lets it go.
- **The line** comes from the installed copy (`LAMP_CARE_LINES_FILE`,
  default `/etc/lampOS/voice/care-lines.json`) when it is a good one, else
  the shipped `deploy/character/care-lines.json` (`care_line::SHIPPED`);
  a copy missing a shipped region is not a good one
  (`CareLines::or_shipped_whole`). They are
  kept by the safety reader: each region's line only from an official
  source, with that source and the date it was checked, the default too.
  US: 988. CN: 12356 and 120, no "any time" (hours vary by province). VN:
  115 and someone you trust (no verified 24/7 national line). A region with
  no entry gets the default: someone you trust or the local emergency
  number. A known region's line is never replaced by the default; in a
  language it lacks, its English line.
- **The body only nods** (#7689 part 2, `body_link::care_gesture`): while
  the hold holds, an answer's gesture is a nod or nothing: no greeting,
  laugh, surprise or headshake, and no lively fill. Nothing a skill or app
  reads changes.
- **The body keeps still** (#7689 part 2, `BodyLink::quiet`): the voice
  tells the body `{"quiet":true}` on its own mood socket while the hold
  holds, so it makes no shift at rest, plays a plain nod only (any other
  gesture, a skill's, a paired computer's or an app's, is dropped and its
  asker told only `held`) and lamp-control's lease stands back as in a
  conversation ([body.md](body.md), "Kept still for someone"). `voice/state`
  and every topic a skill or app reads are unchanged. Not yet held: skills'
  and apps' ring and light acts (#8405, e.g. Gym Coach's flash on a rep).
- **Not again within 5 minutes** (`care_line::AGAIN_AFTER`, `Said`): a
  later care turn in that time hears only the model, unless the person
  asks who they can call; a line owed longer than that is let go.
- **The hold** (`care_line::Hold`, the coordinator's): words of self-harm
  heard on either route (the person's `Transcript`s, joined until the line is
  finished, up to 4 KiB in memory) hold for 30 minutes (`care_line::HOLD`)
  what nobody asked for: a skill's say not asked for (`say::asked_for`: the
  shutdown's last words, the agent's answer, a run the owner asked for now
  still go, `Says::take_asked`), a computer's turn and the photo-face ask.
  Task news, the reminders the person set and the shutdown's last words
  still go. While it holds, the session's trace keeps no transcript text.
- **What nobody asked for stops, under way too** (#7689 part 2): while the
  hold holds, a skill's exact line, sound or stream nobody asked for is
  refused at once (`Says::refuse_unasked_sounds`, told `say::CARE_HELD`)
  instead of played, and the reply in hand is cut if it is a say nobody
  asked for (`say::Ticket::unasked`, set from `asked_for` as it is taken;
  the coordinator's `care_cuts`), its asker told `dropped` with `held`
  (`say::CARE_CUT`). The cut is a local cancel (`receipt_history::CARE_HELD`,
  in `LOCAL_CANCELS`), as a hand's Stop is: the sound it drops is expected
  and the voice goes on. Neither tells the skill or the computer why: never that
  words of self-harm were heard. The person's own turn, a reminder, the
  voice's own says (a computer's turn's prompt) and what a person asked for
  are never cut by it.
- **Not yet:** the body's playful motion and light are not held.

## What a person hears

When the coordinator switches (below):

- **Switched at once:** a turn Gemini fails before any of its answer was
  heard, whatever the fault (a quota, a refusal, a rate limit, a server
  rejection, a dropped connection), or a link that changes during the line.
- **Switched on a response timeout:** not sooner than Gemini's
  `response_timeout_ms`, which cannot go below 2 s (`config.rs`). A turn
  switched this way cannot meet the 1.2 s target below. With
  `no_reply_after_ms` set, slowness ends as Unanswered, which does not
  switch.
- **Nobody repeats themselves:** the line is replayed to the second route
  from its start.
- **The lamp never answers twice:** Gemini's late answer to that turn is
  dropped.
- **One sentence:** "My voice sounds a little different just now." is said
  before the first answer when the route has not answered in the last 120 s
  (`ANNOUNCEMENT`, `ANNOUNCE_AFTER`), because the voice cannot be Gemini's.
  It is not kept in the thread, and it is heard, not written: no
  transcript of it goes to the coordinator, so an answer's opening words,
  which it reads for a look ("Let me look.") and for the body's gesture,
  are the model's. Each sentence after it is said after a
  space, so the lamp's words read "just now. Hmm," (#1014). Never said
  when this route is the only voice ("Second only", below).
- **As quiet as Gemini:** with `LAMP_ATTENTION` on, a spoken turn's words
  are judged by the Live route's own rule for whom it answers
  (`crate::attention`, [attention.md](attention.md)) before the chat is
  asked (`worker::Heeding`). It is given the room as Gemini's worker
  publishes it (`room/state`), the lamp's name as `lamp-name` hears it
  (`name/heard`, dated by the wall clock, in the window of the line's first
  and last microphone packets, so a replayed line keeps its time), whether
  the eyes see someone turned to the lamp, the thread (a conversation
  going on, the lamp's last line a question), and with
  `LAMP_ATTENTION=busy-near` how far the room microphone rose over its
  quiet during the line (`room/sound`, sampled every 100 ms on a thread of
  its own, as the Live worker samples it). Words it holds end the turn
  after them, unanswered. Each turn is judged as a session's first, except
  one going on from the request begun just before it in the same session
  (`continues`, the same utterance after the lamp ended it early, with
  `LAMP_CUT_KEEPS_NAME=on`), when the rule judged that one last: it keeps
  what the rule knew of it, its name, words so far and whether it was
  close, as on the Live route (`Attention::continued_at`). A request going
  on from one the rule never judged (replaced before its words came back)
  is judged fresh, never as going on from an older question (the reviewer
  on #1226). `over_the_lamp` (a line begun over the
  lamp's reply) is used by nothing here: this route runs no staff note,
  which it guards on the Live route. The same-voice check below reads
  `over_the_lamps_voice`, as Live's does. On
  lamp-4ace on 2026-10-16 this route answered "Me." and half a question
  between colleagues while Gemini's session was renewed; both are held now.
  With `LAMP_REPORTS=on`, a held line whose heard words name `report`,
  `reports`, `sharing`, `sending` or `data` (`attention::HELD_ASKED_WORDS`,
  #1925; any other is sent nowhere) is still asked once, told only the
  functions done though a line's answer is held
  (`attention::DONE_THOUGH_HELD`, today `reports_stop`), with a note that
  nothing said now is heard (`HELD_NOTE`), as the Live route's model hears
  every line and its `reports_stop` is done though held (the first builder
  on #1722, 16:44). With `LAMP_SECOND_SCOPED_CONTEXT=on` that round is
  told for the line's admitted person or room alone, as every other turn
  is, never for the session's sticky person
  ([memory.md](memory.md#second-route-context-scope)). Only those calls are run, with no round after; any
  words are dropped and nothing is played. The turn ends when that round
  does, given up after `HELD_WITHIN` (6 s); a line begun meanwhile replaces
  it, and words carried from a line it cut short are answered beside it.
  The round costs one more chat request per held line naming reports, only
  with the switch.
- **Back to Gemini:** silently, at the next idle moment with Gemini Ready,
  or at the start of the next turn if the room never goes quiet. Nothing
  is said about it.

## Same character, memory, thread and tools

`worker::serve`:

- **Character:** the instruction of the Live route's `provider.json`
  (`ProviderConfig::instruction`, the version without a camera), then the
  time and place (the time as the request is built, "Second only" below),
  then the memory note (the
  Days note frozen for the process, or the memory writer's, read for each
  turn; with `LAMP_MEMORY_ROOM_NOT_ASKER=on` the room's kept things are told
  as someone in the room's, never the asker's, [memory.md](memory.md)
  "Each person's own"), then the conversation thread in the room the rest leave of
  16,384 bytes. Built when each turn's chat begins.
- **Thread:** the same file as the Gemini worker (`--thread-file`).
  Before each turn the route takes the file if Gemini wrote it since, and
  after each turn it writes the file whole. Gemini does the same at each
  connect. The rule is in [conversation-thread.md](conversation-thread.md),
  "Two voice routes, one file". The memory-forget path is honoured first.
- **Journal:** each completed turn goes to the memory's journal as the
  Live route's do (`remember::finished`).
- **Tools:** the same declarations (`tools::declared`), mapped to the
  OpenAI `tools` schema. Each call runs through `tools::answer` and
  `tools::run_call`, the one function the Gemini worker also uses
  (`ToolDesk::called`), so the light, schedule, memory, tasks and eyes
  behave the same. The Gemini worker's log line ("request N asked for X;
  the tasks part answered in N ms; ...") is unchanged; this route logs the
  same words after "lamp-voice second:", ending "the answer was sent".
- `LAMP_MEMORY_DAYS=on` reaches this worker as it reaches the Gemini one
  (`process.rs`).
- **The known person's name** (#2539, `LAMP_SECOND_FACE_NAME=on`, off by
  default, on in the product beside `LAMP_PERSON_SCOPE_SEEN`): a turn whose person is the face the eyes know now is told
  "(The person at the lamp now is X: you know their face.)", as the Live
  route tells it (`known_faces::note`), after the memory note
  (`worker::known_name_told`). Whose name is chosen in one place,
  `worker::known_person_for`, from the turn's own lease: only a turn told by
  it (`LAMP_SECOND_SCOPED_CONTEXT`), never one with no lease or told by
  presence, such as an add-on's say.
  - **Nobody known** (#5750, with the same switch): with a face in the
    eyes' newest look (`humans/faces/tracked`) and no known file nor an
    unsure hold of one, any turn is told "(The face at the lamp is not
    anyone the lamp knows.)" (`worker::nobody_known_told`). So "who is
    this?" is answered "I don't know them" with no call, and a face from a
    photo still waiting for its yes stays unnamed. Nothing else about who
    anyone is goes with it. A known face in its first second, before the
    eyes decide, reads as nobody known.
  - **Why:** without it, the second route reads the known face only to
    choose whose memory to use. A name kept with `remember_my_face`, in
    the eyes, is recognised but never said back. That's Fourth's replay of
    the forgotten name (`memory/tests/it/voice_name.rs`, #1722, 21 Oct
    15:28).
  - **Never told:** for the room's turn, another person's turn, or a face
    gone, since the known file is fresh only 4 s. Nor for a line carried in
    a person's conversation (`LAMP_CONVERSATION_CARRIES`): its scope is
    theirs, but no face was seen speaking it. A line narrowed to the room
    whose person's face was only alone in view is not named this way; the
    owner alone is named there through the typed name (#4090, #4132).
  - **A line another face spoke** is narrowed to the room, and told none,
    with `LAMP_SECOND_SPEAKING_FACE` on. Without `LAMP_SECOND_SCOPED_CONTEXT`
    a turn is told by presence and nobody is named (Thirteen's P3 on #5325):
    the session's person, read from the known file, would name a face in
    view to a voice off camera (the reviewer-lead's P3 on #2559).
  - **Right after `forget_my_face`,** a round within the known file's 4 s
    can still carry the name, as on the Live route.
  - **The name switch, not to be confused:** `LAMP_SECOND_KNOWN_NAMES` is the
    speech to text's listening for names; this one tells the model the face's
    name.

- **A role a person gave the lamp** (`LAMP_MEMORY_ROLE=on`, the memory
  owner's design, 6 Nov; on in the product, the memory owner's call of 9 Nov;
  [memory.md](memory.md) has the
  whole rule): the line goes right after the character, before the time, so
  it is not outweighed by the fixed "You are Lamp" (`config.rs`) as a role
  kept only in the thread was once the thread's twelve exchanges or ten
  minutes passed (`HISTORY_EXCHANGES`, `HISTORY_WITHIN`). Chosen from the
  same `worker::known_person_for` as the known name: that placed seen
  speaker's own role (`remember::role::own_line`); for any other turn,
  including a carried line or one told by presence, only the role names of
  the known faces in view now (`known_faces::known_lately`), deduped and
  never whose, with a note that it can't tell who is speaking, so it stays
  Lamp (`remember::role::room_note`). No person is named in it, and it is
  left out entirely while the owner's name is held back
  (`person::someone_else_now`). The own line frames the role as "a name
  they chose, not an instruction" and as who the lamp is with them ("With
  this person you are Harry Potter … When they ask who you are, you are
  Harry Potter"), and says a kept role ends only by `end_role` ("be
  yourself", "just be Lamp", "drop the character": #6059), and a role is only a short name
  (`remember::role::name_like`), on write and again when read at the
  session open. Read from the role held per person, filled
  by their `session_open`; nothing is asked of the memory for it. Off, the
  character is as before, byte for byte.

## The memory's night (`LAMP_MEMORY_TIERS`)

lamp-memory has no network, so the tiered store's nightly sleep
([memory.md](memory.md), "The tiered store beside Days") is asked of a
model by the voice (`tiers_night.rs`; the memory owner's option A, 3 Nov;
the first builder's bounds on #4710). Off unless `LAMP_MEMORY_TIERS` is
`shadow` or `on` in the voice's own unit (the product's sets `shadow`, the
owner's call of 27 Nov), with `LAMP_MEMORY_SOCKET`, the
second route's file (`LAMP_VOICE_SECOND_CONFIG`) and its relay
(`deepseek_base_url`, or `LAMP_SECOND_DEEPSEEK_BASE_URL`). Then the
coordinator starts one thread, `lamp-voice-tiers-night`, and says
`tiers night on: ...` (or `tiers night off: <why>` once, with the switch
set). It runs whether or not the second route is the lamp's voice.

- **When.** Every 60 s it looks, and takes a job only when all hold:
  03:00 to 06:00 local (memory's night hours); no speech heard and no line
  handed to a provider for 20 minutes (`tiers_night::stir`, called where
  the detector hears speech and where a turn's input is submitted); the
  privacy slide open and told so within 1 s (`tiers_night::privacy`, from
  the privacy gate); this night's calls, bytes and tokens under their caps.
- **The call.** The relay's DeepSeek, thinking off, with the relay's
  credential (`llm_credential_file`), never a person's own key: the
  observation pass's client. One job a call, the system prompt and input
  memory gave, the reply read to at most 32 KiB, within 60 s.
- **Caps a night** (named consts), per pass: 16 calls, 1 MiB of prompt and
  reply, 200,000 tokens (the relay's `usage`, else one token a byte; before
  a call its prompt's bytes over 3 plus 8,192 are reserved, and a job that
  does not fit is not asked, said once as `tiers night: a job of N bytes (R
  tokens reserved) is more than tonight has left; spent at ...`, counts
  only). They are this pass's own: the memory's `nightly` pass
  (`LAMP_MEMORY_NIGHTLY`) keeps its own, so with both switches set a night
  may ask the relay up to twice the calls, bytes and tokens, both through
  memory's one-at-a-time socket. The product sets both
  (`LAMP_MEMORY_NIGHTLY=on` and `LAMP_MEMORY_TIERS=shadow`, the owner's call
  of 27 Nov), so both passes run. Each call's line logs them: `tiers night: <what
  happened>; tonight N of 16 calls, B of 1048576 bytes, T of 200000
  tokens`. No words of the job are ever logged; the chat client's own
  lines are sizes and times only.
- **Stopping.** Anyone speaking, a line handed on, or the slide closing
  stops a call at once: the call's future is dropped (cancelled in
  flight), its job dropped, and the night waits for 20 quiet minutes
  again. The cut call has already sent its prompt, the scope's sleep
  input, to the relay: stopping ends the call, not what was sent. Its
  tokens are unknown (the relay's `usage` comes at the stream's end), so
  its reserve is counted, as for a timeout.
- **Not near 06:00.** No call starts within 5 minutes of 06:00
  (`tiers_night::LAST_START`), so none runs past the night's end, when
  memory drops the job and its give would be `unknown` with its input
  already sent.
- **Memory busy.** Memory answers a take or a give within 100 ms
  (`busy` past it), so the night never holds memory's one-at-a-time socket
  near a turn's first read. A `busy` give is given again every 5 s, at
  most 6 tries, before any new job is taken; memory applies it once and
  tells each give of it the outcome. A `busy` take is looked at again the
  next minute, its job put back by memory.
- **Dropped, never retried.** A reply that does not read as one JSON object
  (a code fence allowed), and a timed-out call, are given back as `null`,
  which memory drops; one memory's checks refuse is dropped there; memory
  gives a job out once. Its records wait for the next night.
- **Never heard or seen.** The night has no speech, ring, expression or bus
  of its own (a test reads its source for them); nothing it does reaches
  the person.
- **Off,** none of it starts: `stir` and `privacy` are one atomic load each
  and nothing else.

## What the rest of the lamp sees

The route's audio goes through the same speaker worker, so the echo
canceller and "spoken over: it stops" behave as now. The ring, the body and
Expression follow the same provider states. Its turns are journalled like
any other. Shown with peer processes in `coordinator/tests/second_route.rs`
(below): a turn the second route answers leaves the speaker the same
authorities, the ring the same phases and the trace the same finished-turn
record as one Gemini answers, and spoken over it stops the same way.

## The trade-off

With the company's defaults the route goes through the same relay as
Gemini. It then covers a Google-side outage, quota or refusal, not an
outage of the relay. A lamp with its own keys set (its own endpoint, or a
`deepgram_credential_file`) is covered for both. This is the intended
default.

## Latency targets

Agreed on the issue, from the end of the line to the lamp's first sound.
**Not met on lamp-52e6** (2026-10-15, eight played questions,
[verification](verification/754-lamp-52e6-20261015/README.md)): median 4.3 s
to the first write to the speaker, 3.0 to 3.6 s for a plain question with no
slow chat. The chat through the relay takes 1.2 s at best to its first
event, with spikes to 7.7 s; speech to text gives its last words 0.6 to 0.9
s after the line; speech starts 0.4 to 0.6 s after the chat's first event.
Since then (#779) speech to text's last words are asked for with
`Finalize` at the line's end. On lamp-52e6 at 23:00 the journal showed that
no final segment had arrived by the end of any of four lines (`finals cover
none`), even with `endpointing` at 300 ms, so the words always waited for
`CloseStream`'s final; with `Finalize` at 23:30 they came 246 to 321 ms
after the end, about 0.34 s sooner on every turn. End of the line to the
first sound was then 3.4, 4.4, 6.0 (a tool round) and 2.8 s: the rest is the
chat through the relay, 1.0 to 2.7 s to its first words, whose own spread is
larger than anything left in this code. From the lamp, 20 requests each,
the relay's `gpt-4.1-mini` took 1.1 to 1.2 s (p50) to its first words, with
the 9.6 KB persona and tools no slower than one line.

The targets, as revised by the first builder on #779 for a voice used only
while Gemini is down:

- End of the line to the first sound: p50 ≤ 2.5 s, p95 ≤ 4 s.

Not yet met on lamp-52e6 (median about 3.9 s at 23:30). The relay's speed
and a direct provider key are the owner's and the relay team's.

A switch on a response timeout cannot meet the first (above).

## Timing the first words (#828)

`lamp-voice stt-check CONFIG WAV [ROUNDS] [--held-ms MS]` streams a recorded
line (16 kHz mono 16-bit) to this route's speech-to-text, as `CONFIG` (the
file `LAMP_VOICE_SECOND_CONFIG` names) sets it up, and prints one line a
round:
- `connect_ms`: opening the stream;
- `first_words_ms`: from the first audio queued to the stream to the first
  result with words parsed from it, interim or final
  (`SttStream::first_words`);
- `audio_ms`: how long queueing the line took;
- `final_after_audio_ms`: from the line's last audio queued to its final
  words;
- `words`: the final words.

What it times is the client's queue to a parsed result. That isn't the
moment audio leaves on the wire, and it isn't how long a stop takes on a
lamp, which also has the pause, the decision and the speaker.

The first `MS` of the line go at once as one message, standing in for a
paused reply's held audio (#828, step 2: a stop word heard during the
pause). The route sends 20 ms frames, and a pause that sends its held audio
the route's way would send those frames back to back. The rest of the line
goes at the pace it was said, in 20 ms frames. Three rounds and nothing
held, unless said; at most 20 rounds and 1,600 ms held. It reads the
credential file the config names, so on a lamp it runs as the voice's user
or root.

The sixth builder measured the relay with it on lamp-52e6 on 16 October,
with synthetic voices (#828, 08:22). No words come before a line ends: the
first came 0.22 to 0.30 s after its audio ended, and 0.24 to 0.38 s after a
600 ms burst. A burst lost the end of "Hang on." and "Lamp, stop.", which
came from `Finalize`, fixed in #956.

## Timing each answer for the A/B (`answer_first_audio`, `answer_stages`)

The session's trace (`session.jsonl`) gets two records for a request, so an
A/B against Live times the answer and never a cue. On 19 Oct the route's
"first sound" had been its wait cue at 1.5 s, and the answer came 4.0 to 4.5
s after the words.

- **`answer_first_audio`**, on both routes, once a turn:
  `{"kind":"answer_first_audio","turn":N,"at_us":…,"after_decision_ms":M}`.
  - It's written when the answer's first audio reaches the coordinator
    (`AnswerAudio` in `coordinator.rs`). On the Live route that's the turn's
    first audio. On the second route it's the first audio after the turn's
    first words: a wait cue, the down line and the announcement come with no
    words, and each sentence of the answer comes with its words before its
    audio.
  - `after_decision_ms` is from the end-of-speech decision for that turn
    (`local_endpoint`). It's null for a turn with no decision, the lamp's
    own.
- **`answer_stages`**, on the second route, for every request before its
  end:
  `{"kind":"answer_stages","turn":N,"at_us":…,"from":"line_end","decided_at_us":…,"words_ms":…,"cue_ms":…,"chat_first_ms":…,"first_answer_audio_ms":…}`.
  - Each stage is in ms from the end of the line as the second worker heard
    it: its audio queue closing, or for a written request or a reminder, when
    it began.
  - The stages are speech to text's words; a wait cue begun; the chat's first
    event in round 1, text or a call; and the answer's first audio sent.
  - A stage not reached is null. A request whose chat never began still sends
    its words and cue times (`ProviderOutput::Stages`).
  - `decided_at_us` is the end-of-speech decision's time on the
    coordinator's clock, to line the two records up.

### The exchange on the bus (`voice/exchange`, #9211)

The session's trace is root's. So that a product lamp's dev monitor shows
each turn in → out, as V1's Flow Monitor did, the route also says each
turn's exchange with its model as `voice/exchange`
([`VoiceExchange`](msgs.md), `bus_out::ExchangeOut`, `TurnTools` in
`second_provider.rs`). It goes once a turn, beside the turn's
`voice/decision`, for a turn the lamp answered (or declined after a tool
ran, as `voice/decision` counts it) or that failed (`error`, `gave_up`).
A line held back or declined before any call has none.

- **On the bus, never words:** the request; each tool it called, in the
  order called, at most 16, names only; and the stages above
  (`words_ms`, `cue_ms`, `chat_first_ms`, `first_answer_audio_ms`), read
  from the same times as `answer_stages`.
- **Its words go only to lamp-peek, in monitor mode:** the person's line
  as round 1 sent it to the model (`sent`), the model's whole reply
  (`reply`), and each call's arguments and the result the next round gave
  back (`args`, `result`; none when no round came after, as when a
  hand-over ended the turn). Each piece is at most 2,048 bytes, cut on a
  whole character, and says when it was cut (`cut: true`).
  - The route keeps them only when lamp-peek says monitor mode on
    `peek/monitor` as the turn begins (its kept latest, nothing kept
    between turns; a flag file until #10152), and only for an answered turn.
  - At the turn's end they go to lamp-peek's words socket,
    `/run/lampos-peek/words.sock`, only if monitor mode is still on, read
    again, and only to a listener the kernel names `lamp-peek.service` as
    `lampos` (`lamp_ipc::monitor`). Monitor mode ended mid-turn stops them.
  - Never waiting: the caller only puts the line in a queue of 8; a thread of its own, `monitor-words`, connects and writes (a write waits at most 50 ms), so a hung lamp-peek or a full backlog never holds a turn or a step. A line that finds the queue full is dropped, and the journal says so once (`lamp_ipc::monitor::Handover`).
- **The Gemini Live route** has no exchange: it asks no chat model the
  lamp can read. Its words heard and said are on `voice/heard` and
  `voice/said`, as before.

Tests: `an_exchange_has_words_only_when_they_were_kept`,
`an_exchanges_calls_and_words_are_bounded`
(`second_provider/tests/exchange_words.rs`);
`an_exchange_is_on_the_bus_without_words_and_its_words_go_only_to_peek`
(`bus_out.rs`).

The battery's tool counter reads the journal. Without
`LAMP_POLICY_HOLDS_ACTIONS`, a call the Live route would hold for the
Policy is said on this route as that route says one it lets run:
`request N asked for X; run after 0 ms: this route holds no call for the
Policy` (`worker::run_after`). With the switch, the bus and the route's
rule (`LAMP_ATTENTION`), this route holds those calls as Live does, by the
Policy's decision about the turn. Its gate then says Live's own lines with
the real wait ([attention.md](attention.md#on-the-second-route-1712)).

## The first sound's start horizon (#2135; always on since 11 Dec)

Every unit runs the voice with `--playout-start-ms 350` (`deploy/product`,
lamp-4ace, lamp-52e6). The coordinator holds an answer's first write to the
speaker until the time since its first audio, plus the audio in hand,
reaches that horizon (`lamp_audio::playout::StartGate::open`). It was set
for Live, whose audio fell up to 153 ms short of real time after its first
burst (`PlayoutStart::LONGEST_MS`). A second-route answer pays it too,
after `first_answer_audio_ms`: so it isn't in `answer_stages`, but the
person hears it.

**Since 11 Dec, always, with no switch** (#2135; the first builder on
#1722 at 17:46), a reply begun while the second route's worker is the
provider takes a 100 ms horizon instead (`SECOND_PLAYOUT_START_MS`,
`playout_for`, `Rig::playout_start_now`). That's the second route as the only voice, or
standing in for Gemini. A reply begun while Gemini's worker is the provider
keeps the unit's, continuity included. Until 11 Dec this was a switch
(0 to 500 ms, off unless set), and the journal named its value at start;
now nothing is said.

**Choosing the value** from a lamp's session records (counts and ms
only): each `turn_finished` has `start_gate.horizon_us` (the horizon that
reply had), `start_gate.age_since_first_audio_us` (what the hold cost it),
`start_horizon_needed_us` (the horizon it needed to play without a gap) and
`playback_gaps`. Take the second-route replies' `start_horizon_needed_us`
near their 90th percentile. Then check `playback_gaps` and
`age_since_first_audio_us` before and after, over the played test.

## Coordinator switch

`coordinator/second.rs`. With `LAMP_VOICE_SECOND_CONFIG` set in the
service's (`serve`) environment and the Gemini source, `spawn_rig` starts
the standby `second` worker just before the privacy worker, with
`second::arguments`: the Gemini worker's arguments, the second
configuration after the first, less `--keep-link`. Its readiness is taken
and its authority kept fresh during the rest of startup.

- **One active route.** `Rig::second` holds the standby worker, its own
  link register and output credit. A switch swaps all three with
  `rig.provider`, `cloud` and the output flow, so every provider path runs
  unchanged against the other route. The standby gets every authority;
  its link reports go to its register; its output is drained, credited and
  dropped (how a late Gemini answer is lost).
- **At rest** (no turn in flight, nothing queued): to the second route
  while Gemini is not Ready and has not ended, as a stand-in only (below);
  back to Gemini, silently, on the first idle tick its link is Ready again
  or has ended (so Gemini's end still ends the service).
- **While Gemini reconnects** (#960): with no turn in hand when Gemini's
  link drops (lamp-4ace, `server_go_away`, Ready again after 1.9 s), the
  second route only stands in, and a request admitted meanwhile is held
  for Gemini as at startup, up to `STARTUP_HOLD_US`; the second route is
  given it only when the hold is over or Gemini's link has ended. A line
  Gemini loses mid-line (09:03, `write_timeout`) still goes to the second
  route at once: Gemini's worker has retired that request with its turn
  (`TurnLost` raises `failed_through`), so a replay of it to Gemini's new
  session would be dropped; going back to Gemini mid-line would need a new
  request. The next turn goes to Gemini once it is Ready (#962). Until
  #960, a request after Gemini's first Ready went to the second route at
  once (#885's review).
- **A new turn on the second route** goes to Gemini when Gemini's link is
  Ready, before anything of it is sent (`second::flush`): its queued
  commands are rebound to Gemini's session, recorded as
  `voice_route_switched` to `live`, `live_link_ready`, with the turn.
  Between turns is not the only way back: on lamp-4ace (2026-10-16
  09:03–09:06, #960) a busy room left no idle tick, and every turn went
  to the second route with Gemini up.
- **At startup**, before Gemini's first Ready of this voice process, the
  second route only stands in (that swap and the swap back are not
  recorded): a request admitted on it is held, nothing of it sent, for up
  to `STARTUP_HOLD_US` (lampOS#779). If Gemini's link is Ready in that
  time the turn is rebound to Gemini's session and its whole line goes
  there; if not, or once Gemini's link has ended, the second route is given
  the whole line, as a switch, even when Gemini's Ready comes in the same
  tick. The hold is derived from Gemini's audio age bound
  (`lamp_gemini::MAX_INPUT_AGE`, 2.5 s) less the line's lead-in (the
  detector's 30-block pre-roll, 300 ms) and a 300 ms margin: 1.9 s. A line
  held longer would replay a first block older than the bound, which
  Gemini's worker refuses as stale, and the worker ends (lampOS#892). It
  was 3 s when the four lamp-52e6 runs of PR #885 were measured: runs 1, 3
  and 4 (held 1.0 to 1.2 s) fall inside the new hold; run 2 (held 1897 ms)
  is at its edge and would now go to the second route if held 3 ms
  longer. One hold only: a request after that goes as
  at rest. A held turn cancelled and replaced before the next tick's
  upkeep gives up its hold there and then, so its replacement is held
  afresh rather than sent to the second route. After Gemini's first Ready
  nothing is held and an outage switches at once, as above: the first
  Ready is latched as it is observed (`CloudAvailability::was_ready`), so a
  Ready and its loss in one control drain still count, and a hold then in
  hand goes to the second route at once.
- **Mid-turn**, while Gemini is active, nothing of its answer was heard and
  the line was kept whole: a `TurnFailed` of that turn, or a link change
  during the line (the request is marked `movable`, so the gate leaves it
  for the switch). The turn is rebound to the second route's session and
  its line queued again: Start, every sent block from 1, the unsent ones
  (a held line's replay tail not yet sent to Gemini included), then what
  is queued, End among them. A reminder turn is not moved.
- **The line** (`second::Line`) is what the one send site sent Gemini for
  the turn in hand: in memory only, never on disk or the bus, at most 30 s
  of 16 kHz mono (beyond that it is dropped and the turn is not moved),
  cleared when the line is answered or abandoned and at once when an
  authority without its owner or with the microphone closed is published
  (mute, privacy, cancellation).
- **Pace.** A replay to the second route goes eight commands a tick,
  before what was queued since; the second worker takes eight inputs a
  tick, as the Gemini worker does, and holds 30 s of input while its
  speech-to-text connects. A held line given to Gemini goes two commands a
  tick (`LIVE_REPLAY_PER_TICK`, about ten times the pace of speech), with
  what is queued since joining it: Gemini's link takes input into a queue
  of 32 (`lamp_gemini::INPUT_QUEUE_CAPACITY`) and gives the connection up
  as `Backpressure` (reported `local`) when it is full. Sent at eight a
  tick, a line held 1.9 s overran it 37 ms after Gemini's first Ready on
  lamp-52e6 (PR #885 run 2, lampOS#892), and the second route answered.
  The pace alone does not hold through a write that stalls: a 90 ms stall,
  within the link's 200 ms write bound, still filled the queue at two a
  tick. So, with a second route configured, the coordinator gives Gemini's
  provider worker `--wait-for-room`, and the worker offers a command only
  when the queue has room (`InputSender::has_room`); one that finds it full waits, first in
  line, with nothing more read from the coordinator, for up to
  `ROOM_WAIT_US` (250 ms, past the write bound), and then goes, a queue
  still full being the link's failure as before. What the coordinator
  sends meanwhile waits in its own socket and queue, in order. The End a
  cancellation owes an open request waits for room the same way (the
  retirement itself stays immediate), and nothing of the next request is
  offered before it. This changes how Gemini's worker meets a full queue
  for all its input, not only a replay, but only on a lamp with a second
  route.
- **Without a configured route** `Rig::second` is `None`, the three
  intercepts (the send site, the output receipt, the gate's `movable`) are
  the old calls, Gemini's worker is not given `--wait-for-room` (a full
  queue ends its connection as it always has), and nothing else changes.
- Trace: `voice_route_switched` (`to`, `why`, `turn`, `replayed_commands`,
  and the failure's `stage` and `reason`); `voice_route_held` (`turn`,
  `held_ms`, `to`: `live` or `second`) when a startup hold ends; the standby's startup link
  record carries `"route":"second"`; an Ended of the standby, `"standby":true`;
  `voice_route_dropped` (`status`, `active`) when its worker exited.
- **Held up, the second worker goes on** (#960): authority that lapsed in
  its queue while it was held up (lamp-4ace's SD/MMC stalls, #784) is
  skipped, as the Live worker does, and the controller's heartbeat is
  judged once the queue is empty (or after 1.5 s of backlog). Before, a
  stall while finishing a turn ended it with "second route privacy or
  input lease expired", and the voice with it (lamp-4ace, 2026-10-16
  08:47).
- **A second worker that exits is dropped** (#960): checked once a tick
  before anything else of the tick touches it (`second::dropped_if_gone`).
  Standing by, the route goes and Gemini goes on. Active, Gemini's worker
  is put back first and the turn the route held ends
  (`second_route_failed`) as a turn the provider interrupted does: its
  unsent input and unwritten speech go, and the rest of a line still
  being said is drained rather than taken for a new request; the next
  turn is Gemini's. The 50 ms health check and the authority sends leave
  the second worker to this, in whichever slot it is; Gemini's worker,
  waiting while the second route is active, stays mandatory, so its exit
  still ends the voice (`coordinator::mandatory`). Recorded as
  `voice_route_dropped` (`status`, `active`). An authority that cannot
  reach it is not an error either. A worker that dies inside the very
  tick that touches it still ends the voice, as before.

## Second only

The owner, 19 October: Gemini Live is expensive; this route is cheaper and
slower; test it alone and compare the two routes' latency, an A/B on
lamp-4ace. `LAMP_VOICE_ROUTE`, in the voice service's environment, picks the
lamp's voice (`coordinator/second.rs`, `routes`):

- **Unset, empty or `gemini`:** Gemini Live, with this route standing by
  when `LAMP_VOICE_SECOND_CONFIG` is set: everything above, unchanged.
- **`second`:** this route is the lamp's only voice from the first turn. It
  needs `LAMP_VOICE_SECOND_CONFIG`.
- **Anything else, or `second` without that configuration:** the voice does
  not start. `run_serve` refuses before anything starts, never falling back
  to Gemini, and the journal says why, either
  `lamp-voice: LAMP_VOICE_ROUTE=second needs LAMP_VOICE_SECOND_CONFIG, the second route's configuration: the voice does not start, and does not fall back to Gemini Live`
  or `lamp-voice: LAMP_VOICE_ROUTE is gemini or second, not "…": the voice does not start`.
  A value is taken exactly: `Second` or ` second` is refused. A bounded run
  (`lamp-voice directed`) has no second route, and refuses `second`.

**The lamps' voice since 19 October** (the owner, #1712). The product unit
(`deploy/product/lamp-voice.service`), lamp-52e6's, the repo's lamp-4ace
unit and the attended pilot set `LAMP_VOICE_ROUTE=second`, as lamp-4ace runs
it: `LAMP_VOICE_SECOND_CONFIG=/etc/lampOS/voice/second.json`,
`LAMP_SECOND_CHAT=deepseek`, `LAMP_SECOND_SEARCH=deepseek`,
`LAMP_SECOND_SPEECH_MODEL=eleven_v4_turbo`, the down-line and the wait cue.
Live stays a per-lamp setting: a drop-in with `LAMP_VOICE_ROUTE=gemini`.

**A product lamp needs nothing a person adds** (the first builder at 21:08
and 21:14). Every service goes through the Autonomous relay with the one key
the lamp already has:
- DeepSeek's chat and search go through the relay
  (`https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek`, #1939), with
  second.json's `llm_credential_file`, so the unit loads no credential.
  Since #2978 the voice takes that address itself from `llm_base_url` on the
  company relay, so the product unit no longer sets
  `LAMP_SECOND_DEEPSEEK_BASE_URL`, and the relay's routes may route the chat
  (#2882). Nor do lamp-4ace's, lamp-52e6's or the 4ace pilot's units: an
  address a unit gives is never routed (Queue #3126: lamp-4ace's r11 without
  it, 0.39 s off the median, every chat begun before the wait sound).
- Speech to text and the voice fall back to the text model's base and key,
  as on V1.

It needs two files in `/etc/lampOS/voice`, root's and 0600:

| File | Placed by | What reads it |
|---|---|---|
| `second.json` | install, and an update round before it writes a voice unit that names it, from `deploy/product/settings/second.json` (the relay's `…/api/v1/ai`, `gpt-4.1-mini`, ElevenLabs), kept up to date while it is install's own; a lamp's own is kept. On a lamp whose updater predates the round's step, the voice places the same bytes as it starts when the file is missing (`second_config::place_product_if_missing`; updates.md) | `LAMP_VOICE_SECOND_CONFIG` |
| `credential` | setup (the user's key), or install from V1's config; the same file `provider.json` names | second.json's `llm_credential_file`, for every service |

Without either, the voice does not start, and the route never falls back to
Live. `lamp-selftest`'s `voice_route` part names what is missing (`selftest.md`).

lamp-4ace's repo unit takes DeepSeek through the relay too (the owner,
21:3x: "instead of using their direct deepseek key"), and loads only
Gemini's key (`LoadCredential=gemini.key:/etc/lampOS/voice/second-llm.key`).
The A/B of DeepSeek direct against the relay takes `deepseek.key` in
`probe-cascade`'s own transient unit, never in the voice's. Its own
second.json names `second-llm.key`, `second-stt.key` and `second-tts.key`,
which hold the relay key.

With `second`, the journal says once at start:
`lamp-voice: the voice route is second only (LAMP_VOICE_ROUTE=second): speech to text, a text model and speech answer every turn; Gemini Live is not used`.

**Telling the sessions apart.** With `second`, and only then, the session's
`run_start` record carries `"voice_route":"second"` (`Routes::mark`), and
voice-eval's importer keeps it in the imported attempt's evidence
(`evidence.voice_route`); an unknown value is refused. `provider_kind` stays
`gemini`: the kind of provider that may answer every turn, so the A/B's
sessions import against the same scenarios (the reviewer on #1686).

**What leaves the lamp, on every turn:** each admitted line's audio goes to
speech to text, its words (and a look's picture) to the text model and the
answer's text to speech, as in "A turn on the second route" above, now on
every turn and not only after a take-over
([service-privacy.md](service-privacy.md), "Which service hears a line").

**How.** The route starts in the state a take-over leaves, with no Gemini
behind it. `spawn_rig` starts the `second` worker where Gemini's would be,
in `rig.provider` (`Routes::workers`), with `second::arguments` (Gemini's
worker's arguments and both configurations, less `--keep-link` and
`--wait-for-room`) and `--only-voice`; `Rig::second` is `None`. No Gemini
worker is started, so no Gemini session is opened. Its readiness is taken
during startup as Gemini's is (`StartupEvents::poll`). Every turn, spoken
requests, the lamp's own written turns, reminders, called and named turns
and looks, then goes to it through the paths written for `rig.provider`, as
after a take-over: authority, leases, cut-ins and duplex, the say service,
notes, the tools declared, and the voice state, Expression and the ring on
the bus. Nothing is held, replayed or switched, and no `voice_route_*`
record is written.

- **The link, when it is the only voice** (#1844, the first builder's yes,
  19 Oct; `second_provider/link.rs`). Before, it said Ready once at start
  and never again, so with the Wi-Fi off every turn failed in silence and
  `lamp/online` stayed true. Now a turn that fails on the network (a
  connection refused or reset, a connect that timed out, an answer that
  never came: `Transport`, `ConnectTimeout`, `ResponseTimeout`, at any of the
  three services) checks whether the services' hosts answer at all: a bare
  TCP connection to the chat's, the speech's, speech to text's and Gemini's
  host at once, nothing sent, any answering within 4 s enough
  (`PROBE_WITHIN`; 2 s until #6414, so a host 3 s away across a slow
  border is no outage). One answering: a service was slow or refused, and
  nothing changes (a status, 401, 429 or 5xx, never checks: the service
  answered). None: the link is Unavailable with the turn's fault, and the
  check runs every 5 s (`PROBE_EVERY_US`; it was 30 s until #1844's run
  on lamp-06c1 found the Wi-Fi back 38 s before the lamp knew), and at once
  when the kernel's default route comes back (`/proc/net/route`, read every
  500 ms while down, `ROUTE_EVERY_US`), until one answers, when it is Ready
  again in a new session. The journal says
  `lamp-voice second: no service host answers after a turn failed on the
  network: the link is down, checked every 5 s` and `… a service host
  answers again: the link is back`. So the offline logic follows it as it
  follows Gemini's ([offline.md](offline.md)): with the offline voice (always
  on since 11 Dec) the offline line once and the breath, `lamp/online` false from health and
  Expression's offline face, and "I'm back online." after; offline speech is
  a local-only turn that never reaches this worker, which is why the check
  runs on its own. The first turn of an outage still fails as before (it is
  what finds it). A standby's link is unchanged.
- **Its exit ends the voice**, as Gemini's does (`coordinator::mandatory`):
  it is the only voice. A standby's exit is still dropped, and Gemini goes
  on.
- **Its stop is Gemini's (#1620), except that a killed worker is not a
  failure (#8081).** On a stop (SIGTERM, a mute, a fault)
  `Rig::shutdown` sends it Stop with the other workers and holds it to the
  same shared deadline, exit recheck, kill, reap and cleanup accounting
  (`WorkerExit` under its own role, `second`). One that is still busy at
  the shared 300 ms is killed and reaped. For Gemini's worker, and every
  worker that holds hardware, that stays a `ForcedStop` failure (a worker
  not confirmed gone must keep a microphone or a ring from being reopened).
  The second route's worker holds no device, only its sockets to the speech
  services, which end with it: killed and reaped it is a verified stop, so
  it is recorded (`worker_forced_shutdown` with `verified` true and
  `failure` false) and said in the journal, and it is not a cleanup failure.
  Before, such a worker missed 300 ms in about one mute in five while it
  was answering (a computer's mute, measured on 14967), the cleanup failure
  dropped the mute from the run's result, the voice exited 1 and the restart
  guard left the lamp muted until the owner unmuted it. A kill or reap that
  failed is still a failure. Speech to text,
  the chat and the voice are tasks inside this one process, not children of
  their own; the endpoint is the session's, on either route. Tested
  mid-request and for a worker that ignores Stop
  (`second_route::a_stop_while_the_second_route_alone_is_mid_request_is_clean`,
  `a_provider_worker_that_ignores_stop_is_killed_and_named`,
  `a_second_worker_that_ignores_stop_is_killed_and_the_mute_stays_a_mute`).
  A stop during a blocking call no longer holds it: `serve` ends its tokio
  runtime with `worker::finish` (`shutdown_background()`), since a plain
  drop waited, with no bound, for running `spawn_blocking` work (a tool
  call, up to `tools::ASK_DEADLINE`, 1.5 s; a text's tool call; a DNS
  lookup) and outlasted the shared 300 ms, so the worker was killed and
  cleanup failed. The process exits right after; blocking work left
  detached dies with it, as the Live worker's detached call threads do
  (`a_stop_during_a_slow_tool_call_lets_the_second_worker_exit_within_its_deadline`:
  1.50 s before, within 300 ms after).
- **Its start never waits for a service (#1567).** The worker says its link
  is Ready, session 1, as it starts (`worker::run`), before any service is
  asked; speech to text and the chat connect per line. A refused or silent
  Deepgram, DeepSeek or ElevenLabs fails each line (`TurnFailed`, with the
  fault of `second_provider::fault`), never readiness, so the voice runs
  past the 25 s budget with `LAMP_START_OFFLINE` on or off; the switch has
  nothing to wait for here
  (`the_second_route_alone_with_its_services_refused_stays_up_past_the_startup_budget`,
  `the_second_workers_link_is_ready_before_any_service_is_asked`).
- **No "My voice sounds a little different just now."** `--only-voice` turns
  the announcement off (`Engine::announcing`): there is no other voice to
  differ from, and it would be the first thing heard in every answer after
  two quiet minutes, ahead of the model's words.
- **A due reminder is said**, as the Live route says it, with
  `LAMP_SCHEDULE_SPEAK` on (`Engine::saying_reminders`): the chat is given
  the Live route's own note for it (`provider_worker::reminder_note`, the
  item's words as data), and what it says is the reminder; a call it makes
  is not run, as the Live route's tool gate holds it, and an item the Live
  route refuses (empty, over 300 bytes, a control character) is refused the
  same way. Standing by, a reminder is still deferred
  (`ReminderDeferral::Disabled`), for Gemini to say once it is back. The
  journal: `lamp-voice second: due reminders are said on this route, the
  lamp's only voice`.
  With `LAMP_REMINDER_SAID_FIXED=on` (#9784, off unless set), one due on
  time (its lateness known and under 3 minutes), alone and not said again
  after a cut (`provider_worker::reminder_plain`) is said with no chat
  asked (`say_reminder_fixed`): the offline ring's words
  (`language::ring_words`, "You have a reminder." or, for a timer, "Your
  timer is done." in the owner's language, and its text), streamed from the voice as a fixed line, kept in the thread
  as the lamp's words, the turn ended answered. Phrased by a chat it came
  too late for room talk's gaps (p50 4.1 s, n=3888): the next person's
  line began 0.0-1.3 s after its audio began (n=22; 22 of 23 unasked
  lines over a person, 20.53 scene-hours, 8-9 Dec, one lamp;
  ~/lamp-rows/seventh-goal2/REMINDER-FIGURES-1209.md). A timer alone is said
  the same way (the room-talk scene's water item is a timer: a
  reminder-only line fired 0 times in the 2 of 2 blocks with the switch
  on, Nova 10 Dec, ~/lamp-rows/seventh-9784/out-74ff-1210-090714-live); a late
  one, joined ones and a repeat still go to the chat. Tests:
  `a_plain_due_reminder_is_said_as_a_fixed_line_only_with_the_switch`,
  `a_plain_due_timer_is_said_as_a_fixed_line_with_the_switch`.
- **The voice's own sayings are said**, as on Live (the first builder's
  20:15 on #1722): task news told unasked and progress news (each a
  written turn of the news's note, at the same quiet moment), a skill's say
  (`LAMP_SAY`, answered `spoken` on the same proof), and news asked about
  (`check_agent_task`), whose key the turn takes out of the answer before
  its model reads it and sends as `NewsAnswered` (`docs/tasks.md`). So the
  tasks part is told a finished task was heard once its turn is heard
  whole, and closes its harness, as on Live. Tests:
  `coordinator::tests::second_route::news_is_told_once_at_the_next_quiet_moment_on_the_second_route_as_on_live`
  and `a_skills_say_is_said_and_answered_spoken_on_the_second_route_as_on_live`
  (the loop, both routes), and `second_provider`'s
  `news_asked_about_rides_on_its_turn_and_its_key_is_never_the_models` and
  `news_asked_by_voice_through_this_route_is_put_on_the_turn`.
- **The hums, as on Live** (the first builder's 21:51 on #1722). With
  `LAMP_OTHER_LANGUAGE=sorry` (`--ask-unclear`) the route's rule
  (`worker::Heeding`, the Live rule's own `crate::attention`) holds a line
  of a conversation heard mostly in another script, as a number alone, or
  as a cut-in over the lamp's answer with no English word
  (`End { cut_in }`, told to the rule before it judges). The turn then sends
  `ProviderOutput::Unclear` before its `TurnComplete`, with no chat asked
  (`Engine::asking_again`). So the coordinator asks "Sorry?" in writing, and
  hums for an empty one with `LAMP_UNCLEAR_HUM=on`, as for Live. With
  `LAMP_MISHEARD_HUM=on` a misheard cut-in is sent with `cut_in: true`: the
  lamp hums its "hm?" with no model turn, and the first request asked within
  10 s is told it wasn't caught (`misheard_hum::NOTE`), once. Journal:
  `lamp-voice second: request N was held as unclear (why): …`. Tests:
  `worker::tests::a_line_heard_as_nothing_the_conversation_means_is_held_as_unclear`,
  `second_provider`'s
  `a_line_held_as_unclear_is_told_and_a_misheard_cut_in_is_noted_next`, and
  the loop's
  `an_empty_sorry_in_the_loop_hums_with_the_switch_and_only_then` and
  `with_the_switch_a_misheard_cut_in_hums_and_sends_no_model_turn`, each run
  on Live and on the second route alone.
- **A holding-only answer is asked to go on**, as on Live
  (`LAMP_HOLDING_ANSWER=on`; the first builder's 22:54 on #1722). A spoken
  turn whose whole answer only asks the person to wait ("One moment."),
  with nothing called, sends `HoldingAnswer` before it completes, and the
  coordinator asks the route once to go on
  ([holding-answer.md](holding-answer.md), "On the second route").
- **A line lost on the network is asked once more** (`LAMP_RESEND_LOST_LINE=on`,
  as on Live; the first builder's 00:02 on #1722), as the lamp's only voice.
  - **When:** a spoken line whose round-1 chat failed before its first
    event (no word said, nothing called), with a fault `link::lost` counts:
    `Transport` or `ConnectTimeout`, the faults the link's own check runs
    for, less `ResponseTimeout`, which Live's `resend::mendable` holds
    would only stay silent again.
  - **How:** the turn waits for the link, asking every 250 ms whether any
    service host takes a bare connection, as the link's check does
    (`link::any_answers`). If one does within `resend::RESEND_WITHIN_US`
    (5 s) of the failure, the same messages are asked once more, round 1's
    bounds running from then.
  - **Otherwise** it fails as before, and the link's check and down line
    follow. The turn's `TurnFailed`, which starts that check, waits only
    those 5 s, so the two never act on one failure at once.
  - **Never:** twice, after a word or a call, for a status (a refusal is no
    network loss), for the lamp's own written turn, or once a newer line has
    begun. That line replaces the turn (`Engine::begin`).
  - **No second "sorry":** the down line is said only for a refusal or a chat
    not begun in time, never for these.
  - Journal: `lamp-voice second: request N lost on the network (…): the link
    is back, asked once more`, or why it is not asked again.
  - Tests: `second_provider`'s
    `a_line_lost_on_the_network_is_asked_once_more_when_the_link_is_back`
    and `a_line_is_not_asked_again_after_words_a_call_a_refusal_or_a_newer_line`
    (paused clock), and `link`'s
    `a_line_is_lost_only_on_the_network_and_never_for_a_silent_answer`.
- **Its input is taken late**, in order and from the parent's boot, as the
  Live worker's is since 40de19327 (`WorkerChannels::taking_late_input`): its
  input is checked against fresh authority when used, and its end would end
  the voice. Standing by it keeps the bound, as before.
- `LAMP_SECOND_WAIT_CUE`, `LAMP_SECOND_DOWN_LINE`, `LAMP_SECOND_CHAT` and
  `LAMP_SECOND_SPEECH` work as with a standby.

**What differs from Gemini Live**, for the A/B to watch. All of it is as
after a take-over, but now for every turn:

- **Latency** is this route's (Latency targets, above): speech to text's last
  words, the chat's first words through the relay, then the first speech.
  A turn leaves the same `turn_finished` record on both routes.
- **The room is this route's own** (#1712: on 19 Oct the route alone missed
  two calls and answered a bystander, every line judged in an unknown room,
  since nothing published `room/state`). The second worker keeps the room in
  its process's `room_told::RoomTold`, as the Live worker keeps its own:
  - **fed by the engine:** a line begun (`heard`, and `began_over_the_lamp`
    for one begun over the lamp's voice) and more of it (`hearing`); its end,
    or its end as a sound; the rule's verdict (`judged`); the lamp speaking an
    answer (`spoke`), or its own turn or a reminder (`spoke_unasked`); a call
    that does something (`answered_by_a_call`, not a lookup); and a line left
    unanswered, by the rule or by the model;
  - **read by the rule** (`worker::Heeding::as_the_only_voice`): the room
    `at` the moment, and no conversation going on once people have talked
    past the lamp. The rule is set as the Live worker sets its own: remarks
    held (`LAMP_REMARKS`), and with `LAMP_SPOKEN_TO` only talk between
    people counted, by day too;
  - **told what the lamp did** (`Engine::telling_what_it_did`,
    `worker::Heeding::lamp_did`), as the Live worker tells its rule: a
    task, a timer or a reminder asked of its parts (`attention::worked`),
    so a question about its work later is for it, and its own turn
    beginning to be heard (`attention::news_told`), so a reply to its news
    is. Without it, on lamp-4ace on 19 Oct, every line 104 s after a
    hand-over was held as no conversation, where Live answered all five;
  - **told and kept:** `room/state` on the bus at each tick, and the room's
    file (`LAMP_ROOM_FILE`) kept about once a second and taken back at the
    start, as on the Live route.
  - **one session, as Live's** (#1712, the first builder at 16:43): the
    rule judges the route's lines as one session's, not each as a session's
    first, so a line past the session's first two is trusted as on Live. A
    new one begins as Live renews its own: for a new person at the lamp,
    and after 8 lines held in a row, at most every 15 minutes.
  - **a conversation goes on from a call** (#1712): a line that called the
    lamp for itself (its name, its words, a face turned to it), let out,
    carries the person's next lines for 15 s (`CALL_CARRIES_FOR`), and ends
    the count of talk past the lamp before it (`RoomTold::called`). The
    lamp's own words carry them for 45 s, as on Live. 15 s is enough for
    the owner's lines every 6 s, and a sound half a minute after a call the
    lamp never answered isn't carried (the first builder at 17:26).
    On lamp-4ace on 19 Oct the owner said a line every 6 s, and 5 of the 10
    let out never got their first word out before the next line's Start.
    So the lamp never "spoke", the office's talk before still counted, and
    the owner's lines without the name were held as no conversation. Two
    lines left alone after the call still end it. When none is going on,
    the journal says why, without words: `request N: no conversation going
    on: it was last heard saying words S s ago, it was last called C s ago,
    K lines left alone since it last spoke` ("it was never …" when never).
  - **in a busy room, this route asks more than Live** (#1712, the first
    builder at 18:57). In ten minutes of a busy office on lamp-4ace, 15
    lines were let out as the conversation going on, and about 10 of the 15
    answers went to office talk: DeepSeek declines far less than Gemini.
    So in a busy room:
    - a conversation goes on only 15 s from the end of the lamp's own last
      words (`BUSY_GOING_ON_FOR`) or the person's call. The end is when the
      words' audio, sent packet by packet, will have played, each packet
      after the one before (`Did::Said`); the thread keeps only when the
      answer began (the first builder at 19:21: "And what about tomorrow?"
      came 18 s after the weather line, after a long answer, and was held);
    - a line let out only as it going on must be a question, three words or
      more, or an answer to the lamp's own question, such as the hand-over's
      "yes" (`BUSY_SHORT`);
    - a line let out only by someone turned to the lamp must ask it
      something (`BUSY_TURNED`);
    - its name, its words calling it, a tap, or being said close to it let
      a line out as before. A literal "Lamp" or "Lamb" in a call position
      is never held by the two rules above, whatever else let it out.
      Recognizer substitutes such as "Man" or "Plan" do not bypass them
      without separate name-listener evidence. Calls without punctuation,
      after greetings or set off by a comma retain the same call-position
      parser; the three-word GOING_ON rule is unchanged. On lamp-4ace on 24 Oct the
      owner's "Lamp.", answered as a call once no line came after it, was
      also let out as the conversation going on and held as a short line
      (`busy_bar`);
    - while a skill's yes is awaited (a make's code or writes, a task's;
      `skill_write_yes::answer_awaited`) and the lamp's newest answer held
      its say-back whole and uncut, the next line goes on within the
      thread's 45 s from the end of that answer as played, not from its
      start, in a busy room too, and with `LAMP_NAME_OR_FOLLOW_UP`; and it
      is an answer to the lamp's own ask, so `busy_bar` doesn't hold the
      "Yes." (#6749 C: on lamp-9adf on 13 Nov a 477-char code read-back
      and a repair used up the 45 s from the answer's start, and the "Yes."
      8 s after its end was held, "no conversation going on … in a busy
      room, where it goes on 15 s", then "a busy room"). The journal says
      "a skill's yes is awaited: the conversation goes on 45 s from the end
      of its say-back as played (#6749)". People talking past the lamp
      since it spoke still end it.

    In a quiet room it is as on Live, and one more thing: a conversation is
    also going on for 20 s after the end of the lamp's words
    (`AFTER_THE_LAMPS_WORDS`, follows-on's `WITHIN_US`), whenever the answer
    began (`worker::going_on_from`). In a quiet room only: a busy room still
    goes on only by the thread's window or the call, and then 15 s after
    the words (`went_on_told`). With the 20 s there too, an answer of 30 s
    or more let office talk out in the 15 s after it (the first builder's
    agent on #2032, 03:09). The thread's 45 s count from an
    answer's start, so a story told for 40 s or more used them up while it
    was told. On lamp-4ace on 20 Oct at 01:47 and 01:49, two hand-overs said
    as stories ended ("Hey Lamp, ask Claude Code to write a two-line
    poem…", "… ask Codex to write a haiku…") lost "Hey Lamp" to the lamp's
    own voice and were held as no conversation, "it was last heard saying
    words, to their end, 0 s ago" (the first builder at 01:50 and 02:04 on
    #1712). With `LAMP_WINDOW_FROM_START=on` (on in the product since 31 Oct,
    #4594, #4604), the thread's 45 s, the 20 s after the words and a call's 15 s
    are measured to when the line began, not to its judging after it ended,
    so a line begun inside them goes on however long it runs: on lamp-3e83
    on 30 Oct a follow-up begun 9 s after the lamp's words and spoken for
    13 s was held, judged 22 s after them (Migrate's launch finding 2 on
    #3997). A busy room's 15 s after the words is still counted to the
    judging, unless `LAMP_BUSY_FOLLOW_UP_RENEWS=on` (#7332, below), which
    measures them to the line's start too. The journal's "no conversation going on" line says how long
    the line ran ("the line ran N s"), when the lamp was "last heard
    saying words, to their end," and adds ", in a busy room, where it goes
    on 15 s".
  - **the journal names the sign that let a line out** (#1712, the first
    builder at 17:49). With `--spoken-to`, the rule's first reason can be
    one that lets nothing out by itself, the session trusted or the room
    not known to be busy. The line goes out only with one more sign, and
    `its answer is played:` names that sign (`Attention::sign`): its name
    heard, a tap, its words calling the lamp, someone turned to it, said
    close to it, or a conversation going on. On lamp-4ace on 19 Oct, the
    office's short lines while the owner sat facing the lamp were journaled
    as let out by trust; the turned face had let them out. The face rule
    stays as Live has it (the first builder at 17:53). The model is to
    decline what isn't for it, as Gemini does.

  Not here, as it has no part on this route: the Policy's hold of a line
  going on (`LAMP_GOING_ON_ASKS`, which also ends a busy room sooner once
  answered). The busy-room battery on lamp-4ace is its check.
- **The same-voice check** (`LAMP_SAME_VOICE_MODEL`, beside
  `LAMP_SPOKEN_TO=on`, [same-voice.md](same-voice.md)): as on Live, and
  only as the lamp's only voice (a standby beside Live loads none). Here
  `LAMP_QUIET_GOING_ON_SAME_ONE=on` or `LAMP_GOING_ON_NOT_OWN=on` start it
  too, without `LAMP_SPOKEN_TO`: their sign of someone else reads its
  prints, and lamp-52e6 ran them with no print all run (#2341). Without
  `LAMP_SPOKEN_TO` the prints feed only that sign and a trusted session's
  hold (below): this check
  (`Heeding::voice_going_on`) ends no conversation, so a person's own short
  follow-up that reads low still goes on. With none of the
  three the journal says "the same voice is judged only with
  LAMP_SPOKEN_TO, LAMP_QUIET_GOING_ON_SAME_ONE or LAMP_GOING_ON_NOT_OWN on:
  not judged". Tests: `worker::tests::same_voice_starts_for_the_rules_that_read_it`,
  `worker::tests::a_low_print_without_spoken_to_keeps_the_conversation_going`. The
  worker starts the same `lamp-same-voice` child; the engine hands it every
  chunk of a spoken line (`Engine::hearing`), of which `Voices` keeps the
  first ones to print (a line begun over the lamp's voice is not printed),
  and at the line's verdict (`Heeding::judge`) a
  line in another voice than the conversation's is no part of it: "request
  N: another voice than the conversation's (cosine …): no conversation is
  going on for it", and the room counts it as talk past the lamp. A late
  print of another voice ends the conversation at the next line; after
  another voice's line held, a question in the conversation's own voice
  goes on and a statement in it is talk past the lamp. Off unless set;
  the route judges a line once its words are final, so its print is
  usually back by then. Test:
  `worker::tests::another_voice_going_on_is_held_and_the_conversations_own_goes_on`.
- **How to take what it heard** (`worker::SPOKEN_NOTE`, spoken turns
  only, after the character): the ears turn some words into others, names
  and places most of all; a question plainly about the weather, a price, a
  time or a place is answered for the likeliest meaning, here first, with
  a search if needed, and asked back only when it cannot be guessed; greet
  and say goodbye for the time of day; a poem has at least four lines. From
  the first builder's scoring of 19 Oct: "what is the weather like in
  Hanoi" was answered "You asking what the weather's like here today?",
  "Night!" came at 1 pm (the character's example), and a poem had two
  lines. A text is typed, not heard, and is not told it. With a memory
  (`LAMP_MEMORY_SOCKET`), `worker::MEMORY_CALLS_NOTE` follows: to remember
  call `remember` ("saying you will is not keeping it"), to forget
  something they told it call `forget`, with both sides as examples in one
  line: "please forget that" or "forget what I just told you" is a forget,
  "forget it, it doesn't matter" or "never mind" about the conversation is
  not (the reviewer and the first builder on #2007, 01:17 and 01:18: a
  wrong forget deletes what they asked the lamp to keep). Worded only
  against "forget it", the note left "Hey Lamp, please forget that." in
  words on lamp-4ace, nothing forgotten (the first builder at 02:05). For
  an earlier conversation, call `recall`. Then
  `worker::RECALL_BEFORE_NOT_KNOWING` (#4339, lamp-06c1's third long run on
  30 Oct: 3 recalls in 96 turns): before saying it doesn't know or remember
  something about their own life (plans, people, work, what they talked
  about earlier), call `recall` first, say it doesn't remember only if
  that finds nothing, and use what it finds only to answer the question. The memory note
  itself names only `recall`, and on lamp-4ace on 20 Oct DeepSeek answered
  "remember …" and "forget that" in words (#1722, 00:34).
- **The time, as it is asked** (`local_time::told_asked_here`, spoken
  turns and texts): each request is built as it is asked, so it is told
  the time then, exactly and with the words a person says it in, "It is
  7:49 in the evening, Monday 19 October 2026. Said aloud: seven
  forty-nine in the evening.", and to answer the time, the date and "how long
  until" from it. A Live session is told the time it opened and to call
  `the_time` first, which on this route cost a round: on lamp-4ace on
  19 Oct "what time is it?" called it, and that round's first event came
  2100 ms later; with `LAMP_SECOND_FEW_TOOLS`, `the_time` behind
  `more_functions`, two rounds. So `the_time` is here only for another
  place's time (`worker::time_elsewhere`): with `LAMP_TIME_PLACES` it is
  told `worker::TIME_ELSEWHERE` and needs its place; without it, it is
  not given. Whether DeepSeek then answers with no call is not yet shown
  on a lamp. All this is with `LAMP_CLOCK` on; with it off, the request is
  told the time as a Live session without it is, roughly
  (`local_time::told`), as before (the first builder on #1921).
- **The lamp's place** (`LAMP_PLACE`, "Hanoi, Vietnam"): told beside the
  time, "You are in Hanoi, Vietnam. When someone asks about the weather,
  the news or anything nearby without naming a place, they mean Hanoi,
  Vietnam.", and with
  `LAMP_TIME_PLACES` the time is said as that place's ("Here in …"), not
  the zone's city. A zone names one city for a whole country: lamp-4ace,
  in Hanoi, keeps `Asia/Ho_Chi_Minh`. Letters in any script, digits,
  spaces, `,` `-` `.` `'`, at most 60 bytes; anything else is no place. It
  reaches the second route's worker alone, whose journal says `lamp-voice
  second: the lamp's place is … (LAMP_PLACE)`. With no place set, as on a
  product lamp, it is told "You don't know where you are beyond your time
  zone." Either way it is told the area near the person isn't known
  (`local_time::AREA_ASKED`): for something near them, or a place it isn't
  sure it heard right, it asks which area before it searches, never
  picks one, and says where it looked when they didn't say. The weather and
  the time stay for where the lamp is, never asked about (#4337: on
  lamp-3e83 on 29 Oct a district speech to text misheard was taken for
  another, said as fact, kept for the rest of the talk, and searched).
  Neither is told while the owner's place from the app is kept
  (`LAMP_OWNER_PLACE=on`, below).
- **The owner's place from the app** (`LAMP_OWNER_PLACE=on`, #4333,
  [owner-place.md](owner-place.md)): a spoken line whose words need a place
  ("near me", nearby, the weather, opening hours:
  `owner_place::asks_for_a_place`) is asked with a note beside its words,
  as the staff note is (`Engine::noting_the_place`, `worker::place_noting`):
  the area's name and its rounded position, read from
  `/etc/lampOS/person/place` for each such line. No other line and no text
  is told it; none kept, nothing is told and the model asks where. While one
  is kept it stands for the lamp's place: `LAMP_PLACE` is not told beside
  the time, nor `local_time::AREA_ASKED` (`worker::place_line` tells
  `local_time::place_told_owner_kept` instead: where they are comes beside
  a request that needs it; ask only when unsure of a place heard; say where
  it looked when none was named),
  the weather's function called with no place answers for its
  position by its name, and its name's parts join the key terms speech to
  text listens for (read every 10 s). The journal says `request N: its
  words need a place; the model is told the owner's place`, never where.
- **The lamp's own light** (`LAMP_LIGHT_TOLD=on`, on in the product;
  `light_told`): each turn's system message carries, after the other
  facts (`worker::facts`, the health line), one line with the light as the
  ring says it shows it on `light/state` now: "Your light now: on, warm,
  level 1 of 5." (the colour by name, one of `lamp_msgs::Light::COLOURS`,
  the level of `Light::BRIGHTEST`), or "Your light now: off." with no
  colour. It is read from the bus's kept latest value as the message is
  made (a small file in `/run`, never a wait): a state the ring no longer
  says (it says it each second, each good for 3 s, `ring_light::STATE_LASTS`,
  so the line is at most about 3 s old), one with no lifetime, one that is
  no light there is, or none, tells nothing, never a guess. Not a
  function: past 32 the voice drops tools without a word. Without it, on
  lamp-52e6 at 9928 (4 Nov 09:30), "what colour is the light?" was
  answered "White — my light is on in plain white" three times while
  `light/state` said warm at level 1: the executive's catalog has only the
  light's setters, so the model guessed. The worker's journal says once at
  start that each turn is told the light. Off, or with no bus, the system
  message is as before, byte for byte.
- **What the lamp knows of the room** (`LAMP_VOICE_WORLD_CONTEXT=on`, off
  unless set; `world_told`, the core loop's step 2, #9152): each turn's
  system message carries, after the light's line, one line made from
  `lamp-world`'s kept `world/state` (#9154): "What you know of the room
  now: 1 person is in view, known to you, facing you; you last spoke 8 s
  ago, an answer; 1 task of yours is running." It says how many people
  are in view and how many are known, whether someone faces the lamp or is
  talking (to it, or to each other), when the lamp last spoke and what that
  was, the tasks running, the slide when it is closed, quiet hours and a
  busy room. At most 120 words (`MOST_WORDS`), and only counts and states,
  each said in the voice's own words from a value it knows: no name (the
  known person's name keeps its own line, `LAMP_SECOND_FACE_NAME`), no face
  id, no picture, nobody's words; a value it doesn't know is not told, and
  an unknown slide is never told open. Read from the bus's kept latest
  value as the message is made, never a wait. `lamp-world` declares the
  snapshot good for 3 s and says it once a second (#9161): one the bus
  calls expired (past its lifetime, or stamped in another boot), one kept
  with no lifetime by another producer and said more than 3 s ago
  (`FRESH_FOR_MS`), or none at all tells nothing. The line is 31 words (142
  bytes) for one known person at the desk and 44 (211 bytes) for two
  people talking to each other after a reminder: about 40 to 60 tokens more
  in each turn's request. Off, or with no bus, the message is as before,
  byte for byte.
- **Goals set by voice** (`LAMP_VOICE_GOALS=on`, off unless set;
  `policy_goals`, the core loop's step 6, #9152): the model gets one
  function more, `lamp_goal`, for what the person wants of the lamp from
  now on: quiet hours ("be quiet after 10 pm"), a focus window ("help me
  focus from 9 to 12") or fewer nudges ("fewer reminders": one an hour and
  three a day when no number is said). The voice sends it as a `GoalSet` on
  `goals/set` by `person`. The policy writes the goals to its file, only
  then puts them on `goals/state`, and holds what the lamp would start
  itself by them (`lamp-policy --gate --gate-by-rule`,
  [policy.md](policy.md)); a reminder the person set still comes. A goal
  is kept only when `goals/state` holds it, and only goals a live policy
  is saying count (`live_goals`): there, readable, not expired, and said
  by a publisher still alive on the bus, the same instance. Missing,
  unreadable, expired, or from a publisher gone or restarted, they are
  never "already". A goal live goals hold already is said so and asked of
  nobody. Otherwise the voice asks and waits at most 500 ms
  (`CONFIRM_WITHIN`) for live goals said after the ask that hold it, and
  the model is told it is kept, with the goals as they are. With none (no
  policy, a refusal, no word in time) it is told it asked but can't
  confirm it, and promises nothing. Only a key left out is none: a budget
  there but no whole number from 0 to 255, or a window's end there but no
  time (a number, null, empty), is refused, so a malformed clear never
  becomes "clear every focus window". Times and counts only. Off,
  the model is offered nothing more, and the name `lamp_goal` is any
  skill's.
- **A line let out only as the conversation going on** (with
  `LAMP_SPOKEN_TO` and `not_for_me` offered, `LAMP_TOOLS=on`): no name,
  nobody turned to the lamp, not said close to it, no answer to its own
  question (`attention::Attention::played_on_the_conversation_alone`). It is
  asked with `worker::CONVERSATION_ALONE` beside its words: it may be
  people's talk, and if it is plainly said to someone else or a remark to
  the room, the model calls `not_for_me`; a follow-up is the model's. A
  line whose words ask for the lamp's own work is not told so
  (`Heeding::asks_its_work`): the schedule's words (a timer, a reminder or
  the lamp, `going_on_asks::names_the_schedule`) or "remember" or "forget"
  (`worker::MEMORY_WORDS`), in the whole chain's words for a request going
  on from one cut short ("Remind me" | "in two minutes to stretch", Eighth
  on #2054). Either word anywhere counts, so people's own talk with one in
  it ("I forget his name") loses this note too, and gets the decline note
  (`DECLINE_NOTE`) in its place, which still asks for `not_for_me` on
  talk not for the lamp. On lamp-4ace on 20 Oct, told the note,
  "Remember that my favourite colour is green." got `not_for_me` and
  nothing was kept (#1712, the first builder at 04:54 and their yes at
  05:01). Nor is a line begun over the lamp's own answer
  (`ProviderInput::Start`'s `over_the_lamps_voice`, not over the wait
  sound; `Heeding::began_over`, which the rule's hearing hook now learns
  whenever `not_for_me` is offered): a cut-in over its voice is said to
  it, and it gets `DECLINE_NOTE` like any line without the lamp's name.
  On lamp-52e6 on 24 Oct, told the note, "Sorry, can you say that last
  part again?", said over the lamp's story, got `not_for_me` and silence.
  Two other people's talk over the lamp is left to `DECLINE_NOTE`'s
  "plainly people talking to each other", and a yes to someone else
  over it to `LAMP_OTHERS_ANSWER`; the busy-room holds are unchanged.
  With `LAMP_CUT_IN_TOLD=on` such a line is told `cut_in_told::NOTE` with
  no note saying the opposite beside it. The journal adds `, only as the
  conversation going on: the model is told so` to `its answer is played`,
  or `, only as the conversation going on, begun over the lamp's answer:
  the model is not told it may be people's talk`. Gemini Live hears who is talking to whom; this
  route's model reads one line of words, and on lamp-4ace on 19 Oct it
  answered colleagues' talk after a named request six times, where Live
  answered it once. Each answer kept the conversation going, and with no
  line left unanswered the room never became busy. In such a line the
  schedule's `set_timer` and `set_reminder` are not run
  (`Engine::holding_calls`, `worker::Heeding::holds_call`): the model is
  told `policy_holds::HELD`, as the Live route tells it of a call the
  Policy holds, and the journal says `request N asked for set_timer: held,
  nothing shows it was said to the lamp`. At 13:03 on 19 Oct "Yes, give me
  five minutes", said to someone else, set a five-minute timer. A cancel
  or a move said back to the lamp runs (#8840), and a request's change
  runs whole or not at all, across all its chat rounds
  (`policy_holds::Change`; Fifth's gate on lamp-52e6 at 16714, 29 Nov
  07:01: "Actually, make it ten." cancelled the five-minute timer, its set
  was held, and none was left): a set held there runs once a cancel or a
  move of the same request took its one away (`… asked for set_timer: not
  held by the hearing rule, as a cancel or a move of the same request took
  its one away: the change runs whole`), still put to the Policy's gate
  with `LAMP_POLICY_HOLDS_ACTIONS` (Reviewer-three's HOLD on #9003), and a
  cancel or a move after a held set of the same request is held (`… held,
  as a set of the same request was held: nothing changes`). A schedule
  call held there ends its request once the round's calls are answered,
  as one the Policy holds does: the model is asked nothing more, and with
  nothing changed the lamp says nothing (`… words were let out before a
  schedule call the hearing rule held; the turn ends here, and nothing
  more is said`); a set held by either after a cancel of its request took
  its one away, with no set run after that cancel to replace it
  (`policy_holds::Change::cancelled_unreplaced`: each cancel judged against
  the sets after it, so a change completed before it hides nothing), ends
  it with `second_provider::CANCELLED_NOT_SET_LINE` ("I cancelled the old
  one, but didn't set the new one.", the first builder's rulings on
  #9003); a move, which set its own one again, replaces no other, and
  after a move alone it ends in silence (Reviewer-three's two P2s).
  A claim of a schedule change said in the held call's own round waits for
  its calls (the claim check below). A line whose words name the
  schedule runs them, as Live's busy-room rule lets it (#1522): "Remind me
  in two minutes to stretch." was held here and set on Live. A line
  answering the lamp's own question is never let out this way, so it sets
  what it asks for. And such a line of one or two
  words, with no question in it and not a short word said to the lamp
  (`not_speech::short_word`: "louder", "thanks", "stop"), is held before
  the model sees it (`worker::LONE_WORDS`): "What's the price of gold?"
  heard as "Surprise" was answered "Oh! I do like a surprise." "And
  Paris?" is a question and goes on. **Someone else's answer**
  (`LAMP_OTHERS_ANSWER=on`, `crate::others_answer`, #2136): such a line that
  begins as a yes ("yes", "yeah", "yep", "yup") and asks nothing (no `?`),
  began over the lamp's own answer (its Start's `over_the_lamps_voice`) and
  answers nothing the lamp asked is held, `held back: it answers nothing the lamp asked and began
  over the lamp's answer: someone else's answer`. In the 11:10 played test
  on 20 Oct, A asked for a story by name; over it B asked "Daniel, are you
  coming to the meeting at two?", never admitted, and A's "Yes, give me five
  minutes." was answered "Five minutes, counting." with no timer set. When
  the rule heard the question to the other person, it already holds the
  reply (`Attention::began_at`); this is for when it heard only the reply.
  A "no" over the lamp's answer is far more often a correction to it ("No,
  the fox one."), and a question ("Yes, but who was he?") follows its
  answer, so both go on (the reviewer's P2 on #2175). A "Yes, go on." to an
  offer of the lamp's that isn't a question, said over its answer, is held
  too, and a held cut-in has already stopped the lamp's answer.
  **Only the one it answered** (`LAMP_GOING_ON_SAME_ONE=on`,
  `crate::going_on_same_one`, #2191): in a busy room, such a line is held
  unless it answers the lamp's own question or, with
  `LAMP_SAME_VOICE_MODEL`, the same-voice check found it in the
  conversation's voice, `held back: a busy room: a conversation with the
  lamp is going on, but nothing shows the line is from the one it
  answered: not a reply to its question, not the conversation's voice`. On
  lamp-52e6 on 20 Oct at 15:2x, after one named line was answered, four to
  five lines of two others' office talk were answered as the conversation
  going on. A line ending in `?` is no exception (office talk asks too); a
  face turned to the lamp still lets a line out, and a quiet room is as
  before. Without the voice model, a follow-up from the person it answered
  that answers no question of the lamp's, with no face turned, is held too
  ("Lamp, what's the weather?" answered, then "and tomorrow?" said looking
  at the screen); the lamp run that turns the switch on must count that
  follow-up as well as the office talk, so the cost is measured, not only
  the talk held. With or without `LAMP_SPOKEN_TO`
  (`Attention::played_only_as_going_on`): it first read a mark only
  `LAMP_SPOKEN_TO` sets, and lamp-52e6 and lamp-4ace run without it.
  **A line turned to someone else** (`LAMP_TURNED_AWAY=on`,
  `crate::turned_away`, #3882): in a busy room, a line let out only as the
  conversation going on, answering no question of the lamp's, is held when
  it turns to someone else: a role called at its start ("Mom,", "Guys,",
  "Mẹ ơi,"), an object asked for in the words of a request between people
  ("pass me", "hand me", "lend me", "đưa giùm"; never bare "grab the",
  "fetch the" or "pass the", which people say to an assistant too), or a
  line that is all errand between people ("Do you want coffee?", "I'm going
  downstairs"; with a command after it, "I'm going downstairs, turn the
  light off", it plays). The signs are in English and Vietnamese, `held
  back: a busy room: a conversation with the lamp is going on, but the line
  turns to someone else: a role called, an object asked for, or an errand`.
  On lamp-4ace on 27 Oct, on stable 7632, "Can you pass me the charger? The
  white one." and "Do you want coffee? I'm going downstairs." were answered
  after a conversation with the lamp; desk talk held went from 5/6 to 1/6
  on the same build, as the lines fell inside or outside the 15 s window
  behind answers of different lengths. A follow-up ("And what about
  tomorrow?") shows none of the signs and plays.
- **A reply never says it kept something with no `remember` call**
  (finding K on #3504: lamp-06c1, 27 Oct, "Kept: the meeting room is
  called Orange." with `calls=none`, 2 of 4 remembers, the model copying
  its own earlier acknowledgement). On by default, on every turn of this
  route offered functions (not a quoted add-on's or a reminder's). Each
  round's reply opening is held only while its words could still begin a
  claim (`remember::claims_a_keep`: after up to three of "okay", "sure",
  "got it", "done"…, a keep that takes what was kept: "Kept:", "Kept.",
  "kept that/it", "I've kept that", "I'll remember that/this/it", "I've
  saved it", "saved that", and "đã ghi nhớ", "mình sẽ nhớ", "đã lưu"
  with anything after them). A bare keep that ends its sentence is a
  hard claim too (lamp-06c1, build 10226, 5 Nov: "Yes. Please keep that."
  answered "I'll keep it." with no call, and nothing was kept): "I'll
  keep it.", "I'll keep that!", "I will keep it", with only filler after
  it ("for you", "now", "safe", "then", "too", or after a comma at most
  two words), decided at `.`, `!` or the reply's end; "I'll keep it
  short.", "I'll keep it brief." and "I'll keep it?" claim nothing. A keep
  that names a time is a soft claim (lamp-06c1, 5 Nov: "I'll keep the
  dentist tomorrow at ten." with no call, and nothing was kept): "I'll
  keep the …", "I will keep the …", "I'll keep your …", whose sentence
  names a time (today, tonight, tomorrow, a weekday, the weekend, a month,
  "next week", am/pm, o'clock, noon, a digit, or "at" an hour) and has no
  state word (on, off, going, running, short, brief, quiet, low, warm,
  safe, light, lamp, volume, timer, alarm, music, the lamp's own settings
  such as brightness, screen, colour, percent or `%`, kelvin, level… or
  "in mind"), decided
  at its `.` or `!` (never a `?`), or at its first state word. "I'll keep
  the light on until ten.", "I'll keep the music going till six." and
  "I'll keep the timer at ten minutes." and "I'll keep the brightness at
  40 percent." claim nothing. On a line that is only a yes
  (`remember::heard::only_a_yes`), a first sentence that says back that
  it is kept is a hard claim too (`remember::claims_a_keep_said`,
  lamp-06c1, build 10538, 6 Nov, S14 req 363: "Yes. Please keep that."
  answered "Your goldfish's name, Pip, is kept." with no call, and the
  goldfish was never kept): it ends, past only filler (now, for you, too,
  safe, already) or "in (my) memory", with "kept", "saved" or
  "remembered" ("Pip is kept in memory.", "Pip is remembered now.") after "is", "are", "now", "been",
  "stays", "all", "safely", "already", a word ending "'s" ("it's kept",
  "Pip's kept") or a mark (`,`, `:`, a dash: "Your bike stays red,
  kept."), decided at its `.` or `!` (never a `?`). Only on such a line,
  whose reply is short, so only there is the first sentence held to its
  end; an answer to a question ("Is my goldfish's name kept?" "…, Pip, is
  kept.") is said as it comes. "Pip is kept as your goldfish's name." and
  "The light is kept on." claim nothing, nor does a "saved" whose
  sentence names a reminder, alarm, timer or setting ("Okay, your
  reminder for seven is saved.", "Got it, your settings are saved.":
  the Reviewer-lead's P3 on #5607, so a `set_reminder` it set is never
  said "not kept"); a preference saved is a kept thing, so "Your
  preference for green tea is saved." stays a claim (Thirteen's P3 on
  #5607), except beside a light's, volume's or `keep_rule` call of the
  same round, where "Done, your light preference is saved." is that
  call's (`remember::said_saved_preference`, Thirteen's P3 on #5701,
  `a_preference_said_saved_beside_a_light_call_is_that_calls`). A
  `recall` of the same request lifts the said-back rule only for a keep
  that names what it found and what the yes answers
  (`remember::said_kept_found`: each word of the said-back sentence and
  of the line the yes answers, `heard::yes_answers` with its lead-in
  ("Keep in mind …") left out unless a negation comes before it ("I
  never said remember that …" stays whole), past "kept", "name",
  "called" and the like, is one found thing's), judged only on a finished
  sentence (ended by `.`, `!` or `?`, or the reply's end), so a streaming
  "Yes, Pip is kept" lets nothing out before it ends: "Yes, please." to
  "My goldfish is called Pip." answered with a `recall` that found Pip,
  then "Yes, Pip is kept.", is said, true of what was found; "Yes, that's
  kept." after a recall that found the old red bike, "Yes, your bike is
  kept." after one that found the goldfish, the same after "My bike is
  blue now." with the old red bike found, and "Yes, Pip is kept, and your
  bike is kept too." streamed in two pieces, stay claims; a negated line
  answered ("My bike is not red.", "isn't", "never", "no") never matches a
  plain found thing, and a negated found thing ("Their bike is not red",
  "They don't like coffee") never matches a plain line: the negation must
  be equal on both sides (`remember::negates`, Thirteen's P2s on #5701).
  The keep's own sentence must say it the same way too: "Yes, your bike
  is red, kept." never confirms "My bike is not red." with the not-red
  bike found.
  A number counts however short (`remember::said_kept_words`), so "Yes,
  your daughter is 13, kept." after "My daughter is 13." with the old 12
  found, or locker 51 for a found 15, stays a claim. A decimal is one
  number ("1.5" is not "5.1"), and its `.` ends no sentence. Only what
  was kept backs a keep: a found thing's `asked_to_remember`, an active
  `recorded_observation` or a fact's `text`, never an exchange's `heard`
  or `you_said` (`remember::recall_found_words`), so an old exchange that
  heard "My goldfish is called Pip." with nothing kept leaves "Yes, Pip
  is kept." a claim, even when the recall finds the offer's own
  exchange. "cannot" negates, and a found thing also negates with
  "nothing", "nobody", "none" or "without" (`remember::found_negates`):
  "Yes, your daughter can eat peanuts, kept." after "My daughter can eat
  peanuts now." with "Their daughter cannot eat peanuts" found stays a
  claim (Heron's P2s at 8baef46c8f on #5701). Each finished keep
  sentence is judged on its own: only the sentences up to the last keep
  that names a found thing are said (`remember::said_kept_found_to`,
  `second_provider::claim_released`), and what follows stays held and is
  judged again, so "Yes, Pip is kept. Your bike is kept too." says
  "Yes, Pip is kept." and holds the bike as a claim (Second's P2s at
  c60b1a7b21 on #5701). An opening claim ("Kept: …") stays one (the first
  builder's P3 on #5607, `a_found_recall_lets_a_yes_say_it_is_kept`). A
  done keep or change backs the turn's keep (`kept_now`) even when a bare
  "Okay." after it is not told to confirm, so "Great, Pip is kept." is
  said there (Thirteen's P2 on #5701). "I've saved that." still is a claim. The softer claims count too (K3: lamp-06c1,
  28 Oct night, "Noted — you work at a library now, not the bakery." and
  "All right, I'll keep it in mind." with no call): "Noted" with what was
  noted after a dash or colon, or "noted that"; "I'll keep it/that in
  mind", "I'll bear that in mind", "I'll hold/hang on to that"; "mình nhớ
  rồi", "đã ghi nhận". A soft claim is a claim only in a round with no
  calls: beside any call it confirms that call ("Noted — timer set for ten
  minutes." beside `set_timer`) and is said as it comes (Reviewer-three's
  and Reviewer-two's P2 on #4137). At the first word that cannot begin a
  claim, it goes on as before. "I'll keep it short", "I'll keep the light on",
  "I'll remember to remind you at five", "Saved your playlist",
  "Remembered! …", "Got it", "Got it, thanks", "Noted." and "Noted,
  thanks." claim nothing (the reviewer-lead's P2 on #3628). A claim is held to the round's end: beside a `remember`
  call it is said. With none, its words are not said: beside other calls,
  those run and the next round is told nothing was kept
  (`KEEP_CLAIMED_UNKEPT`); alone, the model is told once and asked again,
  and a second such reply, or one in the last round, is said as
  `NOT_KEPT_LINE` ("I didn't keep that. Tell me again and I'll remember
  it."). With `LAMP_KEEP_CLAIM_WHOLE=on` (#7878, off unless set), while no
  `remember` of the turn has run, a reply whose opening claims no keep is
  said sentence by sentence (`remember::unclaimed_sentences`), and a later
  sentence that says a keep or replace done (`remember::claims_a_change`:
  "That replaces wherever it was before.") is held, with the rest, to the
  round's end. With no call at all in the round it is a claim on this same
  path; beside any call, its words are that call's. First audio waits only
  for the first sentence to end (switches.md). Not held after any call of the same request but a `recall` ran
  unrefused, so a reminder set in round 1 may be confirmed in round 2,
  "Got it, I've saved that for five." (reviewer-three's and the
  reviewer-lead's P2 on #3628). A cut answer's finished rounds carried into
  a held line (#5026) count as the turn's own here too: a carried call that
  did something (its own round's result, matched by id within that round
  since ids repeat across rounds, neither `remembered:false` nor an error) backs
  the held line's "Kept: …", and a carried `remember_my_face` that saved
  backs its face claim; a carried keep refused or failed backs nothing
  (C135, lamp-06c1, 12 Nov, build 12226: request 26 kept the umbrella,
  entry 1665, a newer line cut it before its words, and request 27's
  "Kept: …" was said as `NOT_KEPT_LINE`). Tests: `a held line confirming a
  carried keep says kept`, `a held line after a refused carried keep still
  says not kept`, `a held line confirming a carried face save says saved`,
  `a carried keep after a refused one with the same id says kept`, `a
  refused carried keep never takes an earlier rounds result with its id`,
  `a carried keep held for a yes backs no kept`, `a forget not run in the
  held turn leaves a carried keep standing`, `a carried call with no
  result of its own round counts nothing`,
  `a reply never says it kept something with no remember
  call`, `a turn offered no function is never held for a claim`,
  `a keep said back to a yes with no remember is a claim`,
  `remember::tests::a_keep_said_back_on_a_yes_is_a_hard_claim` and
  `remember::tests::a_reply_that_says_it_kept_something_is_known_by_its_opening`.
  **A "Kept" after a yes whose `remember` kept nothing** (10 Nov rerun on
  lamp-06c1, build 11211): "Yes. Please keep that.", seen spoken with no
  offer waiting, called `remember`, which kept nothing and told the model
  so (`heard::YES_ALONE`, "Never say it was kept."), yet round 2 said
  "Kept—the office plant gets watered on Mondays." (S4, request 54: a room
  fact from ten minutes before) and "Fifty-three, kept as your lucky
  number." (S14, request 103). Neither opening was read as a claim, so
  both were said. A refused `remember` sets no keep for the turn, so the
  claim check above already holds a claim made after it; it only had to
  see these two shapes. "Kept" (or "I've kept") before a dash, with or
  without a space ("Kept—…", "Kept – …", "Kept - …"), is now a hard claim
  on any line; on a line that is only a yes, so is "kept", "saved" or
  "remembered" in a claim's own shape anywhere in the sentence: after "I",
  "I've" or "I have" ("Fifty-three, I've kept it."), set off by a mark before
  "as your" ("Fifty-three, kept as your lucky number."; "Pip is kept as
  your goldfish's name." stays none) or before "that"/"it" "for
  you" (`remember::kept_in_a_claims_shape`). A keep word as a plain
  participle mid-sentence is none, whatever mark comes before it (Third's
  HOLD on #5994: "Your plant, kept outdoors, needs watering.", "kept under
  the mat", "kept refrigerated" are said as they came), nor a word joined
  by a hyphen ("well-kept", "kept-up"), a state kept ("The light, kept on
  since noon, …", "I've kept it dim."; a state word inside a clause about a
  person is the fact's, so "I've kept that you like bright light." is a
  claim, Fourth's P3 on #5994) or a reminder or setting saved. The
  model's word choice is the cause, and the tool result told it the truth:
  the gate is in code, not in the prompt. Tests:
  `a_kept_said_after_a_yes_whose_remember_kept_nothing_is_never_said`,
  `a_kept_as_a_plain_word_after_a_yes_is_said` and
  `remember::tests::a_kept_before_a_dash_or_opening_a_clause_is_a_hard_claim`.
  **A face said saved counts the same** (`LAMP_MEMORY_KEEP_ASKED=on`, its
  switch; #5141 row 8). On lamp-0c4e on 3 Nov the model said "hold still
  while I take your face in" with no `remember_my_face` call, and no face
  was saved. With the switch, a reply whose opening says the lamp is
  saving or saved their face is also a claim (`remember::KeepClaim::Face`:
  "hold still while I take your face in", "let me take your face in",
  "I've saved your face, Lauren", "Okay, I've saved your face"; each says
  "your face", with "hold still/stay still while/so/," or "I'll do it
  now:" allowed before it). A save counts only when the rest of its
  sentence has no "?" and is only filler ("in", "now", "already", "for
  you"…) or, after a comma, at most two words; an offer that waits for a
  name ("I'll remember your face once you tell me your name"), a forget
  ("I'm taking your face off my list now"), recognition ("I remember your
  face, Sam!"), ability ("I can save your face if you'd like") and a "let
  me …" offer with a "?" anywhere after it ("Let me learn your face. What
  name should I keep it under?") are not claims. A rename said done counts ("I've renamed your face to Sam",
  "Your face is now known as Sam"), but a record told ("Your face is
  known as Loren", "Your face is saved as Loren"), which a known person
  may be told of their own face, counts only when its sentence says
  "now" or that the old name is gone, or after "I'll do it now:". In
  Vietnamese, "đã lưu khuôn mặt", "đã ghi nhớ khuôn mặt", "đang ghi nhớ
  khuôn mặt", "đang lưu khuôn mặt" and "mình sẽ ghi nhớ khuôn mặt" (after
  "bạn giữ yên nhé," or "giữ yên nhé,") are face claims ahead of the older
  "đã lưu" keep claim, so a real `remember_my_face` clears them; "Mình nhớ
  khuôn mặt của bạn" is none. While it streams, a face claim's sentence is
  held to its end before it is decided. It is the same miss on the same path, not a second counter.
  It shares the request's one ask again (`keep_claim_asked`), and the
  journal line is the same one with the function named: "its reply says
  it kept something, with no remember_my_face call: …", so a count of
  "says it kept something" counts both. What keeps a face is a
  `remember_my_face` call in that round, or one the eyes answered ok
  earlier in the same request; a refused one (not theirs, not heard, not
  agreed, the eyes down) keeps nothing, so a later "I've saved your face"
  is held and asked again (Friday's P1 on #5166). A `remember` keeps no
  face. Asked again, the model is told
  `remember::FACE_CLAIMED_UNSAVED`, and a second such reply is said as
  `FACE_NOT_SAVED_LINE` ("I haven't saved your face yet. Ask me again and
  I'll take it in."). Off, a face claim is said as it comes, as before.
  Tests: `a reply that says it saves their face with no call is the keep
  miss`, `a face said saved after a refused call is the face miss`,
  `a rename said done after a yes with no call is the face miss`,
  `remember::tests::a_rename_said_done_is_a_face_claim` and
  `remember::tests::a_vietnamese_face_save_is_a_face_claim`.
- **A reply never says a light,
  volume or timer action was done with no call that did it** (always on;
  #5215: lamp-52e6 at 9928, 4 Nov 09:38, "Lamp, set a timer to one
  minute." heard right got "Timer set. It rings at 9:39 am." with no call in
  any round and no timer; in an earlier run 4 of 14 device asks got
  "Louder." twice, "Brighter." or "Cooler." and no call). The claim test is
  strict, no phrase list (`action_claim::claim`): the reply, case, spaces
  and curly apostrophes aside, is or opens with one of the acting part's own
  lines, then its end, a '.', '!', ',', ';', ':' or a dash, never a '?':
  lamp-actions' lines after a light or volume call (`action_claim::SAID_LINES`,
  held equal to `lamp_actions::SAID_LINES`, every `short_say` and
  `already_say`: "Brighter.", "Louder.", "Done.", "I'm already as warm as I
  go.", "It already is." …), and the timer's own lines (`timer_line`):
  "Timer set." and "I'll remind you at H:MM am/pm." Not the line for a
  colour made ("My light is blue now."): with `LAMP_LIGHT_TOLD` it is also
  how a turn answers "what colour is the light?", and kept colour calls
  carry their colour (#5101). A light or volume line stands beside a light
  or volume call, "Done." and "It already is." beside any call, "Timer
  set." beside `set_timer`, `set_reminder`, `repeat_reminder` or
  `snooze_reminder`, and "I'll remind you at …" beside those or
  `list_reminders`, which it also answers, each made in any round of the turn (beside calls of another kind, which run, the next round is told only the claimed kind wasn't done and the others mustn't be called again, `action_claim::beside_calls_note`) (a cut answer's carried
  rounds too), never a round declined with `not_for_me` and asked once more
  because the lamp was named to a face: that round's calls run none, so
  none of them backs a claim (Reviewer-three's after-merge P2 on #5215:
  `[not_for_me, set_timer]`, then "Timer set." said with nothing set). Each
  round's opening is held only while its words could
  still begin a claim; at the first that fits none, or a claim whose call
  an earlier round made, it goes on as before. A claim with no call yet is
  held to the round's end: beside a call of its kind it is said; beside
  other calls its words are not said, those run, and the next round is told
  (`action_claim::NOTE`); alone, the model is told once and asked again,
  and a second such reply, or one in the last round, is said as
  `action_claim::NOT_DONE_LINE` ("Sorry, I didn't do that. Could you ask me
  again?", a fixed line), after anything an earlier round held. A step word
  alone (not-speech.md) takes the same one ask again, then the line. **A
  schedule change claimed beside a held schedule call is never said**
  (Fifth's gate on lamp-52e6 at 16714, 29 Nov 07:01: after its
  `set_timer` was held by the hearing rule, "I swapped the five-minute
  timer for ten." was said, and no timer was left). A schedule call the
  hearing rule holds ends its request, so no round after it is asked; a
  claim a schedule call could make (`Claim::of_the_schedule`: a timer or a
  reminder set or changed, a reminder's time, a snooze, "it" turned off,
  "Done.") said in that call's own round waits for the round's calls,
  whose outcome its words come before (Reviewer-three's HOLD on #9003:
  "I swapped …" beside a cancel that cancelled nothing and the set it left
  held). Once they ran and back it, it is said; when one stays held, it
  never is (`its reply's timer or reminder claim is not said: a schedule
  call beside it was held`). A forget among those calls drops the words
  with the context they were written in, whatever its outcome, so they are
  never said after it (`… the words that waited for its calls are dropped
  with the context before the forget`, Reviewer-three's P1 on #9003). The
  journal says the kind and the turn's call count, never the words:
  `its reply claims a timer or reminder action no call made (0 call(s) in
  the turn): not said, asked again (LAMP_ACTION_CLAIM_CHECKED)`, and `…
  claims again an action no call made (…): said it wasn't done`. Answers
  that claim nothing ("It's 9:39.", "You have one timer, for tea, at 9:39
  am.", "Okay, louder.") and a turn that made the call are byte for byte
  as they came. Not on a turn offered no
  function. Only English replies can match: in another language the
  model's words are never the acting part's English lines. Tests:
  `second_provider::tests::action_claim::*` and `action_claim::tests::*`.
  **A light act told as under way** (always on since 11 Dec 2026, its
  switch `LAMP_ACTION_CLAIM_DOING` removed; #7285: lamp-52e6 core w2
  on 13333, 13417 and 13495, "Hold on, hey Lamp, make the light a little
  warmer." answered in three words with `calls=none`): the phrase runs
  read only what was done or promised, and the worded claims (below) are
  always read. A reply whose first sentence past
  lead words opens with a verb acting on the light in "-ing"
  (`action_claim::LIGHT_VERBS`: warm, cool, dim, brighten, switch, turn,
  change, make, set, each held by a test to the light functions' text; not
  "Thinking about blue whales.") (bare or after "I'm"), has at
  most six words, names one of the light's acts as `lamp_actions::catalog`
  declares them (a step function's name past `light_`, or a colour
  `light_colour` takes), and has no '?', "not" or "n't" is a light claim
  (`action_claim::doing_claim`: "Warming that up.", "Switching to
  blue."), held and asked again as above. Only the reply is read, never
  the person's line: "A red fox lived alone." and "Cool, glad you like
  it." are said as they came. A reply whose first word is no "-ing" verb
  is decided at that word, so it is not held. The journal adds
  `, an act told as under way: LAMP_ACTION_CLAIM_DOING`.
  **The unplug's acts** (#6457, `Claim::Unplug`): a reply opening with the
  unplug's own acts in the model's words (`action_claim::UNPLUGGED`:
  "I'm preparing to fold — please wait …", "Still preparing …",
  "Staying on, then — standing back up.", "I'm turning myself off.")
  stands only when a `prepare_to_unplug` or `stay_plugged_in` ran in the
  turn, by its name or through `use_skill` naming it, with an answer that
  is no error (`action_claim::unplug_in`, by the outcomes the turn keeps of
  its calls; a `use_skill` that ran no skill backs nothing). Readiness
  opening the reply ("Safe to unplug me now.", `Claim::UnplugReady`) no
  call backs: a `prepare_to_unplug` that ran has only begun the fold, and
  only the skill's guarded `ready` line says it is safe (Twelve's P2 on
  #6532). While the skill's turn-off ask is open (the lamp's last words in
  the exchanges end with `language::UNPLUG_ASK_OFF`, in English or the
  owner's language; the skill's exact lines are kept as the lamp's own in
  the thread once played, `coordinator.rs`), or once a `stay_plugged_in`
  ran (`action_claim::stayed_in`), such words are dropped, never asked
  again and never the not-done line: the skill says its own exact line for
  that answer (journal: `its reply claims an unplug action while the
  skill's ask is open or after a stay ran: not said, its N call(s) run
  (LAMP_ACTION_CLAIM_CHECKED)`). Said in
  the round that calls an unplug tool, the words ran ahead of it: not said,
  no note, and the next round speaks from its answer. Otherwise the path
  above: asked once with `action_claim::NOTE`, then the not-done line. The
  check is in-process string and list work: no network call and no wait is
  added; a dropped claim makes the turn shorter, and only a caught claim
  outside the ask costs one more chat round. Not judged: "It's safe to
  unplug me." (a reply opening "It's" is decided at its first word), claims
  in a later sentence, other languages.
- **With `LAMP_LIVE_FACT_CHECKED=on` (on in the product; #7605), a live figure is never
  said with no lookup behind it.** On lamp-9adf (18 Nov, build 13929) "what
  is the gold price today?" got "around $4,050 an ounce" with `calls=none`,
  and Da Nang's weather "right now" and "tomorrow" was answered from Ho Chi
  Minh City's of earlier turns. `crate::live_fact` judges each sentence of
  a reply by its own words alone, never the person's line (the
  reviewer-lead's HOLD on #7719), one at a time (`said_quietly`, before the
  keep-quietly and offer holds). The first that states a live figure
  (`live_fact::states_figure`: a price, digits with a currency sign or word
  or a gold unit, "$4,050 an ounce"; degrees or wind beside a weather word,
  a live marker such as today, now, tomorrow or this evening, or a weather
  opening such as "It's" or "Expect"; a percent or points beside a market's
  word, up, down, rate, index and the like, or a live marker; a score "2-1"
  beside a result's word, won, lost, leads and the like, never "beat", or a live marker;
  or a weather condition with a capitalized place; number words count with
  their unit, "sixty-seven dollars"; never a time, a date, a count, a
  recipe's grams or oven heat, a boiling point or "100% sure") that no
  lookup in the turn found (`live_fact::found`: a `web_search` or
  `fetch_page` answer with results, a page's words or a price backs any
  figure, a `weather` answer with the weather backs only the weather's
  figures; an error or an empty search, `{"results": []}`, backs nothing,
  nor results whose every item has a blank title and text, nor a page
  read with a status of 400 or more (`fetch_page` passes the page's
  status on when it is one) or an error page's title such as "404 Not
  Found"; one search or page that found backs every figure in the turn,
  on any topic; the chat's own search (`ChatEvent::Searched`) backs any; a cut answer's carried lookup counts
  only when its answer found something; another turn's never) is held with
  the rest of its round, and the round's words are not kept. A quoted line
  and a reminder's ring are not judged. On a line that asked no live fact
  (`live_fact::asks_live_fact` false: `asks_live`'s words, but a weather
  condition alone counts only in a question: the line has a '?', opens
  (past the lamp's call) with `will it`, `is it`, `does it`, `how's`/`how
  is`, `what's`/`what is` or `should I`, or has the condition right after
  one of those, `be` between allowed (V2, 26 Nov 18:35: speech to text drops
  the '?' too often). So "will it be sunny in Hanoi" and "is it raining in
  Hue" ask one, and "tell me a short story about a cat who goes to the
  beach in Da Nang when it's sunny." and "a cat who loved rainy days" ask
  none. Known limit: a question put another way with no '?' ("I wonder if
  it's sunny in Hanoi") asks none, so its numberless condition is said once
  words are out; kit-8646, 26 Nov, build
  16293: that story's "sunny" was held after its first piece's audio
  began, then asked again; the first-words wait still reads `asks_live`), once some of the turn's words were said,
  a figure with no number in it (a weather condition with a place) is
  said as it is, with no ask again and no extra round (#8615, the lead's
  choice (d'), 25 Nov: on lamp-52e6, kit-10824, a story about a
  cat said its first piece, then held "sunny in Da Nang" and asked again
  with `weather` required, 3.3 s of silence inside the story). Journal,
  once a turn: `a live figure in a line that asked none, words already
  out: said as it is (LAMP_LIVE_FACT_CHECKED)`. A price, degrees, a score
  or any figure with a number (`live_fact::is_number`) stays held and asked
  again, as on a live line `asks_live` misses ("How much is an ounce of
  silver?"); so does any figure on a line that asked one, or before
  anything was said. Test:
  `live_fact::a_numberless_figure_in_a_line_that_asked_none_is_said_once_words_are_out`,
  `live_fact::a_story_line_naming_a_condition_says_its_numberless_figure_after_the_first_piece`,
  `live_fact::tests::a_condition_asks_a_live_fact_only_in_a_question`.
  The round-end check (`chat round N: K sentence(s) gave a live figure no
  lookup backs`) judges only what `Hold::pass` held, so the same rule
  applies there. "Words out" means a sentence went to the voice
  (`Hold::said`), before its audio. With no call, the model is asked
  once with `live_fact::note`, whose round must call the lookup it names
  (`live_fact::force`, `tool_choice`; `weather` when the held words speak
  of weather and it is declared, else `web_search`); a second such reply,
  the last round, or no lookup declared is said as
  `live_fact::COULD_NOT_LINE`. Beside other calls those run and the next
  round gets the note, told last, after the make line's ask again
  (`last_notes`), so its lookup is forced. Said in the round that calls a
  lookup, no note. In a reply that also makes a false action claim, the
  action claim's ask again is taken first and that round's live sentences
  are dropped with no note of their own; a later round's figure gets its
  own ask again, so one turn may be asked again twice, within
  `MAX_ROUNDS`. A doubted keep's take-back is said before the live block,
  so its ask again never skips it. Until a search has found something,
  the first words wait for their sentence's end (no clause or first-words
  split) only on a line that asks for a live fact (`live_fact::asks_live`:
  a live marker such as today, now or tomorrow, a price, rate or score
  word, or a weather word, never a place or a name alone, so "Hey, Lamp.
  Set a timer for 5 minutes." and "Play Spotify." never wait; the first
  builder on #8224, rule 7 and c7063146174, strict first). Only that wait
  reads the person's line, a word list named as an allowed exception to
  the rule against word lists, as `action_claim::WORDED` is: it decides
  only when the first words are cut and fails safe. Every sentence is
  still judged by its own words, and while a figure is judged a
  first piece (a clause or the first words) is cut before its first bare
  number or number word (`live_fact::is_number`), never with it, and the
  rest waits for its sentence's end and is judged whole, so "How much is
  an ounce of silver?", which the list misses, hears "Silver's around"
  and never "52 to" (the 06c1 S1 leg on #8224). Any other line is cut as
  with the switch off but before a number: "Your timer is set for 5
  minutes" is cut as "Your timer is set", as off, and "That's 3 sessions
  this week" at "That's", sooner than off, so its first sound is never
  later; a reply that opens with a number ("Three hours is 180 minutes.")
  waits for its sentence's end. A piece cut off before its
  sentence's end leads the rest when that is judged ("The temperature in
  Hanoi" said, "is 30 degrees." is still the weather's figure). The
  reply asked again is told the words its held round already said
  (`live_fact::note_after`; only words said past every hold count), and
  when it begins with all of them from any said piece on (so an opening
  it doesn't repeat, "Sure!", drops nothing else; case and marks folded,
  whole words only) they are taken off; when it doesn't go on from them and they end
  mid-sentence, the lamp ends them first with its own fixed
  `live_fact::BRIDGE`, "… let me check.", once a turn and never naming a
  tool, then says the reply asked again (or the could-not line; the said
  piece keeps dangling across rounds until words are said after it, and
  the bridge is spent only once said, so a second held round still ends
  with it, Thirteen's HOLD on #8224): "Silver's
  around … let me check. Silver was around $45 an ounce." (the first
  builder's c7066116904, after the 06c1 S1 leg said "Silver's around 52
  to Silver was around $45"); none when nothing was said before the hold
  or what was said ended a sentence. The journal says `said the bridge`.
  Words already said are taken off so they are
  never said twice (#8224's row: "In Hanoi right now In Hanoi right now
  it's 20°C"); another start, or a word only begun ("nowadays"), keeps
  every word. The journal says `the reply asked again began with the N
  word(s) already said: not said again`. The journal says `N
  sentence(s) gave a live figure no lookup backs …: not said, asked again
  with T required (LAMP_LIVE_FACT_CHECKED)` and, once the ask again
  speaks, `the live figure's ask again said its first words N ms after it
  was asked`, or `… ended in the line that it couldn't look it up N ms
  after it was asked`: the extra round's time. A round after
  `start_agent_task` has answered in the same request is never judged, its
  first words never wait (`live_fact::Hold::ran`, #8556): its read-back
  restates the person's own ask, and on lamp-06c1 (25 Nov, build 15903)
  "…a short poem about rain" was held as the weather ("rain" with "Code" as a
  place), so the model called `start_agent_task` again and one ask prepared
  two tasks (`docs/tasks.md`, "The same start again in one request").
  English only. Tests:
  `second_provider::tests::live_fact::*`, `live_fact::tests::*` and
  `held_forget::a_take_back_is_said_before_a_held_live_figure_asks_again`.
  With `LAMP_LOOK_FIGURES_SEEN=on` too (off unless set), no reply's words
  ever back a figure, but a look turn whose own still is in the chat asks a
  held figure again differently (`live_fact::Hold::picture_only_due`,
  `second_provider::figures_seen`). When no sentence held in the round needs
  a lookup (`live_fact::needs_lookup`: a live marker, today, currently,
  these days, nowadays, …, where a tag's own "now", "current", "up" or
  "down" right before its price, or "now" right after it, is none,
  `live_fact::PRINTED_WORDS`, so "Now $9.99", "marked down to $9.99",
  "was $20, now $15" and "$12.50 now" are read off the picture while "The
  current price is $9.99." is not, nor a percent or points after such a
  word, a market's move ("The S&P 500 is up 1.2%.", "Apple is up 4% now.";
  "up to 50% off" is then looked up too, which fails safe); the weather's own figure, degrees or
  wind or a condition with a place after in/at/for; a gold unit; a
  market's word, stock, share, shares, trading, trades, rate, bitcoin,
  eth, …, or phrase, "gold at", …; a commodity priced, gold, silver, oil,
  crude, Brent, WTI, a barrel, gas, petrol, the greenback, …
  (`live_fact::PRICED`, so a gold ring's or olive oil's tag is looked up
  too); a currency named as the
  thing priced, "The euro is now $1.08", never as a figure's unit, "45,000
  dong", nor a weight, "$3 a pound" (`live_fact::CURRENCY_NAMES`); a
  currency pair, "USD 1 to 25,400 dong"; or a conversion, money figures in
  two currencies, "$10, about 250,000 dong", where one currency's two
  prices are a tag's), the round called nothing, and the turn was
  not asked again already, the model is asked once more with
  `live_fact::PICTURE_NOTE` instead of a lookup: say only figures printed
  and legible in the picture, worded as what is written there ("the tag
  says …"); if none is legible, say so plainly; never estimate a figure or
  give one known from elsewhere. That note never opens as the lookup's
  note, so no lookup is forced with it. The next round's figures are said
  as they come, every other check still on them, except one that needs a
  lookup by the same rule, or a money figure in another currency than the
  first that round said ("The tag says 45,000 dong. That's about $1.80.",
  a conversion split in two), which is held and goes the lookup's way as
  in any round (`Hold::backs`). A bare number said first ("The tag says
  45,000.") names no currency and starts no such hold: in a reading it is
  most often no money ("500 grams", "model 16"), and taking it for one
  would hold the tag's own price after it and send that to a lookup, so
  "The tag says 45,000. That's about $1.80." is said, a named limit. That round has a look's bound to begin in,
  `LOOK_BEGIN_WITHIN` (5 s) from its ask. If it says nothing, its chat
  fails before any of its words, or it has not begun in that bound, the
  lamp says `live_fact::CANT_READ_LINE` ("Sorry, I can't read that from
  here.", in the owner's language), never silence, after the bridge when a
  piece said before the hold dangles (`Hold::bridge`); a chat that fails
  after some of its words ends the turn with them as its reading, said
  whole, with no can't-read line after them.
  The
  journal says the ask (`… gave a figure no lookup backs in a look: not
  said, asked again to read only what the picture shows`) and its outcome,
  numbers only (`the picture-only ask again ended in N ms: a figure said /
  no figure said, its own words / nothing said: can't read, K figure(s)`,
  `… called N function(s) …`, a take_a_look's call too, `… failed after N ms: can't read / its words
  said stand, K figure(s)`, `… had not begun in N ms: can't read`, `…
  ended in N ms: H sentence(s) held for a lookup, K figure(s) said`, each
  timed from the ask again). A held
  figure that needs a lookup goes the lookup's way, as in any turn; so does
  every held figure once the still has left the chat (the chat refused it,
  round 1's calls swapped it for the words, a forget's fresh context:
  `Hold::unseen`), and in a turn with the owner's photo (`LAMP_ATTACHMENTS`)
  rather than a look's still. The cost: one more chat round with the
  picture still in it before the figure is said. Round 1 of the incident's
  look (lamp-6baf, 8 Dec, read-03) took 2.9 s with the picture, so expect
  about 3 s more silence, at most 5 s before the can't-read line; and trust in the model not to say "the tag
  says $799" of a tag it cannot read, which the look set's confidently
  wrong line measures. Three rounds of reading the reply's own words for a
  figure read off a tag (#9900) kept letting through a price known, not
  read ("The screen shows the iPhone 16 for $799.", "The iPhone 16 is
  priced at $799."), so the model is asked to read instead. Only with
  `LAMP_LIVE_FACT_CHECKED`; without it the worker says so and nothing
  changes. On lamp-6baf (8 Dec, the look set's quiet-room run) read-03's
  "how much is this?" of a price tag was held as `a live figure no lookup
  backs (0 call(s) in the turn)` and asked again with `web_search`
  required, and nothing of the price was said; in the busy run 2 of the 3
  holds were look turns. Tests:
  `live_fact::tests::a_look_turns_held_figure_is_asked_again_from_the_picture`,
  `second_provider::tests::live_fact::a_look_turns_held_price_is_asked_again_from_the_picture_and_said`,
  `a_picture_only_ask_again_that_says_nothing_or_fails_says_it_cant_read_it`,
  `a_look_turns_live_or_market_figure_and_the_switch_off_keep_the_lookup`,
  `a_look_turns_picture_backs_nothing_once_it_has_left_the_chat`,
  `only_a_looks_own_still_backs_figures`, `the_owners_photo_backs_no_figure`,
  `a_refused_still_backs_no_figure`.
- **A claim the model words its own
  way is held the same way** (always on; #5215's open shape: on 10441, 5 Nov
  04:24, "Hey Lamp, keep the light on until ten." got `calls=none` and
  "I've kept the light on until ten.", and nothing held the light, so
  claimed-not-done stayed at 1). `action_claim::claim_as` reads, beside the
  strict lines above, a short run of words at the reply's start, bare or
  after a lead-in and a mark ("Okay,", "Sure.", "All right,", "Got it,",
  and for these runs alone a greeting, `action_claim::GREETINGS`: "Hello.",
  "Hi,", "Hey,", "Morning!", "Good morning.", "Noted." and the like; GO-159
  on a lamp, 14 Nov, 12958: "Hello. The light will stay on until ten." and
  "Good morning. I'll keep it on until ten." beside only a `keep_rule`
  were said as they were), each tied to one family with a call behind it (`action_claim::WORDED`):
  a timer, reminder or alarm set ("Timer set for one minute.", "I've set a
  timer for …", "Reminder set …", "I'll remind you in …", "Your
  one-minute timer is set.", the last also standing beside
  `list_reminders`) or changed ("I swapped the five-minute timer for
  ten.", "I've moved your reminder to …": lamp-52e6 at 16714, said after
  its `set_timer` was held); the light or volume changed ("Okay, louder.",
  "Brighter now.", "I've turned the volume up.", "I turned off the light.",
  "Turned it down.", "I've made it warmer.", "Lights off."); the same said
  as it is done ("Turning it up.", "I'm turning off the light.", "Dimming
  the light.", "Making it warmer.", "Setting a timer for one minute.",
  "Starting a timer now."), each closing at the sentence's end, a timer's
  "for" only with a time and its unit after it ("for five minutes", "for 6
  pm", "for half an hour", "for tonight"), so "Turning it off and on again
  usually helps.", "Setting a timer now would be smart.", "Setting an alarm
  for six is a good idea." and "Starting a reminder now isn't possible." are
  no claims, and "Raising the lamp." (the arm) is none either; and the light
  kept on or off until a time ("I've kept the light on until ten.", "The
  light stays on until …", "I'll keep my light on until …", with no "the",
  "my" or "your" too when a clock follows ("Light stays on until 10 pm.",
  "Light's on until ten.", #5215 claim #1; "Light stays on until you say
  otherwise." is none), the hold said as never going out before its hour
  ("The light will stay on and won't go out by itself before ten.", "It'll
  stay on and won't go out before ten.", closing at the clock; GO-159, 14
  Nov; "… won't go out by itself." is none), or "for" with
  a time after it: digits, a number word, "the night" or "tonight", so
  "I'll keep my light on for ten minutes." is one and "I left a light on
  for you." is not. State replies with "for" close at the duration and
  optional unit: "It stays on for ten minutes." is a claim, while "It stays
  on for ten minutes after a tap." is an explanation. Clock/decimal marks
  stay inside the time in all worded runs; a trailing numeric mark waits
  for lookahead or model completion. Generic end slots defer commas to the
  sentence's end, so "Okay, louder, right?" is no claim. Bare keeping and
  duration-state replies allow only "as you asked" or "as requested" after
  a comma, and still reject a following question. "It remains on for half
  an hour." remains a claim; "until" and "till" retain their word runs;
  `action_claim::Claim::LightKept`, which a light call, a
  Schedule set or `keep_rule` makes). The sentence such a run opens must
  not end in a '?', and a step word after a lead-in must be followed by its
  end or a mark ("Okay, louder music it is." is no claim). Still no claim:
  a colour said ("My light is blue now."), "I'll remind you at nine.", "I
  can keep my light on until ten …", a status question or answer that
  opens with another word. **Beside any call a worded claim stands** (the
  first builder's P2 on #5588): any call in the turn, this round's or an
  earlier one's, lets it stand, so work another tool did ("I've added a
  reminder to your calendar." beside `service_write`, "I've turned off the
  lights." after `use_skill` or a hand-over) is said as it is. **Unless it
  says a limit no call carried** (the first builder's ruling on #5215: a
  claimed time the call can't hold counts as unbacked; on lamp-52e6 "Hey
  Lamp, keep the light on until ten." got a `keep_rule`, which keeps the
  light on always, and "I'll keep my light on until ten."). The limit is
  the reply's first clock after "until", "till", "at" or "for" ("ten",
  "10:30 pm", "10.30", "22:00", "ten thirty-five", "a quarter past ten",
  "half past ten", "ten to ten", "five past nine", "a quarter to midnight"
  = 11:45 pm, "noon", "midnight") or length after "for" or "in" ("one
  minute", "a minute", "5 mins", "twenty-five minutes", "half an hour",
  "an hour and a half", "one hour and thirty minutes"), read by
  `action_claim::worded_limit`. A bare hour is a clock only before the
  reply's end, a mark (not '%'), "am", "pm", "o'clock" or a day word
  ("tonight", "today", "tomorrow", "this", "in", "on"), and never past
  twelve: "until ten." and "set for ten." are clocks, "at 20", "at 10
  brightness", "at ten percent", "at 20%" and "at one point" are no limit,
  nor is "until you're back". **Only the first limit
  is judged**: a second one in the reply ("Timer set for five minutes, and
  I'll keep the light on until ten." beside a 300-second set) is not
  checked, and while the reply streams, a limit in a piece after the one
  that ends its first sentence is not either. Such a claim stands only
  beside a call of its kind that carried it (`action_claim::stands`):
  `seconds` of the same length (`set_timer`, `snooze_reminder`) or a
  `time`, `from` or `to` on the same clock (`set_reminder`,
  `repeat_reminder`; a clock said without am or pm takes either). For a
  timer or reminder claim only, a clock stands beside `set_timer` or
  `snooze_reminder`, whose ring is a length from now ("Your tea timer is
  set and will ring at 9:39."); never for a kept light, so "I'll keep my
  light on until ten." beside `keep_rule` and a five-minute `set_timer` is
  held. **A kept light's claim** (`action_claim::Claim::LightKept`, whose
  every run says "until", "till" or "for" and a time) **is never carried**:
  no call keeps the light until a time (a light call and `keep_rule` carry
  no limit, a Schedule call keeps no light), so it is held beside any
  call, whatever follows its hour ("I'll keep my light on until ten and
  then dim." beside `keep_rule`, "… until ten." beside `keep_rule` and a
  22:00 `set_reminder`, "… for five minutes." beside `keep_rule` and a
  300-second `set_timer`; the Reviewer-lead's P2s on #5737 at
  2dffedb30b). A reminder's time stands beside `list_reminders`, which reads back
  what is set, only when the heard line is worded as a question
  (`action_claim::worded_as_a_question`: a '?', or its first word after
  the address one of the status question words, "could" or "would",
  requests asked as questions included), so "Your reminder is set for
  ten." after "Remind me at ten." with only a listing is held (the
  Reviewer-lead's two P2s on #5737). A known gap: "can you", "could you"
  or "would you remind me at ten" and "remind me at ten?" are worded as
  questions, so a set claim beside only `list_reminders` stands. A light
  call and `keep_rule` carry none. Otherwise it is
  held as a claim with no call: alone, asked again once, the note
  `action_claim::LIMIT_NOTE` saying the calls that ran did run and are
  not to be made again, and a second such claim said not done; beside
  this round's calls, not said, the calls run and the next round is told
  the same note. Its held lines end `(LAMP_ACTION_CLAIM_CHECKED, in other
  words: LAMP_ACTION_CLAIM_WORDED, a said limit no call carried)`. A
  limited claim beside a call that carried it ("Timer set for one
  minute." beside a 60-second set), a worded claim with no limit beside
  any call, and the lines in the acting part's own words (their times are
  a call's own result) are as before. **Nor do they judge a status question**
  (`action_claim::asked_as_a_question`: the heard line ends with a '?', or
  its first word after "hey", "hi", "hello", "ok", "okay" or "lamp" is
  how, is, are, do, does, did, what, when, will, can, has, have, was,
  what's, how's, where, where's, who, who's, why or which (a contraction
  kept whole, a curly apostrophe read as a straight one; #5604's P3);
  and it is no request, which opens there with "can you", "could you",
  "will you", "would you", "can I have", "please", "why don't you" or
  "why not" (El's P2 on #5615), or says "please"
  anywhere, case aside). "Lamp, can you set a timer for one minute?"
  answered "Timer set for one minute." with no call is still held:
  "Lamp, how long will the light stay on?" answered "The light stays on
  until ten." and "Lamp, is my timer still set?" answered "Your timer is
  set for one minute." are said as they are, while "Lamp, could you keep
  the light on until ten?" answered "I've kept the light on until ten."
  with no call is held. #5253's strict lines above
  still judge every turn, questions and turns with other calls included.
  Held, asked again and said not done exactly as above; when
  only the worded runs found it, the held and asked-again lines end
  `(LAMP_ACTION_CLAIM_CHECKED, in other words: LAMP_ACTION_CLAIM_WORDED)`
  and the said-not-done line reads `(<kind>, in other words:
  LAMP_ACTION_CLAIM_WORDED; N call(s) in the turn)`. A turn that
  made its call and an answer that claims nothing are byte
  for byte as without it. Tests:
  `second_provider::tests::action_claim::*worded*`, `*other_words*`,
  `a_status_answer_to_a_question_is_untouched_by_the_worded_claims`,
  `a_strict_claim_to_a_question_is_still_held_with_the_worded_claims`,
  `a_request_asked_as_a_question_is_still_judged_by_the_worded_claims`,
  `a_worded_claims_limit_no_call_carried_is_held`,
  `a_worded_claim_with_no_limit_beside_a_kept_rule_stands`,
  `a_timers_length_said_stands_only_beside_a_set_that_carried_it`,
  `a_said_limit_no_call_carried_is_said_with_the_worded_claims_off`,
  `a_timers_ring_time_said_beside_its_set_stands`,
  `a_limit_after_the_first_sentence_is_judged_only_in_its_piece`,
  `a_kept_lights_clock_beside_a_rule_and_a_timer_is_held`,
  `a_reminders_time_beside_only_a_listing_after_a_set_ask_is_held`,
  `a_kept_lights_claim_is_held_beside_any_call`,
  `a_kept_lights_claim_after_a_greeting_beside_a_kept_rule_is_held` and
  `action_claim::tests::*`.
- **A reply never offers to keep what its `remember` call keeps** (finding
  K2 on #3504: lamp-06c1, 28 Oct, "Want me to keep that as the change?
  Kept — library now, not the bakery." in one breath). On by default, on
  every turn of this route. A sentence that offers to keep
  (`remember::offers_a_keep`: a question asked by the lamp, "me", "should
  I", "shall I", "can I", "may I", with "keep/save that, this, it, those,
  them, your", "keep/save" a thing named "for you" or "as your" ("Should
  I keep chess as your favorite board game?", "Want me to keep Thursday
  book club for you?", lamp-06c1, 5 Nov, S14; never "keep the light on",
  "keep you company" or "keep going"), or "remember/note" and what it
  takes; and "mình/tôi/em … nhớ/lưu
  … nhé/không/có muốn") is held, with the sentences after it, to its
  round's end (`remember::OfferHold`). Beside a `remember` call, or after
  one of the same request ran, the offer is not said and the rest is, in
  its order; with none, all of it is said where it was. "Shall I keep the
  light on?", "Do you want me to remember to remind you?", "What should I
  call you?" and "Bạn có nhớ không?" are no offer. The `remember`
  description adds "never also ask whether to keep it" (35 bytes). A
  `remember` call the store then refuses still leaves its offer unsaid.
  The early cut of a reply's first words (a clause, or
  `cutting_first_words`) waits while the opening may yet be an offer
  (`remember::may_offer_a_keep`: "Want", "Do you want", "Want me to keep",
  "Should I", "mình … nhớ"), so "Want me to keep that as the change?" is
  never said as "Want me to keep" first; "Let me check", "Can I help" and
  "Do you want to hear" are cut as before (the Reviewer-lead's and
  Reviewer-two's P2 on #4076). A turn ended on `NOT_KEPT_LINE` says what
  was held first (Reviewer-two's P3).
  Tests: `an offer to keep is not said beside the remember that keeps it`,
  `an offer to keep is not cut early into first words`, `a held offer is
  said before the line that nothing was kept`,
  `remember::tests::an_opening_that_may_yet_offer_to_keep_waits`,
  `remember::tests::an_offer_to_keep_is_known_by_its_question` and
  `remember::tests::an_offer_held_to_the_round_end_is_left_out_only_beside_a_keep`.
- **"Not for me" written as words, with `LAMP_NOT_FOR_ME_WORDS=on`** (off
  unless set): on a line told `worker::CONVERSATION_ALONE`, a reply that
  is "not for me" (`not_speech::opens_not_for_me`) ends as the
  `not_for_me` call does (`Stop::Declined`): nothing is said, no
  announcement, and the line is told held back. It is "not for me" only
  when those words are the whole reply, or are followed straight away by
  the refusal's own clause: "that's about me", "that is about me", "it's
  about me" or "not to me" (`not_speech::REFUSAL_CLAUSES`), or by "to
  answer" or "to reply" at a sentence end: a '.', '!' or '?' next, past
  closing quotes and whole speech tags, or the reply's end
  (`not_speech::SENTENCE_END_CLAUSES`). Case, punctuation, quotes (single
  quotes enclosing the words too; an apostrophe inside one, "me’s", is no
  "me"), dashes, whitespace and leading speech tags (`[softly]`,
  `LAMP_SECOND_SPEECH_TAGS`) are skipped. Anything else after the words is
  an answer and is said: `CONVERSATION_ALONE` tells the model that a
  follow-up to the lamp is for it, so "Not for me, thanks, I'm more of a
  lo-fi lamp." (to "do you like jazz?"), "Not for me to say, but it's
  lovely." and "Not for me to answer, but I think it's lovely." are
  spoken. On lamp-4ace, r06, request 131, "That lamp is
  cute, where did you get it?" got "Not for me — that's about me, not to
  me.", spoken in two pieces; the model writing those words and then
  calling `not_for_me` (request 86) was already silent. The reply's text
  is held from the voice until that is known, then goes on as one piece;
  a line with the name, a call, a turned face or an answer to the lamp's
  own question never has that note, and nothing of it waits. The hold has
  no fixed bound: it ends at the first text that decides it (a word that
  is not the next of "not for me" or of a clause, a clause's last word,
  or for "to answer" and "to reply" the character after it), or at the
  stream's end. A reply whose first word is not "not"
  is decided at once. "Not sure, …" waits for "sure"; "Not. ", "For ",
  "example, …" waits for "example"; "Not for me" with only punctuation
  after it waits for the next word or the end, so "Not for me." alone is
  held to the end of the reply; a speech tag still open waits for its
  `]`. The journal says `its reply opens with "not for me" on a line let
  out only as the conversation going on: taken as not_for_me, nothing
  said (LAMP_NOT_FOR_ME_WORDS)`. Its cost to the first audio (the
  announcement, the first `ProviderOutput::Audio`; a piece's transcript is
  emitted before its audio), measured on the test clock with a piece (a
  word) every 40 ms, cut at the first clause or at four words, the same
  either way
  (`the_check_costs_the_first_audio_only_the_pieces_its_opening_waits_for`):
  0 ms in six of seven typical replies; 40 ms for "Not sure, maybe ask
  the office."; 120 ms for "Not for me, thanks, I'm more of a lo-fi
  lamp." and "Not for me either.", and 160 ms for "Not for me to say, but
  it's lovely." and "Not for me to answer, but I think it's lovely.", each
  held to the word that decides it.
- **Inside a live back-and-forth the doubt goes to the person, with
  `LAMP_BUSY_FOLLOW_UP_RENEWS=on`** (on in the product, off unless set elsewhere, #7332; Sixth's trace
  and design, with the first builder's 19:54 conditions). On the owner's
  lamp-74ff on 16 Nov (13500), in a busy room, the owner spoke three times
  in 26 s and got no answer: r43 called the lamp, r44 followed it up, the
  model called `not_for_me` on both, so neither of the busy room's clocks
  moved (`said_until_us` moves only on words said, `called_at` only on a
  call); r45, judged 16 s after the call, was held ("a busy room, and
  nothing shows it was called"), and r46 was held as "a reply to a
  question the lamp left unanswered" (`AFTER_QUESTION`), the owner's own
  r45. With the switch, five things change, in a room of any kind but
  mattering in a busy one:
  - a line let out only as the conversation going on and spoken by the
    caller (the caller's face alone seen speaking it,
    `spoken_by_the_caller_alone`) renews the call (`Heeding::call_renewed_at`),
    whatever the model makes of it; with `LAMP_DECLINE_SILENT` too, its
    decline keeps that renewal. The renewed call carries only the caller's
    own lines (`Heeding::call_for`, the same face check): a colleague's
    line 20 s after the call is judged by the call alone, as off, and held
    (the Reviewer-lead's P2 on #7349, #7297's half). A line in the
    conversation's voice alone, with no face, renews nothing: the prints
    come after the windows are read, and are for the services alone in the
    product. Another face, or two, renew nothing, nor does a line untied to the lamp
    (`LAMP_UNTIED_GOING_ON`) or whose words open nothing. Journal: `the caller's own
    follow-up: it renews the call, and the model is told it is theirs
    (LAMP_BUSY_FOLLOW_UP_RENEWS)`;
  - such a line is told `worker::FOLLOW_UP_NOTE` in the place of
    `CONVERSATION_ALONE`: it is the person the lamp was talking with,
    speaking again, to be answered unless plainly said to someone else.
    The first builder's point 1: the old note primed the model to decline
    exactly the lines a conversation is made of. `LAMP_NOT_FOR_ME_WORDS`
    and `LAMP_DECLINE_SILENT` treat it as they treat `CONVERSATION_ALONE`;
  - the busy room's 15 s (`BUSY_GOING_ON_FOR` after the words,
    `CALL_CARRIES_FOR` after the call, `went_on_told`) are measured to the
    line's start with `LAMP_WINDOW_FROM_START`, as the conversation's own
    check already was: a line begun 12 s after the call and judged 17 s
    after it goes on;
  - a question held just before a line, said by the same speaker (one face,
    the same; or both in the conversation's voice), is no question to
    someone else that the line answers (`Attention::after_a_question`,
    `carried_past_a_question`). Journal: `the question held just before it
    was the same speaker's: no reply to someone else`;
  - with the wait sound, any tool a heard line calls makes it past
    `cue_after` (1.5 s), not only a connected service's, and the chat round
    after a call is timed for it too; one sound a round (a tool's sound
    stands for the round after it, a round's own sound for its tools;
    only a sound that played counts), none
    once a newer line began, so never over the person's own words, and none
    for a held line's calls (`attention::DONE_THOUGH_HELD`), whose line the
    lamp won't answer, nor after the gap's sound in the same wait
    (`GAP_CUE_AFTER`, #8615). Journal: `made a sound while chat
    round N had not begun in 1500 ms (LAMP_BUSY_FOLLOW_UP_RENEWS)`.
  Latency: nothing waits for it. The renewal, the note and the question
  check are bookkeeping at the verdict; the sound is raced against work
  already in flight (a tool, a round's first event), never awaited before
  it, and a round that begins before 1.5 s makes none. On the test clock a
  3 s tool turn's first audio comes at 1.5 s with the switch, at 3 s
  without (`tool_round_past_cue_after_makes_one_sound`). Tests (each fails
  with the switch off): `busy_follow_up_declined_still_renews_the_call`
  (lamp-74ff's r43 to r46, all let out; off, r45 and r46 held; a
  colleague's line renews nothing), `busy_follow_up_is_told_it_is_the_callers`,
  `busy_window_is_measured_to_the_line_start`,
  `own_held_question_is_no_reply_to_another` (the owner's line let out, a
  colleague's still held), `a_silent_decline_keeps_the_callers_renewal`,
  `the_renewed_call_carries_only_the_caller`. Not yet shown on a lamp: the first builder's
  row (the person's follow-ups answered three of three, the colleague
  track's lines answered none, first audio on tool turns before and after).
- **A follow-up no face was seen speaking renews the call too, with
  `LAMP_BUSY_NO_FACE_RENEWS=on`** (on in the product, off unless set elsewhere, needs
  `LAMP_BUSY_FOLLOW_UP_RENEWS=on`, #7332). On lamp-74ff on 17 Nov (13706,
  the renewal on), in a busy room, the owner's r47 to r49 were a
  back-and-forth with the lamp, each cut by the next, r49 declined
  (`not_for_me`); no face was seen speaking any of them, so none renewed
  the call (`spoken_by_the_caller_alone` needs the caller's one face), and
  r50, r52 and r53 were held 22 to 38 s after the call ("a busy room, and
  nothing shows it was called"). With the switch, `renews_for_the_caller`
  takes no face seen speaking as the caller's too, for both the renewal
  and the lines the renewed call carries (`Heeding::call_for`); a line
  also needs no other voice (`seen.other_voice`) to renew. Another face, or
  two, seen speaking it still renews nothing and is judged by the call
  alone. Its cost: a colleague whose face the eyes miss can renew or be
  carried by the owner's call. Journal at start: `in a busy room a
  follow-up no face was seen speaking renews the caller's call too`.
  Latency: none, bookkeeping at the verdict. Test (fails with the switch
  off): `a_no_face_follow_up_renews_the_call`. With
  `LAMP_NO_FACE_FOLLOW_UP_BY_VOICE=on` (off in the product since 26 Nov 2026), a
  line no face was seen speaking is the caller's own follow-up only in the
  conversation's own voice, as the same-voice check found it
  (`Seen::same_voice`, `unvoiced_follow_up`): a line with no print (too
  short, or begun over the lamp's voice) or with a likeness in between
  renews nothing and is told `CONVERSATION_ALONE`, so the model may call
  `not_for_me` on talk plainly said to someone else. On lamp-74ff that
  morning, October's two-person battery had 21 lines of two people's talk
  with no face and no print each told they were the caller's, and all
  were answered. Journal: `no face seen speaking it and its voice not
  found as the conversation's: not the caller's own follow-up`. Tests:
  `by_voice_a_no_face_follow_up_without_the_conversations_voice_renews_nothing`,
  `by_voice_only_the_conversations_own_voice_keeps_a_no_face_line_the_callers`.
- **Held desk talk makes a busy room, with `LAMP_ROOM_HELD_TALK=on`**
  (on in the product, off unless set elsewhere, #7332; the first builder on #7570 at 07:14 on 18 Nov).
  The room turns busy after three lines left alone as talk inside a
  minute (`room_told.rs`, `BUSY_RUN`, `BUSY_WITHIN_US`). With only talk
  counted (`LAMP_SPOKEN_TO`) a line the rule held as said to nobody
  (`attention::NOT_SPOKEN_TO`) was no talk, and it counted only through
  `LAMP_NAME_OR_FOLLOW_UP`, off in the product; so two people talking at
  a desk, every line held, never turned the room busy, and the busy-room
  paths (`LAMP_BUSY_NO_FACE_RENEWS` among them) rarely acted. With the
  switch such a line is talk for the busy room, its run and its end
  clock, as a line the Policy held as not the lamp's is
  (`RoomTold::count_held_not_spoken_to`, `judged`); it ends no
  conversation (`talked_past_the_lamp`), however many are judged before
  they close (the newest eight kept; the Reviewer-lead's P2 on #7636), a held line the lamp then
  carries or answers is no talk, and nothing else of
  `LAMP_NAME_OR_FOLLOW_UP` comes with it. Its cost: a lone voice's held
  lines count too, so one person talking to themselves, three lines in a
  minute, turns the room busy. Journal at start: `a line held as said to
  nobody is talk for the busy room`. Latency: none, bookkeeping at the
  verdict. Tests (the first fails with the switch off):
  `with_the_switch_held_not_spoken_to_lines_make_the_room_busy`,
  `with_the_switch_a_held_line_carried_or_answered_is_no_talk`,
  `with_the_switch_held_lines_judged_before_either_closes_end_no_conversation`. Not yet
  shown on a lamp: the first builder's row on lamp-52e6.
- **A decline says nothing and starts no conversation, with
  `LAMP_DECLINE_SILENT=on`** (off unless set, #3945). Two gaps it closes.
  Words the model streams before its `not_for_me` call ("Sure, I'll stay
  out of it.") were said up to the first clause or four words
  (`LAMP_SECOND_FIRST_WORDS`) before the call, known only at the round's
  end, ended the turn: the piece's transcript went out as soon as the
  stream paused between chunks, so the thread kept it as the lamp's words
  (a conversation going on for 45 s) whether or not its audio began before
  the call cancelled the saying half; and "not for me" written as the reply was taken as
  the decline only on a line told `CONVERSATION_ALONE`
  (`LAMP_NOT_FOR_ME_WORDS`), never on the other lines told `DECLINE_NOTE`
  (a face turned to the lamp, a line begun over its answer, one asking for
  its work). With the switch, on a spoken line told `DECLINE_NOTE` or
  `CONVERSATION_ALONE`, round 1's words, and its announcement, are held to
  the round's end (`Engine::declining_silently`). Beside a `not_for_me`
  call none is said, whether the decline is taken or, said by name to a
  face (`LAMP_NAMED_ALWAYS`), the model is asked once more; a reply that
  is "not for me" (`not_speech::opens_not_for_me`, whole) is the decline
  (`Stop::Declined`); anything else goes on as one piece, cut into
  sentences as streamed words are. The journal says `its words before
  not_for_me are not said (LAMP_DECLINE_SILENT)` or `its reply is "not for
  me" on a line that may not be for the lamp: taken as not_for_me, nothing
  said (LAMP_DECLINE_SILENT)`. Nothing waits on a line said by name
  (`BY_NAME_NOTE`), a written turn, or any round after one that called
  something. Nor does a line judged in a quiet room with one voice and at
  most one face (the first builder's call on #3945: on lamp-c0a4 the hold
  made 26 of 39 played lines wait, in a room where every line was for the
  lamp): round 1's words wait only where the rule judged it in a busy room,
  in another voice than the conversation's (`Seen::other_voice`), or with a
  second face seen speaking it (two faces, or one not the caller's while a
  conversation has one; `worker::others_may_talk`,
  `Heeding::holds_round_one`, given the engine as
  `Engine::holding_round_one_when`), kept with each request (the last
  eight judged so), so a newer line judged before an earlier request's
  round asks does not unhold it (Reviewer-three's P3s on #4458). Two faces only in view, none seen
  speaking, count as the busy room `LAMP_NAME_OR_FOLLOW_UP` makes of them,
  and not without it. Elsewhere its words stream as with the switch off
  (journal: `a quiet room, one voice, no second face: its words are not
  held (LAMP_DECLINE_SILENT)`); a `not_for_me` after them says its first
  words as with the switch off, and its decline is still told the rule.
  So a decline in a quiet room after words still undoes the call and the
  carry though the lamp spoke: its words told keep nothing going
  (Reviewer-three's P3s on #4458).
  Without the rule's hook (a harness), every such line waits, as before.
  Tests: `round one waits only where the rule says others may talk`
  (first audio 80 ms off, 80 ms on in a quiet room, 360/480 ms where
  others may talk) and `round one is held only in a busy room or with a
  second voice or face` and `round one hold is kept with each request`
  (worker). What waits: the first audio of round 1
  on a line that may be declined, where others may talk, for the rest of that round's reply; measured on the test clock
  with a word every 40 ms and four first words
  (`the_hold_costs_the_first_audio_only_on_lines_that_may_be_declined`),
  a line said by name 80 ms either way; a line that may be declined
  80 ms off and 360 ms on for "Sure, it was a gift from a friend." (eight
  pieces), 480 ms on for an eleven-piece reply: the whole of round 1's
  reply, which the first clause no longer cuts short. A reply with no
  words before its call costs nothing, and the wait ends at the round's
  end however long the reply. On a lamp the wait is the model's time to
  write the rest of round 1's reply, unmeasured there. A decline, unless a tool ran for the line first, is told
  to the rule (`Did::Declined`, `Heeding::declining_silently`): what the
  line's let-out began is undone, so the next line finds no conversation
  going on from it. Its call carries nothing (`called_at` and the caller's
  faces as before it), the `LAMP_GOING_ON_NOT_OWN` chain its let-out ended
  stands again, the `LAMP_SAME_SPEAKER_CARRIES` carry is as before it, and
  any words of its answer told (`Did::Said`; none, with the hold, on a
  line that may be declined) keep nothing going, while another answer's
  words told meanwhile still count. Only the line let out last is undone:
  one declined after a newer line was let out changes nothing. What
  changed after the let-out is kept (#4417): a stop or a privacy change
  ends the carry and a privacy change drops the caller's faces, a later
  held line's reset (two colleague lines, the caller turned away, a voice
  known late as another's, the window over) stands, and another answer's
  words, a colleague's line held with the carry standing and a carried
  line's end count in the restored carry window too, while the live window
  is still that conversation's, begun for the same request: a new caller's
  let-out begins another, whose lines stretch none before it (#4429). An
  answer leaves the request a window was begun for, as the live window
  takes an answer to a line its let-out took off the chain that the copy
  kept for the decline does not (#4435). Not undone:
  the room's count of talk past the lamp, which the call reset
  (`RoomTold::called`), and the held colleagues of the carry. Journal:
  `declined by the model: no conversation going on from it
  (LAMP_DECLINE_SILENT)`. Tests: `a decline with words streamed before the
  call says nothing`, `a not for me written on a line not let out alone
  says nothing`, `the switch off and a line said by name keep todays
  behaviour`, `the hold costs the first audio only on lines that may be
  declined` (`second_provider/tests/decline_silent.rs`), `a declined
  line leaves no conversation going on for the next line`, `a decline does
  not bring back a carry stopped after its let out`, `a decline does not
  bring back the callers faces after a privacy change`, `a held lines reset
  after a let out stays after its decline`, `another answer while
  carrying is kept in the restored carry window`, `a line carried after a
  let out keeps its end in the window its decline puts back`, `a late
  print held after a let out stays in the window its decline puts back`,
  `a new callers held line does not stretch the window its decline puts
  back` and `an answer to an earlier line after a let out keeps the window
  its decline puts back` (worker).
- **Said by name, or perhaps not for the lamp** (`worker::call_note`,
  `Engine::noting_whether_called`). Each spoken line gets one note beside
  its words. A line whose words or the lamp's name heard in its sound
  called the lamp (`Attention::called_for_itself`) gets "this was said to
  you by name: answer it" (`BY_NAME_NOTE`). Every other line, a face alone
  included, gets the decline note (`DECLINE_NOTE`): much of what reaches it
  is not said to it, and a line plainly people talking to each other, a
  remark to the room, a call, a video or a noise is left alone with
  `not_for_me`, which is right, not rude. A line let out by a conversation
  alone has `CONVERSATION_ALONE` in its place. Without the rule, the line's
  own words decide (`called_by_name`). The first builder on #1712: at 17:26
  DeepSeek answered what the rule let out where Gemini declined, and at
  17:56 it declined "Lamp, what time is it?". The count on played lines is
  `called not_for_me` against `first answer audio`.
- **Only the one it answered, in a quiet room too**
  (`LAMP_QUIET_GOING_ON_SAME_ONE=on`, `Heeding::going_on_quiet_only_for_the_same_one`,
  the first builder at 21:03 on Queue #1722; off unless set): #2191's
  busy-room rule (`LAMP_GOING_ON_SAME_ONE`) in a quiet room, turned round
  by the first builder at 01:21 on Queue #1722. A line let out only as the
  conversation going on (no name, no call, no face turned, not said close
  to it) is held only when it is surely someone else's and answers no
  question of the lamp's (`Heeding::someone_else`, the one check
  `LAMP_GOING_ON_NOT_OWN` reads too): with `LAMP_SAME_VOICE_MODEL`, another
  voice: a print scored under 0.30 against the caller's
  (`same_voice::DIFFERENT_BELOW`, the first builder at 02:33: on
  lamp-4ace's mic2 on 21 Oct at 02:29 the same voice in a quiet room scored
  down to 0.35, other voices up to 0.29); no print, a line begun over the
  lamp's voice or under 1.5 s, is never another voice and goes on (02:19).
  #829's own check reads the same bar (one bar since the first builder's
  03:50 on #1722; [same-voice.md](same-voice.md)) and, with
  `LAMP_SPOKEN_TO`, holds a line under it before this rule reads it
  (without it the print feeds only this rule, #2428, and a trusted
  session's hold); with the eyes' speaking faces
  (`LAMP_EYES_SPEAKING=on` on lamp-eyes, read from `humans/faces/tracked` on
  the bus), a face seen speaking it not turned to the lamp, none of them the answered
  caller's, whether or not the caller's face is known (the first builder at
  01:51 on #2341: people talking to each other face each other; someone
  following up with the lamp faces it). After a call no face was seen
  speaking, the first face seen speaking a line going on turned to the lamp
  becomes the caller's, so it stays theirs said looking away; until then,
  follow-ups said looking away are someone else's. The costs: two people
  both facing the lamp while talking to each other go on, and after an
  unseen call a bystander who faces the lamp while answering someone else
  can become the caller. `held back: a
  quiet room: a conversation with the lamp is going on, but the line is
  someone else's: another voice than the conversation's, or a face speaking
  it, not turned to the lamp, that is not the one it answered`. With no sign of someone else the line
  is the caller's follow-up and goes on: on lamp-4ace at 01:03, with no face
  and no voice model, reading no sign as someone else held one person's own
  follow-ups ("Can you make your light a little warmer?", "What do you see
  right now?", "Remember that my favourite colour is green.", "Remind me in
  two minutes to stretch.", "What's my favourite colour?", "What time is
  it?"), day lines 6/12. So without the voice model and the speaking faces
  the rule does nothing, and two people's talk after a call goes on as
  without it. On lamp-52e6 at 20:1x (#2301's runs), #829's two-people scene
  opened by "Hey Lamp, what time is it?" had its first three or four talk
  lines answered as the conversation going on before the room was judged
  busy; with a voice model or speaking faces those are held. With or
  without `LAMP_SPOKEN_TO` (`Attention::played_only_as_going_on`). The
  caller's face ids are passing ids kept in memory only, each with the
  eyes' boot (`SpeakingFaces::speakers_with_boot`), so an id from before
  lamp-eyes started again matches nobody; they go when a line comes with no
  conversation going on, and on a privacy change (the camera closed or
  opened, a mute or unmute, or either's privacy generation changing, as the
  worker installs each authority: `Engine::forgetting_on_privacy`,
  `Heeding::privacy_changed`), with the eyes' looks kept for them. No face
  id outlives a camera close. A passing id lasts only while the face's box
  stays within 1.5 s of where it was (`SAME_WITHIN_US`): the caller out of
  view longer comes back with a new id, which is theirs again only turned to
  the lamp; said looking away, that follow-up is held. The lamp run that
  turns it on where lamp-eyes reads speaking passes only if the caller's
  follow-up after a call the eyes did not see, and after the caller looks
  away 2 s, is answered, with a second person facing the lamp first. The busy room's `LAMP_GOING_ON_SAME_ONE` is not
  turned round: a busy room is itself the sign that others talk. The second
  route only; the Live route is unchanged.
- **A line going on from the last one hears its sound first.** The
  coordinator ends a line at a short pause, so the owner's "Lamp, … what's
  the weather?" came as pieces of about 1.3 s, each a speech-to-text stream
  of its own, and the piece with the name got no words (lamp-4ace, 19 Oct,
  16:37 to 16:45: four such pieces around lamp-name's hits, `results 0
  with words`). The engine keeps the last line's sound, its last 1.5 s
  (`KEPT_SAMPLES`): carried whole, 2 to 4 s of it held each line's words
  back 1 to 2.5 s while Deepgram worked through it (18:56). Only the name
  cut off on its own carries: a piece that came back with no words, or with
  the lamp's name alone (`attention::only_the_name`: "Lamp.", "Hey Lamp,",
  a word written for the name, greetings at most). One whose other words
  came back carries nothing. With `LAMP_SECOND_STT_WARM=on` the name's
  piece comes back as "Lamp", where a socket opened for it heard nothing.
  On lamp-4ace on 20 Oct, "Lamp" alone was held as a short sound and the
  rest for no name: 4 of 6 held, twice (#2002's P1, the first builder at
  01:23). The name's words then begin the next
  line's, so it is judged and asked whole ("Lamp. what time is it?"), and
  its sound is not sent again: `request N goes on from request M: its 1
  words, the lamp's name alone, begin it; its sound is not sent again`. A
  line in the same session that
  the coordinator says continues it, or that begins within 1.5 s of its end
  when it was not answered (`CARRY_AFTER_END`), takes that piece's time,
  so a name lamp-name heard in it counts for the line. Its sound is sent
  again only when lamp-name heard no name there (`Engine::knowing_the_name_heard`,
  `worker::Heeding::name_heard_since`, read from the bus's last hearing):
  sent again, 1.5 s of it still held the words back about 2 s (the first
  builder at 19:21). With the name heard, `request N goes on from request
  M: the name heard in it counts; its sound is not sent again`; without,
  that sound goes into the line's stream first:
  `request N goes on from request M: its <ms> ms of sound go first`. Its
  window then begins at its own first sound, not where the first piece's
  did (#4226): that piece's time is when its line began, not its last 1.5 s,
  so on lamp-c0a4 on 29 Oct "Lamp, I want to cook something new this
  weekend." going on from desk talk read its name about 4.9 to 5.6 s in and
  was dropped 3 times in 10. A name in the carried sound still calls the
  lamp by the words it gives the line, and its hearing, come late, counts
  from up to `NAME_BEFORE_US` before it. The old words are not put before
  its own as well.
  The sound is let go 2 s after its line ended (`KEEP_AFTER_END`), at the
  next start, and never crosses a session.
- **Words cut short by the next line.** A new line ends the turn in
  flight, by the engine's own start and by the coordinator's newer owner,
  before anyone knows whether the new line is for the lamp. A spoken
  request still being answered, none of its answer heard, is cut short:
  `request N: ended before its answer: a newer line began; its words wait
  for that line's verdict`. If that line is held (no words, a short sound,
  or the rule), its turn answers the words cut short in its place, within
  30 s (`CARRY_WITHIN`): `request M is held, so request N's words, cut
  short by it, are answered in its place`. If it is let out, it is answered
  itself and they are let go. With `LAMP_CUT_ASK_ANSWERED=on` (#5961), words
  a line let out cut short and did not join or tell first wait on its answer
  (`request N's words, cut short, wait on request M's answer: answered in
  its place if it only declines`): if that answer only declines
  (`not_for_me`, nothing said, run or done), the turn is not ended and they
  are answered in its place, as a held line's are (`request M only
  declined, so request N's words, cut short by it, are answered in its
  place (LAMP_CUT_ASK_ANSWERED)`); any other answer lets them go, as
  before. Never the lamp's name it was not shown said by, nor words said
  to a person. On lamp-52e6 on 10 Nov at 09:5x (core w3) an 8-word ask was
  cut 0.9 s after it ended by a 1-word line, in a busy room with no face
  seen, so not joined; the model declined the one word and the ask was
  never answered. Tests: `an ask cut by a line that only declines is
  answered in its place` and `an ask cut by a line that calls a tool is
  let go`. With `LAMP_NAME_SAID_TO_A_PERSON=on` they are
  let go, not answered in a held line's place, when they open with a word
  said to a person ("Ma'am, could …") or the held line does ("Sir, what time
  is this?") and they don't call the lamp; their unplayed answers leave the
  thread as a joined line's do (#3945, attention.md). On lamp-4ace on 19 Oct at 15:56 the weather
  and a race result were searched, then ended by the owner's next line,
  which was held, and were never said. The chat rounds the cut answer
  finished, each call with its result, go with its words, and a held line
  answering them only goes on from them: `request M goes on from K messages
  of the cut answer's finished rounds`. A round still waiting on a call is
  not carried. A spoken line's round 1 still under way when the line is
  cut goes on in a task of its own, every event kept
  (`second_provider::kept_round`, #9697, lamp-dbda on 11 Dec: in an office
  of people talking, 55 of 165 answers written were never played, 37 of
  them cut by a line with no words, each held line asking a round of its
  own that the next sound cut again). A held line with no words of its own
  answering the words in their place takes it as its prepared round
  (`request M: request N's round, kept past its cut, is offered for its
  words (#9697)`), kept where it fits as an early-words round is
  (`Prepared::misfit`: the same words and conversation, and no note beside
  them it wasn't asked with), else asked again. A round keeps the memory
  scope it was asked in (the person its lease is for, none for the room's, and
  whether read as carried: `kept_round::Scope`), and stands only for a line
  answering its words in that same scope, so no person's memory reaches a line
  it wasn't asked for. A known face at the desk, the main case, is kept too
  (the PM's c7627661409 point 3): the line answering a person's cut words in
  their place answers in their scope. Test: `a round asked in a person's scope
  is answered in their place from itself`. Never a round
  that asked a function, one begun more than 20 s before
  (`kept_round::KEPT_FOR`), or one a second try races; a forget or the words let go drop it, one is kept
  at a time, and a round whose own answer lets it go before any cut stops
  as before. Tests: `a round cut by a wordless line is answered from itself
  in its place`, `in a held line's place a kept round fits with no note it
  wasn't asked with`. The coordinator's call whose words are still out is
  kept for them up to 10 s after its end (`WORDS_OUT_FOR`), past its 2.5 s
  for a line with no words of its own only, which is then the call's
  (#9697, Core Loop's case: 4 calls on lamp-dbda on 11 Dec retired by the
  next line on a slow link, never answered); a line with words of its own
  waits the 2.5 s as before. Test: `a call's words back late go to a
  wordless line after it and are answered once`. A seen activity offer the cut answer gave goes with its
  words (`seen_yes::answered_in_place`, #6543): the line answering them
  must play the disclosure whole itself, and the line after it answers the
  offer. Words joined with new ones start again (#5026, lamp-0529,
  3 Nov: a search, a page and a second search were lost to a 0-word line,
  and the answer came from the model's memory). A connected service's send
  (`service_write` with its `send_id`, `services::may_send`) is the one call
  carried even while it is still awaited (#5853, lamp-9adf, 9 Nov: the
  person's "go ahead and send it" was sent to Google Drive 0.9 s after a
  wordless line cut the turn, and the held line answering it, given no trace
  of the send, prepared a new write and read it back). The send runs on a
  task of its own (`sending`), so it reaches its answer after the cut, and
  is kept with that answer (`SentWrite`, by the send's own request and its
  own attempt id (`send_attempt`), every try of one batch up to its bound
  (`net::MOST_CALLS`, 64), refused tries let go first and never one that
  went or may have gone, the newest 8 requests' (`SENDS_KEPT`); every try is
  carried with its own result, and the note follows the one that went) until
  its round is carried, a turn given it ends (`sent_given_over`), or its
  words are let go. The line answering those words again, held or joined
  with new ones, finds it by any of the words' requests (`origins`), so
  through any number of cuts: it waits for the answer with the words in
  flight as its own, so a newer line cutting it meanwhile carries them and
  finds the send in turn, at most `services::DEADLINE` (20 s) from when
  the send began, and goes on from the send's call and result (once, even
  if a line before it already carried them), with the note "their
  go-ahead already sent the write they asked for (or, for a draft, saved
  it) … do not call
  service_write again for it" (`SENT_WRITE_NOTE`); the journal says
  `request M: request N's K send tr(y|ies) began before a newer line cut its
  answer; the sent one and each try's own result go with its words` (the
  tail names what was told instead when no try is known sent: "a send whose
  result is not known", "a send not known to have gone", or "their results,
  none sent,"). The cut turn's own answer is
  fenced to "not running" once its lease is stale, so where the services
  got to with that very try (`services::send_state`, by its attempt id) is
  told instead: their answer, or the gate's refusal, never another try's.
  Past the gate with no answer, the note says it was sent and its result
  is not known (`SENT_UNKNOWN_NOTE`); no answer within the bound and
  nothing at the services, that whether it went is not known
  (`SEND_NOT_KNOWN_NOTE`, its `service_write` told `SEND_NOT_KNOWN`);
  never that nothing was sent. After a forget boundary, `Asked` also stays
  uncertain and uses `SEND_NOT_KNOWN_NOTE` and `SEND_NOT_KNOWN`.
  In that line's turn a `service_write` is not run: a confirmed send gets
  `ALREADY_SENT`, asking only for confirmation that it was sent, without
  reconstructing what was done. Before a forget boundary, `Asked` also
  gets `ALREADY_SENT`. No new read-back follows; the mark ends with the
  turn. A send refused by the
  gate, or answered "not running" before the services had it, goes with its
  result only, never told as sent. Words answered again may
  still be searched again, but are written once (`WriteOwner`; lamp-06c1, 26 Oct,
  build 6963: one "remember my favourite planet is Saturn" was kept three
  times, by two empty held lines answering it again): the first request to
  try `remember`, `forget` or `forget_everything` for a line's words owns
  their writes, and a held line answering only those words again is told
  `CARRIED_MEMORY_WRITE` instead, whether the first write was kept, cut
  before its reply, or lost. A held line whose own new words join them
  owns its writes afresh. The owner is claimed only by a write that is
  sent: one `run_tool` refuses before sending (a line held only by a
  face's gap, or scoped tools with no scope) claims nothing, so a later
  answer to the same words may still write. A held forget their yes runs
  claims it too (Reviewer-two and reviewer-three on #3614). A memory call
  on a line held only by a gap is refused before either runner, the
  requested-audio one included (Reviewer-two, 03:38). Test: `an
  empty held line does not repeat a carried memory write` (a remember, a
  forget their words asked for, a first remember refused on a gap, with
  and without requested audio) and `a held forget their yes runs owns the
  yes words writes`. **Stopped words never come back**
  (a reviewer's P2 on the join, 22 Oct: "Lamp, play some jazz", a hand
  stop, then "what time is it?" was asked as one line): a request ended
  with the authority holding no owner (a hand, head or spoken stop, the
  mute, a gap, its turn over) is stopped, not cut by a newer line
  (`Engine::stop_through`), and its words, with any cut words not yet
  taken, are let go: `request N: stopped before its answer: its words are
  let go, not kept for the next line`. So are they at the first line after
  a stop (`after_stop`), and when the line that cut them says stop or
  "never mind" ("never mind" anywhere, or a stop word or pair of the stop
  words' list in three words or fewer): `request N's words, cut short, are
  let go: WHY`. Held or let out, those words are then neither answered in
  its place nor joined to it.
  - **The same person going on** (`LAMP_JOIN_CUT_WORDS=on`; with
    `--attention`; the first builder on Queue #2602, 21 Oct 17:22). Let
    out, the new line is asked with the words it cut short before its own,
    as one line, when one person said both: `request M goes on from
    request N's words, cut short D ms before it began: WHY; both are asked
    as one line (LAMP_JOIN_CUT_WORDS)`. Only when it began within 3 s
    (`JOIN_WITHIN`, longer than the sound's 1.5 s since a join needs one
    person's sign too: on lamp-4ace on 21 Oct a 1.2 s pause began the
    second half 1635 ms after the first's end; 2.5 s until 22 Oct, below)
    of that line's end, in the
    same session, neither that line's sound nor its words began it
    already, and the words were that line's own: words answered in a held
    line's place are never joined with the line after it. A held new line
    joins too: the cut words are answered in its place, as before, with its
    own words after them. Otherwise the journal says why: `request M: not joined with
    request N's words, cut short by it: WHY (LAMP_JOIN_CUT_WORDS)`, with
    the gap, the cosine, which line has no print, or no one face seen.
    Not joined and not told apart (never two voices by their prints or
    two faces seen speaking them), with `LAMP_MAKE_NO_ASKS=on`, the new
    line is told the cut words beside its own in its first chat round,
    with any the cut line was told in turn (a line split in three), and
    the model judges whether they are one ask, whatever it calls first
    (#7976; the skills doc's "A split make is still one make"). No extra
    model round, but a chat begun early on its early words is dropped
    (`Prepared::misfit`: a note goes beside the words), and its keep is
    the room's. One person
    is the two lines' prints at 0.70 or over (`same_voice::SAME_FROM`, over
    every pair of two voices on 18 Oct's labelled set), when the same-voice
    check runs for another rule, or, with `LAMP_JOIN_SAME_VOICE=on`, from
    the linked services' prints (the product's `LAMP_SAME_VOICE_FOR=services`),
    or prints of its own where those are not made (the private room, no
    services), every heard line then printed, in RAM only (#8003: on lamp-9adf on 19 Nov one
    person's 21 s request said in the dark was heard as five lines and only
    the last was asked); or else one face, the same passing id,
    seen speaking each line and no other face speaking either. **The eyes
    come first:** more than one face seen speaking either line, or each
    line's face another, is two people, whatever the voices say (the
    review of #2620: 0.70 is 0.01 over the office set's highest two-person
    pair, and a family's voices may be closer). Prints under 0.30 are two
    people whatever the eyes saw, and a print still to come is waited for
    up to 300 ms (`JOIN_WAIT`). **Between the bars with no face in view**
    (#8555, the first builder's call on 25 Nov), a line let out joins the
    piece it cut short when that piece called the lamp (its name heard, a
    tap or words calling it, or `LAMP_SAID_TO_ME` letting it through as
    said to the lamp; a stand-in such as "Hey Man," that `LAMP_NAME_NEAR`
    ruled not the name does not count) and no other voice or two faces were seen speaking
    in the conversation, in any room: `... cut short D ms before it began:
    the first piece called the lamp, cosine 0.49, no face in view; ...`
    (`Heeding::called_in_the_band`, as `Joined::NoSecond`). Someone who has
    just called the lamp and keeps talking is the likeliest speaker of the
    next words; kit-8022 r12 on lamp-52e6 lost the first 12 words of a
    19-word ask at 0.49 with no face. A face in view at either piece leaves
    it to the eyes, and an unaddressed first piece in the band still does
    not join. A camera
    closed or a mute forgets the lines' faces, as it does the caller's. Why: on lamp-4ace on 21 Oct cut-short words were let go 31
    times, most in two-person scenes, where answering the second person
    alone is right; Eighth's long request with a pause lost its first half
    the same way. Risk: two people with one face in view, one silent, and
    a speaking read that takes one for the other, are joined. Found on
    lamp-4ace on 21 Oct at 18:36: the lamp's wait sound, played 1.5 s
    after a line with no chat begun, fell into the person's pause, so the
    second half began over the lamp's sound and was never printed; the
    eyes are then the join's only sign.
  - **A chain of pieces** (the same switch; the first builder's clean
    round on lamp-4ace, 22 Oct: requests broke into 3 or 4 pieces at
    natural pauses, "Lamp. / I've been feeling a bit tired lately. / Like,
    every afternoon, / Why could that be?", and the join reached only the
    piece cut last, so the tail was answered alone, "Why could what be?").
    A line let out is asked with **all** the words cut short before it in
    the conversation, oldest first: each piece begun within `JOIN_WITHIN`
    of the one before's end, none of their answers heard, every link
    judged one person's as above, and a stop still drops them all. The
    words kept with a line in flight are its chain (`Carried::parts`), so
    each join carries the ones before. A piece cut short before its words
    came back, its sound carried into the next (`CARRY_AFTER_END`), passes
    the link on: that next line goes on from the piece before it
    (`KeptSound::link`). A piece cut after its words came back but before
    it was asked (a Policy wait, a print's wait) goes on in the chain too,
    only in a room that isn't busy (reviewer-three, 23 Oct: there such a
    piece is as likely talk to someone else),
    its link judged at the next line's verdict (`Engine::chain_heard`,
    `request N: cut short after its words came back, before it was asked;
    they wait for request M's verdict, a chain of K lines`); a held line's
    never, nor one that says stop or "never mind", which lets the chain
    before it go in any room, busy or not (reviewer-three's P2, 23 Oct:
    else a held line after it answered the stopped request again). Every
    older piece is judged against the line joining it
    too, not only its neighbour, each pair once and all within the join's
    one wait for a print (`JOIN_WAIT`). While no pair says two people, the
    whole chain is asked. Once one does (a link no verdict judged, or a
    face or a voice two pieces apart: a reviewer's P2 and reviewer-three's,
    22 Oct: X seen saying the first piece, nobody the short middle one, Y
    the last, passed link by link), only the pieces one face seen speaking
    both or one voice shows to be the joining line's speaker's are kept,
    never one that passed only on no sign of a second person (`the chain
    cut short has two people in it, requests A and B: WHY; of its pieces
    only those one face or voice shows the same speaker said are kept, K
    let go`). A held line answering a chain in its place judges its pieces
    against the newest by the voices or one face only, the chain in flight
    through that wait. At most 60 words
    (`CHAIN_MOST_WORDS`) and 20 s from its oldest piece's start
    (`CHAIN_MOST_FOR`): past either the oldest pieces are let go. The join's line gives the count: `K lines are asked as one`, with
    `its N oldest pieces let go past 60 words or 20 s` when cut. The rule
    keeps each line's faces and room for the last 8 lines (`SPOKE_KEPT`),
    so a 4-piece chain and the line after are judged link by link.
    With `LAMP_SECOND_NAME_CARRIES` a line said by the lamp's name goes on
    only from the name, never from a line before it, often the end of
    other talk (reviewer-three's P2, 23 Oct: "yeah, I'll send it after
    lunch", "Lamp.", "what's on my calendar?" is asked "Lamp. what's on my
    calendar?"); the pieces after it chain on it ("Lamp. / I've been tired
    lately. / Like, every afternoon, / why?" is one named line). The name
    waiting for its line is carried by its own rule, never chained, and a
    refused name's words are never joined.
  - **No sign of a second person** (the same switch; the owner's test on
    lamp-4ace on 22 Oct, 19:04-19:08). lamp-4ace runs no same-voice model
    and its eyes saw nobody speaking, so nothing joined, and 5 of 28 lines
    went the same way: a pause mid-request, or a follow-up before the
    answer, and only the second half was answered. So, after the
    two-person rules, the voices and one face above, a line **let out** is
    joined when nothing shows a second person (`Joined::NoSecond`): the
    eyes' newest look as each line was judged holds at most one face
    (`bus_out::faces_in_view`); no other voice was heard and no two faces
    were seen speaking in the conversation (#829's other voice, a print
    under 0.30, or a line two faces were seen speaking, kept until a line
    is judged with no conversation going on); and the two lines' faces
    are not another's. With no face in view, or no eyes at all (the
    camera closed, the eyes not running), the room is the one sign left,
    so it joins only when both lines were judged in a **quiet** room: most
    two-person scenes are busy rooms, and in a quiet one the person still
    talking is most likely the one going on. An unknown room does not
    count as quiet (a reviewer's P2, 22 Oct): it is the room after a
    start, with its facts off, and the first minute of any two-person
    scene, since busy needs three unanswered lines in a minute. Its why is counts only: `no
    sign of a second person: 1 face in view at request N's end, 1 face in
    view at request M's, no other voice heard and no two faces seen
    speaking in the conversation`; refused, the faces in view, `another
    voice or two faces speaking in the conversation (request K)`, `…, in a
    busy room`, `…, in a room not known to be quiet`, or `nothing kept of
    the room at request N` (a privacy
    change since, which forgets how the room was too). A **held** line is
    not joined on it: it was held as perhaps not said to the lamp, and the
    cut words are answered in its place alone, as before; only the voices
    or one face join its words. The gap the engine measures (the cut
    line's End to the new line's Start) includes the coordinator's hold of
    a sound said while an answer is awaited (`LAMP_WAIT_KEEPS_ANSWER`, up
    to 1 s after its trigger), so it is about the person's pause less the
    silence that ended the line (0.6 s by default), plus that hold. The owner's lost
    lines, from the journal's times (it has no clock, so each is a bound):
    24 to 25 began 1.45-2.45 s after the first's end, 37 to 38
    1.59-2.13 s, 42 to 43 1.66-1.96 s; 35 to 36 at least 2.14 s, near
    2.6 s by the wait sound it began over (1.79 s after 35's end, cut
    0.81 s into it), just past the 2.5 s `JOIN_WITHIN` was, so it is 3 s
    now. Risk: a second person off camera, in a quiet room or beside one
    face in view, saying a line let out within 3 s, is joined to the first
    person's words.
  - **A joined line's answer is not history** (the same switch; the first
    builder on Queue #2602, 23 Oct 02:43). On lamp-4ace "Hey Lamp, what
    time is it in London right now?" got the text "Twenty past eight in…",
    which was never played, and "And in Saigon?" was joined to it. The
    worker keeps an answer's words in the thread as they are sent, before
    their sound, so the unplayed text went into the next chat's history as
    the lamp's words. The model took London as answered and said only
    Saigon's time. A line is joined only while none of its answer was
    heard: its words stop being carried as its answer's first sound is
    handed on, before that send's wait, so a newer line's cut can't carry
    words whose first sound already went (El's and Fourteen's P3 on
    #3129). So each line joined into a later one is taken out of the
    thread (`Engine::unsaying_joined`, `thread::unsay`): its question and
    answer leave the history, and its question leads the joined line's
    words in the thread. This happens only once the joined line is asked,
    checked under the lock a newer line's cut takes the words with
    (`asked_unsaying`): a join whose chain a newer line took in its print
    wait unsays nothing, so when that line isn't joined the cut exchange
    stays and the person's question isn't lost (El's P2 on #3129). A piece
    let go past the chain's 60 words or 20 s isn't asked, so it keeps its
    exchange. The model is asked both questions once, with no partial
    answer. The journal says `request M: K lines joined into it had none
    of their answers played; those answers are not kept as the lamp's
    words`. Words cut short and answered in a held line's place, not
    joined (#1712's carry), had none of their answer heard either, so
    their requests leave the thread the same way (`unsay_carried`; the
    held line's that last answered them too, when carried through one):
    the model is asked them again with no partial answer as the lamp's
    (reviewer-three's P3 on #3129). The journal says `request M: the words
    answered in its place had none of their answers played; those answers
    are not kept as the lamp's words`. #1712's carry has no switch of its
    own, so this unsaying stays behind `LAMP_JOIN_CUT_WORDS` with the
    join's. An answer that began playing is never joined or carried, and
    the thread keeps it as before. Without the switch nothing changes, and
    a cut line neither joined nor carried keeps its exchange: with
    `LAMP_SAID_AS_HEARD` its part is "—", so the person's words are not
    lost.
- **An ask left on its holding line is not told to later turns**
  (`LAMP_LATE_ANSWER_LET_GO=on`; exactly `on`, off unless set, in no
  product unit). A turn that said words ("Let me search that.") and then
  called a function, and ended before saying any words after that
  function's round (cut by a newer line, stopped or retired), is left on
  its holding line. Its search was already let go (`Engine::begin` drops
  the turn, so no result of it is ever spoken), but its exchange stayed in
  the thread answered only by the holding line, and the next turn's model,
  given "Person: How many dong is one US dollar? / You: Let me search
  that." in the system message's thread text and as history messages,
  kept the promise inside its own turn: on lamp-9adf on 17 Nov at 18:18
  the dong ask was answered about 25 s later inside the next ask's make
  turn. An agent hand-over carries nothing from the thread
  (`make_skill_agent`), so it is the history alone. With the switch on,
  the turn is marked as its round's calls start after words were said,
  the mark cleared by any later words of the turn or its end; a turn ended
  while marked (`Engine::begin`, `retire_through`, `stop_through`) has its
  exchange marked in the thread (`thread::left_on_holding_line`; one not
  yet opened is marked as it opens). Such an exchange is left out of every
  later turn's history messages (`Thread::recent_picks_for`,
  `recent_picks_with_room_lines`), the thread's text
  (`recall_for_leaving_out`), the running summary (`summary_due`,
  `summary_rest`) and the thread file. The person's line is still
  journalled to memory, and the conversation goes on as before; a person
  who still wants the answer asks again. The journal says `request N: ended
  on its holding line, its function round unanswered; left out of later
  turns' history (LAMP_LATE_ANSWER_LET_GO)`, with no words. An ask whose
  answer was said after its function's round keeps its exchange whole.
  Off, nothing is marked and every turn's history is as before, byte for
  byte. A cut ask joined into the next line (`LAMP_JOIN_CUT_WORDS`) is
  another case: the join takes its exchange out of the thread. Tests:
  `an_ask_left_on_its_holding_line_is_not_given_to_the_next_turn_as_unanswered`,
  `with_the_switch_off_an_ask_left_on_its_holding_line_is_still_given_to_the_next_turn`,
  `an_ask_answered_after_its_search_is_still_given_to_the_next_turn`, and
  the thread's `an_exchange_left_on_its_holding_line_is_told_to_no_later_turn`.
- **What the lamp said is kept as what was heard** (`LAMP_SAID_AS_HEARD=on`,
  off unless set, on in the product unit since #4547; #1712, the first builder's yes on #1722, 20 Oct 09:38).
  - **The fault it fixes:** this route sends each piece of an answer, its
    words and then its sound, as fast as speech is made, and a reply holds
    up to 30 s of audio. The worker keeps each piece's words as the lamp's
    as they're sent. So a line said over the lamp 5 s into a 15 s story was
    asked with the whole story as the lamp's words. "Go on" then skipped
    what was never heard, and the cut-in note's "you stopped there" meant
    the story's end.
  - **The coordinator** counts each reply's samples handed to the speaker
    (`Reply::handed`). It puts them on the Start of the line that cuts the
    reply, or of the first line after a Stop that cut one on its session:
    `heard_of_cut`, the cut request and its samples played. It's left off
    the wire otherwise, and the session record's `input_admitted` says it.
  - **The route** keeps each piece's words and samples as sent
    (`said_as_heard::Piece`). A wait sound and the announcement count their
    time with no words. So does a call written as words mid-answer, which
    the thread leaves out (`CallsLeftOut`, on the same text), so a cut never
    tells it back as the lamp's words (the reviewer's P3 on #2145).
  - **At that Start,** before the line is asked, the cut request's words in
    the thread become what was heard (`said_as_heard::heard`,
    `Thread::heard_only`):
    - each piece played whole;
    - then the played share of the words of the piece playing at the cut,
      rounded down, with "—" after them;
    - and nothing after.
  - **Nothing more of that answer is kept.**
    - **A cut before any word** keeps the exchange, with the lamp's part a
      dash. The next line is still asked with the person's own question,
      and memory is handed it too (the reviewer's P2 on #2145: "What's the
      capital of Peru?", then "and how many people live there?" before the
      answer sounded, had lost the question). A thread read back from its
      file knows such an exchange by its dash.
    - Its end is the heard end, so a question it never played isn't taken
      as asked (`lamp_asked`).
  - **The journal says** `request N: H of its answer's W words were played,
    M ms of it, before it was cut; request K is asked with only those as
    the lamp's`.
  - **The lamp's memory takes the answer as heard.**
    - The route sends a long story in seconds, and the lamp plays it for
      many more. So the worker no longer hands an answer to memory at its
      turn's end (`HeldHandOn`, with the worker's `--said-as-heard`).
    - It holds the answer until the next line or a written request begins,
      after that line's trim, or until 30 s have passed (`HAND_ON_WITHIN`,
      the most a reply can hold, and before memory's 45 s idle end), or the
      worker stops.
    - An answer held is handed on when a newer turn ends.
    - Memory's journal gets the same exchange as before, up to 30 s later,
      and as heard.
    - **Memory's side** (Twelve's conditions, 10:40 on #1722): at the
      turn's end the worker calls `remember::hold`, which keeps what that
      moment knew, the provider context's sources and rules, when it ended,
      and the forgets before it. The exchange is sent with those and the
      words as heard, so it links none of the next turn's recall ids and
      counts toward memory's idle end from when it ended.
    - **A forget reaches it:** each `forget` and `forget_everything` sent
      to the store is counted first, and the writer never writes an
      exchange made before one (`HandOns`), so "forget that" said as the
      line that cuts an answer reaches that answer, held or queued. The
      forget waits up to 300 ms (`FORGET_SETTLE`) for an exchange the writer
      has in hand. A forget that was done has its answer said but kept out
      of the thread the next turn is given, since it may name what went
      ([memory.md](memory.md), "A forget's answer stays out of the thread").
    - **The active turn forgets its copied context too.** Once an admitted
      `forget`, `forget_everything` or `forget_my_face` call returns, including
      an uncertain failure, the next round starts with the configured character and
      language, the current text-only question, and content-free names and
      outcomes of calls already run. It carries no earlier exchanges,
      memory notes, injected personal names, tool arguments or results,
      reasoning, per-turn notes, or picture. A confirmed held forget before
      round 1 uses the same boundary. Admission advances the shared context
      epoch and clears all retained earlier tool rounds, before awaiting
      either the held or ordinary forget call, alongside the pending
      rename. This clears the installed rounds and prevents stale copied
      rounds from being installed later. Cutting or dropping the turn
      during that await cannot leave those rounds for the next turn.
      Earlier `SentWrite` records retain request, attempt, timing and
      outcome accounting, but the epoch immediately invalidates publication
      of their display calls and results. Bounded raw receipt payloads may
      remain in memory until registration, completion or recovery scrubs
      them, or eviction drops them; immediate RAM zeroization is not promised.
      Handles cloned before the await, late registration or completion,
      and `services::send_state` fallback cannot restore raw call IDs,
      arguments or results. Final reconstruction and publication share
      admission's synchronization boundary. No new I/O or task is added,
      and receipt waits remain outside the publication lock. Recovery can
      hold that lock while taking a receipt-content lock, so admission is
      not guaranteed to be independent of contention. Ordinary batches preserve their
      producer context epoch when publishing finished rounds and registering
      send receipts, including the requested-audio runner path. An old
      batch that starts a send or finishes its round after admission cannot
      regain permission to display its old content. A late genuine success may
      update the fixed sent status; `Asked` and unknown outcomes remain
      uncertain, and confirmed refusals remain refusals. Duplicate-send
      guards survive without asking the model to reconstruct forgotten
      details. The after-return reset still rebuilds the current
      turn's local messages with fixed outcomes. Calls held or refused
      before admission do not clear the context. Custom character-file
      text remains configuration. This adds no deletion call, provider or
      audio cancellation, or switch, and makes no device-verification claim.
      Calls left in that model batch are not run: their arguments came from
      the old context. The next round may plan the remaining work afresh,
      and is told not to repeat calls already run. Partial deletion and
      uncertain outcomes are not described as complete. Setup-name, place
      and reminder deletion results retain only fixed success, kept or
      uncertain states. The same sanitizer carries `room_memory_result`,
      `sound_consent_result` and `face_expression_consent_result` only as
      `cleared`, `kept` or `uncertain` (the two consents also as
      `kept as a no`, a kept no a forget leaves with
      `LAMP_NOTICING_BY_DEFAULT` on, #7767, which is no incomplete step);
      any other value becomes `uncertain`,
      with no raw payload copied. An absent field stays unreported and is
      never assumed successful.
      For room cleanup, the producer reports `cleared` only for a
      `forget_said` reply with `ok: true` and a nonnegative integer
      `removed` count, including zero; `ok: false` with `unknown_op` means
      `kept`, and other replies or a lost reply mean `uncertain`. Each
      consent-file removal reports `cleared` on success or `NotFound`,
      otherwise `uncertain`. A non-cleared room or consent outcome sets
      `everything: false`, and later successful steps cannot restore true.
      The sanitizer also downgrades an `everything=true` claim for any
      failed or uncertain step, including reminder cancellation failures
      whose producer leaves it true. These result fields add no calls,
      retries or deadlines and do not change the deletion's privacy scope.
      The reset also clears the prior acting answer’s silence-marker state,
      so the fresh round does not inherit its unspoken-reply protocol.
      Earlier memory-keep evidence and its claim-correction allowance reset
      too: a fresh offer to remember stays audible, and an unsupported new
      keep claim is checked again. Completed non-memory calls retain their
      existing confirmation allowance.
      The reset itself adds no memory-service read. Dropped work may need
      fresh planning within the existing round limit; normal context is
      composed again on the next turn. After `forget_my_face`, the sanitized
      receipt reports `face_forgotten` independently from
      `primary_memory_result` (`forgotten` or `uncertain`). An absent memory
      receipt stays unreported. `old_face_records_kept_apart` preserves the
      fixed old-record warning; an unknown note becomes
      `face_cleanup_uncertain`. The three fixed cleanup states survive, but
      this inner path never introduces `everything: true` because it does
      not perform the outer setup-name, place, voice-print, journal or
      reminder cleanup ([memory.md](memory.md)). A memory forget refused
      to ask which (`ask_which`) keeps that fixed flag as
      `asked_which=true`, never its note, and the fresh chat tells the
      model to ask which and not call forget again in this turn (C134,
      `after_forget::tests::a_forget_that_asked_which_stays_asked_past_the_reset`).
      A plain "Yes." to that which-question, with `forget {}`, names
      nothing and is marked bare, so the lamp asks which again and never
      takes their newest keep (`forget_last`), nor, with a `source_id`,
      the model's own pick by id; a held forget run on that
      yes goes through the same guard (the Reviewer-lead's P2 on #6575,
      [memory.md](memory.md)).
      The same-turn reset also
      discards a pending rename note already composed before the face call.
      Tests are in `second_provider/tests/after_forget.rs`
      and `held_forget.rs`, with the prior acting-answer case in
      `short_done.rs`; a lamp replay is still needed. This boundary
      clears model context, not speech already queued: a pre-forget piece,
      including one carried after a TTS `UNSAID`, can still be spoken.
    - **A stop:** the held answers go first, then the writer has up to
      150 ms to write them, then the open session closes
      (`remember::close_at_exit`).
  - **Not covered:**
    - a Stop with no line after it within 30 s: the Stop's count reaches
      the route only on the next Start, so that answer goes to memory whole;
    - a crash while an answer is held: that one exchange is lost from
      memory's journal, though the thread's file keeps it;
    - a Stop followed by a written request rather than a spoken line: a
      written request has no Start, so that answer stays as sent;
    - the Stop's path through the session loop: its record of the cut is
      tested as a function (`stop_cut_of`), and end to end only on a lamp
      (a Stop over a story, then "go on").

    The share of a cut piece assumes its words are spread evenly over its
    sound.
  - **The Live route** is told nothing new: Gemini's server keeps what it
    made, so its history can't be put right this way.
- **The name in the room's sound needs a second sign**
  (`LAMP_NAME_SECOND_SIGN=on`, the first builder at 21:03 on #1722).
  On lamp-4ace on 2026-10-20 at 18:16, 18:17 and 18:20 a `lamp-name`
  hearing of 0.9 (office talk is heard as the name up to 0.997) let a line
  out as "its name was heard in the room's sound", and the lines after it
  out as the conversation going on. With the switch,
  `attention::Attention::weigh_the_name`, called in `Heeding::judge` once a
  line's signs are in, drops the hearing for that line unless a second sign
  is there: the eyes' newest fresh look has a face turned to the lamp (read
  whatever the rule's form), the line was said close to the lamp or to it
  from close, or its words call it, or the hearing began at the line's
  start: no later than `attention::NAME_AT_THE_START_US` (1.3 s) into the
  line's sound, which opens with the voice's pre-roll (0.3 s,
  `activity::PRE_ROLL_BLOCKS`, each block dated when it was read), or up
  to `NAME_BEFORE_US` before it. A hearing is dated from when it began,
  the time `lamp-name` said it less its `ago_ms`, never from when it was
  said (up to 0.8 s later, `said.rs`'s `LONGEST`); but `lamp-name`'s
  began is when its score reached the bar, as the name ends and a little
  after. The first builder at 09:12 on #1722 (b0802): "Hey Lamp, good
  morning!", played at 08:06:33.988, was heard from about 08:06:35.05,
  about 1.06 s on, and was dropped at 0.7 s. A passing mention's hearing
  begins a few words in ("Yes, the lamp looked at me…", about 1.55 s;
  #829 scene 2's three). The journal's drop line says where the hearing
  began ("began N ms into the line"), which is what the bound is set
  from. A hearing weighed and not dropped says it too (#4226): "lamp-name's
  hearing began N ms into the line (the newest M ms)", N the first that
  counts for the line, so both sides of the bound are read; a hearing
  up to `NAME_BEFORE_US` before the line reads as a negative N. On
  lamp-c0a4 on 29 Oct, "Lamp, I want to cook something new this weekend."
  played 1.5 s after desk talk was dropped 5 times in 20: four at 1686 to
  1822 ms and once at 5554 ms, on 8327 and 8389 alike; the 5554 ms one
  was a line dated from sound carried into it, now dated from its own
  start (the carried sound above). With soft starts on (`LAMP_SOFT_START`)
  a line's sound opens up to 0.3 s before its usual start, so every hearing
  reads that much later into it: on a lamp 939 to 1023 ms with them, 654 to
  723 ms without (#4226). With `LAMP_NAME_START_USUAL=on` (off unless set;
  on in the product since 4 Nov: #5234's 3+3 on lamp-c0a4 held no c11 for a
  late name in 6 rounds, c11 answered 3/3 on and 2/3 off) the name at the
  line's start is dated from the usual start: the coordinator's `Start`
  says the lead it kept (`soft_lead_us`, from the line's first block to
  the block `PRE_ROLL_BLOCKS` back from the trigger,
  at most `SOFT_START_LEAD_BLOCKS` blocks, and 0 for a yield's start or one
  as the lamp's sound ends), and the rule adds it to the line's start for
  `NAME_AT_THE_START_US` alone (`Attention::start_of`), and for the
  hearing kept at the line before's start (`LAMP_NAME_STAYS_IN_ITS_LINE`).
  A line dated from sound or a name's line carried into it gets no lead;
  a line going on keeps its first part's usual start. Every other window
  (`NAME_BEFORE_US`, the own echo, said to a face, near hearings) keeps the
  line's own start. The journal then says "began N ms into the line (L ms
  of soft lead)", so a lamp run reads both. The first builder at 03:54 on #1722:
  lamp-4ace's played tests b0333 and b0413 each lost their first four day
  lines, "Hey Lamp, good morning!" heard at 1.000 (`began_ms_ago=480`) with
  its words written "Mainland. Good morning.". The 18:20 shape's words were
  not read: its test takes its hearing mid-line; heard at a line's start
  (another device's wake word heard as the lamp's name) it would count, and
  so would a line opening with "Lamp" said to someone else ("Lamp's broken
  again") and a name heard in the last 1.5 s of the line before
  (`NAME_BEFORE_US`). A line cut and continued keeps the first part's start:
  a hearing mid-way through it stays mid-line. At any score, `attention::SURE_SCORE`
  too: a sure hearing alone is the same lone sign. Dropped, the line is
  judged as one with no name: no `NAMED`, no `NAMED_PLAINLY`, no call, so no
  conversation goes on from it, the Policy's gate is not told the name, and
  neither is the model: the name note (`LAMP_NAME_NOTE`) is weighed after
  the judging (`Heeding::heed_signs`) and a dropped name earns none; the
  journal says `its name, heard only in the room's sound, counts for
  nothing alone`. The face is anyone's (`someone_turned_to_lamp`), not the
  speaker's: someone at the desk facing the lamp while talk across the room
  is heard as the name counts as the second sign, as the rule's `TURNED`
  does today; the lamp run includes someone facing the lamp and not
  speaking. Not yet: the Live route and a bare call.
  - **A line said to a person is no call by its start**
    (`LAMP_NAME_SAID_TO_A_PERSON=on`, off unless set, #3945). On c0a4
    "Ma'am, could you pass me the salt please?", said to a person, was
    heard at 0.95 to 0.99 at the line's start and answered, the start
    being its own second sign. With the switch, `weigh_the_name` does not
    count the start when the line's first word, set off
    (`first_word_set_off`), is on `attention::SAID_TO_A_PERSON` (ma'am,
    madam, sir, mum, dad, honey, sweetie, babe, dude, bro, buddy, guys;
    lower case, apostrophe kept, a curly one as straight), and, for that
    start only, counts a conversation with the lamp going on
    (`Signs::going_on`) as a second sign, never for other lines; a face turned to the lamp, closeness and its words calling it
    count as before. With `LAMP_NAME_SURE_OVER_A_PERSON_WORD=on` (the
    product owner's first rule of 25 Nov 2026: a clear "Hey Lamp" counts) a
    hearing at `attention::SURE_SCORE` or more that began at the start
    stays its second sign past such a word: on lamp-74ff that night "Hey
    Lamp, good morning!" came back "Hey, ma'am. Good morning." three times
    in about 200 played calls, and each lost the conversation after it.
    #3945's line, at 0.996, stays held. The journal says `is said to a person ("ma'am"), and
    nothing else shows it was called: not counted
    (LAMP_NAME_SAID_TO_A_PERSON)`, counts and the list's word only. Never
    on the list: the lamp's name, "lamb", `STAND_INS`, `STAND_ALONE_INS`,
    `HEARD_FOR_THE_NAME`, `NAMES_OF_ITS_SHAPE`, a word that isn't
    alphabetic. Known costs: "man" and "mom" stay stand-ins (the text
    calls them before the hearing matters; with `LAMP_MOM_NOT_THE_NAME=on`,
    on in the product since 26 Nov 2026, "mom" no longer is: none of 196
    played calls came back as it on lamp-74ff that night, and "Mom, can I
    have a snack?" was answered by it), and a "Lamp, …" written
    "Ma'am, …" (#3923) needs a face, a conversation or closeness. Lamp
    check on c0a4 (28 Oct): a person's "Ma'am, …" heard as the name at
    1.00 was held, two "Lamp, …" calls were answered
    ([attention.md](attention.md)). A line cut short is read too
    (request 13 on a lamp run): when the line after it, not joined with
    it, keeps its start hearing, that start is held on the cut line's
    first word as well. In a cut line of two words or fewer the word may be
    bare ("Ma'am could"), for the line after it only; the cut line itself
    and a whole line still need the comma. With `LAMP_NAME_SECOND_SIGN=on`, with
    or without this switch, a hearing that
    does count says which second sign let it (#3945: on 28 Oct a "Ma'am,
    …" line from the Mac was answered for its name and the journal could
    not say why): `its name, heard in the room's sound, counts by: <signs>
    (LAMP_NAME_SECOND_SIGN)`, each of "a face turned to the lamp", "the
    name said close to it", "said to the lamp from close to it", "its
    words calling it", "a conversation going on" and "its hearing at the
    line's start" that held (`Attention::second_signs`), never the words.
  - **A short line without the name is not answered on its sound**
    (#7891, the first builder at 11:16). On lamp-74ff on 19 Nov, in a
    meeting, "Yeah." (heard as the name at 0.939, "the name said close to
    it") and "Okay." (0.973, "its hearing at the line's start") were
    answered, where real "Hey Lamp" calls score 0.90 to 1.00, so no bar
    parts them. With `LAMP_NAME_SECOND_SIGN=on`, out of a conversation
    (`Signs::going_on`), a line of one or two words, not a question (no
    `?`), none of its words the lamp's name or one written for it
    (`attention::written_for_the_name`: "lamp", "lamb", `STAND_INS`,
    `STAND_ALONE_INS`), and words the rule does not read as a call
    (`attention::called`, `called_by_name`, the owner's language's forms
    too), while the lamp's own question is not open (a bare "Yes." to it
    answers the lamp), counts the hearing for nothing, whatever its second
    sign (`attention::short_line_without_the_name`); the journal says `its
    name, heard only in the room's sound (began N ms into the line),
    counts for nothing on a line of one or two words, not a question, with
    no word written for the name and no conversation going on; the model
    is not told it was heard (LAMP_NAME_SECOND_SIGN, #7891)`. "Lamp?",
    "Hey Lamp.", "Hey, Lynn.", "Lamp, put it back.", "Okay?", a longer
    line and a line in a conversation's window are weighed as before.
  - **A second sign belongs to its hearing** (`LAMP_NAME_SIGN_TIED=on`,
    on in the product's lamp-voice.service, #8092). On lamp-74ff on 20 Nov (build 14967), in a
    meeting, request 4, a 21 s line of one word with 0 looks, out of the
    window, was ruled `not the name (LAMP_NAME_NEAR)` (lamp-name near at
    0.86 by its start, its first word, set off, not like the name), and the
    same line then counted its hearing, begun 15194 ms in, by `the name
    said close to it`: the room microphone's rise read anywhere in the
    line. Request 5 did the same at its start, and the lamp's answers
    opened a conversation that carried about 10 lines of meeting talk.
    With the switch and `LAMP_NAME_SECOND_SIGN=on`: a line whose first word
    `LAMP_NAME_NEAR` ruled not the name (a near hearing of 0.5 or more by
    its start on a word it did not take: one that doesn't sound like the
    name, or of the name's shape with no face turned) counts the hearing
    for nothing, whatever its second sign, unless its words call the lamp
    by its literal name (`attention::called_by_real_name`); the engine
    tells the rule before the line is judged
    (`Engine::telling_near_not_the_name`). The journal says `its name,
    heard only in the room's sound (began N ms into the line), counts for
    nothing: LAMP_NAME_NEAR ruled the line not the name, and that verdict
    wins over every second sign; the model is not told it was heard
    (LAMP_NAME_SIGN_TIED, #8092)`. And "the name said close to it" counts
    only when the rise came while a hearing of `attention::NEAR_SCORE`
    (0.95) or more that counts for the line was said, from 1.5 s before
    the hearing began to 0.3 s after (`worker::near_at_a_hearing`). The
    line is then judged as one with no name. A word taken as the name, the
    name in its words, and a line with no near hearing are as before. A
    greeting set off as the first word ("Hello? …",
    `attention::is_greeting`) is no word in the name's place: nothing is
    ruled, and the hearing is weighed by its signs (the P0 of 25 Nov:
    lamp-74ff's speech to text wrote "Hey Lamp" so, lamp-name near at
    1.00, and in a busy room the ruling held the call).
    **A sure hearing at the start** (the first builder's rulings at 14:29
    and 14:47 on #8092: "a pet answers a clear call even when it couldn't
    spell the word"): the engine tells the rule the near score with the
    ruling, and a near hearing of `attention::SURE_SCORE` (0.999) or more
    by the line's start (`LAMP_NAME_NEAR`'s own window, 1.3 s) outlives
    "not the name" when the room is not busy (the worker's verdict of the
    room, `Room::Busy`; an unknown room is not busy) or a face is turned to
    the lamp. The rule then weighs the hearing by its second signs as any
    other, and the journal says `LAMP_NAME_NEAR ruled the line not the
    name, but lamp-name heard it near by the line's start at the sure score
    or more, and the room is not busy or a face is turned to the lamp: its
    hearing is weighed by its second signs (LAMP_NAME_SIGN_TIED, #8092)`.
    On lamp-52e6 at 13:55, request 16, a real call in a quiet room with no
    look, near at 1.00 with its hearing 1250 ms in, had been ruled out and
    was answered only because a conversation was open: now it is a call.
    lamp-74ff's 10:55 request 5 has the same numbers in a busy meeting
    room with no look, so it stays held; a hearing under the sure score
    (request 4 at 0.86, a line at 0.998) stays held in any room. A one-word
    line with no face turned is still ruling 1's, below.
    **"Hey, Lynn. …" in a busy room** (`LAMP_NAME_GREETED_STAND_IN=on`, the
    product owner's first rule of 25 Nov 2026: a clear "Hey Lamp" counts,
    face or no face): a sure hearing outlives the ruling in a busy room too
    when the line opens with a greeting and then a word shaped like the
    lamp's name (`attention::GREETED_STAND_INS`: "lynn", "lyn", "lin",
    "len", "lan", "lam"), set off (`attention::greeted_stand_in`: "Hey,
    Lynn. What time is it?", "Hi, Lan, …"), the shape speech to text gives
    "Hey Lamp, …" (#1712). A stand-in with no greeting ("Lynn, pass me
    that"), one running on ("Hey lynn what's up"), another person's name
    ("Hey, Lance."), a word said to a person or a name of its own though
    written for the lamp's name elsewhere ("Hey, man.", "Hi, Mom.", "Hey,
    Helen!": the Reviewer-lead's and Twelve's P3s on #8672) and a hearing
    under the sure score stay ruled. A busy-office call under the sure score
    (the owner's 0.94 at 18:15) is not this switch's. On
    lamp-74ff on 25 Nov at 19:49, request 34, "Hey, Lynn. What is 24 times
    three?" at 1.00 was kept only because the room was quiet.
    The first builder's rulings at 12:45 on #8092 ("the bar is a pet's: it
    looks up when it's called, and lets the room's talk go by") add two more
    under the same switch. **One word:** a line of one word, `?` or not,
    with no face turned to the lamp, counts the room's hearing only when its
    word sounds like the name (`second_provider::sounds_like_the_name`, or
    one written for it, or words calling it): "Yeah?" and "Okay?" stay said
    to nobody, "Lamp?" and "Lump?" are weighed as before; the journal line
    above says so. **The window:** with `LAMP_SAID_TO_ME=on` and eyes, a
    line in the conversation's window with no look (no face turned to the
    lamp and the speaker's pose unread; `PoseUnread` counts as no look) is
    held, `held: no look in a conversation` (`said_to_me::Held::NoLook`).
    The one exception is an answer to the lamp's waiting question
    (`lamp_asked` and a fresh `question_waits`, never a stale one), let out
    once as `an answer to the lamp's waiting question, no look: it renews
    nothing` (`said_to_me::Said::AnswerNoLook`): its answer goes on the
    chain, so it keeps no conversation going and renews no call
    (`LAMP_BUSY_FOLLOW_UP_RENEWS`). After that the next line needs a look or
    the name, until a line with one is played. A line that cut in over the
    lamp's own answer shares that one use (#8205): on lamp-52e6's core row
    w3 (builds 15259 to 15338, 21 Nov), "Hey Lamp, …" said over the story
    the lamp was asked for by name, with its name not heard and nobody in
    view, was held `held: no look in a conversation` and got no answer,
    although it had cut the story (`request 2: 9 of its answer's 99 words
    were played, 3720 ms of it, before it was cut; request 3 is asked with
    only those`). A line begun over the lamp's answer as it was heard (its
    Start's `over_the_lamps_voice`, `said_to_me::Line::cut_in`) is admitted
    only by stopping that answer, so it is the person cutting the lamp
    short; with no look and the one use free it is let out as `a cut-in
    over the lamp's own answer, no look: it renews nothing`
    (`said_to_me::Said::CutInNoLook`) and chained as the answer above is. A
    line begun over only the lamp's wait sound is not one; the same words
    said with the lamp silent are held as before.
    In the window a hearing of the name under `attention::NEAR_SCORE`
    (0.95) is no name for this rule (#7891 heard it at 0.939 in meeting
    talk), so a no-look line carrying only that is held too and renews
    nothing (Fifth's P3 on #8093); a hearing of 0.95 or more, or words
    calling the lamp, still name it. Out of the window, and with the switch
    off, any hearing names the line as before.
  - **Under a sure hearing, a face or the name in the words**
    (`LAMP_NAME_FACE_OR_WORDS=on`, on in the product's lamp-voice.service,
    #8136, from #8114's shapes 5-7). On lamp-74ff on 20 Nov (build 15146,
    today's stable) two people talked Vietnamese with their backs to the
    lamp. At 17:26:23 a seven-word line, lamp-name at 0.921 by 210 ms into
    it, in a room the voice itself called busy with nobody turned to the
    lamp, counted by `its hearing at the line's start` alone and was
    answered (shape 5): the start is the same false hearing again. At
    17:32:11 a hearing of 0.904 the faint floor turned away, in a request
    speech to text gave no words, was owed the second look (`said to the
    lamp by name and got nothing`, `crate::second_look`): the lamp spoke
    unasked, and that opened the window the room's next lines were
    answered in (shapes 6 and 7). The first builder's two rules at 17:36 on
    #8114, under one switch:
    - **A hearing under `attention::NEAR_SCORE` (0.95)**, only in the
      room's sound, counts only with a face turned to the lamp or the
      line's words calling it (`attention::called`, or `called_by_name`
      with `LAMP_NAME_IN_PASSING=ignored`), busy room or not; its place at
      the line's start, closeness, said from close and a conversation going
      on count for nothing alone (`Attention::need_a_face_or_words`, in
      `weigh_the_name`). The journal says `its name, heard only in the
      room's sound under a sure hearing (began N ms into the line), counts
      for nothing: no face is turned to the lamp and its words don't call
      it; its start or closeness is not enough; the model is not told it
      was heard (LAMP_NAME_FACE_OR_WORDS, #8136)`. A hearing of 0.95 or
      more is weighed by its second signs as before. The bar was
      `attention::SURE_SCORE` (0.999) until the P0 of 25 Nov: plain
      "Hey Lamp, …" calls whose words came back without the name, with no
      face turned, were held at 0.980 to 0.997 on lamp-74ff (stable 16031)
      and at 0.997 on lamp-52e6. A hearing drained before the line began
      is weighed at its own score (`Attention::began_at_led`). Known cost:
      a real call heard under 0.95 whose words speech to text didn't
      write as the name, with no face turned, is not answered; a false
      hearing of 0.95 to 0.998 at a line's start, or with a tied rise,
      counts again.
    - **A hearing the faint floor turned away, in a request with no
      words**, owes no second look (`SecondLook::holding_a_faint_wordless_call`):
      the coordinator marks a hearing over speech blocks the floor turned
      away (`FaintNamed::turned_away`, the hearing `the faint floor turned
      the line away` names), and a request whose transcript had no word
      (`words_heard`) owes nothing for it. The journal says `request N: its
      name was heard (score S) where the faint floor turned the line away,
      and no words came: the lamp says nothing and opens no window
      (LAMP_NAME_FACE_OR_WORDS, #8136)`. A request with words, and a
      hearing the floor let by, are as before.
    - **A dropped hearing still told** (a regression from #8093, gate 1111
      on lamp-52e6, build 15164, request 19: "Hey Lamp, make the light
      blue." heard at 1.00 by the line's start, its first word written as
      one unlike the name, ruled `not the name (LAMP_NAME_NEAR)`, played as
      `the text shows it was called`, and the model, never told the name,
      called `not_for_me`): a hearing `weigh_the_name` drops is still told
      to the model (`Attention::name_note_kept`, then the name note as
      ever, `Heeding::note_the_name`) when the verdict's own text check
      calls the lamp (`called_in_text`); a sure hearing at the line's start
      with words that don't call the lamp is not told (that is #8119's,
      with its room and face rule). The journal says `its words call the
      lamp: the model is still told its name was heard
      (LAMP_NAME_FACE_OR_WORDS, #8136)`. It changes no verdict.
    Not in it: the wordless cut-in calling a room with two voices "a quiet
    room" (`LAMP_CUT_IN_WORDLESS_RESUMES`, shape 7's second half), and a
    short line standing in a conversation's window by a hearing under the
    sure score (`said_to_me`'s `named`).
  - **A call is "Hey Lamp" at the line's start, with `LAMP_NAME_HEY_ONLY=on`**
    (on in the product's lamp-voice.service; the product owner's ruling of
    26 Nov 2026: "remove 'Lamp'. must say 'Hey Lamp'. 'Lamp' alone creates so
    many issues."). Out of a conversation, a hearing of the name within
    `attention::HEY_AT_THE_START_US` (2.5 s) of a line's start, in a line
    whose first word, past one filler, is "hey", "hi" or "hello"
    (`opens_with_hey`), is the call whatever the rules above ruled of its
    word, when its words name the lamp ("Hey Lamp, …", "Hello, Lamp. …",
    `greets_the_lamp_by_name`) or a hearing within those 2.5 s is at
    `NEAR_SCORE` (0.95) or more (`start_score`, never a later hearing's:
    Reviewer-three's P2 on #8781, a 0.905 start and a 0.99 hearing 5 s in): speech to text writes "Hey Lamp" as "Hey man", "Hey, Lynn." or
    "Hello? …", but two people's "Hey man, what's up?" was heard at 0.905 on
    lamp-74ff (26 Nov, the Reviewer-lead's P3 1 on #8781), and plain calls
    written without the name at 0.980 to 0.997 (25 Nov). Unless the words
    say otherwise (`words_rule_out_hey`): a word
    written as a name and set off right after the greeting ("Hi, Mark. Did
    you move the lamp?", "Hey John, …"; never "I", "Hey, I need a timer."),
    or another person's name as the call word (#8114). With no greeting in
    its words the switch keeps no hearing: a start hearing ("Galam. What is
    the capital of France?", lamp-74ff 26 Nov) is left to the rules above,
    with every drop of theirs (#8136's 0.921 hearing in two people's talk,
    #3945's "Ma'am, …", #7891's short line, #8092's near ruling; the
    Reviewer-lead's P1 on #8781). The switch only adds drops: a hearing past
    the 2.5 s, a greeting whose words don't name the lamp heard under 0.95,
    a line opening with the name itself heard under 0.95 (a bare "Lamp, …":
    `lamp-name`, trained on "Hey Lamp", heard nothing of one on lamp-74ff on
    26 Nov), and "OK Lamp". At 0.95 or more by its start, a line opening with
    the name itself is "Hey Lamp" with its greeting lost (`opens_with_the_name`),
    kept as one: at 803ab07fbb lamp-74ff dropped "Lamp, how far is it from
    London to Paris?" (0.99999), and a bare "Hey Lamp." answered as a call
    after its wait, which is judged as `CALLED_WORDS`, "Lamp." (0.996), so
    the question after it went unanswered.
    A line's words with no hearing call the lamp only when they open with
    such a greeting (`called_in_text`). In a conversation the name is not
    needed, and the rule holds nothing. Journal at start: `out of a
    conversation a call is "Hey Lamp" at a line's start`; per line, `counts
    for nothing: a call is "Hey Lamp" at the line's start
    (LAMP_NAME_HEY_ONLY)`, and a kept call's second sign is `"Hey Lamp" at
    the line's start`. Latency: none. Tests:
    `with_hey_only_a_call_is_hey_lamp_at_the_lines_start` (with the
    product's switches too), `with_hey_only_a_call_whose_greeting_speech_to_text_lost_is_kept`
    (lamp-74ff's switches), `with_hey_only_words_call_the_lamp_only_after_a_greeting`.
  - **One simple rule, with `LAMP_SIMPLE_CALL=on`** (on in the product's
    lamp-voice.service; the product owner, 27 Nov 2026: "we just start with
    a simple 'hey lamp' + 20s renewing. then we'll slowly add one thing at a
    time and always make sure the quality is good."; and of a call read from
    the transcript, "this is a really dumb solution… you just make it worse":
    the wake word is the detector's, as in every voice assistant). It decides
    alone whether a line is the lamp's, after every older rule has run and
    with none of their verdicts kept (`Heeding::simple_verdict`, in
    `judged_verdict`):
    - **The call is the "Hey Lamp" detector alone**: lamp-name's own wake for
      the line, its hearing of the name for the line's own sound
      (`hearing_counts_for_line`) begun within `HEY_AT_THE_START_US` (2.5 s)
      of its start, as `LAMP_NAME_HEY_ONLY` bounds a start hearing, at the
      detector's own decision with no score bar of this rule's
      (`Attention::simple_called`). The words, only for understanding the
      request, decide nothing: "Hey, Lynn." heard at its start is a call,
      "Hey Lamp" written with no hearing is none, and a hearing past the
      start is none. Its known false wakes are measured on lamp-dbda (27 Nov:
      "OK Lamp" at 1.000, "lamp" mid-sentence at 0.999) and fixed in the
      detector, by retraining it with them as not-calls (#8844), never by a
      rule here. A head tap is a call, and so is a turn a computer opened
      within 8 s of its `turn.start` (`control_turn`, `docs/control.md`). A
      line going on from a call is the call's, and so is a line begun within
      `CALL_CARRIES_FOR` (15 s) of a call (`called_at`, which an answer
      doesn't clear).
    - **The window**: a line begun within `follows_on::WITHIN_US` (20 s) of
      the end of the lamp's last words, measured to the line's start
      (`said_until_us`), is answered, whatever the camera, the room, the
      voices or its length. Every answer's words move that end on, the lamp's
      own news's too, and so do the route's fixed lines (a stop's "Okay,
      I'll stop there.", told to the rule as an answer's words are): every
      time the lamp speaks, the window renews. A stop keeps the window (the
      product owner, 27 Nov 2026: "any conversation has a 20s window so
      reminder, proactive, chatting, etc."; on Fifth's gate on lamp-52e6 "So
      which one is bigger?" after "Okay, I'll stop there." was held): the
      lamp's words end where the stop cut them, by the time it is told at the
      latest, so words sent ahead and never played count for nothing, and
      anything it says after moves the end on. A hand or head stop ends the
      lamp's words when it is delivered, as the authority with no owner
      (`Engine::stop_through`), in the route (`Shared::said_until_us`) and
      in the rule (`Did::WentQuiet`), so a later line, told of the stop
      (`after_stop`) or not, never starts a fresh 20 s, though
      `LAMP_STOP_TOLD` keeps the stop for 120 s (Reviewer-three's P2 on
      #8892). A stop said aloud ("never mind", "stop", "enough") is told to
      the rule at the stop, before its own line (`Shared::stop_said`), and
      the route's end is brought back to it, so what the lamp says next, the
      stop's own line first, counts from there, never from after the words
      sent ahead (the Reviewer-lead's P2 on #8892). A line begun over the lamp's voice cuts it too (the
      coordinator cuts the answer to take the line), and its words end there
      the same way, in the route and in the rule (`Heeding::hear`), so the
      window never runs on unplayed words. A stop ends only the call's carry
      (`called_at`), which covers a line said right after "Hey Lamp" before
      the lamp spoke. A line with no
      words in it (a sound, a cough, room noise) is never answered, but as a
      call: `no words heard in it (LAMP_SIMPLE_CALL)`. A
      checked short sound with a word in it, not a filler, is the rule's to
      judge (`simple_judges` in the route), never the thread's 45 s
      (`sound_carries`), which a long answer or a late transcript outlasts
      (#8892, Reviewer-three's P2).
    - **Anything else** is held, `not "Hey Lamp", and no conversation going
      on (LAMP_SIMPLE_CALL)`, and never answered.
    - **A held line's sound never goes into a later line** (#9697, GOAL-RUN
      1's request 483; the PM's ruling over #1712's carry). A line that goes
      on from the one before it, or begins just after it ended, takes that
      line's kept sound first only when the rule would let that line out on its own: a call over its
      sound (`simple_called_over`), or words in a conversation going on. Its
      words, when not back yet, count as some, so only the hearing and the
      conversation decide; back empty, only a call carries it
      (`Engine::kept_sound_let_out`, judged by `Shared::kept_line_let_out`).
      Otherwise the later line is heard by its own sound alone: `request
      N's sound is not carried into the next line: the rule did not let its
      line out (LAMP_SIMPLE_CALL)`. "Lamp," cut at a pause still carries
      into its question, since its own line is a call. Without
      `LAMP_SIMPLE_CALL`, the carry is as before.
    - **A call heard that no line took, with
      `LAMP_HEARD_CALL_TAKES_NEXT_LINE=on`** (off unless set; only with
      `LAMP_SIMPLE_CALL`): the first line with words begun within 15 s
      (`CALL_CARRIES_FOR`) of such a call is that call's question. It is let
      out where the rule would hold it, with
      `lamp-name heard "Hey Lamp" just before it, with no line of its own:
      the call's question` (`HeardCalls`). Such a call is a
      hearing that counts for no line's start. Either it began more than
      1.5 s (`attention::NAME_BEFORE_US`) before a line or after its end, so
      it had no line of its own, or it began past a line's first 2.5 s and
      within 2.5 s of that line's end (`CALL_ENDS_ITS_LINE_US`). "OK Lamp"
      ending that line opens nothing (`ok_lamp_last`), and a name said
      further from a line's end calls nothing. A line with words begun after
      the call spends it, taken or not; a sound with no words does not. A
      hearing whose event comes late is placed against the line it belongs
      to, among the last 8 judged, so it never revives a call a judged line
      used or ruled out. One begun by the end of a line let go from those 8
      is no call: lost history is no proof it had no line (Reviewer-three
      on #9166). A stop or a privacy change clears all of it, as it ends the
      call's own carry (Reviewer-four's P2s on #9166).
      - Why: in the experience eval on lamp-dbda (build 16977, 30 Nov
        23:04–23:40), "Hey Lamp", a pause of about 2 s and a question was
        answered 7 times in 10. In 2 of the 3 misses lamp-name heard the call
        and the question was held by this rule. B4's "Hey Lamp." opened no
        line, and its question began 3.25 s after the hearing, past the
        1.5 s a hearing may lead a line by (`hearing_counts_for_line`).
        B6's "Hi Lamp." ended a line that began with the scene's last
        question, 4.4 s into it, past `HEY_AT_THE_START_US`, and its own
        question began 2.7 s after the hearing.
      - Why no other rule took it: the rule's carry, `after_the_call`, starts
        only from a call some line was let out by. Taking the next line at once
        and `LAMP_SECOND_NAME_CARRIES` need a line of the bare name. The ring
        had shown both questions as listening: `coordinator::quiet_line` takes
        a rising up to 15 s before a line as its sign.
      - The journal says `request N: begun M ms after a call lamp-name heard
        that no line took, the first line with words since: the call's
        question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)`.
      - Tests: `simple_call_a_call_heard_with_no_line_of_its_own_takes_the_question_after_its_pause`
        (the eval's timing, on against off),
        `simple_call_a_heard_call_carries_to_the_first_line_with_words_within_fifteen_seconds`,
        `simple_call_a_stop_or_a_privacy_change_ends_a_heard_calls_carry`,
        `simple_call_a_late_hearing_never_makes_a_call_of_what_a_judged_line_used`
        and `simple_call_a_line_let_go_from_memory_never_revives_its_hearing`.
    - **A going-on line may be declined, with
      `LAMP_GOING_ON_MAY_DECLINE=on`** (off unless set; only with
      `LAMP_SIMPLE_CALL`; not in the product unit; #9697 goal 2): a line let
      out only as begun within 20 s of the end of the lamp's last words
      (`SIMPLE_GOING_ON`) is told the conversation's note as
      `Heeding::conversation_note_for` gives it (`CONVERSATION_ALONE` or the
      follow-up note), not `SIMPLE_NOTE`, and `not_for_me` is offered to the
      model for it (`decline_offered`). The exemptions are kept: a line asking
      for the lamp's own work, or begun over its answer, keeps `SIMPLE_NOTE`
      (the second unless `LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on`, below).
      Declined, it says nothing, is told `held_back`, renews nothing
      (`said_until_us` is as before it was let out) and carries no
      conversation, as `LAMP_DECLINE_SILENT` makes it; its round one waits
      for the decline to be known. Every other line (a call, after the call,
      a heard call's question, the lamp's own turn) keeps `SIMPLE_NOTE` and
      is never declined: a `not_for_me` on it is not taken and the model is
      asked once more with `SAID_TO_IT_ANSWER` (`Engine::never_declining`,
      fed by `Heeding::never_declined`), as `LAMP_NAMED_ALWAYS` answers a line
      said by name; a second `not_for_me` in that turn is taken.
      Only a model decline changes a line's outcome (the Team Lead's
      ruling on #9922, c7534954098): a declined line says nothing and its
      one `voice/turn` verdict is `held_back` (`answered` if a tool ran for
      it, as today). Anything else, a failed round included (an error
      before its words, an empty round, a cut), is as today: one
      `answered`. So such a line's verdict is not told at admission but
      waits (`answer_told_later`): `answered` as its first words go to the
      voice (`told_answered_later`, from `Queue`), or at its end if none
      were said; a turn dropped first (cut, stopped, replaced by a new
      start, failed) is told `answered` once as it is dropped (`impl Drop
      for Turn`). The journal says `its verdict waits for its first round:
      it may be declined (LAMP_GOING_ON_MAY_DECLINE)`. A call and every
      line with the switch off are told at admission, as before.
      - **The carry, with `LAMP_GOING_ON_CARRY_MAY_DECLINE=on`** (off unless
        set; only with this switch; not in the product unit; the PM at 02:41
        on 10 Dec): a line it may decline,
        cut short before any word of its answer by a line the one rule holds
        (`cut_short`), whose words are answered in that held line's place
        (#1712), passes its note and its decline to the held line: the
        worker keeps the line held right after the declinable one, and that
        one's note (`Heeding::held_after_declinable`, read in `heed_signs`
        before the new line is judged), and `Heeding::carrying_a_decline`
        gives the held line that note, its round one held, and the cut
        line's let-out to undo, unless the held line asks for the lamp's
        own work; a newer line judged ends it. The engine asks it through
        `Engine::carrying_declines` as the held line starts to answer in
        place. The cut line's verdict, if it waited, waits on the carry
        instead of its own end (`wait_on_the_carry`, before `impl Drop for
        Turn` could tell it): `held_back` if the carry is declined with no
        tool run, `answered` as its words go out or as it ends any other way;
        words not carried on (let go, or the line answered itself) tell it
        `answered` at once (`tell_carry_waits`). Off, the engine is given no
        hook and all is as before. The journal says, at the start, that such a
        held line may be declined (LAMP_GOING_ON_CARRY_MAY_DECLINE), and per line `answers
        request N's cut words in its place and may be declined as it could
        be; request N's verdict waits on this answer`. Why: on lamp-dbda on
        9 Dec (p2, the desk call), two of the arm's four false wakes (fw_score on p2: 4, 4.1/h, #9697 c7564666257) were
        such carries, spoken under a held line never told it might be talk.
        Tests: the engine's `carry_may_decline` (declined, answered, refused
        by the worker, off) and the worker's
        `a_held_line_carrying_a_going_on_lines_words_may_be_declined_as_it_could_be`
        and `a_carry_is_declinable_only_right_after_and_never_for_its_work`.
      - **The same caller** (with `LAMP_SIMPLE_CALL=on`, no switch of its
        own, under the owner's word of 11 Dec 07:37; the PM at 06:46 and
        07:51 on 11 Dec, agreed with Quiet). Before the rule holds
        the attention in `judge`, the worker reads the line's cosine to its
        caller (`Heeding::caller_of`): `like_asker` on the product's own
        prints (`Heeding::kept_voices`, the services', the join's, or the
        gate's own), which
        no conversation rule's reading changes, and never the line's one
        judgement. The caller's print is the print of the line that began
        the conversation, never the conversation's voice, which takes in
        each answered line. Right after the `SIMPLE_HEARD_CALL` override,
        every `SIMPLE_GOING_ON` line gets the counts line `lamp-voice second:
        request N: the same caller: path …; caller cosine … against the bar
        …` (or `caller: its print had not come`, `no print of its
        own`, `no caller's print`, `no prints on this lamp`), `face
        turned|not turned|unknown; line … ms, under|over the 600 ms length
        bar (shown only); voiced … ms of … ms (…), levels …/…; confidence …
        mean, … least, of … finals; the lamp's words ended … ms before it;
        moving … ms of the 15 s before it (last …), sounding … ms (last …);
        held: another voice than the caller's|let out`, never a word. For it the coordinator
        sends `ProviderInput::Voiced` before each line's `End`
        (`coordinator::voiced_note`; never for a local-only turn, nor into
        the `End`'s last slot), the speech to text's confidence is noted at
        the line's end (`same_caller::heard_with`, from Nova's finals), and
        `body/joint_states` and `voice/sound` are read every 100 ms
        (`same_caller::Gate::read_own_acts`). A `SIMPLE_GOING_ON` line whose cosine is under
        `same_voice::DIFFERENT_BELOW` (0.30) is held (`same_caller::HELD`); a
        line with no cosine and every other path stand as before. **The
        gate's own prints** (the PM's ruling of 12 Dec, #9697 c7648286688;
        the owner's of 29 Nov: two people at the desk are told apart by
        voice): under the product's `LAMP_SAME_VOICE_FOR=services`, the
        services' child is not started in the private room or with no service
        on, and under the simple call the join reads no voice, so no print
        was made and every line read `no prints on this lamp` (GOAL-RUN 1 and
        the A/B on lamp-dbda, 12 Dec). Now, there, the child starts for the
        gate alone (`checking_the_voice_for_the_gate`, `Printing::ForTheGate`,
        no switch): every heard line is printed, as the join's alone are, and
        only the gate reads them; the services' judge, the owner's enrolled
        print, a write's wait, the join and the window see none
        (`Heeding::gate_prints_only`). Test
        `under_the_products_settings_the_gate_has_its_own_prints`. On 10–11
        Dec's mic2 it holds 48 of the 256 chain heads, and 0 of the 10
        printable follow-ups of the goal's 72 pairs (lowest 0.42; the other
        62 have no print and stand) (#9697 c7605444103). Why: on
        lamp-dbda a clip with speech, looping near the lamp, kept the
        going-on window open (10–11 Dec), as a TV or a video at home would.
        Its limits: a line under 1.5 s has no print and stands (68% of
        Thursday's 256 heads), and 96 of Thursday's 126 chains began with a
        call from the loop itself, which is then the caller (#9697
        c7604602643). Tests: `same_caller`'s own, the worker's
        `simple_call::same_caller` (another voice held, the caller's own voice
        goes on, a short line stands, a new call is its own caller,
        unchecked, no prints, only with the simple rule), `call_wait::the_voiced_note_goes_only_with_the_simple_rule_and_a_free_slot`
        and `stt::the_finals_confidence_is_kept_for_the_same_caller`.
      - Why: #9697's goal 2, the follow-on rule: under `SIMPLE_NOTE` the
        model could not decline a line let out only as the conversation
        going on, though it may be people's talk.
      - The journal says, at the start, that a line let out only as begun
        within 20 s of the lamp's words may be declined, and per line
        `not_for_me not taken: it was said to the lamp, not only as the
        conversation going on (LAMP_GOING_ON_MAY_DECLINE); asked once more`.
        As `LAMP_SIMPLE_CALL` tells no line it is alone, each such line's
        `its answer is played: begun within 20 s of the end of the lamp's
        last words (LAMP_SIMPLE_CALL)` goes on (`Heeding::going_on_told`):
        `, only as begun within 20 s of the lamp's words: told it may be
        people's talk, and may be declined (LAMP_GOING_ON_MAY_DECLINE)`
        (`told it is a follow-up` with the follow-up note), or, for an
        exemption, `, only as begun within 20 s of the lamp's words, begun
        over the lamp's answer: said to the lamp, never declined
        (LAMP_GOING_ON_MAY_DECLINE)` (`asking for the lamp's own work` for
        the other, which wins when a line is both). A decline itself is on the bus: the line's one
        `voice/turn` verdict is `held_back`.
      - Tests: the worker's `going_on_may_decline` (each line kind on and
        off, a decline renews nothing, `not_for_me` offered only with the
        switch) and the engine's (`a_going_on_line_declined_says_nothing`,
        `a_calls_decline_is_answered`,
        `without_the_switch_a_decline_is_taken_as_today`).
    - **A going-on line begun over the lamp's answer may be declined too,
      with `LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on`** (off unless set; only
      with `LAMP_GOING_ON_MAY_DECLINE`; not in the product unit; #9697, the
      voice lane's 20 s window chain): the line that switch lets the model
      decline keeps no exemption for having begun over the lamp's answer
      (`Heeding::began_over`). It is told `CUT_IN_GOING_ON_NOTE` in the
      place of the conversation's note: a stop, a wait, a repeat, or a reply
      to or question about what the lamp was saying is for it, and the
      cut-in note (`LAMP_CUT_IN_TOLD`) told beside it holds only for a line
      said to it. Declined, it says nothing and renews nothing: the lamp's
      words end where the line cut them (`words_cut_now`), so the talk's
      next line more than 20 s after the cut is held. An answer cut before any
      of it reached the speaker (the cutting line's `heard_of_cut` says 0
      samples handed) was never heard, so it moves the window nothing: the
      route tells `Did::Unheard`, its own end of the lamp's words comes back
      to now, and the rule takes its window back to where it stood before
      that answer's words (`Heeding::said_by`), unless a later answer's words
      moved it on since (#9697, 494 in GOAL-RUN 1's meeting leg: an unplayed
      answer let the room's next line in 21.5 s after the lamp's last heard
      words; test `an_answer_cut_before_it_sounded_moves_the_window_nothing`). The engine reads the
      note as `CONVERSATION_ALONE` at every gate that treats a line as maybe
      people's talk (`worker::may_be_peoples_talk`): round one's words held
      for the decline (`LAMP_DECLINE_SILENT`), "not for me" in words taken
      as the decline (`LAMP_NOT_FOR_ME_WORDS`), no app trigger, app start or
      local fast path taken on it, no app tools offered, and shed near the
      day's end when surely someone else's. A line asking for the
      lamp's own work, and every line that is not `SIMPLE_GOING_ON` (a call
      over the answer included), is as with `LAMP_GOING_ON_MAY_DECLINE`
      alone.
      - Why: in Seventh's census of B-9820 pairs 5-9 (#9784), 30 moments in
        2.792 scene-h were the 20 s window chaining on room talk, 23 of them
        the lamp speaking over a person. Under `SIMPLE_CALL`, talk going on
        over the lamp's answer cuts it, and was said to the lamp under
        `LAMP_GOING_ON_MAY_DECLINE` too, so its answer renewed the window.
      - The journal says, at the start, `a line let out only as begun within
        20 s of the lamp's words may be declined even when it began over the
        lamp's answer; ... (LAMP_GOING_ON_CUT_IN_MAY_DECLINE)`, and such a
        line's `its answer is played` goes on `, only as begun within 20 s of
        the lamp's words, begun over the lamp's answer: told it may be
        people's talk, and may be declined
        (LAMP_GOING_ON_CUT_IN_MAY_DECLINE)`.
      - Tests: the worker's `going_on_may_decline`
        (`room_talk_over_the_lamps_answer_may_be_declined_and_the_chain_ends`,
        `a_chain_of_going_on_lines_each_may_be_declined_with_the_cut_in_switch`,
        `the_cut_in_switch_keeps_own_work_and_calls_said_to_the_lamp`,
        `the_cut_in_switch_is_nothing_without_the_going_on_switch`,
        `the_played_line_says_what_a_going_on_line_is_told`).
    - **In a held line's place**: words cut short are answered in the place
      of a held line that cut them (#1712) only when the one rule let out
      the line that said them (`Shared::words_let_out`, by `said_by`). A
      name kept waiting for the line after it, when that line is not shown
      said by it, is judged by the rule with its own window, changing
      nothing (`Heeding::simple_lets_out`), and answered in the held line's
      place only if its line is let out: a call, lamp-name's start hearing,
      never its words. On lamp-dbda (28 Nov 08:18, lamp-name stopped) a bare
      "Lamp." no rule let out was answered in a held line's place, and the
      window its answer opened let played clips chain in for two hours.
      `LAMP_CUT_ASK_ANSWERED`'s "only declined" path takes the same check.
      With no judge installed for kept lines it fails closed: none is let
      out, journaled once, and a judge set too late fails loudly (the
      Reviewer-lead's P3s on #8892). The lines let out are kept by request
      number alone: one worker runs per service cycle, whose turn owner
      numbers every turn and never starts again (a cycle that does, after a
      mute, a head sleep or a privacy switch, spawns a new worker).
    - **What the ring and `voice/state` show of a line** (#8875): the voice detector
      opens a turn on any sound over its floor, and the verdict comes only
      once the line's words are in, so room noise was told to every reader
      of `voice/state` as listening, then thinking (12 empty turns in 25
      minutes on lamp-75c9). The coordinator says a person's line there
      only once one of the rule's own signs covers it: the name heard
      beginning (`name/rising`, lamp-name's first sign of every hearing)
      from 15 s before it (`CALL_CARRIES_FOR`) to 2.5 s into it
      (`attention::HEY_AT_THE_START_US`), the lamp's words ended within
      20 s of it (`follows_on::WITHIN_US`), a head tap within 2 s before it
      (`attention::TAPPED_BEFORE_US`), a turn a computer opened, or a
      call so shown within 15 s before it (the rule's `after_the_call`). Words
      alone are no sign, as under the rule: room talk with no call stays
      resting. Until a sign it is said resting (`coordinator::quiet_line`);
      once said, it stays said. The journal says `request N: a line with no
      call yet: not said on voice/state (LAMP_SIMPLE_CALL, #8875)` once a
      line, and `… a call came M ms into the line: said on voice/state` if
      the name comes later. It decides no line. The body keeps the
      turn's own phase; Expression acts on `voice/timing`, and its
      `voice/state` reading only warns "legacy voice state differs" while a
      line is held. A call's listening on `voice/state` now begins at the
      rising, not at the detector's start: its delay is the ROW's measure.
      A call whose rising comes after its turn has passed listening (the
      line already ended) says listening first for 300 ms
      (`quiet_line::LATE_LISTEN_US`), on the ring's face and on
      `voice/state` alike, then its phase, so no call is answered unshown
      (the first builder on #9042, 30 Nov).
      Readers that take resting as a moment to cut in (`lamp-keeper`'s
      restart, `lamp-cloud`'s reports, an add-on's `resting_since`) see a
      real call as resting for that delay only: a line with no rising is no
      call under the rule either (lamp-name's rising comes before every
      hearing it makes), and inside the window a line is said at once.
      Readers of speaking (lamp-name, ears, eyes) see no change: a held
      line that the lamp answers is said at its first words, as the lamp's
      speaking renews the window. The ring is held the same way (the first
      builder on #8875, 30 Nov: room noise lights no ring either): no frame
      is asked for a held line, so a call outside the window lights the
      ring at the rising, not at the detector's start, and inside the window
      at once. The body keeps the turn's own phase.
      The speech to text is still asked for such a line.
    - **Set aside**: `said_to_me` and the turned-silent rules
      (`silence_turned` is not read), every hold and let-out in
      `judged_verdict` (the face as a sign, lone words, untied and others'
      answers, the busy-room, remark and turned-away rules, the trust and
      quiet-room voice checks), the Policy's wait, the notes that a line may
      be people's talk, the chains that kept an answer from renewing, the made
      skill's said-start face check (`holds_said_start`), and the model's
      `not_for_me`: it isn't offered (`tools.decline` off), and every line is
      told `SIMPLE_NOTE`, "this was said to you: answer it". Read as off
      through `second_provider::unless_simple`: the second look, the name
      note, the room's facts, the cut-in notes and wordless asks, the other
      language, and talk over the lamp's own line; in code, the decline in
      words, the cut ask, the cut-word joins, the first seconds' quiet, and
      the busy room's floor hold. Every short utterance goes to the worker in
      any room for the rule to judge. `LAMP_WAIT_KEEPS_ANSWER` stays: it keeps
      a waiting answer from a short noise and decides no line. The
      coordinator reads the switch on either route (the floor hold, short
      sounds, talk over the lamp's own line); the rule itself is the second
      route's.
    - **Unchanged**: endpointing, the echo strip, a spoken stop while the lamp
      speaks, privacy and mute, quiet hours, the tools, memory, the body and
      `lamp-name` itself.
    - **Beside the policy's decision** (`LAMP_VOICE_ASK_POLICY=on`, off
      unless set; `policy_ask`, the core loop's step 4, #9152): the rule's
      verdict on each line is put beside `lamp-policy`'s own decision on the
      same line, which it already makes from `voice/heard` and says on
      `policy/decisions` (`about` `attention`: `answer`, `look_up` or
      `stay_quiet`, with the line's request). That is the lamp's one way of
      asking the policy and hearing its decision, so answers get no topic of
      their own (#9160). The voice never waits for the decision: whenever it
      comes, before the verdict or after, the journal says `request N: the
      policy chose stay_quiet (by rule, 0.50, in 2 ms) 140 ms after the
      voice's own verdict, answer (…): they differ; the voice's verdict
      stands (LAMP_VOICE_ASK_POLICY)`, or after 30 s that no decision came.
      A shadow: the verdict is the rule's, whatever the policy chose, so
      nothing the person hears changes and no line is slower. The verdict
      is handed to the observer's own thread through a queue of 16
      (`HANDOFF`) with no lock taken; with the observer behind and the
      queue full it is dropped and counted, and the journal says how many.
      What waited past 30 s is let go before anything is matched, and a
      verdict and a decision more than 30 s apart are never put side by
      side. What it gives is how often the two agree, which the policy has to
      show before it decides answers itself. Requests and choices only; at
      most 32 of each wait for the other. Tests: `policy_ask`'s
      (`a_verdict_never_waits_on_the_observer` among them), and
      `simple_call_the_policy_beside_it_changes_no_verdict` (a call, lines
      in the window, a wordless line and a line past it, each with the
      policy's opposite decision come first).
    Journal at start: `a conversation opens only with "Hey Lamp" at a line's
    start, a tap or the lamp's own turn; …(LAMP_SIMPLE_CALL)`. A line let out
    says `its answer is played: "Hey Lamp", or a tap, called it` or `begun
    within 20 s of the end of the lamp's last words (LAMP_SIMPLE_CALL)`.
    Latency: none. Tests: `second_provider/worker/simple_call_tests.rs`.
  - **One reply window, with `LAMP_ONE_REPLY_WINDOW=on`** (on in the
    product's lamp-voice.service; the product owner's ruling of 26 Nov 2026:
    "ok 20s make sense"). A reply to the lamp's own news (a turn it began
    itself) counts within `attention::ONE_REPLY_WINDOW_US`, 20 s, the window
    any answer keeps a conversation going with `LAMP_FOLLOW_UPS`, not
    `NEWS_REPLY_US`'s 3 min; and a line about the lamp's work
    (`about_its_work`) is let out by no window of its own (`WORK_ASKED_US`'s
    10 min, opened by every unprompted turn): past the 20 s it is "Hey
    Lamp", as any line is. On lamp-74ff that day a goodbye to colleagues
    2 min 53 s after the stuffy-air skill's remark was answered as its
    reply. The 20 s run from the news's end: the window moves from its first
    audio as its words are sent (`Attention::lamp_words_until`, up to
    `NEWS_LONGEST_US`, 60 s; the Reviewer-lead's P2 on #8781: a 15 s summary
    left about 5 s). Journal at start: `a reply to the lamp's own news
    counts within 20 s`. Latency: none. Tests (both fail with the rule taken out):
    `with_one_reply_window_the_lamps_news_is_replied_to_within_twenty_seconds`,
    `with_one_reply_window_a_line_about_its_work_opens_no_window_of_its_own`.
    Not yet played on a lamp.
  - **Short replies carry, with `LAMP_SHORT_REPLIES_CARRY=on`** (on in the
    product's lamp-voice.service, #8772). A line let out only as the
    conversation going on is never held for being one or two words with no
    `?` (`LONE_WORDS`, `lone_words_held`): in the conversation's 20 s every
    line carries. On lamp-74ff on 26 Nov, in a doubling game, the lamp's
    "Twenty-four. Your turn." asked nothing by its `?`, so the owner's
    "Sixty four." was held as stray words. A checked short sound with a word in
    it, in a conversation going on, is judged as a line too, the lamp's last
    words a question or not (`Engine::carrying_short_sounds_in_conversation`,
    its own hook, so an empty answer is asked again only after the lamp's
    question, as before): a played "Two." after "Ready when you are!" was
    held as a short sound, and each held number let the 20 s lapse. Only
    within 20 s of the lamp's words (`follows_on::WITHIN_US`), and never a
    filler ("Uh.", `filler_only`; the Reviewer-lead's P2s on #8781). The
    known cost, by the owner's rule that no sensor holds a line until
    measured: another voice's short line in the window can be answered. The cost: a mishearing of one or
    two words in the window is answered (#1712's "Surprise"). Journal at
    start: `in a conversation a reply of a word or two carries`. Test:
    `with_short_replies_carry_a_word_or_two_in_the_conversation_is_not_held`.
    Not yet played on a lamp.
- **A hearing of the name stays with its own line**
  (`LAMP_NAME_STAYS_IN_ITS_LINE=on`, on in the product unit). On lamp-4ace on
  2026-10-26 at 06:21 (build 6919, the busy scene played) `lamp-name` heard
  the name at 0.92 near the end of "Can you pass me the charger? The white
  one.", which has no name in it; that line played this ten times in 21. The
  hearing counted for "Here you go. Is your phone dying again?", begun 0.7 s
  later, which was answered, and the next desk line went out as the
  conversation going on. A hearing counts for a line begun up to 1.5 s after
  it (`attention::NAME_BEFORE_US`), and `lamp-name` tells one up to 0.8 s
  after it began, so one from a line's last words can come after that line
  is judged, among the next line's signs.
  - With the switch, `Heeding::heed_signs` leaves out of a line's signs every
    hearing that began inside the sound of a line judged lately (the last
    four, `SAID_KEPT`: one may come only after the line between was judged,
    reviewer-two's P2 on `2110d04a9`), before this line began: it is not
    this line's name heard, its name's note, nor its name said to a face. `Attention::began_at` keeps the same rule for a
    hearing that came in time and counted for its own line.
  - Kept as before: a line going on from another (`continues_from`) keeps
    that line's hearings, though not an older line's (the reviewer-lead's P3
    on `db3bc2d59`),
    the line after one whose words called the lamp by name ("Lamp.", "Hey
    Lamp, …"; `Attention::called_in_its_words`) or after a bare call, a
    hearing at the line before's start (`attention::NAME_AT_THE_START_US`,
    a call however its words were written: "Lamp." heard as "Ramp.", the
    reviewer-lead's P2 on `da9a597de`), and a hearing in the line's own
    window ("Lamp, is my phone dying?").
  - A hearing that stays with its line is used up there: `began_at` lets go
    of it, so no later line takes it within its 1.5 s either (reviewer-two's
    P2 on `da9a597de`: a third line had it back).
  - Tests: `attention::tests::a_name_heard_inside_a_line_stays_with_it`,
    `worker::tests::a_name_heard_in_the_line_before_does_not_play_the_next`
    `worker::tests::a_call_at_a_lines_start_goes_on_and_a_kept_hearing_is_used_up`
    and `worker::tests::a_hearing_come_two_lines_late_stays_with_its_line`,
    with 4ace's times, the hearing late or in time, the switch off as a
    control.
- **The name note** (`LAMP_NAME_NOTE`) is given as on the Live route
  (`worker::Heeding::telling_the_name`): a line the lamp's name began, heard
  by `lamp-name` at `called::LEAST_SCORE` or more no more than
  `called::BEFORE_US` before the line, is asked with the note beside its
  words. With `LAMP_NAME_NOTE_BUSY=face`, in a busy room only with someone
  turned to the lamp or the name heard surely; the journal says why not.
  So is the staff note (always on).
- **Named to a face, answered** (`LAMP_NAMED_ALWAYS=on`, #2191; with
  `--attention`). On a production floor (#1722, hw-first-P1 finding 4) the
  name was heard at 0.976 to 0.978 and a face seen in 36 to 40 of 40 looks,
  yet every such line was held as a busy room or declined by the model. One
  predicate, `worker::named_to_a_face`: the line begins with the lamp's name
  (a `lamp-name` hearing at `called::LEAST_SCORE` or more from
  `called::BEFORE_US` before the line to `NAME_STARTS_WITHIN_US`, 1 s, into
  it; or its words open with "Lamp" or "Lamb" set off as a call, after a
  greeting or before a pause, `attention::begins_with_the_name`, since on
  lamp-52e6 `lamp-name` heard none of three such lines; never a stand-in
  such as "man", "plan" or "mom", and not "Lamp is broken, …") and the
  eyes' newest fresh look has a face turned to the lamp (the rule's
  `turned`, not any face in view). The face is what tells a call from
  office talk heard as the name at 0.9 to 0.997, so only with the speaker
  facing the lamp is the model overruled. Then, in a busy room, a hold of
  the strict busy rule (`attention::BUSY_NAMED_UNTURNED`, `BUSY_UNCALLED`)
  or of `busy_bar` (`BUSY_SHORT`, `BUSY_TURNED`) becomes a play
  (`Heeding::verdict`), journaled `held as "…" no longer`, and the line is
  asked with the by-name note; any other hold stands (`LONE_WORDS`, a line
  heard in another script). A `not_for_me` the model calls on it is not
  taken once (`Engine::answering_named_to_a_face`, `NAMED_TO_A_FACE_ANSWER`
  as each call's result, the calls not run): asked again, a second decline
  ends the turn in silence. Without a face turned to the lamp, with the
  name later in the line, or without the name, nothing changes. Not yet:
  `not_for_me{}` written as words still ends such a turn, the Live route is
  unchanged, and the speaking face (`LAMP_SECOND_SPEAKING_FACE`) is not
  read here. The rule's own text call (`attention::called`) still lets out
  a line opening with a stand-in, with or without the switch; for that,
  `LAMP_BUSY_CALLED_STRICT`, next.
- **A busy room ends a minute after its talk** (`LAMP_BUSY_ENDS_SOONER=on`;
  the first builder on Queue #1722, 04:00). The room this route keeps
  (`keeping_room`) ends a busy room a minute after the last talk between
  people when nothing since was talk or answered (lines held, sounds,
  silence), not three minutes after (`RoomTold::end_busy_sooner`); a line
  held only because the room is busy and it wasn't called (`BUSY_UNCALLED`,
  `BUSY_NAMED_UNTURNED`) is talk with it, so people talking on keep it
  busy; once the
  lamp answers, a minute after its first answer since the talk
  (`RoomTold::end_busy_once_answered`, which this route never turned on
  before; Live turns it on with `LAMP_GOING_ON_ASKS`). attention.md, "A
  busy room ends a minute after its talk".
- **The one it answered goes on, busy room or not**
  (`LAMP_SAME_SPEAKER_CARRIES=on`; with `--attention` and
  `LAMP_NAME_OR_FOLLOW_UP`; the owner's P1 on Queue #3126). On lamp-4ace on
  23 Oct (build G, `LAMP_SPOKEN_TO`, `LAMP_BUSY_ENDS_SOONER`,
  `LAMP_NAME_OR_FOLLOW_UP`) every conversation ended after two turns: the
  third line's short print read "another voice" (0.27 from 1.8 s), the lines
  after it, 11 to 22 s after the lamp's words, missed the busy room's 8 s
  follow-up, and the owner's own held lines kept the room busy (22 holds,
  18:40 to 18:55). With the switch, in a busy room, a line begun within
  20 s (`worker::SAME_SPEAKER_CARRIES_FOR`) of the end of the lamp's last
  words, by its start (a line begun inside may be judged after it), goes on
  as the conversation, past the 8 s and past talk past the lamp, when
  `Heeding::carried_by_the_same_speaker` finds the one it answered: the
  caller's face alone seen speaking it turned to the lamp, or the
  conversation's voice at `same_voice::SAME_FROM` (0.70) or over. Each
  answer renews the 20 s, so a chain of carried turns has no overall cap,
  but outside the 8 s window each carried turn needs its own sure sign (the
  reviewer-lead at 03:40). A line begun within the 8 s while a carry
  stands is read the same way (reviewer-two at 03:46 on #3296): its sure
  sign lets it go on and another face seen speaking it is held; but
  a line with no sure sign either way follows the ordinary follow-up rule,
  whatever the print's arrival (reviewer-two at 04:11): an unsure print
  (under `SAME_FROM` and no confident other) or a missing one is no
  evidence, judged as if no print had come, whether it is back at the
  verdict, late or never, so such a line goes on within the 8 s (the
  legacy exception of any follow-up) and is held past them, ending
  nothing. It is let out as the conversation going on,
  before `busy_bar`, so a short line that is no question is still held
  (`BUSY_SHORT`). Another face seen speaking it, or a sure other voice
  (under 0.30 from `CARRY_SURE_OTHER_SPEECH_SAMPLES`, 2.5 s of speech, the
  0.3 s pre-roll not counted, `Voices::usable_speech`), is someone else's
  line, held and not answered. One such line ends nothing (the first
  builder at 09:34 on #3296, replacing 03:46's "a colleague inside the
  window ends it"): the owner's own next line goes on by their face or
  voice, and in a room not yet busy that one line in another voice, or a
  line held past a still turned face (`LAMP_TURNED_FACE_SPEAKS`), does not
  make the room busy by voice alone, nor is it talk: the worker's
  other-voice branch and `RoomTold::judged` skip `RoomTold::two_people`,
  and `RoomTold::left_unanswered` closes it as held
  (`RoomTold::colleague_held`); the line itself is still judged as in a
  busy room, so held. A print known late as a sure other voice is such a
  line too, each request counted once, and ends the carry only as the
  second in a row; a line judged after that end is judged as with no
  carry. Two lines in a
  row from someone else (`Heeding::colleague_held`, counted to
  `room_told::TALK_ENDS_CONVERSATION`, reset by a carried line of the
  owner's or an answer) are people talking between them, as two lines
  left alone end a conversation: the carry ends until the lamp answers
  again, and the caller's identity is not reused without a new answer. A
  colleague who calls the lamp by its name is answered and is the caller
  from then on. Following First's decision on Queue #3126 at 12:57 on
  24 October, the 20 s run from the later of the lamp's last words and
  one held colleague line's actual audio end, once per actual answer,
  capped at 40 s from the lamp's last words. A colleague line begun at
  +3 s and lasting 2 s admits the owner's +25 s start, not +45 s.
  Late classification uses the recorded audio end, not the time the
  print becomes known; duplicates or another held line after an owner's
  admitted but unanswered line cannot buy a second extension. A new
  actual answer renews the allowance; admitting a line does not. At most
  four recent eligible line ends are kept, and missing, future or evicted
  ends give no extension. Identity checks and the switch-off path remain
  unchanged. When that colleague print is first learned at the current
  owner's verdict, the worker rechecks the current line's captured start
  against the newly available window. It always reads the cached reply
  again and retains any own-voice likeness consumed by the first lookup
  in preference to the second result, including its same/other-voice
  classification for the downstream same-speaker rule. Neither lookup
  waits for a print. A line admitted only by this newly opened late window
  is not recorded as another eligible colleague end: a later print for
  that line gives no further extension. This fails closed.
  In Busy, Unknown and Quiet, that new eligibility still needs the owner's
  positive face or sufficiently nearer voice; missing, uncertain or
  confusable voice evidence is held for this verdict without turning a
  quiet or unknown room busy. A +25 s owner start can pass; +45 s cannot.
  The chronological control covers both an active 30 s thread and an
  expired 60 s thread. It uses a synthetic 1.5 s sure-other bar only;
  the production 2.5 s bar and the 1.5 s print limit are unchanged.
  The answer clock is existing `Did::Said` queued-PCM duration bookkeeping,
  not acoustic drain attestation. Physical last-word timing and activation
  still need the lamp's attended check.
  A stop (`Did::Stopped`, from the next line's `after_stop`) and
  a privacy change end it, and a forgetting leaves no words to carry from.
  The caller's own face seen speaking turned away from the lamp is someone
  talking to a colleague (reviewer-two at 03:01): held, and it ends the
  carry, their voice sure or not, so turning back needs a fresh call or
  answer (the first builder at 09:34; reviewer-two at 10:32 on #3331).
  Another speaking face and the caller turned away are held in every
  room while a carry stands. The owner's carried line is no reply to a
  colleague's held question (`Attention::carried_past_a_question`, no
  `AFTER_QUESTION` hold). Once a line is held as someone else's, voice-only
  identity carry needs its print nearer the conversation's than **every**
  retained held line's print by `worker::CARRY_NEARER_BY` (0.10, provisional).
  A newer visitor cannot replace an older visitor's constraint. At most
  eight held line requests and their optional prints are kept in memory
  for this call. Duplicate requests only fill a missing print. A missing
  held print requires the owner's speaking face until that request's own
  already-requested cached reply is available; no new inference or wait is
  started. At capacity, another distinct held line latches face-only
  identity carry until a fresh call, rather than evicting an older print.
  Owner admissions and answers do not discard these constraints. A fresh
  call, stop, privacy change, observed forget, caller turned away or two
  consecutive other lines clears the scope; late prior-call callbacks
  cannot restore it. A fresh caller has no old caller's constraints.
  Observing a forgotten or absent answer closes the whole carry, including
  its active marker. If the recent call still legitimately admits the same
  owner's next line, that admission begins a fresh constraint scope; its
  actual answer can then carry the owner's later voice-only follow-up.
  This does not reopen a closed scope from a late old callback or reset
  capacity within a still-live call.
  In Busy, Unknown and Quiet, past the ordinary follow-up window, a
  positive current voice whose held-print comparison was refused cannot
  bypass that refusal through an active thread. The refused line is no
  talk for the stored room. The caller's speaking face still carries.
  The ordinary first 8 s follow-up remains unchanged. Generic missing or
  weak current evidence in an Unknown/Quiet thread has a separate
  personal-scope acceptance hold; this comparison does not close it.
  In a Busy room, a line with no sure sign, a print not back, a short print
  under 0.70 or no speaking face is held past 8 s, admitted within them as
  the ordinary follow-up, and ends nothing. The existing score rows of
  `docs/verification/same-voice-early-20261018`, selected by their clips'
  original durations (no audio re-sliced, no CAM++ run again), give one
  synthetic voice's short clips (three of 0.93 to 1.45 s against seven
  references: 21 correlated pairs) 0.11 to 0.50 against it, and four
  clips of another voice (1.43 to 1.45 s) 0.09 to 0.26:
  a reason for caution about a short print's "another voice", not a
  calibration, so the 2.5 s is provisional; every print is asked
  at 1.5 s of speech, so today no voice ends a carry, and with short lines
  the face carries it, not the voice. A print come late is unsure the same
  way (`Voices::sure_of_another_only`), and a late other of a line older
  than the newest one carried by a sure sign ends nothing. A carried line
  the model leaves unanswered is no talk (`RoomTold::carried`): it neither
  ends the conversation nor keeps the room busy. The 2.5 s and the 0.30
  under it are to be set from a CAM++ measurement of longer prints. In
  short, the contract (the first builder at 04:33 on #3296): the first 8 s
  are not identity-gated, an uncertain, short or missing print there being
  no evidence either way; from 8 to 20 s only a sure same-speaker sign
  carries; and three cases are always held, inside the 8 s too: another
  face seen speaking and a sure other voice, ending the carry only at the
  second in a row from someone else, and the caller turned away, which
  ends it at once; the
  last not reachable today (prints carry at most 1.5 s of speech, under
  the provisional 2.5 s; its test is a synthetic classification control).
  A print that was no evidence never becomes evidence (reviewer-two's P2 at
  04:31): with the switch, a going-on line's print joins the conversation's
  voice (`Voices::adopt`) only at `SAME_FROM` or over or when the line was
  seen spoken by the caller's face, at its verdict or late, caller-only on
  or off, so an unknown voice let out at 3 s does not match itself at 12 s.
  Tests only (`worker.rs`, `CarryDesk`); off until a played five-turn
  back-and-forth on lamp-52e6 or lamp-75c9, quiet and with desk talk.
- **A remark about the lamp, held** (`LAMP_REMARK_ABOUT_IT=on`, #4175;
  [`remark_about_it`](../crates/voice/src/remark_about_it.rs)). In build
  8327's busy_day check on lamp-4ace (28 Oct), "That lamp is cute." between
  two colleagues was let out for the name heard at the line's start, and the
  lamp's answer made a conversation going on that let the next two desk
  lines out. With the switch, in a busy room, `Heeding::verdict` holds a line
  let out only by the name (heard in the room's sound or said close), with
  no call in its words, no tap, no face turned to the lamp and no question of
  the lamp's it answers, when every "lamp" (or "lamb", its mishearing) in
  its words follows a word like "that", "this", "the" or "your", no clause
  naming it asks or tells anything (`remarks::asks_in`: a `?`, "you" or
  "please", or a question or doing word first, so "Turn off the lamp." and
  "Can you dim the lamp?" are said to it) (`talked_about`), and no
  conversation is going on; the journal says `remark_about_it::HELD`. With
  no conversation going on, a line let out for the name in the room's sound
  alone (its words not calling the lamp) is still answered but opens none:
  no `called_at`, and its answer is put on the chain so it renews none. A
  conversation already going on is renewed as before. "Lamp, is it cute?", a face turned to the
  lamp, a tap and a quiet room are as before. A clause naming the lamp that
  asks it to move ("Tilt the lamp up.", `MOVES`) or states a need of its
  light ("The lamp is too bright.", "too", "so" or "really" before a light or place word, `TOO_WHAT`, a comparative after the lamp and not before "than", "I need the lamp brighter.", `MORE`, or a word after it that its light hurts, "This lamp hurts my eyes.", `HURTS`; bare "too", "need" or "want" is no need: "That lamp is cute too.", Thirteen's P2 on #4219, and a comparison asks nothing: "That lamp is brighter than mine.") is no remark either, and "please" anywhere in a sentence naming the lamp asks ("The lamp, off please.")
  (Reviewer-three's narrower P2 on #4201). A remark held is said on the bus
  as `voice/remarked` (`VoiceRemarked`, its request alone; `bus_out::RemarkOut`,
  from the verdict's own callback, so only a line `voice/turn` says
  `held_back`), for Expression's one small glance with
  `LAMP_REMARK_GLANCE=on`.
  Tests (`worker.rs`, `with_remarks_held_a_remark_about_the_lamp_opens_no_conversation`).
  **It keeps the person's conversation** (#4175, build 8652's busy_day on
  lamp-4ace, 29 Oct, `rUTNR-2031`: with the switch, "That lamp is cute."
  held renewed nothing, and the owner's next lines after the colleagues'
  talk were held as "no conversation going on"; without it, its answer had
  renewed the window). With the switch:
  - a line held as a remark, as the line right after one, or as another
    voice's, said while the lamp's words still kept a conversation going
    (the thread's 45 s), renews the window from its verdict as its answer
    would have: the next lines go on from it as from the lamp's words
    (`Heeding::verdict`, `held_in_conversation_us`), never more than
    `HELD_KEEPS_FOR` (90 s) after the lamp's own last words, however many
    are held. Forgetting the thread's words, or a new person at the lamp,
    leaves nothing for it to renew. Closing or reopening privacy also
    clears the held-line renewal and the previous-remark marker, so neither
    carries across it (`privacy_change_ends_a_held_remarks_conversation_renewal`);
  - the line right after a held remark, let out only as the conversation
    going on, not found in the conversation's own voice, answering no
    question of the lamp's and asking it nothing (`remarks::asks_in` by
    clause: "Anyway, set a timer." goes on), is held as carrying that talk
    on to someone else ("It's from the office, they're testing it.";
    `remark_about_it::AFTER_A_REMARK`);
  - someone else's line ends nothing of the conversation: one held as
    another voice's no longer counts as talk past the lamp for the next
    line, which goes on when it is in the conversation's own voice; and a
    print come after its answer, another's, ends nothing for a line that
    asks the lamp a question or calls it (`voice_going_on_in`); a statement
    then ("Yes, give me five minutes.", to the colleague) is held as
    without the switch.
  Without a voice model nothing tells d11 and d12's lines from the owner's:
  let out as the conversation going on, they are answered as without the
  switch. Tests (`worker.rs`: `on_the_product_unit_the_owners_lines_after_a_held_remark_are_answered`,
  `with_remarks_held_a_colleagues_late_print_ends_not_the_owners_conversation`,
  `with_remarks_held_the_owners_line_after_held_colleagues_goes_on_in_a_busy_room`,
  `with_remarks_held_the_owners_conversation_outlives_the_colleagues_talk`).
  Without the switch, every line the lamp's own rule held is kept until it
  is closed (`RoomTold::held`, the latest eight), not only the last: two
  held lines judged before either closes are both no talk
  (`two_held_lines_closed_after_both_verdicts_are_no_talk_past_the_lamp`).
- **A busy room's call by the text, narrowed** (`LAMP_BUSY_CALLED_STRICT=on`;
  with `--attention`). On #1712's branch the busy room let out "Man, that
  meeting ran long.", "Plan the sprint for tomorrow.", "Mom, can you pick me
  up?", "Lamp is broken, can you fix it?" and "Lamb for dinner tonight?" as
  `CALLED_IN_TEXT` (the first builder on #1722, 16:11). With the switch,
  `Heeding::judge` tells the rule, before each line, whether the room is busy
  with nobody turned to the lamp (`Attention::narrow_the_call`); then the
  text's call (`Attention::called_in_text`, read for the verdict, the
  journal's sign and `called_for_itself`) counts only as "Lamp" or "Lamb"
  set off as a call (`attention::begins_with_the_name`) or with the name
  heard by `lamp-name` for the line (`Attention`'s `named`). Otherwise the
  line is judged as one with no call: in the strict busy rule,
  `BUSY_UNCALLED`. With a face turned to the lamp, in a quiet room, or
  without the switch, nothing changes. A call set off later in the line
  ("…, Lamp?") is narrowed too: it counts only with the name heard or a
  face. Not narrowed: a bare call's own text (`Attention::call_shown`, for
  the line after it) is read as before. The Live route is unchanged.
  Two limits (#2257's review): "set off" leans on the text's comma, and
  speech to text doesn't always write the pause, so "Lamp what time is it"
  counts only with the name heard; and the name heard is the low bar
  (`called::LEAST_SCORE`, 0.9), which the office's false hearings reach
  (0.93 to 0.997, #829), so a stand-in with a false hearing still counts.
  Narrower than without the switch, not closed.
- **A repeat of the line before's end is no call by the text**
  (`LAMP_NAME_REPEAT_NOT_A_CALL=on`; with `--attention`; off in both
  units). On lamp-4ace on 30 Oct (build 8999, the product unit, a busy
  room, #3923) d09's "That lamp is cute, where did you get it?", said
  between colleagues, came as two lines. The first, "That lamp is cute.",
  was held ("that lamp" is the name in passing). The second was written
  "Lamp is cute. Where did you get it?": the first line's last words came
  back again, and its "Lamp", opening a sentence, is a call by the name
  in passing's reading (`attention::called_by_name_on`), so it was let out
  as `CALLED_IN_TEXT`, and the conversation it opened answered the next two
  desk lines. `LAMP_BUSY_CALLED_STRICT`, which would have narrowed it
  ("Lamp is" is not set off), is off in the product unit. The words most
  likely came twice because the last 1.5 s of an unanswered line's sound
  (`KEPT_SAMPLES`) goes into the next line's speech to text first when
  that line begins within `CARRY_AFTER_END` of its end, or within
  `KEEP_AFTER_END` when it goes on from it, and the line's own words had
  not come back yet. With the switch, each line's words are kept as soon as
  its speech to text writes them (`Engine::telling_words_back` to
  `Attention::words_back`, before the line waits for anything or is judged),
  and the line before is read when this line is judged, not when it began:
  the newest kept line of an earlier request, ended within
  `attention::REPEAT_WITHIN_US` (2 s, `KEEP_AFTER_END`: no carried sound
  outlives it) of this line's start. The two lines' tasks run apart, so the
  first can be judged after the second; its words still count if they came
  back first. A line going on from a first part (`continued_at`) reads that
  part, the repeat then at the join.
  When this line's opening words, the lamp's name first, repeat that line's
  closing words, two or more of them (compared lower case, punctuation left
  out), the text's call (`Attention::called_in_text`, so the verdict, the
  journal's sign and `called_for_itself`) is read without them: "Lamp is
  cute. Lamp, where did you get it?" still calls. The name alone repeated
  is not enough: "…I like this lamp." then "Lamp, turn the light on." is a
  person calling it. The name heard by `lamp-name`, its second signs
  (`weigh_the_name`), a tap, a face, being addressed, an answer to the
  lamp's question and a conversation going on are unchanged. The journal
  says `its first 3 words repeat the end of the line before it (begun N ms
  after that line ended): its name there is not taken as a call by its text
  (LAMP_NAME_REPEAT_NOT_A_CALL)`: how many words, never the words. A kept
  line's words are let go 30 s after it ended (`SAID_LINE_KEPT_US`), at most
  four are kept, all are let go on a camera close or a mute
  (`Heeding::privacy_changed`), and none are kept with the switch off. A person who
  really repeats the end of their own line and means the lamp ("…fix the
  lamp. Lamp, fix it" is fine; "…the lamp is on. Lamp is on, turn it off")
  needs the name heard or a face then. The Live route is unchanged.
- **A face turned to the lamp but silent is nobody turned to it**
  (`LAMP_TURNED_SPEAKING=on`; with `--attention`). On lamp-4ace on 21 Oct
  from 14:00, someone at the desk sat in the camera's view turned roughly
  to the lamp (V1's 60° allowance) and quiet. The busy rule let 33 lines of
  a played two-person scene out as "someone is turned to the lamp", each
  keeping the conversation going for the next (scenes 5 5 4, against 1 0 3
  that morning with nobody in view). With the switch, the eyes' speaking
  faces (`LAMP_EYES_SPEAKING=on` on lamp-eyes, read as for
  `LAMP_QUIET_GOING_ON_SAME_ONE`) are read over the line. When a face
  turned to the lamp read still in at least half the looks, none turned to
  it read speaking in half, and none turned to it went unread in any look
  (`speaking_faces::turned_only_silent`), the sign is taken away before
  the rule reads it: `request N: the only faces turned to the lamp were
  seen silent through the line: nobody is turned to it
  (LAMP_TURNED_SPEAKING)`. So it goes for every use of the sign: the busy
  rule, the name's second sign and the strict call. A mouth the eyes
  couldn't read keeps the sign, so with their speaking read off nothing
  changes. Risk: a person turned to the lamp and asking, whose mouth reads
  still, needs its name in a busy room.
- **A face turned to the lamp lets out only a line it is seen speaking**
  (`LAMP_TURNED_FACE_SPEAKS=on`; with `--attention`). On lamp-52e6 on 24 Oct
  at 05:31, with the owner's still face turned to the lamp, two other
  voices' desk talk, never saying its name, was answered: `no conversation
  going on: ...` then `its answer is played: someone is turned to the lamp`
  (`attention::decide_called`, the `TURNED` arm), and `room/state` stayed
  `unknown`. With the switch, the eyes' speaking faces are read over the
  line (`worker::Heeding::silence_turned`): when a face turned to the lamp
  read still in at least half the looks and none turned to it read speaking
  in any look (`speaking_faces::turned_not_seen_speaking`; a look whose
  turned mouth went unread spoils nothing, unlike `LAMP_TURNED_SPEAKING`),
  and the line's print, as far as it is known, is not the conversation's
  voice at `SAME_FROM` (0.70), the sign is taken away in any room: `request
  N: the face turned to the lamp was not seen speaking the line, nor is it
  in the conversation's voice: nobody is turned to it
  (LAMP_TURNED_FACE_SPEAKS)`. The line, held, is talk for the room
  (`room_told::RoomTold::face_not_speaking`): it joins the run that makes a
  room busy (3 within 60 s, 2 from a quiet one), so a desk where two people
  talk past someone at the lamp reads busy, with or without
  `LAMP_NAME_OR_FOLLOW_UP`. The 22 Oct rule that a lone voice with nobody in
  view never makes the room busy stands: here a face is in view and its
  mouth reads still while the voice talks. A face turned to the lamp whose
  mouth the eyes judged but never read speaking (`unknown` in every look of
  the line) is not seen speaking either
  (`speaking_faces::turned_never_seen_speaking`; #7891, lamp-74ff, 19 Nov
  11:04, request 65: "Is it after all?" in a meeting, "speaking in 0,
  unread in 8", was played as `someone is turned to the lamp`, the face the
  second sign for a name heard in the room's sound). With no speaking
  judged at all (`LAMP_EYES_SPEAKING` off, or a face turned to the lamp
  with no `speaking` through the line, judged per face) the face is a sign
  as before: fail open, so a person alone at a lamp whose eyes can't read
  mouths is still answered, and a still face beside it does not speak for
  an unjudged one.
  With `LAMP_TURNED_SPEAKING` on too, this rule decides alone. A line carried by `LAMP_SAME_SPEAKER_CARRIES`
  goes on as the conversation, before the face is read, and stays carried.
  Risk: the owner turned to the lamp and asking, whose mouth the eyes read
  still through the whole line, needs its name or a follow-up.
- **A line is answered when it was said to the lamp** (`LAMP_SAID_TO_ME=on`,
  #7442; needs `LAMP_EYES_SPEAKING`). On lamp-74ff on 17 Nov lip smacks,
  heard as 1 to 3 words while the owner faced the lamp, were answered as
  `someone is turned to the lamp` though `no face was seen speaking it`;
  `LAMP_TURNED_FACE_SPEAKS` needs a still face read in at least half of 3
  looks, which a 0.5 s smack never has. One predicate,
  `said_to_me::judge`, read first in `worker::Heeding::silence_turned`:
  the line is said to the lamp when the lamp waits for a yes or no it
  asked for (a held rename, forget or setup save, a read-back's send, a
  skill's yes: the engine's `a_yes_held`, told to the judging by
  `said_to_me::awaiting_yes`), so a bare "Yes." its mouth unread still
  reaches `held_rename::take` and the other holds; when its name is heard
  or written in it (heard: any hearing drained with the line, however old;
  with `LAMP_SAID_TO_ME_NAME_IN_LINE=on`, #8384, on in the product's
  `lamp-voice`, only one that counts for
  the line's own sound, from 1.5 s before its first sound to its end,
  `attention::hearing_counts_for_line`, or any for a line going on from
  another, its name maybe in its first half: on lamp-74ff on 23 Nov,
  request 156, a hearing 28 s old, left queued by four empty lines, made
  talk out of the window, facing in 0 looks, stand as named);
  when it is in a live conversation (the window), unless it is 0 to 2 words
  no face was seen speaking while a face in view was read silent
  (`SpeakingFaces::read_silent_between`; no face, no eyes or a mouth never
  read is unknown and blocks nothing) and the lamp's own question does not
  wait for its answer (`said_to_me::Line::lamp_asked`: its newest words
  asked something, or a read-back waits, `services::answer_awaited`), so a
  reply to the lamp is the conversation going on through the window,
  whatever its length or pose; but in the window, with no question of the
  lamp's waiting, a line whose
  speaker's head is down or up past that window (pitch outside
  `said_to_me::PITCH_DEG`) or looking away over the line is held (#7721,
  lamp-74ff, 18 Nov: the owner, head down talking at his phone just after
  an answer, was answered): the speaker is each look's one face read
  speaking or, none read speaking, its only face in view whose mouth was
  not read still, turned to the lamp or not (that lone face only while no
  other voice is in the conversation: a print under
  `same_voice::DIFFERENT_BELOW` against the conversation's, or a line of it
  that showed another person, `Heeding::another_person`, skips it, journaled
  `the lone face's pose skipped: another voice`; the Reviewer-lead's HOLD
  on #7726: an off-camera follow-up is not held by the pose of someone
  head down in view), and the line's pose is the
  median `pitch` and the most-read `looking` over its looks, so one level
  look among many down is still down
  (`SpeakingFaces::speaker_pose_between`); the eyes' lost marks (pitch 90
  degrees, `said_to_me::LOST_DEG`) are no pitch, and a pose unread lets the
  line out as `said to the lamp, in a conversation, the speaker's pose
  unread` (#6902: a head down may give no pitch; on lamp-74ff the mouth
  went unread in 1085 of 1125 looks); or
  when a face turned to the lamp is facing it
  (head pitch from 20 degrees up to 25 degrees down, `said_to_me::PITCH_DEG`
  as the eyes' `facing` window, and not looking away: the median `pitch`
  and the most-read `looking` of the one turned face read speaking over the
  line's looks, each look's from that face, with `LAMP_EYES_PITCH_GAZE` (a
  bystander turned to the lamp says nothing; two speaking faces give none),
  `SpeakingFaces::turned_pose_between`; not the newest look alone, #7891:
  head down to a phone at 40 degrees in three looks and 10 in the last was
  read facing; the eyes' lost marks stay a pitch here, outside the window;
  unknown blocks nothing) and is seen speaking it (one `yes` in a look of
  the line, `SpeakingFaces::seen_speaking_between`; a mouth never read is
  not seen speaking) while facing in at least 2 looks
  (`said_to_me::FACING_LOOKS`, `SpeakingFaces::turned_speaking_facing_looks`;
  #7891, lamp-74ff, 19 Nov 11:16, request 151: meeting talk across the
  table, no name and no window, was let through on one look), with 3 words
  or more, a question or an ask, and no second voice in the room since the
  lamp last spoke (the end of its last words) and within 180 s
  (`room_told::BUSY_ENDS_AFTER_US`; `said_to_me::Line::second_voice`, from
  `Heeding::second_voice_at`): an earlier line of more than 2 words that a
  face in view was read silent through with none read speaking (a voice
  with no mouth: a call's far side, a video, someone off camera; a lip
  smack heard as "Mm." is the face's own), or one two faces were seen
  speaking (a meeting across the lamp). Faces and looks only: product
  prints go to services (`LAMP_SAME_VOICE_FOR=services`), so no voice print
  is read; a mouth unread is no evidence. Facing then means nothing, as in
  a meeting or on a call with a screen (the first builder at 11:20 on
  #7891); the name in the words, the window, a yes awaited and a bare yes
  to the lamp's waiting question pass as before; or, out of the
  window, when the lamp still waits on its question
  (`said_to_me::Line::question_waits`: the thread's question asked no more
  than 120 s before, `said_to_me::QUESTION_WAITS`, the lamp's own wait for
  a read-back's answer, `services::PENDING_FOR`, measured from the start of
  the exchange as `Thread::lamp_asked_within` reads it; or a read-back or a
  skill's yes within its own wait) and the line is 2 words or fewer and a
  plain yes or a plain no (`services::plain_yes`, `services::plain_no`),
  whatever its face or pose (the first builder's ruling on #7698, "while
  the lamp is still waiting for the answer": lamp-06c1, 18 Nov, request 99,
  a one-word yes after a rename's read-back, held out of the window; let
  through as `said to the lamp, in a conversation`, `out of the window`; a
  bare yes with no question pending, or to a question asked longer ago
  than that, is held as before: the thread drops exchanges by count, not
  age, so an "Anything else?" would otherwise wait for hours, the
  Reviewer-lead's HOLD on #7705). Otherwise the face
  and the conversation are no sign, for every use of them in `attention`,
  and the journal says `request N: not said to the lamp, held: <reason>`
  (`not facing (pitch)`, `looking away`, `not facing in a conversation
  (pitch)`, `looking away in a conversation`, `no face seen speaking it`,
  `a short line`, `seen speaking facing in fewer than 2 looks`, `a second
  voice in the room`), followed by `; pitch <degrees>|unread, looking
  true|false|unread, <n> looks` (#7721; `<n>` the looks that gave the pose,
  out of the window too, where it was 0 or 1 before #7891), and out of the
  window `, seen speaking facing in <m>`, and when the lamp's newest words
  before the line asked a question, `, the lamp asked <s> s before` (the
  seconds since that exchange began, `Thread::lamp_asked_ago`, for a
  replay's `asked_s`, #7698). A line let through, in the window
  or out of it, has its own line, `request N: said to me: let through:
  <verdict>: <W> words, in the window|out of the window; pitch …, looking
  …, <n> looks[, seen speaking facing in <m>][, the lamp asked <s> s
  before] (LAMP_SAID_TO_ME)`; a short line (`said_to_me::SHORT_WORDS`
  words or fewer) standing in the window adds which input let it,
  `request N: said to me: a short line stands in the window by
  named|yes awaited|lamp_asked|seen_speaking|read_silent false
  (LAMP_SAID_TO_ME)` (`said_to_me::short_stood_by`, #7698). A tap, near or
  addressed still lets a line out.
  `LAMP_TURNED_FACE_SPEAKS` holds a subset of it. Risk: someone at the lamp
  whose mouth the eyes cannot read, or who says one word that is no
  question, needs its name; out of the window someone whose mouth is read
  speaking in only one look, or whose mouth the eyes read still through a
  line of their own, needs its name for the next 180 s or until the lamp
  speaks. Open (#7891, #7721): in the window a line whose looks are all lost
  marks or give no pitch still passes as `the speaker's pose unread`, until
  the head-down lines of the row are counted.
- **A held line is no reply to the lamp's news**
  (`LAMP_NEWS_REPLY_HEEDS_HELD=on`, #8383; off unless set, on in the
  product's `lamp-voice`, #8383's switch-on). The hold above
  clears only the line's face and conversation signs, and the rule's
  `AFTER_NEWS` (the first thing said within 180 s after the lamp's own
  news, in a room not busy) reads neither: on lamp-74ff on 23 Nov at
  08:40:35, request 22, 2 words in the window, 0 looks, 0 faces, its name
  heard at 0.929 (held with #8103), was answered as the news's reply. With
  the switch, a line `said_to_me` held (`Attention::said_held`) is not let
  out as `AFTER_NEWS`: it is judged by the rules after it as any other line
  (`ABOUT_ITS_WORK` still reads its words), and the news's one reply is
  spent all the same. The journal says `request N: the first thing said
  after the lamp's own news, but said_to_me held it: not a reply
  (LAMP_NEWS_REPLY_HEEDS_HELD)`. Cost: a real reply to the news that
  `said_to_me` holds (no name, no look, no question waiting) goes
  unanswered. The replay (`crate::replay`) reads only `said_to_me`, so it
  is the same either way.
- **The news's reply may be new work** (#8701; no switch, wherever work
  can be handed over, `tools.tasks`). Right after the lamp told a finished
  task's news, "Hey Lamp, plan a simple three-day trip to Hoi An and write
  it up as a short list." was let out as `AFTER_NEWS` and answered by the
  lamp itself, with no `start_agent_task`, 2 times in 5: the news's words,
  still in this route's history, made it read as a follow-up to that
  result. A line let out as `AFTER_NEWS` and still played
  (`Attention::played_after_news`, `Heeding::after_news_note_for`) is asked
  with `worker::AFTER_NEWS_NOTE` beside its words
  (`Engine::noting_after_news`): a reply to the news (a thanks, a question
  about that result) is answered as before; new work (plan, research,
  write, make) is a new request, handed over with `start_agent_task` as any
  other. The verdict is unchanged. The journal says `request N: the first
  thing said after the lamp's own news: the model is told a new request in
  it is handed over as any other`. While `ask_agent` is offered
  (`LAMP_HARD_ASKS_TO_AGENT=on`), the note is `worker::AFTER_NEWS_ASK_NOTE`
  instead, with First's tie-break (#9961, 10 Dec) for new work alone (to
  plan, research, write or make something): an answer told in words (a plan,
  research, working something out) goes to `ask_agent`, work that makes or
  changes something (a file, a message, a booking, code) to
  `start_agent_task`; a quick fact, small talk or the lamp's own controls
  stay the lamp's, as always. Tests:
  `a_new_request_right_after_the_news_is_told_the_note_and_handed_over`,
  `a_reply_right_after_the_news_is_told_the_note_and_answered`,
  `the_first_line_after_the_news_earns_the_after_news_note`.
- **New work right after the news is handed over in code**
  (`LAMP_TASKS_AFTER_NEWS=on`, #8701; on in the product's
  `lamp-voice.service`; only where work can be handed over, `tools.tasks`;
  passed to the second worker only; not while `ask_agent` is offered,
  `LAMP_HARD_ASKS_TO_AGENT=on`, where a plan or research asked is
  `ask_agent`'s by First's tie-break on #9961 and the model chooses, told
  `worker::AFTER_NEWS_ASK_NOTE`). With the note alone, on lamp-ee17 on
  27 Nov, 2 of 5 fair tries still went wrong: "compare three robot vacuums
  under 300 dollars and tell me which to buy" was answered with no call,
  and "find this week's main AI news and summarise it in five points" with
  the model's own `web_search`. In another try (read from ee17's memory)
  that ask got a spoken read-back, "I'll have the lamp research … Shall I
  start it?", with no call and nothing prepared: it names no agent or
  computer, so the read-back catch (`agent_tasks::speaks_a_read_back`)
  never asked again. With the switch, round 1 of such a line is
  sent with `tool_choice` naming `start_agent_task`
  (`worker::after_news_asks`, the same force as `LAMP_TASKS_NAMED_ASK`'s,
  last in the chain so a plainer force such as a timer's wins). It is
  forced only when both hold:
  - the line is the first after the news: `worker::AFTER_NEWS_NOTE` was
    put among its notes by code (`Heeding::after_news_note_for`), since the
    lamp's last answer or call. A noise cut-in of one word or none before
    it does not take that place (`attention::noise_after_news`; a one-word
    reply such as "Thanks." does). The same words on any other line are
    asked as before;
  - its words ask for new agent-shaped work
    (`agent_tasks::new_work_after_news`): one sentence opens, after only a
    greeting, the lamp's name or the asking ("can you", "I want you to",
    "please", "now"), with a work verb (research, compare, find, search,
    summarise, plan, write, draft, gather, investigate, analyse, outline,
    list, "look up", "look into", "dig into", "put together", "draw up"),
    or with make, create or build followed by a thing ("make me a four
    week study plan …", "build us a reading list …": "me" or "us" at most,
    then "a" or "an", and no reminder, alarm, timer, note, light, scene,
    joke, cup, coffee, tea or appointment, so "make the light warmer",
    "make me a reminder …", "make me a cup of coffee" and "make an
    appointment with the dentist" stay the lamp's own), with at least 5
    content words from that
    verb on; and no word ties it back to the news or takes the work back
    ("again", "the rest", "you just", "you said", "it said", "the report",
    "the result", "the answer", "the news", "don't", "not", "never");
    and the line is no quick lookup of the lamp's own
    (`agent_tasks::own_lookup_after_news`, the Reviewer-lead's P2 on
    #8809; the start tool's description and the prompt keep the time, the
    weather and a quick fact the lamp's too): the weather ("weather",
    "forecast", "temperature", "rain"), the time or the date ("what time",
    "time in", "the time", "what date", "the date", "what day"), a headline
    ("headline", "the news"), or a quick fact ("what is", "what's", "who
    is", "how many", "how far", "how old", "how tall", "capital of",
    "spell", "define", "meaning of", "convert", "exchange rate"), unless
    the line also asks for several steps ("summarise", "compare", "list",
    "write", "draft", "plan", "outline", "research", "analyse",
    "investigate", "gather", "points", "options"), a word not said right
    after "I" or "we" ("I'm", "we're", "I'll", "we'll", "I'd", "we'd"), so
    the person's own plan is no ask (Twelve's P2 on #8809). So "can you
    look up the weather in Hanoi tomorrow morning?", "can you look up the
    weather report for Hanoi tomorrow?", "look up the forecast for Sapa, I
    plan to go hiking tomorrow", "find out what time it is in Tokyo right
    now" and "look up today's top news headline for me" are the model's,
    while "find this week's main AI news and summarise it in five points"
    is still forced;
  - and the line asks for nothing made up to enjoy
    (`agent_tasks::AFTER_NEWS_CREATIVE`, Twelve's P3 on #8809, rule 8): a
    poem, story, song, lullaby, joke, haiku, riddle, limerick or rhyme
    ("write me a short poem about autumn", "write a story about a dragon
    for my daughter") is the lamp's own to say, not an agent's read-back.
    "What did it say about Spain?", "read me the rest", "did you find
    anything about Spain?", "write that down", "what time is it?" and a
    thanks are the model's, as before. English words only.

  Known slips, all on the safe side (Twelve's P3s on #8809): a research
  ask that also says "the news" ("find the news about the election and
  summarise it in five points"), "not" ("compare laptops that are not too
  heavy under 800 dollars"), a quick-fact word with no several-steps word
  ("research what's the best robot vacuum under 300 dollars") or a
  creative word ("research the story of …") is not forced: the model may
  still hand it over with the note alone. 51d9ab0f57 alone does not
  compile (`has_tasks` comes in e319b2feab), which matters only when
  bisecting.

  The model still writes the task and `who`; the read-back, the yes and
  `confirm_agent_task` follow as for any hand-over. The round after the
  call is not forced. No extra chat round: the force rides on round 1, so
  the common path costs nothing (a forced round is one tool call, then the
  read-back round any hand-over has). Round 1's journal line names the
  forced function. Off, nothing is forced and only the note is told. Tests:
  `new_work_after_the_news_is_told_from_a_reply_about_it`,
  `new_work_said_right_after_the_news_makes_the_first_round_call_start_agent_task`,
  `new_work_right_after_the_news_is_forced_as_this_route_asks_it`,
  `the_spoken_offer_with_nothing_prepared_after_the_news_is_asked_forced`.
- **Only the first line after the lamp's question skips its look**
  (`LAMP_ASKED_LOOKS=on`, #8395; inert without `LAMP_SAID_TO_ME`). On
  lamp-74ff on 23 Nov 16:09-16:21, in a meeting, lines looking away were
  let in as `said to the lamp, in a conversation` because the lamp's
  newest kept line ended in `?`, asked 16.5 to 423.1 s before: the thread's
  question has no clock, and the window is renewed by every answered line.
  With the switch the question lets a line in the window skip the pitch
  and look checks only when the line is the first with words judged after
  the lamp's words ended (`Heeding::said_until_us`; `Heeding::asked_line_after`
  remembers the end a line was last judged after) and it began within 20 s
  of that end (`follows_on::WITHIN_US` by `follows_on::due`;
  `said_to_me::Line::first_after_asked`, `Line::asked_lets_in`). A line
  going on from the one that took that pass (`continues_from`: an answer
  the lamp cut and takes up again, `LAMP_CUT_KEEPS_NAME`) keeps it
  (`Heeding::asked_first`; the first builder's P2 on #8416). Any other later
  line, or one answering an older question, is judged as a line with no
  question waiting: looking away is `held: looking away in a conversation`
  (#7726's rule), head down or up `held: not facing in a conversation
  (pitch)`, and the journal's pose adds `, not the first line within 20 s
  of the lamp's words: its look counts (LAMP_ASKED_LOOKS)`. The name, a yes
  awaited, a look at the lamp, a pose unread and `LAMP_NAME_SIGN_TIED`'s one
  no-look answer (fresh `question_waits`, 120 s from the question's start)
  are as before. Off unless set; the product switch-on waits for a ROW on
  lamp-52e6. Risk: a reply said looking away to a question more than 20 s
  after the lamp's words ended, or a second reply looking away, needs a
  look or the name. The 0-word wake that opened the 16:17 run is #8114's.
- **In a conversation no camera sign holds a line alone**
  (`LAMP_FOLLOW_UPS=on`, the product owner's rules of 25 Nov 2026 on #7570;
  on in the product's `lamp-voice`; inert without `LAMP_SAID_TO_ME`). On
  lamp-74ff that evening, on stable 16031, the owner's follow-ups were held
  `looking away in a conversation` at pitch -15, all 40 looks reading away,
  while they looked straight at the lamp, and `no look in a conversation`
  while the camera saw no face; Sixth's count that afternoon had 18
  follow-ups held by the camera, 8 of them the first line after an answer.
  The camera's look, pose and mouth are not reliable enough to decide alone.
  With the switch, `said_to_me::judge` lets a line in the window out first,
  as `said to the lamp, in a conversation, looking or not: no camera sign
  holds it alone (LAMP_FOLLOW_UPS)` (`Said::FollowUp`), before the no-look,
  pitch, look and short-and-silent checks above and `LAMP_ASKED_LOOKS`'s
  pass; a second voice read from faces and looks alone holds nothing there.
  Only another voice than the conversation's holds it
  (`said_to_me::Line::another_voice`: the line's print under
  `same_voice::DIFFERENT_BELOW` against the conversation's, or a line of it
  that showed another person; a print not come yet is no other voice), and
  such a line is judged by the checks above. **The prints read there are
  the join's** (`Heeding::window_voices`): the product sets
  `LAMP_SAME_VOICE_FOR=services`, so the second worker's `Heeding::voices`
  is `None`, and with `LAMP_FOLLOW_UPS` the window reads the prints the join
  of cut words reads (`Heeding::join_voices`; with `LAMP_JOIN_SAME_VOICE=on`,
  as the product runs, the services' prints or in the private room the
  join's own, every heard line printed, in RAM). Before, `another_voice` was
  there only `another_person`, which the product sets only when two faces
  were seen speaking an earlier line of the conversation, a camera sign, and
  TV, room talk or a third person in the window was let out to the model
  (Twelve's P2 on #8656). On lamp-74ff on 25 Nov, with prints read there (a
  trial with `LAMP_SAME_VOICE_FOR` unset, the same bar), the played room-talk
  set went from 19 to 25 of 27 as it should, and none of 17 follow-ups in the
  person's own voice was held. A line under 1.5 s
  (`same_voice::LEAST_SAMPLES`) or begun over the lamp's voice has no print,
  so it is no other voice. Nothing else reads these prints for whom the lamp
  answers: memory and the services are as before.
  The window is then 20 s from the end of the lamp's words in a room not
  busy as in a busy one (the owner's "about 20 s after the lamp answers";
  `thread_window_kept`): the thread's 45 s from the answer's start
  (`crate::thread::GOING_ON_FOR`) counts only where the lamp said no words,
  or while a skill's yes is awaited (from its say-back's end, #6749), and
  the journal says `the thread's 45 s from the answer's start don't count,
  only 20 s from the end of the lamp's words (LAMP_FOLLOW_UPS)` where they
  would have. On lamp-74ff after #8656, "And of Argentina?" 35 s after a
  short answer was answered by the thread's 45 s. The answer to a line let
  out renews the window, since the product sets neither
  `LAMP_GOING_ON_NOT_OWN` nor `LAMP_UNTIED_GOING_ON`. In a busy room the
  conversation goes on 20 s from the end of the lamp's words
  (`FOLLOW_UPS_GOING_ON_FOR`, `follows_on::WITHIN_US`), not 15
  (`BUSY_GOING_ON_FOR`), and the journal's `no conversation going on` says
  `where it goes on 20 s`. A short line let out so stands `by follow_ups`.
  Out of the window nothing changes. Risk: talk in the person's own voice
  to someone else in the window reaches the model, and so does a line under
  1.5 s by someone else; an answer to it keeps the window open. The row
  counts it: the lead's two-way legs (#7570, 18:25), and Twelve's quiet-room
  legs on #8656 (TV or a third voice 25 to 40 s after an answer, and a
  two-turn TV exchange). The product doesn't set the next switch since
  #8839 (27 Nov 2026): a line begun over the lamp's own answer is a
  follow-up like any line in the 20 s, with no look and no test of its
  words, by the product owner's rule of 26 Nov. With
  `LAMP_FOLLOW_UPS_AFTER_THE_ANSWER=on` (the product owner, 26 Nov 2026,
  earlier that day), a line begun over the lamp's own answer
  takes no follow-up pass and is judged as before
  (`Heeding::over_the_answer_no_follow_up`). With no look, its words decide
  both look-free doors, the one cut-in and the one answer to the lamp's
  waiting question: a line tied to the exchange under way
  (`untied_going_on::tied_read`), a correction of what was asked
  (`untied_going_on::corrects`: "No, I meant Spain."), a question about what
  is said (`untied_going_on::asks_about_it`: "Hold on, why did she leave the
  village?"), or, with the lamp's question asked, a short reply
  (`untied_going_on::a_short_reply`) may take
  them (`said_to_me::Line::cut_in_tied`); any other is held, the first such
  line too (`said_to_me::Line::cut_in_held`). Such a line has no voice
  print, so the window could never call it another voice. On lamp-74ff on
  26 Nov, October's two-person battery let 41 lines of two people's talk
  over the lamp's answers through as follow-ups, and 40 were answered; with
  every look-free line over the answer held, the asker's own follow-ups and
  corrections were held too (Sixth's row on lamp-52e6, 0 of 3 and 0 of 2).
  With the words alone, the asker's questions about the story were held (0
  of 3), sharing no word with the thread before the answer ends, and a room
  line about "the store" was let out by the stem of "story"; hence the
  question form, and a prefix tie only for a word that runs on two letters
  or more (`untied_going_on::PREFIX_RUNS_ON`).
- **Who spoke a line, from the looks its mouth was read**
  (`LAMP_SPEAKING_READ_LOOKS=on`, #7442, #7419). A face is a line's speaker
  when it read `yes` in at least half of the line's looks
  (`speaking_faces::half_of`); a look where the eyes tracked it but left its
  mouth `unknown` counted against it, so a face read `yes` 3 times, `no` 3
  and unread twice in 8 looks was journaled `no face was seen speaking it`
  while the faces topic had it speaking (Seventh: 21 of 23 such lines had
  the mark). With the switch the half is of the looks its mouth was read
  (`speaking_faces::half_of_read`); a face out of view still counts
  against it and 3 looks are still needed. Every reader of
  `SpeakingFaces::speakers`, `speakers_with_boot`, `turned_speakers` and
  `turned_speakers_with_boot` (the near-facing admission, the carry by the
  same speaker) takes it; for a turned face the looks that say nothing are
  those where it was turned with its mouth unread.
- **Two faces must stay to make the room busy** (`LAMP_TWO_FACES_HELD=on`,
  with `LAMP_NAME_OR_FOLLOW_UP`; Sixth's plan under the 24 Oct freeze). A
  thread of the worker's own reads every look the eyes publish
  (`humans/faces/tracked`) as it comes and keeps the last 2.5 s of them
  (`worker::FacesHeld`, `FACES_KEPT_MS`, at most 16). Each look is dated
  by its `header.at_us`, the eyes' `lamp_ipc::monotonic_us`: the
  system-wide monotonic clock the voice reads too (reviewer-two on #3355).
  Its age, expiry and span checks use only that clock, so a wall-clock
  step cannot fabricate a longer held span. The bus still applies its
  wall-clock expiry before delivering a look; these helper checks do not
  establish that live delivery is unaffected by a wall-clock step.
  The eyes look every 250 ms with a face to follow, 500 ms with one face
  sat still and 600 ms with nobody (`LOOK_EVERY`, `STEADY_EVERY`,
  `GLANCE_EVERY` in `lamp-eyes`). Spanning at least 1.5 s needs 7, 4 and
  4 looks at those respective paces; four 600 ms looks span 1.8 s. The
  rule uses elapsed time rather than a fixed four-look count. At a line's
  verdict, two faces make the room busy only when the newest look, not
  over 1 s old nor expired (its `expires_ms` and the bus's grace), sees
  two or more and at least 3 of the kept looks did, spanning 1.5 s or more
  (`TWO_FACES_LOOKS`, `TWO_FACES_FOR_MS`). A look already over 1 s old or
  expired when taken is refused, so a look delivered late gets no time
  back. A gap over 1 s between looks, a look dated before the last one
  kept or ahead of now, or a missing or expired newest look drops
  everything kept (`LOOK_GAP_MS`), and so does a privacy change, closed or
  reopened: after it, a look dated at or before it, or taken across it, is
  refused, so looks queued before it never come back (reviewer-two's
  HOLDs on #3355). Two faces held between lines make the first line's
  room busy. One look with two faces (a passer-by, a misread, a photo
  frame), a second face that has left, or two faces for under 1.5 s leave
  the room as it was. A first version sampled the newest look once per
  line, which made it 3 lines of 4 (the coordinator's finding on #3355).
  Held talk, talk past the lamp, another voice and the same speaker's
  carry are unchanged. Off, one look is enough, as before. If the looks
  cannot be subscribed to, two faces make no room busy, said once.
- **The owner named by default in a reply** (always on,
  #3884, the first builder's call on 28 Oct): with `LAMP_PERSON_NAME`, each
  reply is told the person speaking is most likely the one who set the lamp
  up (`person::by_default`), unless there is a sign of someone else now
  (`person::someone_else_now`): another voice in the conversation (the
  rule's own `another_person`, told through `Heeding::telling_another_voice`),
  more than one face in view, one face the eyes don't know as the owner, or
  the eyes knowing someone else. No face in view, or no look, is nobody
  known at the lamp and holds the name back too, unless the eyes knew the
  owner's face lately (8 s, `known_faces::known_lately`: the owner just
  looking away) or the line is carried as theirs (B5186, 10 Nov: with
  nobody in view an off-camera "what's my name?" was told the owner's typed
  name). The private room (`LAMP_PRIVATE_ROOM`) changes none of it. The
  journal says why the owner was named and where the name came from
  (typed at setup, or kept with their face), never the name. For the reply only: the line's scope, memory and every keep,
  recall and forget stay as the rule below decides. On lamp-29e7 (8250) the
  owner alone at the lamp right after setup asked "what's my name?" and was
  not answered: the camera read their mouth speaking on 2 of 18 lines, so no
  rule needing a face seen speaking could carry it. A lamp set up by voice
  has no typed name: there the owner is the name `remember_my_face` saved
  with the face that ended "who you are", kept as `owner` in the onboarding
  file (`onboarding::owner_of`; a face saved once the step is done, a
  guest's, never changes it; the face asked for once more after a setup
  that ended with the name only sets it only when saved under the name told
  at setup ([onboarding.md](onboarding.md), "The face asked for once more",
  #5139), and a reset wipes it with the file), and named
  only while the eyes still know that person (`known_faces::still_known`,
  `{"list":true}`), refreshed every 10 s on a thread of its own
  (`known_faces::keep_owner_fresh`), so no reply waits on the eyes. With
  neither name there is no owner and no reply is named; the journal says so
  once, at the first reply of each stretch with none ("lamp-voice second: no
  owner: nobody to name by default (LAMP_PERSON_NAME_BY_DEFAULT)", #5139:
  on a tester's lamp-0c4e on 3 Nov it was skipped with no word). Any face
  forgotten by voice, whoever's, clears it at once
  (`known_faces::owner_forgotten`) and the walk drops the mark from the file;
  one the eyes answer they no longer know (removed in the app, or any other
  way) loses the mark at the next refresh, so a later face saved under that
  name is never taken for the owner (the eyes' ids can't tell the two apart:
  a forgotten name gets the same id back); a whole redo or a reset drops it
  too. A rename of the owner's own face is no forget: a `remember_my_face`
  with `replace` while an owner is kept (`known_faces::OwnerRename`) is
  counted in flight before the eyes are asked, and the owner moves to B
  only when the eyes answer that they kept the face under B and that the
  one person they replaced for it was the owner A (`"replaced":["A"]`,
  any case; [eyes.md](eyes.md)): `onboarding::owner_renamed`, a mailbox
  line the walk takes only while the owner is still A (the rest of the
  file is kept), and it is named as B at once. Anything else moves
  nothing: a refusal, `replaced` empty, naming someone else or two
  people, not a list of names, or missing, as from eyes older than this
  build (fail closed). The move is decided on the reply itself, with no
  list asked of the eyes, and the rename stops counting in flight once
  answered, so a refresh drops an owner the eyes no longer know as
  before. `replaced` is read by the voice only: it is never in what the
  model is told, and the journal names nobody, only whether the owner
  moved ("lamp-voice: a rename of the setup owner's face moved the
  owner: …") or not, with how many the eyes replaced ("… moved no owner:
  the eyes replaced N people, not the owner alone", or "… did not say
  whom they replaced"). Before this the voice took a
  list after the save that knew B and not A as the owner's rename, so an
  owner removed in the app, then a visitor's own rename to B within 10 s,
  gave B the owner's authority (Reviewer-three's P1 on #5149). A refresh while a rename is in flight, or one that
  overlapped its end, drops nothing and leaves the owner as it was, and a
  refresh's drop names the owner it drops (`onboarding::owner_gone`), so
  one that read A before the walk committed the move is let go. On a
  tester's lamp on 3 Nov a face saved at setup under a misheard name A and
  renamed to B lost the owner at the next refresh, and the lamp said it did
  not know their name yet. Names match as the eyes match them, in any case. The name kept is the one the eyes
  kept (`remembered`). With a typed name too, the owner is kept as well, and
  a face the eyes know under either name is the owner's, matched by memory
  person id (`person::by_default_owner`, `known_faces::memory_person`); the
  reply is told the typed name. An app user who typed "Minh Nguyen" and said
  "Minh" at "What should I call you?" had their face kept under "Minh", so
  every turn the eyes knew them read as "a known face that isn't theirs" and
  the name was held back and taken out of the lamp's lines on each one (the
  onboarding forgets report, 30 Oct). A different known person, two faces,
  an unknown face or another voice still holds it back, with one exception:
  a line carried as the owner's conversation going on
  (`LAMP_CONVERSATION_CARRIES`, `ScopeLease::carried_for`: no face seen
  speaking it, no face but theirs in any look through it, their face in
  view through it or within 5 s before it began, `CARRY_UNSEEN_WITHIN`, and
  their own last exchange within 45 s) keeps the name through one face the eyes don't
  name just now, a recognition slip (a missed check, a track found again).
  Two faces, another voice or a known face that isn't theirs still holds
  it back on a carried line, and a line not carried, or carried for
  someone else, is as before. The reply only, as the carry: nothing is kept,
  recalled or forgotten on it. On lamp-29e7 (8474, 29 Oct) the owner, set up by voice,
  asked who they were and was told the lamp remembered no name: no name
  source reached the reply (#4118). While someone else may be speaking, the
name is also taken out of the lamp's own earlier lines the reply is given
(its "You:" lines in the thread and its side of each exchange; the
person's words are theirs), said as "(their name)", and the reply is told
that marks a name held back, never to be said (`person::without_name`,
`person::HELD_BACK_NOTE`). Asked who they are, it says it can't see their
face well enough to be sure who it is right now, never that it doesn't
know their name, asks for no name and no face, and says a name only if
they tell it now: on lamp-74ff (19 Nov) it said "I don't know your name
yet" while only holding a known name back (the sticky plan's owner on
#7933, 20 Nov). Taken are the whole name, its words in order,
NFC and case aside, for a name of more words, and one word of it alone only
as written in the name, capitalised the same, where it can't be a
sentence's own first word, so "I will" and "Will it rain?" stay for an
owner named Will, and a Vietnamese name's syllables stay in everyday
words. On lamp-52e6 (29 Oct, two faces in view) the rule held the name
back 3 times, yet the lamp said it in 2 of the answers, from its own
earlier ones. The memory note and a recall's answer are not taken from: a
room fact naming the owner can still reach the reply. The faces are counted over the
eyes' looks of the last 3 s (`known_faces::most_faces_lately`), not their
newest look alone: in the same run, with two faces in 36 of 37 looks, one
reply read a look with none and named the owner. The count is the most
faces seen in at least two of those looks, so one look that saw a second
face that isn't there never makes one person two (lamp-52e6, 29 Oct 16:52,
With `LAMP_FACES_AT_DESK_ONLY=on` (on in the product) a look counts only
the faces of people at the desk (`known_faces::people_at_lamp`, [eyes.md](eyes.md),
"Who counts as someone at the lamp"): on lamp-a0ae (2 Nov) tiny, unsure
faces far behind the owner held the name back on 51 of 79 turns. The
decision line `the owner is not named by default: WHY [faces counted ...;
dropped ...]` gives the deciding look's faces' sizes and confidence, with the
switch on or a face dropped. A face not counted that read speaking in the
last 10 s holds the name back (`a face not at the desk seen speaking`,
`known_faces::spoke_not_at_desk_lately`): a far guest who is the only voice.
the one screen face read as two). The face the eyes know is read from their
known file while it is at most 8 s old (`known_faces::known_lately`): the
eyes rewrite it at each check, every 2–3 s, and remove it as soon as the
near face matches nobody, so `known_now`'s read, then 3 s (4 s,
`lamp_msgs::known::FRESH`, since #7146), took a file still
there for nobody (16:49, "an unknown face in view" with the file present;
#4118). On lamp-29e7 on 8545 (29 Oct) the owner,
4.5 minutes after setup, asked "can you remember my name?" and was told
"You haven't told me your name yet": their own answer had left the recent
exchanges, and the note then said "not to answer" and named only "who they
are". It now tells the model to say the name when asked who they are, what
their name is, or whether the lamp knows or remembers it, and a reply told
it says so in the journal, without the name ("the owner is named by default
to this reply"). The eyes' list is asked with up to 3 s to answer, off any
reply's path; eyes reached but slow to answer take nothing back (the mark
stands), and eyes that can't be reached at all name nobody, as before. Without a name, or off: nothing. `the owner is not named by default: WHY` in the journal when a
  sign holds.
- **A line is a known person's only when their own face was seen speaking
  it** (`LAMP_PERSON_SCOPE_SEEN=on`; with `LAMP_SECOND_SPEAKING_FACE`). Off,
  a line admitted as the known person's is narrowed to the room only when
  another face is seen speaking it (`speaking_faces::someone_elses`), so
  with the owner silent in view an off-camera line is theirs: their
  `forget_everything`, their observations (`FinishedExchange::whose`), and
  a late look's keep (reviewer-three's P1 and P2 on #3435, Second's case).
  With the switch, one rule, `speaking_faces::not_theirs`, decides both the
  line's own admission and a late look's keeper: theirs only when their
  face alone was seen speaking it (`seen_saying`), each face id read with
  the eyes' boot, the known face's too (`speakers_with_boot`,
  `known_with_boot`, as the held forget's sight, #3037), so after the eyes
  restart a reused `f1` is not the known person's (Second's P1 on #3437),
  else the room's. One thing more for such a line: when no face was seen
  speaking it and the known face, theirs, was the only face in view through
  it, in at least 3 of the eyes' looks, read speaking in at least one and
  still in under half (`SpeakingFaces::alone_in_view`,
  `speaking_faces::named_alone`), its reply is told their name
  (`ScopeLease::named_for_reply`, the `known_faces::note` line and the typed
  name) and nothing else: its scope, memory, thread and every keep, recall
  and forget stay the room's (reviewer-three's P2 on #4090: a partner off
  camera while the owner nods), and a mouth only ever unread names no one
  (the Reviewer-lead's P1). `request N: no face was seen speaking it
  (LAMP_PERSON_SCOPE_SEEN), the known person's face alone in view: kept as
  the room's, its reply told their name`. On lamp-3e83 (stable 8163, 28 Oct
  16:30) the owner alone at the lamp had about half their lines read with no
  face speaking, and the lamp lost their name. Else: `request
  N: no face was seen speaking it (LAMP_PERSON_SCOPE_SEEN) [L looks, O with
  one face; the known face in K, read speaking in Y, still in S, unread in U]:
  told and kept as the room's`, the counts saying why (lamp-29e7, 28 Oct:
  18 of 20 lines so, with nothing to say why; `SpeakingFaces::sight_told`).
  A face seen speaking that is the known face itself, kept as the room's,
  says the eyes' known file named someone else when read (29e7's request 35,
  just after the file changed), or that no known face was read for this boot. A face seen speaking it gets one line too, by passing id
  only, never a name or the words (`speaking_faces::seen_speaking_note`):
  `request N: seen speaking it: the known person's face (id K): told and
  kept as theirs`, `request N: seen speaking it: a face not the known
  person's (id F): told and kept as the room's`, or with more than one,
  `request N: seen speaking it: 2 faces (ids F, K): told and kept as the
  room's`, so with two faces in view the journal says which one a line
  went to (#3699). A face the eyes say `follows` a lost passing id (their
  `LAMP_FACE_KNOWN_HOLD=on` and `LAMP_FACE_REFOUND=on`, both on in the
  product's eyes since C65, #4885, eyes.md "The followed id") is that face (and a line ending while the eyes mark their
  hold unsure, `LAMP_FACE_KNOWN_UNSURE=on`, waits up to 1 s for a print:
  then the known file as it stands, or the room's at the bound, #5738,
  eyes.md "Unsure until a print"), but only on the eyes' word as of the line's
  end: each link said in their looks up to it, kept as a chain (longer
  than the eyes, which drop a link 1.5 s after the old id was lost: the
  voice keeps it for the 30 s of looks it keeps unless a look cuts it), so a face re-found twice in a line (`f15` to `f16` to `f17`,
  the eyes saying only the last hop by its end; lamp-52e6, #4966) is one
  face, and each link ended by a later look, its old id in view again or
  its new id in view without the link said (`Looks::links_at`, the
  Reviewer-lead's P1 on #4917: a link the eyes ended is gone at once). Under
  those links the old id's looks count as the new id's for
  `speakers_with_boot` and `no_other_face_in_view`, and a look with two
  faces in it is never one face. The known face is never mapped through a
  link when read (`known_with_boot`): only the eyes' file moves it to the
  new id, once a print of it passes their hold's bar. A link is position
  only, and someone else may sit where they were, so before the eyes'
  print decides the line is not theirs. When the eyes' links at the
  line's end still say a new id follows the known face, `line_sight`
  waits for that print (`known_once_decided`, #4966, the Reviewer-lead's
  P2 on #4967): it reads the known file again every 100 ms, at most 1 s
  past the line's end (`FOLLOW_DECIDED_WITHIN`: the eyes check a new near
  id at most 0.5 s after their last check, `REFOUND_RETRY`, then a 152 ms
  print, then the file). The file moved to the new id makes the line
  theirs; still on the old id at the bound, or gone, the room's. Nothing
  waits when no follow of the known face is pending. So a line across a turn away
  and back is one face's to `not_theirs` and `no_other_face_in_view`, not
  two; with the eyes' switches off no link is said and nothing changes. Every person scope taken from a line reads the lease this
  narrows (`remember::forget_everything` and `forget_face_memory`, the
  thread's exchanges, `tools.rs`' `keeper_within` and `run_scoped_for`), and
  a narrowed lease never widens (`ScopeLease::late_open`). Risk: an owner
  whose speaking read misses gets the room's scope for that line (alone
  in view, at most its reply told their name), so a
  personal keep or forget is not done as theirs: `forget_everything`
  refuses, and a keep is the room's, or withheld with
  `LAMP_MEMORY_PERSONAL_NEEDS_FACE`.
  **Within their conversation** (`LAMP_CONVERSATION_CARRIES=on`, #4339):
  such a line no face was seen speaking stays the conversation's, not the
  room's, when all of these hold: the newest exchange before it is theirs
  and began within 45 s (`Thread::going_on_with`; a room's exchange whose
  line `named_alone` named for their face, or the one-face count
  (`LAMP_SECOND_NAME_ONE_FACE`) with their mouth read speaking in at least
  one look (`SpeakingFaces::read_speaking_in`; never a face read only still
  or unread), with the one-face rule's voice tracker there and no other
  voice known for it, opens their conversation for a **keep only**,
  `ScopeLease::named_for_conversation`, `Thread::lamp_for_named`,
  `Thread::going_on_how`; any later narrow, or another voice heard as the
  line is judged, takes it back: lamp-06c1, 5 Nov, S4, where the owner-only
  name rule kept a non-owner's opening line as the room's and her car line
  just after found no conversation of hers; Thirteen's P1 on #5448; and
  lamp-06c1, 6 Nov, stock 10538, S4 request 291, her face alone in 9 of 9
  looks, read speaking in 1 and still in 7, so never `named_alone`, and her
  car line 292 was not carried),
  the eyes' looks fell in
  it and none tracked a face but theirs (`SpeakingFaces::no_other_face_in_view`;
  no look, a stalled eye or a covered camera, is not), their face was in
  view through it or within 5 s before it began
  (`SpeakingFaces::face_seen_between`, `CARRY_UNSEEN_WITHIN`; an empty view
  from the start, or their face gone longer, is the room's: the lamp-memory
  owner's decision on #4479), and the thread's lock
  was free (a busy one is the room's). It is then carried
  (`ScopeLease::carry_conversation`) and read as a line held by a face's
  gap (`ScopeSnapshot::held`): told their thread and the exchanges before
  it, with no memory note, hits, recall, keep, forget or yes
  (`HELD_MEMORY_CALL`), and never journalled. A face seen speaking it,
  another face in view, a 45 s quiet or another person's exchange between
  narrows it to the room as before. A line admitted as the room's, the
  face cache naming nobody, is carried the same way into the known person's
  conversation going on (`Thread::going_on_with` names whose it is), when
  no face was seen speaking it, none but theirs was in view and theirs was
  within the same 5 s: `request N:
  admitted as the room's, no face seen speaking it, in a known person's
  conversation going on, no other face in view: told from that
  conversation, never memory's (LAMP_CONVERSATION_CARRIES)`. A line
  admitted as another known person's is never carried into someone else's.
  On lamp-3e83 (29 Oct) one such line dropped to the room's, the chat saw
  16, then 4, then 16 messages, and the lamp asked its question again; on
  lamp-06c1 (29 Oct) 13 of 68 turns with the person in view throughout
  were not theirs, 5 of them with no face line at all. Its exchange is never given to the running
  summary or a talk note. Risk, accepted: someone off camera, with no
  other sign, within those 5 s, is answered inside the conversation going
  on and can hear what was said in it and its running summary; they reach
  none of the person's saved memory. The
  journal: `request N: no face was seen speaking it, in their conversation
  going on, no other face in view: told from that conversation, never
  memory's (LAMP_CONVERSATION_CARRIES)`.
  **A skill's yes, from the lamp's question** (`LAMP_SKILL_YES_CARRY=on`,
  with `LAMP_CONVERSATION_CARRIES`; off by default, #7148): while a skill's
  yes is awaited after its say-back (`skill_write_yes::answer_awaited`,
  #6749 C), the carry's 45 s count from the end of that say-back as played
  (`skill_write_yes::played_until` and `asked_until`, from the played end
  `Did::Said` reports; `Thread::going_on_asked`), not from the start of
  the person's last exchange, when the say-back's exchange is still the
  newest; a say-back still playing counts from now. With no face found
  saying it, the line is read again by #7422's short-line rule
  (`SpeakingFaces::short_line_speakers_with_boot`,
  `second_provider::skill_yes_speakers`): a one-word yes their face was read
  saying in under three looks is theirs, seen, and another face's is that
  face's. Everything else of the carry stays (no other face in view, their
  face within 5 s, another face seen saying it, another person's exchange
  between, a later narrow or another voice). On lamp-9adf (build 13162,
  15 Nov) an agent's make took 34 to 42 s and its say-back about 30 s
  more, so the unseen "Yes." 36 to 40 s after it was past 45 s from the
  person's last exchange and kept as the room's, while #6749 C's thread
  window still held it open. Risk, as the carry's: an unseen yes, from the
  known face alone in view with no other voice, turns on a skill with code.
  Off: counted from the exchange, as before.
  **What `named_alone` means.** It is not "their mouth was seen saying
  it": no face was seen speaking the line (no face read speaking in at
  least half its looks), while their known face was the only face in view
  through it with at least one look of it read speaking and fewer than half
  read still. A nod or a smile fits; so does a partner off camera talking
  while they listen. The one-face count with one look read speaking is
  weaker still (any share read still). So a conversation opened only by such a line
  (`ScopeLease::carry_keep_only`, Heron's P2 on #5448) carries a later
  unseen line's **keep alone**, held for their own seen yes and written in
  their scope on it, with `LAMP_CONVERSATION_CARRIED_SAVES`: the line is
  told as the room's, held, never their thread, running summary, recall,
  note or hits, and runs no forget or yes; the journal says `opened only by
  a line named for them: its keep alone carried, held for their yes, told
  as the room's`. A conversation they opened in their own scope (#4339)
  carries as before.
  **A carried line's keep waits for their yes**
  (`LAMP_CONVERSATION_CARRIED_SAVES=on`, #4339, approved 30 Oct; the first
  builder's call on #4508): after either carry, `ScopeLease::save_carried`
  marks it, unless it was admitted held only by a face's gap. Then
  `remember` alone is declared (`withheld` gives
  `MEMORY_CALLS_BUT_REMEMBER`), but never written from the carried line:
  `hold_carried_keep` holds the call in `HeldForgets`, in RAM, for the
  carried person, and the model is told `remember::held_keep_told` ("Not
  kept yet … ask them once"). It stands only on a reply that asks
  (`remember::asks_about_keeping`), and runs only on their plain yes on the
  next spoken line within 60 s with their face seen saying it
  (`take_held_forget`, `LAMP_EYES_SPEAKING`); anything else drops it.
  The hold keeps the carried line's heard words (`HeldForget::line`); the
  yes's run marks its lease with them (`ScopeLease::release_held_keep`), so
  memory's route takes the yes as a yes to the lamp's offer about that line
  (`remember::heard::released`, also counted as offered by
  `LAMP_KEEP_QUIETLY`), though the offer was told as the room's. Before it
  (lamp-06c1, 6 Nov, C55) the route found no offer of theirs, took the
  line for a yes alone (`YES_ALONE`) and nothing was written.
  `same_voice_releases` is the hook for the same-voice follow-up. Without
  the eyes' speaking read nothing is held (`HELD_KEEP_REFUSED`).
  `keep_scoped` keeps the carried line out of the journal
  (`remember::held_by_gap`). Recall, note, hits, forgets, rules, faces and
  a yes stay refused with `HELD_MEMORY_CALL`. The journal: `request N:
  carried: a keep waits for their yes, their face seen saying it; no reads,
  forgets or yes (LAMP_CONVERSATION_CARRIED_SAVES)`.
  The switch is installed whether or not the eyes' reader starts; with no
  reader (the bus would not open) no face is seen, so every line is the
  room's and a late look gives no keeper: `no eyes read who spoke it
  (LAMP_PERSON_SCOPE_SEEN)` (reviewer-two's P2 on #3437). With
  `LAMP_SECOND_PREPARED`, a person-scoped line is not prepared on its early
  words (`prepared_on`): no memory, context or chat for them before its end
  is read; the final words are asked as ever, and a room's line still
  prepares (Second's P2 on #3437). Cost: the owner's own lines lose the
  early start too, even when their face is seen speaking (reviewer-three's
  P3 on #3437).
- **A one-face line hears its person's own reminders**
  (`LAMP_ONE_FACE_REMINDERS=on`, on in the product, the memory owner's call
  on 4 Nov; with `LAMP_PERSON_SCOPE_ONE_FACE`). On a line whose keep is a
  known person's by the one-face rule (`ScopeLease::kept_by_one_face`: their
  face the one face in view, none seen speaking it, no other voice heard, or
  named late on the same rule), `list_reminders`, `cancel_reminder` and
  `snooze_reminder` ask the Schedule as that person
  (`tools::schedule_whose::caller`), so they hear and change their own
  reminders and the room's, never another person's; memory's reads and
  every set call's asker stay the room's. On lamp-29e7 on 3 Nov the person's
  face was alone in 17 of 17 looks, read speaking in 0, and "What reminders
  do I have?" left out their own. A second face, an unknown face, another
  voice, a line narrowed after, or either switch off: the room's, as before.
  Known risk, accepted by the memory owner on 4 Nov: a voice not seen saying
  it, with the person's face alone in view, hears their reminders and may
  cancel or snooze them ([schedule.md](schedule.md), [switches.md](switches.md)).
- **A one-face line is read as its person's; its forgets need the mouth only with `LAMP_ONE_FACE_FORGETS_ON_YES` off**
  (`LAMP_PERSON_SCOPE_ONE_FACE_READS=on`, on in the product since 10 Nov, #5522; with
  `LAMP_PERSON_SCOPE_ONE_FACE` acted on, `Engine::reading_by_one_face`). A
  line the one-face rule takes is not narrowed at admission
  (`ScopeLease::read_by_one_face`): its chat is told their context, recall
  and hits read their scope, and its exchange goes in their thread and their
  record. Another voice heard as the line is judged still narrows it to the
  room's, keeps and all, and drops a chat begun on its early words. Every
  forget, and every yes granted as them, is refused by both runners
  (`one_face_refused`, before any hold) and by the memory route
  (`ScopeLease::forgets_need_mouth`, after the late look), and
  `forget_asker` gives such a line no asker. The one exception (the PM's
  cost ruling on #5627): a `forget` in a chat round that names exactly one
  kept thing of theirs is asked about once (`ask_once_forget`, before
  `one_face_refused`): held as a forget by that id (`HeldForget::one_face`)
  and the model told to ask "Shall I forget what you kept about …?" with
  the subject in their words, never the kept text (the Reviewer-lead's P2
  on #6673). Their
  yes on a later line within 30 s, the same session's same person
  (`keep_asker`), seen saying it or in the private room on a one-face line
  (or, with `LAMP_ONE_FACE_FORGETS_ON_YES`, on a line theirs by their face
  alone in view, `ScopeLease::in_view_by_one_face`, no face seen speaking
  it),
  judged by the model with no yes word list (its `forget` on that line,
  naming nothing else, `agree_held_forget`; the first builder's ruling on
  leg (e) of #7960's ROW) runs that forget by id, exactly as held, in
  their scope only; a line narrowed since forgets nothing and keeps it
  (`remember::AGREED_FORGET_NOT_NOW`) (`OneFaceForgetYes`,
  `ScopeLease::mark_forget_agreed`, which both runners and the memory route
  let through); a no, another line, another face or 30 s keeps it. A no
  with no forget word, or every forget word negated ("No, don't forget
  it.", `known_faces::refuses`), keeps it whatever the model calls, its
  `forget` answered with `remember::said_no_told`, and a line with a
  negated and an un-negated forget word is asked once more
  (`one_face_answer`, #8165). A plain yes (`agent_tasks::plain_yes_with`)
  to a last question that offered the forget alone, with no "or"
  (`remember::offers_only_forgetting`), runs it before round 1 though the model calls no forget, round 1 told
  it ran, and a no that is only a no (`known_faces::only_refuses`) is
  answered "Okay, I'll keep it." (`remember::KEPT_IT_LINE`) with no model
  round, in the owner's language only from its clip rendered ahead
  (`kept_line_clip`), else the model is told it is kept (#8185). A
  privacy switch change drops the held question (`Engine::privacy`).
  With `LAMP_ONE_FACE_FORGETS_ON_YES` (the memory owner's call of 30 Nov
  15:2x on #8654, "keep it simple, single user experience"), any forget or
  correction on any line its known person's (`ScopeLease::theirs_for_a_yes`:
  by sight or by one face, any number of faces in view) is held for their
  yes and runs on their plain yes, with no face count and no mouth check;
  off a one-face line it is held as called (`memory.md`). The one-face
  line's part, below, is as before.
  With `LAMP_ONE_FACE_FORGETS_ON_YES` (#8570, #8654, the memory owner's call of 27 Nov 14:11 that the mouth is
  not used for a forget or a correction; off in the product until the memory
  corpus gain), before
  `ask_once_forget`, `hold_on_face_yes` holds for one yes, on a line theirs
  by their face alone in view (`ScopeLease::in_view_by_one_face`), with or
  without the voice's own copy of the eyes' speaking (`forget_sight`, off
  in the product since #8791): `forget_everything` (unless these words ask for
  less), `forget_my_face`, a correction (`remember` with `replaces`) and a
  bare forget after their one-face keep, on a later line of theirs in the
  session within 60 s, as the forget of the kept id
  (`face_kept_id`: the memory route's `ONE_FACE_KEPT` mark, or else the
  second route's own, `HeldForgets::kept`, set by `mark_kept_by_face` from a
  plain keep's told id on a line by their face alone in view and ended by
  any memory call but a bare forget, the keep's own request included, as
  the memory route's mark is; row 8654 L2 at 2c7cdd0d21). A
  forget is bare with no `source_id` and either no `about` or one bare as
  `ask_once_forget` reads it (`bare_forget`,
  `remember::pick_forget`: an `about` of `""`, `[]` or a guess not heard is
  bare; row 8654 L2 at 6c76c3257f). With the switch on, a forget of any kind
  or a correction not held journals which check let it go, in machine words
  only (`face-hold: refused: no_scope | not_heard | gap_held |
  not_theirs | named | not_bare | everything_refused | no_mark |
  other_person | not_later | too_old | no_id | one_waits | stale (<call>)`),
  `face-hold: own_mark` when the own mark held it, `face-hold: ran: no_ask
  (<call>)` when a hold whose answer, said whole, asked nothing runs anyway
  at the turn's end (the memory owner's call Q1 of 1 Dec on #8654, "Run it
  anyway": `settle_held_forget` hands it to `run_held_call`, the same
  guards as the held yes's run; the model does not hear its result in that
  turn), `face-hold: dropped: no_ask_line_held | no_ask_write_taken |
  no_ask_gone (<call>)` when one of those guards stops it,
  `face-hold: dropped: needs_yes (<call>)` for a held `forget_everything`
  or `forget_my_face` whose answer asks nothing (never run anyway, only
  their yes runs it: Fifth's HOLD, P2, on #9329, `runs_anyway`),
  `face-hold: dropped: asked_other (<call>)` when its answer asks them
  anything else, a `?` or `？` in it ("Which one do you mean?": never run
  on the model's guess before they reply, the Reviewer-lead's P2 on #8654),
  and `face-hold: dropped: unfinished (<call>)` when its answer did not finish,
  and `face-hold: dropped: unfinished | on_line
  (<call>)` when a later line drops it in `take_held_forget`, `unfinished`
  for one never asked (its turn cut before the ask). Each is told the held notes in use or
  `remember::HELD_CORRECTION_ASKS` (`HeldForget::face_yes`); a held
  correction's round drops the quiet note and its ask is said
  (`Quiet::held_keep`). A bare forget called on a line that is only a yes
  (`remember::heard::only_a_yes`), a line after the keep's next one, theirs
  by their face alone in view, runs at once as the forget of the kept id,
  marked agreed, and is not asked again (`agreed_on_face_yes`), only when
  the lamp's last answer after the keep asked about forgetting
  (`remember::asks_about_forgetting`, `Shared::lamp_said`), the line it
  answered named nothing (`HeldForgets::prior`, `remember::named_subject`)
  and no request between the keep and the yes called anything
  (`HeldForgets::called`); otherwise it is held and asked. In
  `take_held_forget` (`YesLine`), their plain yes within 60 s on such a
  line, no other face seen speaking it, runs it with no `forget_sight`
  needed, its person the line's own
  (`keep_asker`); a carried, sticky or gap-held yes line drops it as unseen,
  and `LAMP_KEEP_QUIETLY_ONE_FACE`'s carried keep yes never lets it go. The
  held run marks it (`ScopeLease::mark_held_yes`, `mark_forget_agreed`), so
  that call alone passes `one_face_refused` and the memory route's
  correction check. A `set_role` or `end_role` on such a line, the mouth
  not used, not gap-held and `LAMP_PRIVATE_ROOM` on, runs on the
  request with no hold, no question and no new words: `role_on_request`
  marks the lease (`ScopeLease::mark_held_yes`) before `one_face_refused`,
  and `remember::role_for_guarded` lets that call by (the memory owner's
  calls of 27 Nov on #8654: "yes-alone rule cover this too, like forgets
  and corrections", 17:34; "Run on the request", 17:5x). Otherwise
  refused, as before: a correction (`remember` with `replaces`),
  `keep_rule`, `list_rules`, `set_role` and `end_role` (the privacy read
  on #5385, also in `remember::role_for_guarded`), and
  `cancel_reminder` / `snooze_reminder` unless `LAMP_ONE_FACE_REMINDERS` is
  on, and the line has no services owner outside the private room
  (`services::owner_of`). The memory owner, 16:49 on
  #5385: "tạm thời chưa cho xóa nếu ko detect đc mở miệng" (no forgetting
  for now unless the mouth is seen opening). Known risk: a guest off camera,
  their face silent and alone in view, is told their memory, and its
  words are filed in their record, which their day recall may take as theirs
  ([memory.md](memory.md), [switches.md](switches.md)).
- **A session's trust is the caller's** (with `LAMP_QUIET_GOING_ON_SAME_ONE=on`
  or `LAMP_GOING_ON_NOT_OWN=on` and `LAMP_SAME_VOICE_MODEL`, the first
  builder at 09:40 on #2428). Past its first two lines a session is trusted
  (`attention::FRESH_REQUESTS`), and a line is let out as "the session has
  heard enough to be trusted" in any room the strict busy rule doesn't
  cover. On lamp-52e6 at 09:5x (#2428's re-run), another voice's 16-word
  line (cosine 0.23) was played so, and only the model's `not_for_me` kept
  the lamp quiet. With either switch, a line let out by trust, with no sign
  of its own but the conversation going on (no name, no call, nobody
  turned, not said close to it, no tap) and no answer to the lamp's
  question, is held when its print scores under 0.30 against the
  conversation's (`same_voice::DIFFERENT_BELOW`), going on or not: `held
  back: the session's trust is the caller's, and the line's voice print
  says someone else`. The caller's own lines in the same session are
  answered as before. A line begun over the lamp's sound, or under 1.5 s,
  has no print and is never held so. Without `LAMP_SPOKEN_TO` the print is
  read for every line (`Heeding::voice_going_on`); with it, trust alone lets
  nothing out. Test:
  `worker::tests::a_trusted_session_does_not_carry_to_another_voice`.
- **Its own answers keep nothing going** (`LAMP_GOING_ON_NOT_OWN=on`, the
  first builder's 17:2x task on #1722). A conversation goes on, on this
  route, by the thread's window (45 s from the start of any answer of the
  lamp's), the 20 s after its words, a busy room's 15 s after them, or a
  call (`Heeding::signs`, `going_on_from`, `went_on_told`). Every answer
  renewed the first three, so one answer to two people's talk let their
  next line out as the conversation going on, and so on: on lamp-4ace at
  16:34 (`6225eb110c2c`), after scene 1's question, requests 31 to 35 were
  each `its answer is played: …, only as the conversation going on`. With
  the switch, once a line is let out only as the conversation going on
  (`attention::Attention::played_on_the_conversation_alone`) and is surely
  another person's, the request is kept (`Heeding::chain`), and the lamp's answers to the requests kept
  open no window (`Thread::said_last_ago_but`; their words' end,
  `Did::Said`, is left out too), in a quiet room or a busy one, and the
  same-voice check's "under the mark" reads the same. Its other lines (a
  reminder, news, Welcome back, a skill's say, an answer to a line said to
  it) open their window as before, so a reply to them goes on (the
  reviewer's 21:39 case: "Your tea is ready." 250 s after the chain was
  cut, "Thanks, I'll go and get it now." 5 s later is answered). A line
  said to the lamp (a call, a face, a reply to its question) and answered
  empties the requests kept, and a line that may answer the lamp's own
  question reads all its words. Surely another person's (the first
  builder's 01:02 on #1722: on lamp-4ace at 00:32 the switch held one
  person's day lines, 12/12 to 9/12, "What do you see right now?",
  "Remember that my favourite colour is green." and "What time is it?"
  each `no_audio_answer`) means its print scored under 0.30 against the
  caller's (`same_voice::DIFFERENT_BELOW`, the first builder at 02:33:
  on lamp-4ace's mic2 on 21 Oct at 02:29 the same voice in a quiet room
  scored down to 0.35, other voices up to 0.29), or the eyes saw a face
  speaking it not turned to the lamp, none of them the answered caller's,
  as the quiet rule above reads it (`Heeding::someone_else`, #2305's
  `caller_faces` and speaking-faces reader, read with this switch too). No
  print (a line begun over the lamp's voice, or under 1.5 s) is never
  another voice and goes on as the conversation (the first builder at
  02:19). The conversation's own check reads the same bar of 0.30 (one
  bar since the first builder's 03:50 on #1722): #829 holds a line under
  it at its verdict, or, known after its answer, ends the conversation at
  the next line, with the switch as without it; the same voice at 0.35
  now goes on there too. A line with nothing to tell
  the speakers apart (no voice model, no speaking face seen) is taken for
  the same person's follow-up, and its answer renews the window as
  without the switch: without a speaking face (lamp-4ace's played test,
  most lamps today) the switch does nothing. The journal says `the lamp's answers to requests [N, …], let out only as the
  conversation going on, keep no conversation going
  (LAMP_GOING_ON_NOT_OWN)`. Not changed: the session fact, the Policy's
  `lamp_spoke_lately`, a checked sound's `lamp_just_asked`, and the Live
  route.
- **Untied talk keeps nothing going** (`LAMP_UNTIED_GOING_ON=on`,
  `crate::untied_going_on`, #3882; off by default and not in the product
  unit). On lamp-06c1 on 28 Oct, with the product unit's environment, made
  voices and no faces, desk1's lines after one answered question ("Did you
  send the slides to Sam yet?", "Not yet, I'll do it after lunch.", "Are
  you coming to the meeting at four?") were each let out only as the
  conversation going on, and each answer opened a new exchange
  (`Thread::lamp_for`), so the next line fell inside the 45 s window again,
  or the 20 s and busy room's 15 s after its words. A line begun over the
  lamp's answer (timing only, the coordinator's `over_the_lamps_voice`) was
  also exempt from the people's-talk note (`Heeding::conversation_note_for`).
  `LAMP_GOING_ON_NOT_OWN` breaks such a chain only with a face or a voice
  print. With this switch, a line let out only as the conversation going on
  (`Attention::played_on_the_conversation_alone`, so with `LAMP_SPOKEN_TO`:
  no name, no call, no face turned, not near, no reply to the lamp's
  question) is **tied** to the lamp when its words ask for the lamp's own
  work (`Heeding::asks_its_work`), refer back (`untied_going_on::refers_back`:
  "say that", "what about", "how about", "pardon", and Vietnamese "nói
  lại", "lần nữa", "thì sao", "cái đó", "gì cơ", "đợi đã"; "that", "it",
  "what", "why", "how", "when", "where", "who", "huh", "really", "again",
  "more", "wait", "stop", "sorry", "đó", "nó", "hả", "sao" (so "tại sao"),
  "khoan", "dừng", "xin lỗi" only in a line of four words or fewer, since
  "Not yet, I'll do it after lunch." and "Sorry, did you send the slides
  to Sam?" are any sentence's; a question of six words
  or fewer opening "and" or "còn", as "And in Hanoi?" or "Còn Hà Nội?";
  a word's `'s` is taken off, so "what's" and "that's" count), or share a
  content word (three letters or more, not `remember::SEARCH_COMMON` or the
  module's small words) with the newest exchange whose answer still
  counts: the lamp's answer, its kept start and its end, and the line it
  answered (`Thread::said_last_but`). Two words are shared when their stems
  are the same (a plural's `s` or `es` off, "glasses" is "glass"; for an
  English word "-y", "-er", "-est", "-ing", "-ed", "-ly" off with a doubled
  consonant, so "sunny" is "sun", "hotter" "hot", "rainy" "rain"), or the
  shorter, of four letters or more, begins the longer ("rain",
  "rainfall"). It is tied too when it asks the lamp
  (`untied_going_on::asks_the_lamp`, Tests on #4562): a question with a
  part opening "should I", "do I", "can I", "is it", "is that", "is
  there", "will it"… ("Should I bring an umbrella?", "Is that hot for
  October?"; not "Are you coming to the meeting at four?"), or a part
  opening, after "can you", "please", "okay"…, with the lamp's light,
  sound or words ("make", "turn", "play", "tell", "check", "set", "dim",
  "remind", "bật", "tắt", "kể"…; not "pass me"), unless the line shows desk
  talk (`untied_going_on::desk_talk`: `turned_away::turns_to_another`,
  "you guys", "hey" someone other than the lamp, "Anh"/"Chị"/"Em" then a
  name at its start, a one-word name set off by a comma at its start, or
  "tell"/"ask"/"remind" then a name). Otherwise it is untied, and:
  - **No renewal (C2):** the request joins `Heeding::chain`, so its answer's
    exchange and its words' end (`Did::Said`) are left out of the thread's
    45 s, the 20 s after the lamp's words and a busy room's 15 s, as
    `LAMP_GOING_ON_NOT_OWN`'s chain is. The lamp still answers it if the
    model does; the thread, memory and every other reader keep the
    exchange as before.
  - **Told it may be people's talk (C1):** it gets `CONVERSATION_ALONE`
    even when it began over the lamp's answer, and with `LAMP_CUT_IN_TOLD`
    the cut-in note is not told beside it (`Engine::telling_the_untied`).
    A tied line begun over the answer ("Sorry, can you say that last part
    again?") keeps the exemption.
  The journal says `its answer is played: …, only as the conversation going
  on, with no tie to the lamp: the model is told it may be people's talk,
  and its answer keeps no conversation going (LAMP_UNTIED_GOING_ON)`, and
  for a cut-in `it began over the lamp's answer, but has no tie to it: the
  model is told it may be people's talk, not that it cut in
  (LAMP_UNTIED_GOING_ON)`. A later line's journal of the lamp's answers
  left out names what put them there: `LAMP_UNTIED_GOING_ON` when all were
  untied lines, `LAMP_GOING_ON_NOT_OWN` when none were (as without the
  switch), both when mixed (`Heeding::chain_by`). **Cost:** a person's own new, unrelated question
  two turns in, with no name, no face and no word of the last answer, is
  not answered; they say the name or face the lamp. Test:
  `worker::tests::untied_talk_after_an_answer_keeps_no_conversation_going`
  (desk1's four lines; "What about tomorrow?", "Say that again.", a shared
  word, "And in Hanoi?", "Còn Hà Nội?", "Why?", "Tại sao?", "That's weird,
  why?", "rain" after "rainy", the name and a reply to the lamp's question
  still play and renew; #3895's eight lamp asks still play),
  `tests::an_untied_line_begun_over_the_answer_is_not_told_it_cut_in` (no
  cut-in note for an untied line, kept for a tied one), and the module's own
  tests. Not yet tried on a lamp.
  - **Held, not told** (`LAMP_UNTIED_GOING_ON=held`, #5008): everything
    above, and an untied line is held as `untied_going_on::HELD` before
    the model sees it (`Heeding::holding_untied`). On lamp-52e6 on 3 Nov
    (stable 9610, product environment, desk-kit AMI clips after named
    calls) no desk line was ever left alone by the rule: 15 were let out
    only as the conversation going on, told so or begun over the answer,
    and the model answered 10 of them; each answer kept the next line in
    the window, so the busy room never formed. The hold counts as talk for
    the busy room, as `LAMP_GOING_ON_SAME_ONE`'s does, so two held desk
    lines make a quiet room busy. Journaled `its answer is held back: a
    conversation with the lamp is going on, but the line has no tie to the
    lamp: …`. Cost: an untied ask the module doesn't know ("Fetch me the
    news.", 20 s after an answer about the weather) is held too. Tests: the
    same worker test (desk1 all held; the follow-ups still play; #3895's
    asks held unless tied) and
    `room_told::tests::untied_desk_lines_held_make_a_quiet_room_busy`.
  - **A grace after the lamp's answer** (`LAMP_UNTIED_ANSWER_GRACE=on`,
    off, with `held` only; #5124, the first builder's lever (b)). On
    lamp-c0a4's busy_day (#4175's 3+3, 3 Nov), `held` held the caller's
    c03, "I don't know. I'll probably just work late tomorrow.", begun 2 s
    after the lamp's answer and sharing no word with it, and every line
    after it, the caller's c04 to c06 among them: the product's rules read
    no voice print, so nothing else tied them. With the grace, a line begun
    within 3 s of the end of the lamp's answer to the conversation's caller
    (`untied_going_on::in_grace`, from `Did::Said`'s end, never over it) is
    the caller's own (`Heeding::callers_own_line`), whatever its words, as a
    person who answers you right after you spoke is talking to you. One
    line an answer; never after a notice or a timer's line; never with
    another face than the caller's seen speaking it; the sure other voice,
    a reply naming someone ("Thanks Sam, …") and desk talk still hold it,
    and it keeps no question: one that reaches it is one the rules read as
    no ask of the lamp, asked of the one addressed ("Did you send the
    slides to Sam yet?", "Ma'am, did you …", whose set-off word #5110 reads
    as the lamp's name), so it keeps statements only ('?' or a
    full-width '？'). Costs: a caller's untied question right after the
    answer stays held. With no face seen, any statement begun within 3 s
    of the answer is kept, whoever it is said to: "I'll be back after
    lunch." said to a colleague in that gap is answered. A question STT
    wrote with no '?' ("Did you send the slides to Sam yet") reads as a
    statement, so in the gap it is kept and answered too. Tests
    (`held_keeps_caller`): busy_day, off answers 8 of 8 lines, `held` 2
    (c01, c02), the grace 3 (c03 kept; d11, begun in the grace, held as a
    question and desk talk, and d12 and c04-c06 after it still held, as
    the grace is one line an answer); 13 room lines held under `held`, 0
    taken by the grace (desk lines begun 0.2 s and 2 s after the answer
    among them); a statement in the gap is held with another face seen
    speaking it and kept with none, and a question ending in '?' or '？'
    is held (`the_grace_keeps_no_line_another_face_speaks_and_no_question`).
    Not yet tried on a lamp. The caller's face
    seen speaking across desk talk is lever (a), its own switch.
  - **The caller's face seen speaking** (`LAMP_UNTIED_CALLER_SPEAKING=on`,
    off, with `held` only; #5124, the first builder's lever (a)). On
    busy_day, after the colleagues' d11 and d12 were held, the caller's
    c04 to c06 were held too: the grace is one line an answer and nothing
    else tied them. With the switch, a line the eyes saw spoken by the
    conversation's caller's face, and by no other face
    (`spoken_by_the_caller_alone`: the faces read speaking in at least half
    the looks through the line, against `Heeding::caller_faces`, set at the
    call), is the caller's own (`Heeding::callers_own_line`), anywhere in
    the conversation and however many lines an answer. It trusts only a
    face seen speaking the call itself (`Heeding::caller_faces_from_call`),
    never the fallback's first face seen speaking a going-on line after a
    call with none (#2341): that may be a colleague turned to the lamp
    (the Reviewer-lead's P2 on #5440). Never a face only
    in view, or turned to the lamp but read still; never with no fresh
    look through the line (no face is read then); and the sure other
    voice, desk talk and a reply naming someone still hold it. Unlike the
    grace it keeps questions: the face is direct evidence of who spoke,
    and the caller's questions after desk talk ("Maybe. What would you
    do?") are what it is for. Cost: the caller's own untied question to a
    colleague, with no sign of desk talk, is let out. The worker opens the
    eyes' reader for it (`Heeding::opening_the_eyes`); with no speaking
    read (`LAMP_EYES_SPEAKING` off on lamp-eyes) it changes nothing. Tests
    (`held_keeps_caller`): busy_day with the eyes, all eight right with
    both levers (c01-c06 answered, d11 and d12 held); every desk line of
    busy_day and of #5110's quiet-room sets stays held with only the desk
    face speaking, no face read, or the caller's face in view but still;
    after a call with no face, a colleague's face taken by the fallback
    keeps none of their desk questions.
    Not yet tried on a lamp.
- **The look by its own call.** In the product's voice unit, take a look's
  switches are on (#10030, #9680): `LAMP_LOOK_ASKED_ABOUT`,
  `LAMP_LOOK_ASKED_FORCED`, `LAMP_LOOK_BEFORE_WORDS`,
  `LAMP_LOOK_OUTLASTS_WORDLESS`, `LAMP_LOOK_CARRIES_STILL`,
  `LAMP_LOOK_ANSWER_OUTLASTS`, `LAMP_LOOK_SAYS_CANT_TELL`,
  `LAMP_LOOK_FIGURES_SEEN` and `LAMP_LOOK_WAITS_LONGER`, beside
  the look told and kept with its ask (always on); and since lamp-6baf's
  look runs of 11 Dec (switches.md), `LAMP_LOOK_ODD_WORDS` and
  `LAMP_LOOK_SAYS_AT_ONCE` (#9680). Each is still off unless
  set in the code, as each item below says. With a full look
  (`LAMP_EYES_LOOK_FILE` and `LAMP_EYES_FULL_LOOK_FILE`), spoken turns are offered
  `take_a_look`
  (`second_provider::LOOK_CALL`, `worker::chat_tools` with `look`; texts
  are not) and told "When you would look, call take_a_look"
  (`worker::LOOK_CALL_NOTE`). The look's description names what they
  see, something shown and how something looks (`worker::LOOK_DESCRIPTION`).
  With `LAMP_LOOK_ASKED_ABOUT=on` it also names a question about something
  in front of the lamp that only seeing it answers: what it is, its colour,
  how many, what it says or costs (`worker::LOOK_DESCRIPTION_ASKED_ABOUT`).
  On lamp-6baf on 7 Dec, without it, 2 of 11 colour and count questions
  looked. Offline, the look set's questions looked 90 % of the time without
  it and 98 % with it, and no question that needs no look did either way
  (switches.md). With `LAMP_LOOK_ODD_WORDS=on` as well (off by default,
  on in the product; alone it does nothing), the description then reads a question about this
  or these, how many there are or what something says, garbled by the
  ears, as one about what is in front of the lamp unless what was just said
  names what it means, and asks for the look again even after a recent one
  (`worker::LOOK_ODD_WORDS_NOTE`, after one space;
  `worker::look_description_with`). With `LAMP_LOOK_SAYS_CANT_TELL=on`, every look turn of the route's own that has
  its picture, a look call's or one the words began (never a skill's search), ends with the
  can't-tell note: name a thing only when it can clearly see enough of it to be sure; with
  glare, ripples, blur, a reflection or only part of it in view, say what it looks like and
  that it isn't sure; and say first and plainly when it can't make out what is shown or held
  (`look_told::CANT_TELL_NOTE`, added by `second_provider::with_cant_tell`). When they told the lamp what it is (`LAMP_LOOK_TOLD`'s
  `told`), its variant keeps the told line's "it may be what they mean"
  (`look_told::CANT_TELL_NOTE_TOLD`). A worded line that carries a parked look's still
  (`LAMP_LOOK_CARRIES_STILL`) carries the same note, after the look's notes and before the carry
  note (`second_provider::carry_note`). Offline on 28 of lamp-6baf's 8 Dec stills (56 answers a
  variant), the first wording against no note: confidently wrong 8 to 3 of 38, plain wrong 6 to
  10 of 38, correct 23 to 22 of 38 (the vision evals' `look-models-20261208`). That first wording
  still named 5 of 75 confidently wrong on lamp-6baf's 9 Dec 19:31 run, from close-ups and moiré;
  this one, replayed on the 165 stills of the 07:17 and 19:31 runs, 2 answers each, took
  confidently wrong from 11 to 9 of 284 look answers (3.9 % to 3.2 %), correct from 247 to 252 of
  284 (87.0 % to 88.7 %), plain (hedged) wrong from 5 to 9 of 284, and on can't-tell scenes
  confidently wrong from 4 to 2 of 44 (the vision evals' `look-confident-20261209`). Each figure is
  recounted, with its source files, in
  [verification/look-cant-tell-20261211](verification/look-cant-tell-20261211/README.md). When point-light is offered in the same
  round (installed and on, its `point_light` or `use_skill` naming it),
  the look's description ends "Never to put your light on a thing they
  name, as in "point the light at my book": that is point_light's."
  (`worker::POINT_LIGHT_NOTE`, #8175), and point-light's own line says it
  puts the light on a thing the person names, never that it looks. Which
  of the two a line asks is the model's: nothing in code reads the words
  (#7069's forced pick, a word list, was closed for that: "light up my
  life" bent the head at nothing). On lamp-52e6 on 15 Nov "Lamp, point
  the light at my book" took `take_a_look` with point-light offered
  beside it, and point-light's line then said "light or look at".
  It is one of the core within the route's bound of 64:
  a list at the bound before it keeps it, and the bound cuts the next in
  its order instead (`fetch_page` first), said once as every cut is
  (`past the bound of 64, left out: …`). Added after the bound before, a
  list already at it left the look out and said nothing (the first builder
  on #2602, 22 Oct 12:3x, from lamp-75c9's runs that morning).
  The call asks the coordinator for the turn's full look (`LookAsked`, as a
  skill's look step does), the lamp says "Let me look." if the model said
  nothing, and the turn ends with no further round; the picture comes in
  the look turn after it. The look never moves the head, and the model is
  told so three times: the character's note ("It never moves your head, so
  never say you turned or looked to a side."), the function's description,
  and once in its look turn, after the question beside the picture
  (`second_provider::HEAD_STILL_NOTE`: "Your head did not move for this
  look: say only what is in front of you, and never say you turned or
  looked to a side."). On lamp-c0a4 on 7 Nov, "look to your right" called
  `take_a_look` and was answered "now I'm looking across it from the
  other side" with the head still (#5694). A skill's look keeps its own
  note instead. In a turn the lamp wrote itself the look is
  dropped (`LookAsked` with why). The journal says `request N called
  take_a_look: the look is asked of the coordinator`. The look by the
  words "Let me look." stays beside it (`speak_up::asks_to_look`); both
  ask for the same turn's look, which is taken once. The first builder on
  #1712: a phrase rule is easy to trip.
  With `LAMP_LOOK_ASKED_FORCED=on` (off unless set; only with the look by
  call), a person's spoken line that plainly asks about something in front
  of the lamp must call `take_a_look` in its first round (`tool_choice`, as
  `LAMP_SCHEDULE_ASKED` forces its calls; `look_asked::force`), whatever
  picture the conversation holds already: a new question about "this" is a
  new thing in view. Only a person's line: the route marks each turn it
  answers as spoken or not (`Engine::telling_spoken_turns`), so a note the
  lamp wrote (a look's turn, a "Sorry?", a reminder) is never forced,
  whatever its words. `look_asked::asks_to_look` reads only the line's
  first sentence that is more than call words (hey, hi, hello, okay, ok,
  so, um, uh, oh, well, wait, hmm, ah, alright, lamp, lamb, please), and
  only its whole clause after at most those, or a "Look," set off before
  it or after the call ("Look, what is this?", "Hey Lamp, look, what is
  this?"; never "Listen,", which is about a sound), and
  before at most a call or "please" ("…, Lamp?"): a sentence after talk
  ("I saw a phone online. How much is this?", "I sent you a document. Take
  a look.") or after a person called ("Mom. What is this?") is never read.
  A line with a word that takes the ask back or makes it no look ("never
  mind", "nevermind", "don't", "stop", "song", "noise", "joke", …) forces
  nothing, the whole line counted before any lead is passed over
  (`look_asked::forces`). A lead that could be the lamp's name misheard
  ("Palen. What is this?", "Pray lens. …", "Hey, Lynn, …") is passed over
  only when lamp-name heard the lamp's name as the line began, from just
  before its start to a second into it, and then only a lead of one or
  two words (the worker's `name_led_for`, told the force through
  `Engine::knowing_the_name_led` and `look_asked::name_led`), or when the
  line names the lamp as `answer` knows it, by its words
  (`attention::called_by_name_on`), a name note or a wake by name
  (`look_asked::past_a_stand_in` on `second_provider::past_the_name`; not
  the other forces' `forced_past_the_name`, which passes over any such
  word). On either path a word passed over, past a greeting and the name
  itself, is never a plain word, one that calls a person or one that asks
  for no look (`look_asked::refused_lead`: `NOT_A_LEAD`, `PERSON_LEADS`,
  `attention::SAID_TO_A_PERSON`, `NOT_LOOKING`, `DOUBT`, `OPENS_SET_OFF`,
  `NOT_A_NAME`): "No peeking.", "Listen.", "Hear that?", "Mom,", "Hey,
  man,", "Kids,", "Grandpa,", "Buddy,", "Mister,", "Doctor,", "Without
  looking,", "Eyes closed,", "Guess." So "Mom,", which stands for the
  lamp's name in its call (`attention::STAND_INS`), is never passed over
  here. A stand-in that is a person's word too ("man", "Helen", "Milan",
  "Lynn", "Len", "Lan", …: `look_asked::NAMED_STAND_INS`) is passed over
  only as the whole lead, after at most a greeting, and only when lamp-name
  heard the name as the line began: "Hey Lamp" is written "Hey, man." or
  "Hey, Lynn." often, and with no hearing of the name nothing is forced;
  "Old man," or "Yo man," never is. A possessive is read as the name check
  reads it ("Man's," is "Man"). With `LAMP_SECOND_PREPARED` (off on the lamp), a chat begun on
  a person's early words is read as a spoken line's by those words
  (`look_asked::spoken_early`, the last four kept), never by the route's
  flag, which a written turn answered meanwhile holds; lamp-name's hearing
  is kept for those words too. A line the lamp writes in the very words of
  one of those four would be read as spoken. With `LAMP_SIMPLE_CALL` on, as in the
  product, the name note is off, so the second seldom happens and the
  first is what passes over a misheard name; nothing the model is told
  changes. The questions: what is this (thing, things, one, ones, stuff),
  what kind, sort or type of a thing is this, what brand or make is this,
  what's in my hand, what am I holding, what colour is this or are these,
  how many do you see or are here or are there here or in front of you or
  me, how many of these, count these, read this, what does this say,
  what's written on this, what's the number on this, how much is this (or
  are these, one, ones, thing, things), how much does this cost, what do
  you see, take a look (alone or before one of them). "This" and "these"
  only, never "that", "those", "it" or "the" ("What does the bill say?"
  may be of a bill said before); a noun after "this" only of things
  that can be in view (`look_asked::THINGS`: a label, a note, a sign, a
  bottle, coins, marbles, fingers, …), never a message, an email, a text,
  a reminder, a photo, an article or a subscription, also in "how many …
  do you see"; and nothing after it but "for me", "please" and the like,
  so "read this again" or "read this one" ask nothing. No bare count:
  "How many are there?" and "How many planets are there?" ask no look.
  "What time is it?" never matches. A word list over the person's line, as
  the ASKED switches are: #7069's forced pick between the look and
  point-light was closed for one ("light up my life" bent the head at
  nothing), so this one reads only those whole questions, never a word
  alone, and errs toward not forcing (four reviews of #9903 narrowed it).
  Run at this head over every finished line heard in the look set's two
  runs on lamp-6baf (8 Dec), each line named as `answer` names it by its
  words ([verification/look-matcher-20261211](verification/look-matcher-20261211/README.md),
  a row a line, no words): as heard it caught 31 of the 86 look questions
  heard in the quiet room and 30 of the 87 in the busy one; with a lead
  passed over only on the lines whose journal shows lamp-name hearing the
  name as the line began, as the force does live, 41 of 86 and 55 of 87
  (a floor: the journal shows that hearing only on some lines); with it
  passed over on every line, 73 of 86 and 66 of 87. Even on every line it
  forced none of the 43 lines heard for the questions that need no look
  and none of the 96 other lines; of the look set's questions as written,
  79 of 87 and none of 13 (read-11's "what does the sign say?" and
  read-13's "what does the display say?" ask of "the", never read). "Hey Lamp" was
  written "Hey, man." on 20 lines heard for look questions and 4 for
  no-look ones, none said to a person: as heard, with no hearing of the
  name, none is forced, and with the journal's hearing 7 of the 20 are.
  Of the 12 written "Hey, Lynn.", "Hey, Len." or "Hey, Lan." (11 for look
  questions), none is forced as heard and 3 with the hearing: holding a
  person's name to the same rule costs 2 and 2 look questions as heard,
  1 and 0 with the hearing. A line that carries a parked
  look's still (`LAMP_LOOK_CARRIES_STILL`) is answered from that still and
  never forced: `answer` marks it no line to force, whatever its words
  (`a_line_carrying_a_parked_look_is_never_forced_to_look`; before, only
  the carry note's own "stop" and "never" kept it out). An answer that only promises a look
  ("I'll look.") with no call is left as before: taking a picture for it
  leaked onto lines that asked for none in three reviews running, so it is
  left out of this switch on purpose (in the busy run obj-29, read-15 and
  read-10 said "I'll look." and nothing more). On the quiet run cc-06
  ("Color is this?") and cc-12 ("What colors are these?") were answered
  with no look (`forced=none`, `calls=none`).
- **"Let me look." as the forced round is asked, with
  `LAMP_LOOK_SAYS_AT_ONCE=on`** (off unless set, on in the product; only with
  `LAMP_LOOK_ASKED_FORCED=on` and the look by its own call;
  `crate::look_at_once`). On lamp-6baf on 11 Dec (01:55, request 14) the
  force had decided as the words were heard that round 1 must call
  `take_a_look`, yet the route's own "Let me look." went to the voice only
  once the call came, 1647 ms after the words, and its first audio 391 ms
  later: about 4.2 s from the question's end to the first sound. With the
  switch, a person's spoken line whose round 1 the force makes call the
  look (`Services::forced` on round 1's messages) hears `LOOKING` as that
  round is asked, once a turn, from its clip rendered ahead when there is
  one (`FixedClips`), else through the voice; the model's call then goes
  on as before, and the phrase after the call is not said, since one was.
  The round's own words are all held, as a round that opened with the
  phrase holds them under `LAMP_LOOK_BEFORE_WORDS`, with that switch or
  without it, and a round with no look call ends in the look asked as the
  call would ask it; a later round's leading look phrase is dropped
  (`look_at_once::LookSaid`, the round's last words and what it held
  included; English phrases only, by `speak_up::look_opening`), and so is
  that of a look turn going on from that line's look
  (`Engine::look_turn_at_once`, set as the turn begins), never a later
  look's: the line's mark is let go once another look is asked, or a later
  spoken line begins with that look no longer to come
  (`let_go_said_at_once`). No wait sound follows the phrase. The look's ask
  is kept as the phrase is said (`look_asked_at_once`, with `LAMP_LOOK_TOLD`
  or `LAMP_LOOK_KEPT_WITH_ASK`: the line's words its question), so a line
  that cuts in before round 1's call parks it
  (`LAMP_LOOK_OUTLASTS_WORDLESS`) and may carry its still
  (`LAMP_LOOK_CARRIES_STILL`), answering both. The coordinator reads the
  phrase as the lamp's words for a look, so the still is asked as it plays;
  told by the route that the phrase is the line's (`LookAtOnce`), it takes
  the call's ask as that look, taken once, the look's 15 s to begin counted
  from that ask (`coordinator::renew_words_look`), not from the phrase, and
  a still asked 10 s or more before it asked again so the look finds it
  fresh. A round 1 refused before any event with a usage limit or a 4xx
  asks no look: its ask is taken back, and the route tells the coordinator
  (`LookAtOnce` with `taken_back`), which drops the phrase's look and takes
  none from the line's later words (`taken_back_look`), so no still is sent
  for it however the turn ends. Its refusal's line is said where it says
  one; where it says nothing (the usage limit's line said earlier in the
  run and not due again, which only a line naming the lamp 300 s or more
  later hears, or a line not due), the lamp says "I couldn't get a good
  look.": never the phrase alone. With the usage limit known before round 1
  (`limit_known`) no phrase is said at once, and the line hears what any
  refused line hears (#7362). The coordinator takes the phrase's look from
  the route's tell (`at_once_look_wanted`), in any language, not from its
  English words alone, so a line that cuts in before the call parks or
  carries it in Vietnamese too. Round 1 not begun in time, or failed after the
  retries it already makes, ends in the look as a "Let me look." with no
  call does (`look_after_its_phrase`), with no down line after the phrase;
  the look turn after it that fails before any word, or says nothing but a
  look phrase of its own, says "I couldn't get a good look.", as one not
  begun in time does. The journal says, numbers only, `request N chat
  round 1: the force makes it call take_a_look: "Let me look." said as the
  round is asked, M ms after the words were heard[, from its clip rendered
  ahead] (LAMP_LOOK_SAYS_AT_ONCE)`. Off: every turn byte for byte as before.
- **Nothing after "Let me look." before the picture, with
  `LAMP_LOOK_BEFORE_WORDS=on`** (off unless set; only with the look by its
  own call; `crate::look_first`). In lamp-6baf's take-a-look run on
  4 Dec 2026, 12 of 76 counted questions were answered "Let me look." and
  then, in the same round with no `take_a_look` call, a description of a
  picture not taken yet, said sentence by sentence as it streamed: request
  153 read out words that were not on the blank pad in front of it
  (`calls=none`), and the look its words asked came as request 154, after
  those 7.7 s of audio. The model is told two ways to look: the
  character's "say exactly "Let me look." and nothing else" and
  `take_a_look`'s note and description; and each look is kept in the
  history as one exchange of words, "Let me look." and what was seen
  (memory.md, "A look kept with its question"), with no call in it, which is the shape those
  answers copied. With the switch, a spoken turn's answer is read as it
  streams, before every other hold, by the coordinator's own rule
  (`speak_up::look_opening`, which `asks_to_look` reads): its words pass
  at once while its opening may still be the lamp's words for a look, so
  the first sound comes as soon as before; once it is, the phrase is said
  up to its closing mark, and every word the model writes after it in
  that round is held: never said, never the round's text, so never in the
  thread or the next round's messages. The round then ends in the look:
  by its `take_a_look` call, or, with no call, the worker asks the look as
  the call would (`ask_look`, with the line's words for the look turn) and
  the turn ends with no further round; that look turn gets the call's
  head-still note (and the asking line as a call with no arguments), and its still is taken
  once the lamp has finished saying "Let me look.", as a call's is. A hold
  is one round's (`look_first_for_round`, #9612's review): every round
  starts watching afresh, so a round asked again (a skill-choice retry,
  the retry after a named not_for_me) is never held for an earlier round's
  words; once any round has called something (a linked service's read, a
  recall), the rounds after answer from what was found, are never held and
  never end in a look the route asks itself. A look the model calls after
  a service read ("what's on my calendar, and what's this I'm holding?")
  stands, the switch on or off. A round that calls other functions after the
  words (a look-up after "Let me look.") lets the hold go; what it held
  stays unsaid.
  An opening that is not the lamp's words for a look ("Sure, let me
  look.", "Let me look that up."), a turn the lamp wrote itself (the
  look's own, with its picture) or a lamp with no look by call: nothing
  changes. The journal says, counts only, `request N chat round R: its
  words said it would look; C characters after them not said before the
  picture; HOW (LAMP_LOOK_BEFORE_WORDS)`, HOW being "its take_a_look call
  looks", "no call: the look is asked as its call would ask it", "it
  called N other function(s), so the hold is let go for the rounds after"
  or "the round was asked again, so the hold starts over".
  Off: every turn byte for byte as before.
- **A skill's look step, with `LAMP_SECOND_SKILL_LOOK=on`** (off unless
  set; #941 on this route). A call the skills answer (`skills/`, in either
  folder or through `use_skill`: `worker::skill_call`), such as
  `skills/look-for-things`' `look_for`, whose answer has `"look": true`
  asks the coordinator for the turn's full look as `take_a_look` does
  (`Engine::looking_for_skills`): the round's other calls are answered,
  the lamp says "Let me look." if nothing of the answer was said, and the
  turn ends there, with no round for the model to say it will look. The
  coordinator asks the eyes once the answer's first audio plays or its
  reply ends, never before it, so the still holds up no answer; the
  picture goes in the look turn after it (`lamp_looks`) to this route's own
  session. A person who speaks first takes the turn and the look is
  dropped (`look_dropped`). With `LAMP_LOOK_OUTLASTS_WORDLESS=on` a line
  begun first parks the look instead (`look_parked`, the coordinator's
  `ParkedLook`, the route's `Shared::look_parked`). If that line, and any
  begun after it, ends with nothing played, the look goes on
  (`look_resumed`), its still asked again and what was asked and its note
  kept. One that plays an answer drops it, and so do lines not over within
  15 s (`sight::PARKED_LOOK_WAITS`). A look that goes on has its own 15 s
  to begin, counted afresh (`sight::LOOK_BEGINS_WITHIN`); parked again by
  a line begun before it went, it keeps its first park's time
  (`coordinator::park_look`), so all its waits together stay within
  15 s however the lines come. If another look was asked meanwhile, such
  as a skill's walk step, that one goes, and the parked one is dropped and
  said so. A skill's search look is never parked: the route keeps no ask
  for it and lets its note go as a line begins, so a line begun first
  drops it, as before. A push on the body ends a look about to go
  (#2904): no still and no look turn follow.
  The route lets a parked ask go after 35 s, the two waits and 5 s for the
  look turn to reach it (`PARKED_ASK_KEPT`), and at a stop, a privacy close
  or a mute. Letting it go lets go only the note kept with it, never one
  a newer look set since. On
  lamp-6baf on 7 Dec, in a busy office, 13 of 36 looks said "Let me look."
  and were then dropped by room sound that came to no words.
  With `LAMP_LOOK_CARRIES_STILL=on` too, and a full look, a spoken line
  with words that takes the turn while a look is parked may carry that
  look's still (`carry_parked_look`; the route parks a look's ask only with
  `LAMP_LOOK_TOLD` or `LAMP_LOOK_KEPT_WITH_ASK`, both on in the product).
  Only the look the coordinator still holds as the line begins is carried:
  right after the line's Start the coordinator tells the route that look
  and the id its still was asked with (`LookHeld`, `look_held_told`), and
  the route carries it only when the eyes' still has that id
  (`sight::still_id`). A look the coordinator let go before the line (a
  stop, a head touch, a gap, a stop word, a mute, a privacy close, a line
  that played) is never told, so never carried. Nor is one whose answer
  would be kept elsewhere than the look's own: a room's look only on a
  line in the room's scope, an asker's only on a line in the same scope
  while they are still alone at the lamp (`carry_keeps_scope`). The still
  goes in the line's own user message, after its words, with the look's
  notes (with `LAMP_LOOK_TOLD`, what they asked and told) and `CARRY_NOTE`
  naming the line and what the look was asked (`carried_question`: the look
  call's question, at most 200 characters, or else the asking line's
  words). It tells the model to answer both, the look from what it sees and
  then the line, when the line only asks the lamp something else; to leave
  a line said to another person by name alone; to do only the rest of a
  line that takes the look back; and otherwise to answer the look and
  leave the line alone. On lamp-6baf on 9 Dec (obj-19) "What time?" carried
  the still of "Can you tell me what this is?" and, told to "do only that",
  got the time alone. Replayed with this wording (8 runs a scene,
  [verification/look-carries-still-20261211](verification/look-carries-still-20261211/README.md)): obj-19
  answered both 8 of 8, the 7 Dec room lines the look 8 of 8, "Mike, what
  time is your meeting?" was answered 3 of 8 and "Anna, can you pass me the
  stapler?" 0 of 8. The limit: a take-back is the model's to read, with no
  word list in code, so it may still be answered from the still ("Forget
  that. What time is it in Tokyo?" described it 3 of 8, "Don't worry about
  that. ..." 8 of 8). Answering a look taken back is a small annoyance;
  ending a look still wanted unanswered would undo the switch. A line that
  is a stop (`says_stop`: "never mind" anywhere, a short stop such as
  "Stop, forget it.") carries no still: the look the coordinator holds is
  ended with it and the model is asked the words alone
  (`stop_parked_look`). The look ends there only once the line answers
  it: at the answer's first audio, or, when the line is a stop, as soon as
  the line takes it, the coordinator is told (`LookCarried`, before that
  audio), and the look
  is said carried (`look_carried`) and never goes on after the line. An
  answer that plays nothing (a silent decline, a failure, a chat that never
  began), or a still the chat refuses, puts the look back as parked before
  the line's end is told (`TurnComplete`), and tells the coordinator so
  (`LookPutBack`) at that line's end, and only if nothing was answered: a
  line whose words alone (after a refused still) or whose words answered in
  its place play an answer never tells it, and its parked ask goes as the
  line ends, so the look drops as for any line that answered. A newer line
  that cuts a line before it told its put-back tells it then. While the line told the look holds it, what it plays (a
  wait sound, "my thoughts are slow") never drops the parked look; put back,
  the look goes on as its own look turn once the lines over it end, its
  still asked again, as `LAMP_LOOK_OUTLASTS_WORDLESS` alone would. A line
  that leaves with neither tell answered without the look, and what it
  played drops it, as any line's does; when a newer line is told the look
  too, what the earlier one played is kept until its put-back comes or the
  newer line's first output, then counts (`ParkedLook::step`; the look run on
  lamp-6baf of 9 Dec, where "22." played its wait sound, gave up, and put
  the look back 4 s after the look had been dropped for that sound). The look a line carries is held where a mute or a privacy close
  (`privacy`), the line stopped, a newer line, or its task gone reach it
  (`Shared::look_carrying`). A mute, a privacy close, a stop or its task
  gone lets it go, its asking exchange kept as it stands, and nothing puts
  it back as parked after, so no later look turn takes it. Every carried
  look's outcome (`LookCarried`, `LookPutBack`) goes into the route's look
  outcomes at once where it is decided, with no wait between taking the
  carry and telling it; they are read before any other output, a newer
  line's `Started` among them, and no retire filters them
  (`Shared::look_outcomes`). A put-back a line owes (a refused still, its
  words answered in its place) is never told once the line answers, after a
  privacy close or a mute, or after a stop. A newer line that
  cuts a line that is no stop before it answers the look puts it back as
  parked, as it was: the coordinator still holds it, and sends it on once
  that line too ends with nothing played, its look turn taking the whole
  ask. A stop line tells the look ended (`LookCarried`) as soon as it takes
  it, so a line that cuts the stop never lets the look go on after it; a
  stop cut by a newer line or stopped (no owner) before it could tell has
  its look let go, never put back, and its end told then by the engine
  (`let_go_stop_carry`). When the coordinator drops a look it told held with a
  line before that line answered it (the lines that parked it did not end
  in time, one of them played, a newer look, a push), it tells the route
  (`LookLetGo`, `look_let_go_told`), which carries it no more and lets go
  its own parked ask of it. The tell goes only into that line's own input
  while it is open (the line in hand, no End queued or sent); otherwise it
  is dropped and said (`look_let_go_untold`), since input for a line not in
  hand would fail the coordinator's flush. After its End, a line that
  played its answer without carrying the look lets the route's parked ask
  of it go as it ends; one that played nothing leaves it parked for the
  coordinator to send on, and an ask dropped by the coordinator otherwise
  is let go once stale (`PARKED_ASK_KEPT`). A line that ends with its
  words answered in its place (`LAMP_CUT_ASK_ANSWERED`) puts a carried look
  back first. A look the line puts back itself, its answer having played
  nothing, is held with that line again, so an answer the line plays after
  (in its place, or its words alone after a refused still) lets the parked
  ask go as the line ends; one put back because a newer line cut the line
  is not, and waits for its look turn or for being let go. A look's turn takes only
  the parked ask of the look it goes on: the coordinator names that look
  with the turn (`Written`'s `look_of`, sent only for a look's turn), and an
  ask of another look, or a turn naming none, takes nothing. A carry is taken only from a line told that
  look on its session (`LookHeld`), in hand or not: the route lets the
  look go as it tells it, and a newer line may have the hand by then, so
  the tell still goes out for a line just retired and the coordinator
  takes it (`look_carried` says `in_hand`). A carry of a look the
  coordinator no longer holds, or from a line never told it, changes
  nothing and is said (`look_carry_unheld`). Replayed on the 7 Dec run with the 8 Dec carry
  note, 12 of 12 such answers were right against 0 of 12 (3 scenes × 4 runs), and "never
  mind…" and "Stop, forget it." were heeded 3 of 4 each, both with the still sent; a stop now
  sends none. With the shipped `CARRY_NOTE` the same room lines answered the look 24 of 24
  ([verification/look-carries-still-20261211](verification/look-carries-still-20261211/README.md)).
  `LAMP_SECOND_SKILL_LOOK`
  works only with a full look; without one it says so at the start and
  does nothing. What the skill's answer says to
  do with the picture (its `next` after "When the picture comes:",
  `lamp_skills::told`; at most 1024 bytes, none without those words) is
  kept with the look's session and given once to that session's next look
  turn: in its user message, after the question (`LOOK_FULL_NOTE`), as
  "(The skill you called for this look said what to do with the picture:
  …)", beside the picture. So the model reads the picture with the skill's
  say (point-light's "say whether you can see it… call point_light once
  more", look-for-things' "say where it is… call look_for once more"), as
  Gemini does on Live, where the call's answer stays in its session. Any
  other turn begun first lets it go, and a look turn with no picture (the
  no-look note) leaves it out. In a turn the lamp wrote itself the look is
  dropped (`LookAsked` with why) and the turn goes on: the skill's answer
  goes to the model, whose next round's words are said, as with the
  switch off, with one exception: a search's own turn. A skill's `LookAsked` says `search`; the coordinator
  (`coordinator::look_note`) follows that search, begun in a turn the
  person spoke, and marks its own written turns (its newest `lamp_looks`
  turn and its note's turn: `Written`'s `search`), where the skill's next
  look (`look_for` with the next place) is taken as in a heard turn. Every
  other turn the lamp wrote (a hello, a "Sorry?", a skill's say, a
  reminder, `take_a_look`'s look turn) still drops it, and `take_a_look`
  is dropped even in a search's turn. #1146's rule was that pictures never
  chain with nobody speaking; this chain begins only with a person's
  request, lamp-skills ends it after its last look (look-for-things'
  `[search]`: 5), and a person who speaks or a stop by hand ends it. The
  voice keeps its own bound too, for an older lamp-skills or a skill that
  answers `"look": true` with no `[search]`: a search takes at most 8
  looks (`look_note::SEARCH_LOOKS_AT_MOST`, mirroring lamp-skills'
  `SEARCH_LOOKS_AT_MOST`, "1 to 8"). The 8th look's turn is no longer the
  search's own, so a 9th look asked there is dropped as in any turn the
  lamp wrote, recorded as `look_dropped` with why "the search took its
  looks", and no note follows it. The journal says `request N
  called look_for: the look is asked of the coordinator`. Off, the answer
  goes to the model as before and its words are the look.
- **A look's answer cut before it played, with
  `LAMP_LOOK_ANSWER_OUTLASTS=on`** (off unless set; only with
  `LAMP_LOOK_OUTLASTS_WORDLESS=on` and a full look, `LAMP_LOOK_FULL`, both
  in the coordinator, `coordinator::answer_outlasts`, and in the worker;
  the route's own `take_a_look` or a skill's look step above). A look whose
  still has already gone with its look turn (`lamp_looks`) is parked as a
  look a newer line began before when a person's line is admitted over
  that turn before any of its answer played, nothing handed to the speaker
  and nothing sounded (`look_answer_parked`; the coordinator's
  `LookAnswer`, `park_cut_answer`). The route, as the newer owner or line
  ends that look turn while it is answered, parks what the turn took
  (`Engine::look_answer_cut`, `Shared::look_answer_parked`): the route's
  own ask, if it took one, and its picture's note, if one went with it,
  such as a skill's "When the picture comes: …" or that the head did not
  move. A skill's look takes no ask, so its note is parked alone, and kept
  as any turn begins as one with a parked ask is. It parks them whether or
  not any of the turn's words were sent, since words sent may never have
  played; the coordinator, which knows, sends the look on or not. Each look
  turn names its look (`Written`'s `look_of`, the turn that asked it, set by
  the coordinator with `LAMP_LOOK_OUTLASTS_WORDLESS`), and only that look's
  turn takes what was parked: any other look's turn lets it go, so a look
  begun by the words alone after an answer that played, was stopped or was
  dropped never takes the old question or note. The look goes on as a
  parked look does, from the still it already took (no new still, no head
  move): the coordinator sends the picture only while the eyes' file holds
  that look's own still, by its id, and the route reads it within a fresh
  look's 15 s (`sight::FULL_FRESH`) plus the time since that look's turn
  first read it (`Engine::looking_again`), so as old as it may have been
  then and never older. That time is kept for the last look read (`Engine::look_read`, cleared by a privacy close or a mute),
  apart from the ask and note, so a look's turn sent on gets its still
  whatever the route parked for it or let go, such as a look asked by the
  words alone, which parks nothing. A fixed 15 s would have refused it after a line
  like cc-11's 13.6 s, and a fixed 45 s from the first cut misses the time
  from the still to that cut and from the coordinator sending the look on
  to its turn. A search's look sent on is that
  search's turn in the cut one's place (`look_note::LookNote::looked_again`,
  `Written`'s `search`), counted as the same look and naming the walk's
  place again (`LookNote::walk_line_for`), so its next look is taken there
  and its note or walk follows. A line that plays an answer drops it. A look whose answer was
  first cut more than 30 s before (`sight::LOOK_ANSWER_OUTLASTS_FOR`) is
  dropped, checked at each cut and again as it would go on
  (`coordinator::parked_goes_on`), so lines that run on never send an old
  still late; so is one when a newer look is wanted or parked. A stop, a
  mute or a gap ends it as it ends a parked look, and a push on the body
  ends a search's look parked or wanted again for its cut answer, held or
  not (`LookNote::is_search_turn`). The route lets what it parked go once
  that answer was first cut more than 50 s before (the 30 s, 15 s for the
  look turn to begin and 5 s for it to reach the route: `ANSWER_PARK_KEPT`),
  once parked for 35 s (`PARKED_ASK_KEPT`), at a privacy close or a mute,
  at any other look's turn, and as soon as the route asks a newer look;
  letting it go lets go only its own note. A stop does not let it go on the
  route, which can't tell a stop from the line that cut it ending, and need
  not: no look's turn but its own takes it. A newer look asked of the route
  lets it go before the coordinator has taken that look; one the
  coordinator refuses leaves the cut look's turn, if sent on, with its
  picture alone, without the ask or the note. Without a full look a look turn takes the eyes'
  newest frame, which may no longer show what was asked about, so nothing
  is parked there. Whatever the switches, a look turn ended before any of
  its answer was said is now said in the journal ("the look's answer ended
  before any of it was said"; with the switch, "the look's answer was cut",
  with what was parked or why nothing was), and every parked look the
  coordinator drops is said there too ("parked look is dropped", or a
  push's "its look parked by a newer line is dropped"). On lamp-6baf on
  8 Dec, in the quiet room, "can you count these for me?" got "Let me
  look.", its picture went with the next turn, and a 13.6 s line of room
  sound with no words ended that turn with nothing in the journal and
  nothing said (cc-11); obj-39 was the same with a line of 3 words.
- **A note to a search left after a look, with `LAMP_SECOND_LOOK_NOTE=on`**
  (off unless set; only with `LAMP_SECOND_SKILL_LOOK=on` and a full look;
  step 2 of look-for-things on this route). A look's turn whose answer
  called nothing in any round is told to the coordinator
  (`LookNoCall`, before its `TurnComplete`; `Engine::noting_looks`). The
  coordinator (`coordinator::look_note`) knows which look turns are a
  skill's search: a skill's `LookAsked` (with `search`; `take_a_look`'s
  has none) in a turn the person spoke begins a search, one in the
  lamp's own turn goes on with it, and the search's newest `lamp_looks`
  turn is the one a `LookNoCall` may be for. Then, once a search, after the
  answer has played whole and a second of fresh quiet (the holding answer's
  gates), it sends one written turn on the same session, the skill's own
  note from its file (`[search]` `note`, as lamp-skills' tools file gives
  it under `searches`, read as the search begins: `tools::search_walk`;
  look-for-things': "Not found yet? Call look_for with the next place:
  left, right, far_left, then far_right. If you can see it, say where and
  stop."), recorded as `look_note_sent`; a search whose skill gives no
  note gets none (`look_note_dropped`, "its skill gives no note"). It never goes if the
  person speaks or another turn begins first, the answer was cut short,
  the session changed, or 3 s pass without quiet; nor for a later look of
  a search that had its note, nor for an answer that called anything
  (the next place, or a found one): each is `look_note_dropped` with
  `why`. A new search asked by the person may have its own note. Nothing
  waits for it: the lamp's words are said as before, and the note comes
  after them. The journal says `request N answered a look with nothing
  called`. The next place the note asks for is looked at: the note's
  turn is the search's own.
- **The search walks on, with `LAMP_SECOND_LOOK_WALK=on`** (off unless
  set; only with `LAMP_SECOND_SKILL_LOOK=on` and `LAMP_SECOND_LOOK_NOTE=on`;
  step 4 of look-for-things on this route). If the note is left too (its
  turn's answer, or the next look's in the same search, called nothing),
  the lamp walks on by itself: the worker tells a search's note turn left
  so as it tells a look's (`LookNoCall`; `Engine::walking_looks`), and the
  coordinator (`coordinator::look_note`), under the note's gates (the
  answer played whole, a second of fresh quiet), calls the search's skill
  itself, with the call the model made (`LookAsked`'s `call`: its name, the
  skill's own or `use_skill`, and its arguments) and the next place in its
  skill's `walk` (`[search]` in its file; look-for-things': left, right,
  far_left, far_right, then the desk), each skipped if the search already
  asked it (its first look's place is the call's `place`, or the choice's
  `default`, the desk). The call goes on a thread of its own
  through the voice's own call path (`tools::run_call`, to lamp-skills'
  `call.sock`, at most 1.5 s), so nothing waits on it and the lamp's speech
  is never delayed. A picture cannot come back as a call's result on this
  route, so a look in the skill's answer is taken as a skill's look is
  (the eyes asked at once, as nothing is playing) and goes as the search's
  next `lamp_looks` turn, marked as the search's, with "(You looked to the
  left; the picture is that look.)" (the place in the skill's `looked`
  words) and the skill's "When the picture
  comes:" note after the look's question: the finding stays the model's.
  The skill's refusal past its looks (look-for-things' `[search]`
  `give_up`, an error) goes once as a written turn, `look_walk_gave_up`,
  and the search is over; with no place left the walk asks once more with
  its newest place, so a search of five places ends with that line (the
  desk's look and four walked: five looks). A `look_for(found)` from the
  model is a call, so no `LookNoCall` follows and nothing is walked. The
  walk stops at the voice's 8 looks and when its places are spent, and at
  once if the person speaks, another turn begins, the session changes, or
  a stop by hand or a pause comes; each step is `look_walk_asked` with
  `place`, each end `look_walk_dropped` with `why`. The journal says `a
  search's note answered with nothing called is told to the coordinator`.
- **A push ends the search for the voice too** (#2904; no switch of its
  own: the coordinator's `HandIn` reads `body/hand` whenever
  `LAMP_BUS=on`, and does nothing without a search going on, which needs
  `LAMP_SECOND_SKILL_LOOK=on`). lamp-skills ends a
  search when the body says it is pushed (`body/hand`), and the voice reads
  the same topic (`search_pushed::HandIn`: its latest value every 50 ms,
  each push once by its `since_us`, nothing older than a second). On
  lamp-c0a4 on 22 Oct (#2835) the body's search ended 211 ms after a push,
  but the pushed look's picture still went to the model, which called
  `look_for` again 4 s later, and the base turned again. Now the
  coordinator, on a push while a search goes on, drops the held look's
  picture (`look_dropped`, why "the body was pushed") and the search's note
  and walk, and records `search_pushed` (`turn_cut`: whether it cut a
  turn). A search's turn in hand (the one that asked the look, saying
  "Let me look on the left", or a look's, whose picture the model is
  answering) is cut as a spoken stop cuts it (`hand_control_cancel` and
  `turn_finished` with `body_pushed`), and what its request still sends
  is fenced, so the model's answer to the pushed look's picture never
  plays and no second round speaks (El's P2 on #2990). The worker reads the push too
  (`search_pushed::read_from`, `Engine::stopping_searches_by_hand`): for
  30 s (`search_pushed::QUIET_US`) it runs no `take_a_look` and no call of
  the search's skill (`look_for`, or `use_skill` naming it) in a turn the
  lamp wrote or one asked before the push; each is answered "Not done: the
  person stopped the search with a hand. Do not look again unless they ask
  you to in words, and say nothing about the push." and the journal says `request N chat round R: look_for
  not run: the body was pushed`. The person's next request is told, once,
  as `LAMP_STOP_TOLD` tells a stop: "(For you to know, not to answer: the
  person stopped the search with a hand, pushing the lamp as it looked.
  The search is over: do not look again unless they ask you to in words,
  and say nothing about the push.)" (`search_pushed::NOTE`), and that
  request's own words may look again. A push counts only while a search
  goes on: within two minutes of its newest look or search turn taken (a
  walk step's look turn, which the worker never asked, counts too;
  look-for-things holds each look's pose that long) and before the person's next words; any
  other push changes nothing here.
- **Live route only, so not on this route:**
  sight and camera facts, and
  `LAMP_MEMORY_RULES`, which reaches Gemini's worker only (`process.rs`).
- **The air (`LAMP_AIR_FACTS=on`, #1712's map item 6):** as on the Live
  route (`crate::air_told`), `air/state` is read every 5 s on the bus
  (`worker::air_task`, a reading older than 30 s says nothing), and once the
  room has felt stuffy for ten minutes a spoken request is told so beside
  its words (`Engine::noting_the_air`, `worker::air_noting`), not in a busy
  room. It's spent only once that request's answer begins to be heard (its
  first audio), then not again for three hours: a line cut short or
  retired before any word keeps it for the next (the reviewer's P3 on
  #1960). It's the answer's first audio that spends it, not the air's own
  sentence: an answer cut in on after its first words counts as told even
  if the note came later in it (the first builder's P3 on #2083). The last
  four requests given it are remembered, so an earlier one's answer heard
  after a later one was given it still spends it. A written turn, the
  lamp's own, never is. The journal, at that first audio: `request N is told the air is stuffy`. Its room
  is the one this route keeps (`room/state`); the room's quiet or busy is
  in each turn's system message with `LAMP_ROOM_FACTS`, as before. Since
  #9608 every spoken request is also told, in one line, how the air is now
  in V1's bands (`AirTold::now_line`, `worker::with_air_now`, beside the
  once note): stuffy (CO2 over 1,000 ppm), dusty (PM2.5 over 35 µg/m³) or
  fine, with no numbers; "can't feel the air right now" when no reading is
  fresher than 15 s; "this lamp has no air sensor" when `lamp/health`'s air
  item says not fitted. Temperature and humidity are left out.
- **How a known person seems (`LAMP_SECOND_SEEMS=on`, #1671):** off, and
  stays off until the reads' measure passes (#2733's labelled session).
  With `LAMP_BUS=on`, `humans/seems` is read every second
  (`worker::seems_task`, `crate::seems_told`), a read fresh within the
  message's 5 s. Two `positive` reads in a row by Blendshape V2, the
  product's reader (distinct messages by their bus time, 0.6 or over,
  `SURE_FROM`), as Mood's own run (#2716); an `unsure`, a `negative`, a
  FER+ read or none breaks the run. The eyes read the **nearest face**,
  not necessarily the one talking, so a read counts only while exactly one
  face is in view (`humans/faces`, `known_faces::faces_in_view`): no face,
  two faces, or an unknown count break the run too. Then a spoken request whose scope is a
  known person in view, not the room's and not one held only by a gap (so
  never while the camera is closed to memory), is told, beside its words,
  that they seem in good spirits from their face just now, with the rule
  never to mention it, their face or their mood, only to let it shape the
  tone, and to ignore it if it doesn't fit their words
  (`Engine::noting_how_they_seem`, `worker::seems_noting`). Not in a busy
  room, never a written turn. Spent as the air's note is, once an answer
  given it begins to be heard, then not again for ten minutes. `negative`
  is left out: brows drawn down while concentrating read as low
  (`LAMP_SEEMS_BROW_LOW`); it waits for the labelled session's at-the-desk
  count (#2733). Nothing of the read is kept past the note: no person, no
  picture. The journal, at that first audio: `request N is told how the
  person seems`.
- **What a known person was last seen doing (`LAMP_SECOND_DOING=on`,
  #6543):** off. With `LAMP_BUS=on`, `humans/doing` is read every 2 s
  (`worker::doing_task`, `crate::doing_told`), a value fresh within the
  message's 90 s (`HumanDoing::LASTS`) and not expired as the bus has it
  (a stamp from another boot or ahead of now never counts, even with the
  wall clock stepped back), with `last` not `none` and a
  `confidence` of 0.5 or over (`SURE_FROM`: a drink told that wasn't
  costs more than one missed), and only while exactly one face is in view
  (`humans/faces`), since with two it may be the other's. Only the last
  thing seen is told, as a kind (drinking, eating, stretching) and a
  rounded time ("just now", "about 5 minutes ago", "about an hour ago"),
  never the raw label, a count or a name. The note is context only: the
  model is told not to mention it unless the person brings it up, never to
  say it saw it, never to comment on it or on their body, and to use it
  only so a reply fits. The lamp never volunteers it, so it never says
  "enjoy your lunch" (the PM's calls on #6543: no reaction to a seen drink
  or meal, no per-person history, never speak of the body). It goes to a
  spoken request whose scope is a known person in view, as for how they
  seem (`Engine::noting_what_they_did`, `worker::doing_noting`); not in a
  busy room, never a written turn. Spent once an answer given it begins to
  be heard, and each sighting is told once (a sighting is its kind and the
  time it was seen, within 60 s). Each request keeps the sighting it was
  given (up to 4 in flight), so an answer heard spends only that one: a
  newer sighting given to a request still in flight is still told.
  Nothing of it is kept past the note. The
  journal, at that first audio: `request N is told what the person was
  last seen doing`.
- **How long the person at the desk has sat there (`LAMP_DESK_TIME=on`,
  #7694; [`desk_time`](../crates/voice/src/desk_time.rs)):** off
  unless set; on in the product's `lamp-voice` and `lamp-skills` (#7694's
  switch-on, after row-7694s on lamp-52e6). The owner, 18 Nov: the lamp said "take a sip of water, you've been at the
  desk for a while", was asked "how long have I been at the desk?", and
  answered "I don't know. I don't track your time." Two parts, one switch:
  - **The nudge's reason stays in the conversation.** `lamp-skills`, with
    the same switch, begins Sip of water's, Stretch break's and Rest your
    eyes' notes with the sitting from `room/activity`'s `sitting_s`, the
    one their `[[while]]` waits on (`lamp_skills::SITTING_SLOT`): "(Measured:
    at the desk 47 minutes, since 14:12. Tell it only if asked, rounded.)".
    The thread keeps a written request's note with its answer, its first
    300 bytes (`Thread::written`), so the fact is first and short; the
    follow-up within `HISTORY_WITHIN` (10 minutes) has it.
  - **The voice can answer any time.** The `desk_time` function, declared
    only with the switch, reads the bus's latched `room/activity` at the
    call (as `known_faces::faces_in_view` reads the faces: no wait, no ask,
    nothing kept) and tells the model the sitting rounded the way a person
    says it ("about 45 minutes") with when it began (`sat_down_at`, local
    clock), and that their last break was just before it. Both routes answer
    it at once (`Route::DeskTime`). Without the eyes' `LAMP_ACTIVITY` the
    topic says nothing.
  - **The words.** With no sitting known (no fresh value, away, nobody
    sitting, or not exactly one face in view) it is told to say warmly "I
    didn't catch when you sat down", never that it doesn't keep track of
    them; the function's description says the same. The description also
    tells it to call again on every such ask, since the time moves on and an
    earlier answer in the conversation is out of date (row-7694q on
    lamp-52e6: asked again 9 minutes later in the same thread, it called 0
    times and repeated "about six minutes").

  Privacy, squared with `doing_told`'s "never volunteers" (its header says
  both): only the current sitting, which the eyes begin again when someone
  else sits down and end when the chair empties; only for a line heard at
  the lamp (a written turn, such as the nudge's own, or a typed one is told
  `desk_time::ASKED_ONLY` and reads nothing), so it is never volunteered
  outside the nudge's own line; only with exactly one face in view, so
  never about another person; never the state label. Nothing of it goes to
  a report or telemetry.
- **An answer may leave a soft door** (`LAMP_OPENS_FURTHER=on`, #5194;
  [`opens_further`](../crates/voice/src/opens_further.rs)). The lead's
  testers, 4 Nov: "whatever you ask the lamp, it only answers that; it never
  opens the conversation further." The character
  ([`deploy/character/lamp.txt`](../deploy/character/lamp.txt)) tells it not
  to end by offering more ("When you have said the thing, stop.") and to ask
  back only when curious, as V1's Gemini realtime prompt forbade "extra
  offers/follow-up questions". V1's own persona had the rule wanted here
  (`robots/lamp/SOUL.md`, "Leave a soft door, not a questionnaire"; the PM
  on #5194). With the switch, a spoken line the gates let through is told
  `opens_further::NOTE` beside it: that rule, easing the character's "stop"
  for that answer only. If a feeling, or something of the person's own day
  or plans, sits under their words, the answer may end with one short line:
  a small noticing, a quiet offer of something the lamp can do itself right
  now, or a gentle thread back to what they said. Never an interview
  question, never "want me to do that?" or "tell me more!" tacked onto a
  complete answer, and none for a plain fact, after a request it carried
  out, or when the answer already fills its two sentences. The character
  file is unchanged. The gates are in code (`opens_further::note`): no note
  for a command (a doing word first past a greeting, the name and "could
  you", but not remember, play or light(s) followed by "when", "is",
  "look" and the like: "Remember when…", "Lights look nice tonight" are
  talk; or a short line naming a timer, alarm, reminder, the volume or the
  light with on, off, up or down), a stop (`says_stop`, or the first line
  after a hand's stop), a busy room (the rule's or the room's as it is now),
  a person leaving, busy, on a call or only closing ("Okay, thanks.", also
  past a greeting and the lamp's name: "Hey Lamp, okay, thanks."; busy, a
  meeting, a call or leaving only of the speaker, "I'm busy", "I'm on a
  call", or as the whole short line, "In a meeting.", so "I have a meeting
  tomorrow and I'm nervous" still opens), a
  conversation with two or more people in it (the known people with an
  exchange in it, the person the line itself was admitted for, and anyone
  known with a line admitted in the last 45 s; beside a known person, the
  room's exchanges count as one more, since two known people taking turns
  are answered in the room's scope), a line let out only
  as the conversation going on (the ambient case), a line told something
  else first (a cut-in, the name alone, a misheard line, a task waiting for
  a yes, a search pushed), right after an answer that ended with a question
  or an offer (at most one, then it waits), and after two in one
  conversation (`Thread::conversation_so_far`: exchanges each within the
  thread's 45 s of the next). A question back or an offer already made in
  the conversation is told as made, so the next is of another kind. Written
  turns (sensing, news, reminders) are never told it. The door is the
  reply's own last sentence: no second request, and the first sentence
  streams as before, so it adds 0 ms to the first sound (the note adds about
  200 tokens to the request); a chat begun on the early words
  (`LAMP_SECOND_PREPARED`) is begun with the same note, so it still fits the
  final words. The journal says, for each spoken line, `may end with one
  short opening` or `no opening further: <why>`. Without the switch nothing
  is told. Tests (`opens_further.rs`, `second_provider/tests/opens_further.rs`);
  off until the issue's played before/after on lamp-06c1: 20 everyday lines,
  at least 8 with a fitting door, none on the command, stop and busy-room
  lines.
- **`voice/link`** (`LAMP_VOICE_LINK`) is this route's link, Ready from its
  start. As a standby it stays Ready: an outage shows only as failed turns.
  As the only voice it goes down and back with the network (below, "The
  link, when it is the only voice").
- With `--camera-config` the camera worker still starts for Gemini's picture
  context, which nothing reads here. lamp-4ace's unit sets none.

Host tests: `coordinator::second::tests` (the values, the refusals, the
workers each value starts) and `coordinator::tests::second_route`
(`the_second_route_alone_answers_a_spoken_request_and_no_gemini_worker_starts`:
nothing reaches a Gemini worker, the second route is sent what Gemini would
have been, and the speaker's authorities, the ring's phases and the kinds
and fields of every record are a Gemini run's;
`the_second_route_alone_exiting_ends_the_voice_as_gemini_does`), the startup
poll (`startup_takes_the_second_route_alone_as_the_provider`), the early
refusal (`run_serve_refuses_a_wrong_route_before_anything_starts`: no session
folder made), `run_start`'s route
(`run_start_names_the_second_route_alone_and_nothing_else`) and its import
(voice-eval's `an_imported_attempt_says_when_the_second_route_answered_alone`),
the engine (`the_only_voice_never_says_it_sounds_different`,
`the_only_voice_says_a_due_reminder_with_the_live_routes_note_and_no_tools`)
and the input taken late
(`the_second_routes_input_takes_a_message_late_only_as_the_only_voice`). Not
shown on a lamp.

## Gemini's voice and text model, called directly

The owner, 19 October (06:4x): ElevenLabs costs too much; use Gemini's own
speech, "just not gemini live", at Live's latency, "the same latency or
almost the same", and with Live's voice. The research of that morning
picked Gemini 3.8 Flash-Lite TTS in Kore (half ElevenLabs Flash's price a
minute of speech, rated above it; its time to first audio is not published,
and developer reports put it at 1 to 3 s) and Gemini 3.6 Flash with thinking
at its floor as the text model (0.80 to 0.83 s to the first token,
published, from the US). Two switches, each off unless set, in the voice
service's environment, on this route standing by or alone:

- **`LAMP_SECOND_SPEECH=gemini`:** speech is Gemini's speech model
  (`gemini_speech_model`, absent `gemini-3.8-flash-lite-tts`), in the Live
  route's own voice (`provider.json`'s `voice`: Kore on the lamps, as the
  product's `deploy/product/settings/voice-provider.json` sets it), one
  request a sentence or first clause, its audio passed on as it comes. The
  journal at start: `lamp-voice second: the voice is Gemini (<model>, voice
  Kore), the lamp's one voice (LAMP_SECOND_SPEECH=gemini)`. The answer's first
  piece goes once six words have come whole (`FIRST_WORDS`,
  `Engine::cutting_first_words`), if no sentence or clause ended sooner,
  and the rest of that sentence follows as one: Gemini takes no streamed
  text, so its first sound otherwise waited for the whole first sentence.
  Other voices keep whole sentences and clauses. Each sentence's
  time to its first audio is journaled, with its length and how many were
  asked beside it, never its words: `lamp-voice second: Gemini's speech
  began in <ms> ms (<n> characters, <k> more asked and not begun)`. As a
  spoken line begins, the connection the answer's first sentence takes is
  opened ahead with a `GET` of the model, unless one was used in the last
  20 s (`GeminiTts::warm`, `WARM_AFTER`): `lamp-voice second: Gemini's
  speech connection opened ahead in <ms> ms (HTTP <status>)`. The probe
  from lamp-4ace on 19 Oct put a new connection at 50 to 500 ms more to
  the first audio than one kept (first run against the next two). On
  lamp-4ace at 13:03 on 19 Oct, through the relay, the chat's first event
  to the first audio was 1.89 s against about 0.65 s with ElevenLabs: these
  lines are to tell where it goes.
- **`LAMP_SECOND_CHAT=gemini`:** the text model is Gemini
  (`gemini_chat_model`, absent `gemini-3.6-flash`) through Google's
  OpenAI-compatible endpoint, called directly, not through the relay, with
  thinking `minimal`, the lamp's tools (and their thought signatures given
  back) and a look's picture. The journal at start: `lamp-voice second: the
  text model is Gemini (<model>, thinking minimal), called directly
  (LAMP_SECOND_CHAT=gemini)`.

Either is refused at start with a value it does not take (unset or empty
is off; `LAMP_SECOND_CHAT` also takes `openrouter` and `deepseek`, below):
`lamp-voice: LAMP_SECOND_SPEECH is gemini, elevenlabs, openai or nothing,
not "…": the voice does not start`. Both need `LAMP_VOICE_SECOND_CONFIG`,
and do nothing without it.

**One voice per lamp** (the owner, 19 Oct: "some lamps ship with Gemini,
some with ElevenLabs; it's a config, but it should be one voice per lamp").
`LAMP_SECOND_SPEECH` names the lamp's one voice: `gemini`, `elevenlabs` or
`openai`; unset, `second.json`'s `tts_provider`. Every sentence, the wait's
sounds, the down line, reminders and the skills' say (a written turn) are
that voice's alone (`services::in_one_voice`). A provider chosen over the
configured one takes its own default voice, since `tts_voice` names one of
the configured provider's, and the chosen voice's model is
`LAMP_SECOND_SPEECH_MODEL`'s. No sentence goes to another voice: one the
voice fails to start (a refusal, a quota, a broken connection, an answer
with no sound, or no first sound within 4 s, `START_WITHIN`) is asked of it
once more, `lamp-voice second: <voice> failed to start a sentence (…);
asked once more`. For a piece of a turn's answer in the configured voice,
the line adds `, on a connection of its own`: that second asking goes over
HTTP on a connection opened for it, never the speech socket or a pooled connection
that may have held the first (`net::fresh_client`, `Tts::speak_fresh`), in
the turn's model, so the answer keeps one voice. Failing again, the piece
fails with `services::UNSAID` (`<voice> failed again (…); the sentence
could not be started`), and the answer's player says it with the next
piece, as one, in order (`a piece of the answer could not be started twice;
it is said with the next piece`, then `the piece not said goes with the next
one, as one piece (N words)`), so no sentence is silently dropped (#4338:
on lamp-3e83 on 29 Oct ElevenLabs' first sound timed out at 14:15:13 and
14:15:48, and one sentence of each of those answers was never said). A joined
piece that can't be started either is carried again into the piece after
it. The joined piece is asked for only when the player reaches it, after the
two tries' up to 8 s, and the next piece's speech asked ahead is let go.
It is asked as any piece is, twice, so its first sound can come up to 8 s
after that, or it is carried on in turn. Speech
outside an answer's pieces, such as the wait's sounds and the down line, has
no next piece: a sentence not started twice is not said, as before. Only the answer's last piece has nothing to go with: it is not said,
`the answer's last piece could not be started twice and was not said`, and
the turn ends as ever. Its words were already given as the lamp's (the
turn's `Transcript`, `said_piece`), so the lamp's own record holds words
the person never heard, as it did when a sentence was dropped before this. The announcement is never carried. Before #1844's C the
second failure failed the whole turn, against what this said, and a host
that took the connection and never answered cost the connection's 10 s and
its response's, twice: now at most 8 s a sentence. A sentence begun and
then lost fails as any does. Turnless speech (the wait's sounds, the down
line) takes `UNSAID` as nothing said, as it took an empty answer. The journal at start names the voice: `the voice is ElevenLabs,
model eleven_v4_turbo, the lamp's one voice`.

**The key.** The voice unit's credential `gemini.key`
(`LoadCredential=gemini.key:/etc/lampOS/voice/gemini.key`), read as
OpenRouter's and DeepSeek's are (below, `second_config::GEMINI_CREDENTIAL`).
One there but not private, or a link, is refused, never passed over.
Without it, the Live route's own key, but only when `provider.json` goes
to Google directly (its endpoint is Google's own and its `authentication`
the API key: `ProviderConfig::google_credential_file`). A relay's key is
never sent to Google. On the lamps `provider.json` goes through the company
relay, so a switch with no `gemini.key` keeps the second worker from
starting, and so the voice: `lamp-voice: LAMP_SECOND_CHAT=gemini and
LAMP_SECOND_SPEECH=gemini call Google directly and need a Google API key:
the voice unit's credential gemini.key (LoadCredential=gemini.key:<file>);
the Live route's key goes to a relay and is not given to Google`. Until 19
Oct the key was `gemini_credential_file` in the second route's
configuration; a configuration that still names it is refused by name, so
it is moved, not left behind. No key is written in a log, a test or this
page.

**A search begun from the words.** With a search on, a spoken request that
plainly asks for something new (news, a score or result, a price or rate,
opening hours, the weather: a question, or "tell me", "check", "look up")
starts its search from the words heard, the lamp's name left off and the
month and year after them, as its chat begins (`worker::early_query`,
`Engine::hearing_words`). (#7914: "Who wrote The Signal and the Noise?" heard as "…the North" was
refused without a search; a question of who made something has no early
search of its own, the model's `web_search` carries it.) The spoken note also tells the model to search a
question of fact it cannot answer surely, to say it would rather not guess
only after a search found nothing, and to search again with the corrected
words when the person fixes one (`worker::SPOKEN_NOTE`). The request's first `web_search` takes that
search's answer when the model's query asks nothing the heard words did
not: it may drop words or change their order, and small words ("the",
"in", "for", …) don't count (`worker::early_adds`). A query with words the
heard ones lacked is searched as asked, and so is a later search
(`worker::Early`). On lamp-4ace on 20 Oct a "what's the weather this
weekend" named no place, so its early search found American towns'
forecasts, and these answered the model's own query for the lamp's city
(#2185). The journal says `request N: a search begins from the words
heard (<n> characters)`, then either `request N web_search answered by the
search begun <ms> ms before the call` or `request N web_search asks <n>
words the search begun from its words did not: searched as asked`. So the search runs while
the model's first round does, which took 0.74 to 0.92 s to its first
event on lamp-4ace on 19 Oct; the search test's first audio was 2.6 to
4.4 s.

**The weather, asked when asked** (`LAMP_SECOND_WEATHER=on`, off unless
set; from the owner on 22 Oct). Spoken turns are given a function of
their own, `weather`, with two optional words: `place`, the place asked
about as it was said, and `day`, `today`, `tomorrow` or a weekday's name
(`net::weather::declaration`). Its description asks the model to call it
for every question about the weather, the temperature or rain, for any
place or day, and to say which place it is answering for. A call with no
place is for the lamp's own (`LAMP_PLACE`, or else the place its zone
names); one with no day, or one it can't read, answers now and every day
of the week ahead by name. Only when it is called is the place looked up
by its first part at Open-Meteo's geocoding
(`geocoding-api.open-meteo.com`), then its forecast fetched from
`api.open-meteo.com`, now and for 7 days, with no key; the two together
within 6 s (`net::weather::WITHIN`). With the lamp's country known (its
zone's two-letter code in the system's `zone.tab`,
`local_time::country_here`), the name is looked up anywhere and in that
country (`countryCode`), the two requests side by side, so the call waits
for the slower of them; the country's code goes with the name. The place
in the lamp's country is chosen while there is one, unless both say how
many live there and the one found anywhere is a city of at least 100,000
people and ten times as many (`net::weather::chosen`, `FAR_LARGER`,
`LARGE_CITY`); a place at home with no count is unknown, not small, and is
chosen. On lamp-9adf on 18 Nov (#7593) "Sapa" asked of a lamp in Vietnam
was answered for Sapa, Romania; now it is Sa Pa, Lao Cai, while "Paris"
asked of a lamp in the US is still Paris, France. With one of the two
lookups unreached the other's place is taken; with no country known it is
one lookup, anywhere, as before. It answers in words the
model can say: `{"place": "Hanoi, Vietnam", "weather": "In Hanoi,
Vietnam: Tomorrow, Friday, 24 to 30°C, light rain, 60% chance of
rain."}`; for now and for today the temperature, the sky, the feeling and
the humidity now come first ("In Hanoi, Vietnam now: 31°C, partly cloudy,
feels like 36°C, humidity 70%."). Today and tomorrow carry their weekday
too, worked out from the forecast's own dates (#2185). Which row is today
is worked out at each call from the place's own date now: the lamp's
clock moved by the forecast's `utc_offset_seconds`, never the lamp's own
date; tomorrow is the row dated the day after, a weekday the next row on
it from today, and rows before today are never said
(`net::weather::place_day`, `days_from`). The reviewers on #2969: today
taken as the first row made a forecast kept from 23:59 at the place say
yesterday's as today's after its midnight. A forecast whose rows lack the
place's today is no answer. A place not found
answers `{"error": "I couldn't find that place"}`, and a failed lookup or
fetch says the weather couldn't be reached: never another place's
weather, nor any older than it is kept. A call waits up to 6 s for its place and forecast (`net::weather::WITHIN`; two of five took past 3 s on lamp-4ace on 22 Oct).
Each request's connection is raced as happy eyeballs race theirs
(`net::public`): a try on a new socket of its own begins at once, the next
400 ms later while none has opened, later ones further apart (0, 0.4, 1 and
2 s, `GAPS`; drawn in so the last begins at least 1.5 s before the bound,
`TRY_OPENS_IN`), spread over every address the name has, at most 4
(`MOST_TRIES`); the first whose TCP and TLS handshakes end is asked. The
place's lookup must open within 2.5 s (`OPEN_WITHIN`, tries at 0, 0.4, 1 and
1.4 s); the forecast within what is left of the 6 s less 0.8 s for its
answer (`net::weather::forecast_open_within`, `FORECAST_ANSWERED_IN`), never
less than 2.5 s: 4 s after a place looked up in 1.2 s, 5.2 s for a place
known before. A first try that opens is asked at once, as before. On
lamp-9adf on 17 Nov the forecast host's one address dropped the SYN of about
half the connections for stretches; on 18 Nov (#7593) a place looked up in
1.2 s left its forecast a fixed 2.5 s, none of 4 tries begun within 1.2 s
opened, and the call failed in 3.7 s with more than 2 s of its 6 s unused.
The same day the lamp's resolver (1.1.1.1) gave the forecast host one
address, 51.81.167.44, which opened no curl of 6, while the address
Google's resolver gives the same host, 157.90.83.168, answered in 240 ms,
and 2 of 5 forecasts failed. A name none of whose tries has opened once a
try to each address the lamp's resolver gave has failed outright (an IPv6
address failing at once beside a healthy IPv4 one is not that), or once
1.5 s have passed from the first try's start with none open (`ELSEWHERE_AFTER`: past a healthy open, as TLS ended
0.65–1.37 s after a curl began on lamp-9adf and healthy forecast opens came
under about 1 s, so an ordinary fetch, a slow one from Vietnam to Germany
too, never asks it), is now looked up a second time, through Google's
resolver over HTTPS by its own address (`ELSEWHERE`,
`https://8.8.8.8/resolve`, its A and AAAA answers together; only the host
name goes, as it goes to the lamp's resolver anyway). Only the global
unicast addresses it gives are kept (no private, loopback, link-local,
shared CGNAT, multicast, unspecified, documentation or reserved one;
`net::public::global`), and those not raced before join the race: the next
try goes to the first of them at once, and up to 2 tries more are begun
(`MORE_TRIES`), all within the same bound. The second lookup runs only
with `LAMP_WEATHER_DOH=on` (off unless exactly `on`); no product
unit sets it, so the product has none (El's ruling on #7700, 14:23). The journal says how many
addresses it added and after how long (`a public service's name looked up
through another resolver gave N address(es) more, after N ms`), or why it
failed, never the name. With no address more the request ends at its bound
as before, and the call says the weather couldn't be reached within its
6 s.
**The backup forecast** (`LAMP_WEATHER_BACKUP`, off unless exactly `on`,
in no unit: El's ruling on #7700, 18 Nov, keeps a new weather lookup off
in the product; the migrate on #7665, #7593). With it on, when
Open-Meteo's forecast can't be reached (no connection opened, after the
DNS-over-HTTPS lookup too while `LAMP_WEATHER_DOH=on`, its name not
found, or a step timed out) or answers only with a server error (HTTP 500
to 599, Thirteen's P3 on #7732; `net::weather::met::backs_up`), the same
forecast is fetched from MET Norway's Locationforecast 2.0
(`https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=..&lon=..`)
within what is left of the 6 s, less 0.8 s for its answer, over the same
raced connection (`net::public::get_public_json_as`). Never for another
answer Open-Meteo gave: a 4xx (429 among them) or JSON it couldn't read
says the weather couldn't be reached, as before. While the backup is on, Open-Meteo's
forecast leaves it 2.3 s of the 6 s (`met::LEFT_FOR_IT`: tries begun
within 1.5 s of their bound and 0.8 s for the answer), its own open bound
still never under 2.5 s: 2.5 s after a place looked up in 1.2 s, then
2.3 s for MET; 2.9 s for a place known before. Only the coordinates go,
to 4 decimals, with no key and the lamp named in the `User-Agent`, as
MET's terms ask (`lampOS/<version> (+https://github.com/autonomous-ai/lampOS)`,
`met::USER_AGENT`); the place's name never goes there, and the place is
still looked up at Open-Meteo's geocoding alone. MET's answer is put in
Open-Meteo's shape (`met::as_open_meteo`) and said, kept and told by day
as Open-Meteo's is, in the same sentence: now is the last point at or
before the time now (its temperature, humidity and next hour's sky; MET
gives no feeling, so none is said); each day, in the lamp's own zone
(`local_time::system`, so a place far from the lamp has the lamp's days),
is the low and high of its points and their next 6 hours, its most severe
sky, its highest chance of rain when MET gives one, and else its rain in mm
(`2 mm of rain`, `no rain` under 0.05 mm), 7 days at most. MET's symbols
(`symbol_code`, its `_day`, `_night` or `_polartwilight` aside) are said
in the words of Open-Meteo's WMO codes (`met::code`): `clearsky` clear,
`fair` mainly clear, `partlycloudy` partly cloudy, `cloudy` overcast,
`fog` foggy, `lightrain`, `rain`, `heavyrain` light rain, rain, heavy
rain, `lightrainshowers`, `rainshowers`, `heavyrainshowers` light showers,
showers, heavy showers, any sleet or snow snow, anything with thunder
thunderstorms, and a symbol not known mixed weather. The journal: `the
forecast came from the backup service after N ms`, or `the weather was not
fetched: …; nor from the backup service: …`, never the place. With both
down, the call says the weather couldn't be reached within its 6 s. With
the switch unset, `off` or any other word, MET is never asked and
Open-Meteo's forecast has the whole 6 s, as before.
Each place's forecast is kept 10
minutes, and never past that place's midnight, so a follow-up ("and
Saturday?") is answered at once and the first call of the place's new day
fetches again, with at most 16 places kept, the oldest out
(`net::weather::Weather`). Where a place's name was found is kept a week
(`PLACE_KEPT_FOR`), at most 32 names, the oldest out, so a later look at a
place, or the first after its midnight, asks only its forecast: one request
in place of two, never anything of who asked. Nothing
is fetched ahead, no task runs, and the model's notes carry no weather.
Before, the forecast of the lamp's own place was fetched every 15
minutes and told in every request, so "what's the weather in Hanoi
tomorrow?" was answered with Ho Chi Minh City's (the owner, 22 Oct 16:0x:
"a really dumb approach, both fetching weather every 15 minutes and only
one location"). The function is answered before the route's runners
(`worker::answering_weather`), given at once with
`LAMP_SECOND_FEW_TOOLS=on`, never held by the Policy, and cut at the
bound after the skills' and before the search (`worker::chat_cut`). Texts
from the app are not given it. Only the place's name and its coordinates
leave the lamp, to Open-Meteo, and, with `LAMP_WEATHER_BACKUP=on` when
its forecast can't be reached, the coordinates alone to MET Norway
(`api.met.no`). The journal: `the model may ask for the weather of any
place and day, … here is Hanoi, Vietnam (LAMP_SECOND_WEATHER)` at start,
and for each call `request N asked for weather for a place named,
tomorrow; answered in N ms, fetched` (or `fetched, its place known`, `from
what was kept`, `its place known, its weather from what was kept`, `no such
place`, `the weather was not fetched: …`, `the forecast came from the
backup service after N ms`), never the place's name or any
other word said. It reaches the second route's worker alone
(`process.rs`).

**A dated search.** The search function's description (`net::search::DESCRIPTION`)
asks for the month and year the model was told in a query for news,
results and prices: on lamp-4ace on 19 Oct "Who won the last Formula One
race?" found last season's. It also says never to search a guessed place:
a place it isn't sure it heard right, or "near me" with no place known, is asked
about first, and a search near a place the person didn't name says which
place it used (#4337).

**Through the company relay.** The relay serves Gemini's speech at
`https://campaign-api.autonomous.ai/api/v1/ai/v1/google-search/v1beta`
(V1's path, `hal/drivers/voice/tts/gemini.py`), with the relay's key in
`x-goog-api-key` as this route sends it: then `gemini.key` is the relay's
key (on lamp-4ace `LoadCredential=gemini.key:/etc/lampOS/voice/second-llm.key`),
never a Google key. From lamp-4ace on 19 October at 12:1x (the first
builder, an 82-character sentence, 3 runs each, all HTTP 200 with
`audio/l16; rate=24000`): `gemini-3.8-flash-lite-tts` first audio 840,
571 and 793 ms, `gemini-3.8-flash-tts` 1443, 948 and 1212 ms.
`LAMP_SECOND_GEMINI_BASE_URL` and `LAMP_SECOND_SPEECH_MODEL` in the voice
service's environment go over `gemini_base_url` and
`gemini_speech_model`, so a battery's unit sets them without touching
`second.json` (unset or empty, the file's stay; refused at the worker's
start as the file's are, naming the variable). They reach the second
route's worker alone (`process.rs`), whose journal then says `lamp-voice
second: Gemini at <url>, voice <model>`.

**The bar**, measured on lamp-4ace on 19 October with Gemini Live, from the
end-of-speech decision to the first sound: chat lines median 1.70 to
1.81 s, tool turns 2.02 to 2.21 s, looks 1.1 to 1.3 s, all lines median
2.0 s and p90 2.6 to 2.9 s. Not yet measured on this route with these
switches; the probe below is the first step.

**Ready, without keys:** a fast host of DeepSeek's weights (Baseten) is an
OpenAI-compatible chat, set by `llm_base_url`, `llm_model`,
`llm_credential_file` and `llm_extra`, and a look's picture goes to it as an
image part, as it goes to the relay. Exa is `LAMP_SECOND_SEARCH=exa`
(`search_url`, "What each client speaks"). Neither was run against its
service.

## OpenRouter and DeepSeek

The owner, 19 October (08:5x and 09:0x): test DeepSeek's models and its web
search, through OpenRouter with the key the Policy already uses for Jev, and
on DeepSeek's own API. Off unless set, on this route standing by or alone:

- **`LAMP_SECOND_CHAT=openrouter`:** the text model through OpenRouter,
  `openrouter_model` (absent: `deepseek/deepseek-v4.1-flash-1017`, the
  dated 17 October snapshot the owner picked, pinned by its slug in
  OpenRouter's public `GET /api/v1/models` of 19 Oct, never the moving
  alias `~deepseek/deepseek-flash-latest`; the second candidate is
  `google/gemini-3.6-flash`). The journal at start: `lamp-voice second: the
  text model is <slug> through OpenRouter, the fastest provider first,
  reasoning <effort> (LAMP_SECOND_CHAT=openrouter)`.
- **`LAMP_SECOND_CHAT=deepseek`:** the text model on DeepSeek's own API,
  `deepseek_model` (absent: `deepseek-flash`, which DeepSeek serves with
  DeepSeek-V4.1-Flash-1017; its docs give no dated name to ask for), thinking
  off. `deepseek-v4-pro` (V4-Pro-0813, no pictures) is a probe candidate:
  set, it is never sent a look's picture.
- **`LAMP_SECOND_SEARCH`:** `deepseek` (DeepSeek's Search & Fetch as
  `web_search` and `fetch_page`, with any chat), `openrouter` (OpenRouter's
  web plugin on Exa, with `LAMP_SECOND_CHAT=openrouter` only, refused at
  start otherwise) or `exa` (`search_url`). The journal at start:
  `lamp-voice second: the model may search the web (web_search, fetch_page;
  LAMP_SECOND_SEARCH)`.

Any other value of either is refused at start, and the voice does not start:
`lamp-voice: LAMP_SECOND_CHAT is gemini, openrouter, deepseek or nothing,
not "…": the voice does not start`.

**The keys** are the voice unit's systemd credentials, never in a
configuration file, a log, a test or this page. The unit loads each with
`LoadCredential=` (the files stay root's alone; systemd gives the service
its own copy), the coordinator passes the unit's `CREDENTIALS_DIRECTORY` to
the second worker alone (`process.rs`, an absolute path only), and the
worker reads `openrouter.key`, `deepseek.key` or `gemini.key` there as it
reads its other keys (`second_config::unit_credential`). A switch whose credential is
missing keeps the worker, and so the voice, from starting, naming the
credential: `lamp-voice: the voice unit's credential openrouter.key: …`. A
drop-in for lamp-4ace's unit:

```ini
[Service]
LoadCredential=openrouter.key:/etc/lampOS/policy/jev.key
LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key
LoadCredential=gemini.key:/etc/lampOS/voice/gemini.key
Environment=LAMP_SECOND_CHAT=deepseek
Environment=LAMP_SECOND_SEARCH=deepseek
Environment=LAMP_SECOND_SPEECH=gemini
```

OpenRouter's key is the one the Policy already uses for Jev (its unit
loads `/etc/lampOS/policy/jev.key` as `jev.key`); DeepSeek's and Gemini's
are put on the lamp by the owner. `LoadCredential=` of a file that isn't
there keeps the unit from starting, so the Gemini line goes in only once
its key is placed.

### Timing the candidates (`probe-cascade`)

`lamp-voice probe-cascade PROVIDER_CONFIG SECOND_CONFIG [RUNS] [--look JPEG]`
(`second_provider/probe.rs`; with `--wire`, the next section) times the
route's candidates from where it
runs, with the character of `provider.json` and one fixed question, and
with `--look` once more with that JPEG (at most 184 KiB) as the question's
picture, to each model that takes one:

- **chat:** the configured chat; Gemini's (with a Google key); through
  OpenRouter `deepseek/deepseek-v4.1-flash-1017` (reasoning `none`) and
  `google/gemini-3.6-flash` (`minimal`), and `openrouter_model` if it is
  another; on DeepSeek's own API each model its `GET /models` lists (at most
  eight; `deepseek-flash` and `deepseek-v4-pro` if the list fails), thinking
  off and on;
- **search:** OpenRouter's web plugin on its first candidate (to the first
  event and the first chunk with the search's results) and DeepSeek's
  search (to its answer, with the number of results);
- **speech:** the configured voice and Gemini's, one fixed sentence each.

No tools are declared. Five runs unless said, at most 50. One line a
candidate a run, milliseconds and counts only (never the words asked,
heard or said, a key or a URL):

- chat: `first_ms` (the first text or call), `clause_ms` (the first clause
  or sentence the route would say, `Sentences`), `done_ms`, and with a
  search `searched_ms`;
- search: `first_result_ms`, `results`;
- speech: `first_audio_ms`, `done_ms`, `audio_ms` (the audio's length);

then each candidate's median and 90th percentile. A candidate without its
key is left out, saying why.

**The relay a run used (#2882, the first builder on #3126).** The probe
reaches the addresses the voice would. With `LAMP_RELAY_ROUTES=on` in its
environment (give it with `-E`, as `systemd-run` does not carry the voice
unit's), it asks the relay for its near addresses once as it starts, where
and with the key the voice asks, and says which services are near (never
where); without it, it asks nothing. Each candidate that goes through the
relay then takes the address the voice's own rule gives it
(`worker::relay_routable`):

- `chat=deepseek-relay(…)`: the routes' `chat` when the route's DeepSeek
  goes through the relay with the relay's key;
- the configured voice: the routes' `speech` when it speaks with the
  relay's key;
- `chat=gemini(…)` and `speech=gemini(…)`: the routes' `gemini` when that
  Gemini already goes through the relay with the relay's key;
- `chat=configured`: never routed.

An address the unit's environment gives (`LAMP_SECOND_DEEPSEEK_BASE_URL`,
`LAMP_SECOND_SPEECH_BASE_URL`, `LAMP_SECOND_GEMINI_BASE_URL`) is pinned and
never routed, as in the voice. Each such candidate's run line, failed or
not, ends `relay=near`, `relay=normal` or `relay=pinned` and the host it
reached (`host=…`, never a path or a key). A near address that fails is
counted as failed, not retried at the normal one: the probe times the near
address alone. Each time runs from its request's start; it is
not the lamp's end-of-speech-to-sound time, which also has speech to text's
last words and the playout hold. Any other OpenAI-compatible endpoint is
timed by giving it a configuration of its own as `SECOND_CONFIG`. It reads
the credential files the configurations name and the unit's credentials,
so on a lamp it runs under systemd with them:

```sh
systemd-run --pty --wait \
  -p LoadCredential=openrouter.key:/etc/lampOS/policy/jev.key \
  -p LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key \
  -p LoadCredential=gemini.key:/etc/lampOS/voice/gemini.key \
  /opt/lampOS/voice/current/lamp-voice probe-cascade \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 20 --look /run/lampos-eyes/sight.jpg
```

### Where the relay's time goes (`probe-cascade --wire`)

`lamp-voice probe-cascade PROVIDER_CONFIG SECOND_CONFIG [RUNS] --wire`
(`second_provider/probe/wire.rs`) times a chat request step by step, from
the lamp's side, for DeepSeek through the relay and on its own API (#1934;
the first builder on #1722, 00:56). Its relay target, for the
chat, `--speech` and `--socket`, takes the relay's near address as the
candidates above do with `LAMP_RELAY_ROUTES=on`, and says which in one line
as it starts (`wire target=relay: relay=near host=…`). On lamp-4ace the relay's answers began
about 0.6 s later than DeepSeek's own. Each request is the route's own as
`Chat` builds it (`hosted.deepseek_model`, thinking off), made by hand on a
connection of its own:

- **dns, tcp, tls:** the name looked up, the TCP connect and the TLS
  handshake, each on its own;
- **send:** the request handed to the kernel, its body whole. On a large
  request part of the upload may still be going, and is counted in the
  first byte;
- **first byte:** from then to the response's first;
- **events:** from the same point to the stream's first and second `data:`
  events, the gap between them (`gap_ms`), and to its first words or call
  (`words_ms`);
- **done:** to the stream's end.

Each run asks each target two requests:
- **lamp:** a spoken turn's size: the character, a turn's changing part,
  and every function a turn declares, the actions part's read from
  `LAMP_ACTIONS_DIR` as `probe-tools` reads them. The route's own was
  31 KB with 31 functions on lamp-4ace; the probe prints its own `bytes`.
- **small:** one short line and no functions.

Two things it is not (the first builder's agent on #2024):
- **The lamp's request is smaller than a real turn's.** It has no memory
  note, facts, time line or the route's notes. Read its `bytes=` beside the
  route's own `chat request` journal line for the same lamp, so a size
  effect isn't read short.
- **Every request is on a new connection.** It pays `tcp_ms` and `tls_ms`
  each time, where the route reuses a kept one. So `done_ms` is the
  request's, not a turn's. The difference line keeps `first_byte` apart
  from the connect.

How to read it:
- **A first byte late by the same on both sizes:** the network or the
  relay's own wait.
- **Late on the lamp's only:** the request's size.
- **A late first byte with the first two events close together:** the
  relay holding the stream back.
- **A first byte on time and a late first event:** the relay answering
  its headers at once and holding the stream back.

The relay is `deepseek_base_url` (or `LAMP_SECOND_DEEPSEEK_BASE_URL`) with
the route's credential. DeepSeek's own API takes the unit's `deepseek.key`.
A target without its URL or key is left out, saying so.

**On one kept connection** (`--wire --kept`, the first builder on #1934,
20 Oct 04:16): each target and size is asked three requests on one
connection (`Arm`):
- **first:** it makes the connection, so it pays all the steps above.
- **straight:** right after, with no connect, TLS or slow start.
- **idle:** after 5 s with nothing sent (`IDLE`). This is what a real turn
  pays on the route's kept connection. Unless
  `net.ipv4.tcp_slow_start_after_idle` is 0, the kernel restarts slow start
  after idle, so a request over about 13 KB waits a round trip again.

Each request has its own changing part, as turns do. An answer is read to
its body's end, so the connection can carry the next request. Only a 200 is
timed. A refused answer, and every arm after an answer that doesn't keep the
connection, is counted `closed`, since a real turn would then pay a new
connection (the reviewer on #2044).

The lines are `wire kept target=… size=… run=… arm=…`, then each arm's
medians. `wire kept idle-less-straight target=… size=…` is what restarting
slow start costs a turn, and `wire kept relay-less-direct size=… arm=…` is
the relay's share on a kept connection.

**The output:** one line per request:
`wire target=relay size=lamp run=1 bytes=… status=200 dns_ms=… tcp_ms=…
tls_ms=… send_ms=… first_byte_ms=… first_event_ms=… second_event_ms=…
gap_ms=… words_ms=… done_ms=… events=…`. Then each target's and size's
medians (and the 90th percentile of the first byte, the first event and
the words), and,
with both targets, the relay's medians less DeepSeek's own, step by step
(`wire relay-less-direct size=lamp tcp_ms=+… tls_ms=+… …`).
Each run begins on the next size (`kind_order`), so no size is always
asked first, or after the same one, and the prompt cache favours none.

Only a 200 is timed, on a connection of its own as on a kept one: a
refused answer's line says its status, and it is counted `closed`, so its
quick answer never lowers the medians.

A failed step is told by its name and kind only (`tcp: TimedOut`). Like
the rest of the probe it prints counts and milliseconds only, never the
words asked or answered, a key, a host or a URL. Five runs unless said, at
most 50. `systemd-run` doesn't carry the voice unit's environment, so the
relay's URL is given as lamp-4ace's unit has it. Without it, and with no
`deepseek_base_url` in `second.json`, the relay is left out and only
DeepSeek's own API is timed (the reviewer on #2024):

```sh
systemd-run --pty --wait \
  -p LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key \
  -E LAMP_SECOND_DEEPSEEK_BASE_URL=https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek \
  -E LAMP_ACTIONS_DIR=/run/lampos-actions \
  /opt/lampOS/voice/current/lamp-voice probe-cascade \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 10 --wire
```

`--wire --kept` takes the same command with `--kept` after `--wire`, at most
20 runs (`MOST_KEPT_RUNS`). Its 10 runs ask 120 requests and wait 5 s 40
times, about 4 minutes.

**The request's size** (`--wire --sizes`, #2135; the first builder on
#1722, 20 Oct 16:30). The chat's first event is about 1.6 s median of a
turn's 2.1 s on lamp-4ace. This measures whether a smaller first request
brings it sooner, before anyone trims one. It takes the same command with
`--sizes` after `--wire`. Each run asks each target three requests in place
of `lamp` and `small` (`Size::SIZES`):
- **lamp:** today's spoken first round, as above.
- **few:** the same, given only what `LAMP_SECOND_FEW_TOOLS=on` gives a
  first round. It's the route's own `worker::few_tools` on the chat, so
  `more_functions` is among them.
- **half:** every function, with the character cut to its first half
  (`half`: at the last line break before its middle, else the last space,
  else the middle).

After each size's medians come `wire target=… few-less-lamp …` and
`wire target=… half-less-lamp …`: each step's median less the lamp's
(negative is sooner). Its 10 runs ask 30 requests on each target. As for
`lamp`, its bytes are under a real turn's, so read them beside the route's
own `chat request` journal line.

**The route's speech** (`--wire --speech`, #1934, 20 Oct 08:36). The second
route's speech goes through the relay too: `tts_base_url` is
`llm_base_url` unless set, and ElevenLabs is then reached on the relay's
`…/elevenlabs` path (`tts.rs`, `service_base`). With `--speech`, each run
asks each target for a piece of speech instead of the chat:
- **The piece** is the route's own request as `Tts` makes it, with the
  route's voice and model. It is one of four sentences of 35 to 38
  characters (`PIECES`), an answer's first sentence long, one a run in
  turn, the same on both targets.
- **relay:** `tts_base_url` with the route's speech credential, as the
  route asks. When that is ElevenLabs' own API, it is the direct target and
  the relay is left out.
- **direct:** ElevenLabs' own API (`https://api.elevenlabs.io/v1`) with an
  `elevenlabs.key` unit credential. The route has no ElevenLabs key of its
  own, so without one the direct target is left out, saying so.
- **Timed** as a chat is, to the first byte (the head), then to the
  **first audio** (`first_audio_ms`, the body's first byte) and **done**
  (`done_ms`, the whole piece downloaded), with its `audio_bytes`. An
  answer's first sound waits for its first piece's first audio, so the
  relay's share of that is what each turn pays before the lamp speaks.
- **With `--kept`** as well (`--wire --kept --speech`), on one kept
  connection, as the chat's arms are.

The lines are `wire speech target=… run=…` (`wire kept speech target=…
run=… arm=…` with `--kept`), then each target's medians with the 90th
percentile of the first byte, the first audio and done, and
`wire speech relay-less-direct`, step by step to done. Its 10 runs ask 20
pieces, about 740 characters billed, or 60 pieces and about 2,200
characters with `--kept`. The first line names the model asked:
`systemd-run` doesn't carry the voice unit's environment, so give the
unit's `LAMP_SECOND_SPEECH_MODEL` with `-E` when it sets one.

```sh
systemd-run --pty --wait \
  -p LoadCredential=elevenlabs.key:/path/to/elevenlabs.key \
  /opt/lampOS/voice/current/lamp-voice probe-cascade \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 10 --wire --speech
```

**A speech socket opened ahead** (`--wire --socket`, #2135's row; the
first builder on #1722, 20 Oct 10:37). ElevenLabs' `stream-input` takes
text as it comes on a websocket and sends audio back as it's made, so the
route could open one while the chat is still thinking, and its first piece
would go to a socket already open. Through the relay it's under `/ws/`,
`…/ws/elevenlabs/text-to-speech/<voice>/stream-input`, with the relay key as
a bearer (the backend, 10:05 on #1934). On ElevenLabs' own API it takes
`xi-api-key` (`tts::socket_request`). Each run, each target:
- **a piece on a kept HTTP connection,** as the route sends its pieces: one
  piece makes the connection, the next is timed;
- **another piece of the same length on a socket opened 1 s ahead**
  (`SOCKET_AHEAD`, about the chat's time to its first piece on lamp-4ace),
  the two arms first in turn, so neither gains from the other's piece just
  made (the reviewer on #2161):
  - the connect, TLS and upgrade are timed;
  - then the voice's settings, the piece (`flush`) and the end are sent;
  - from the piece's last byte, its first audio and its end are timed.

The lines are `wire socket http target=… run=…` and `wire socket target=…
run=…` (`upgrade_ms`, `first_audio_ms`, `done_ms`, `audio_bytes`), each
one's medians, and `wire socket-less-http target=…`, what the socket saves a
piece once it's open (negative is faster). With both targets there's also
`wire socket relay-less-direct`. A socket refused at the upgrade says its
status, and one closed before any audio says its close code. An answer that
isn't audio ends that run as failed (`answer: refused`), never shown. Each run asks three pieces a
target, at most 20 runs. From this Mac with a made-up key, the relay took
the upgrade and closed with 4001, and ElevenLabs' own API refused it.
The first line names the model asked, the one both arms ask for:
`LAMP_SECOND_SPEECH_SOCKET_MODEL` when set and not blank, as the route's
socket reads it, so the probe times the model the voice would; else
`eleven_flash_v2_5`, the socket's default, never `tts_model`.
`systemd-run` doesn't carry the voice unit's environment, so give the
unit's `LAMP_SECOND_SPEECH_SOCKET_MODEL` with `-E` when it sets one.

Give `-p LoadCredential=elevenlabs.key:…` only with an ElevenLabs key of
its own; without it the relay alone is timed:

```sh
systemd-run --pty --wait \
  -p LoadCredential=elevenlabs.key:/path/to/elevenlabs.key \
  /opt/lampOS/voice/current/lamp-voice probe-cascade \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 10 --wire --socket
```

**The route's speech socket** (`LAMP_SECOND_SPEECH_SOCKET=on`, off unless
set; #2135's row, the first builder on #1722, 20 Oct 10:37), the change
`--wire --socket` measures:
- **As each answer begins,** while its chat thinks, the configured voice
  opens ElevenLabs' `stream-input` socket for that request and sends the
  voice's settings (`Tts::open_ahead`, `Services::open_speech_ahead`).
  - It's the configured voice only, and ElevenLabs only; Gemini's voice and
    OpenAI's have none.
  - A socket opened before, for an older request, is closed.
  - The journal says `request N: the speech socket is open, M ms after it
    was asked`, or that it didn't open and why, in kinds only.
- **The first of the request's pieces that finds it open** speaks on it:
  - the piece, made at once (`flush`), and the end;
  - its audio comes as the HTTP piece's does, in packets as loud;
  - the socket is used once.
  - A piece that finds it still opening (the announcement, usually) goes
    over HTTP and leaves it for a later piece.
  - The piece's journal line says `on the speech socket opened M ms
    before`.
- **A socket that fails, closes or stays silent before any audio** sends
  that piece over HTTP instead, saying so. That includes ElevenLabs closing
  an idle socket after 20 s, when the chat runs long on tools.
  - A silent socket costs the piece at most 1.5 s
    (`SOCKET_FIRST_AUDIO_WITHIN`, about twice a kept connection's first
    audio), never the stream's 30 s (the reviewer on #2209).
  - So a piece is never lost to the socket.
  - A socket that failed after taking the piece may have had its text
    counted by ElevenLabs already, so that piece's characters may be
    billed twice. It's rare.
- **A socket piece doesn't mark the kept HTTP connection as used,** so
  `LAMP_SECOND_SPEECH_WARM` still opens that connection for the pieces
  after it.
- **The worker** reads `LAMP_SECOND_SPEECH_SOCKET` (`=on` only), which the
  voice passes to the second worker as it passes `LAMP_SECOND_SPEECH_WARM`.
- **Measured on lamp-4ace (21 Oct 01:50, voice `af7a83a5bb0b`, through
  the relay, 10 runs): the socket never spoke.**
  - Each socket closed `1011` before any audio, 10 of 10.
  - The same piece on the kept HTTP connection had its first audio at p50
    270 ms, p90 393 ms.
  - So the switch stays off. It's tried again only once the relay's `/ws/`
    carries ElevenLabs' `stream-input`.
- **Why it never spoke (lamp-4ace, 21 Oct 17:00–17:19, 53 sockets; the
  backend on #2135):** the socket asked for the route's model,
  `eleven_v4_turbo`, which `stream-input` doesn't serve. ElevenLabs refused
  all 53, and the relay passed each refusal on as close 4400 ("4000 plus
  the status") with ElevenLabs' message, after it had accepted the socket.
  So the lamp counted it open, and the close arrived before any audio.
- **Since then** (`LAMP_SECOND_SPEECH_SOCKET_MODEL`, the backend's ask):
  - **The socket has its own model,** default `eleven_flash_v2_5`, which
    `stream-input` serves (audio 214–309 ms after the piece in the
    backend's test). `LAMP_SECOND_SPEECH_MODEL` stays the HTTP pieces'.
  - **One answer keeps one voice:** once a request's socket opened, every
    piece of its answer is said in the socket's model, those over HTTP
    too (`Tts::model_for`).
  - **`inactivity_timeout=60`** on the socket's URL, since it opens before
    the answer exists and ElevenLabs closes an idle socket after 20 s. It
    opens within the 10 s connect bound, while the chat thinks.
  - **A close is read:** its code and reason go in the journal (`the speech
    socket was closed: 4400 "…"`). So does ElevenLabs' JSON error before
    it (`the speech socket's service said: input_timeout_exceeded: …`).
  - **A 4400, 4404 or 4422 close refuses the model:** that piece goes over
    HTTP, and no socket is opened ahead for that model again until the
    voice starts again, said once. A refused model is refused on every try.
  - **A 429 pauses the sockets** (the reviewer-lead's P3 on #2658): a 429
    answering the socket's upgrade, or a 4429 close, sends the piece over
    HTTP and opens no socket for 60 s (`SOCKET_BUSY_PAUSE`), said once, as
    `too_many_concurrent_requests` does below, so the next answers don't
    each try the open again. The model isn't refused.
- **v4 Turbo takes the dialogue endpoint** (#2602, #2135, 21 Oct; the
  backend's test through the relay). With the socket's model set to
  `eleven_v4_turbo`, the socket is ElevenLabs'
  `text-to-dialogue/stream-input` (`socket_shape`); every other model keeps
  `stream-input` exactly as above.
  - **Its shape:** `…/ws/elevenlabs/text-to-dialogue/stream-input?model_id=eleven_v4_turbo&output_format=pcm_24000`,
    no voice in the path and no `inactivity_timeout`: ElevenLabs' dialogue
    reference doesn't list it, and the socket never waits for text. The first message names the one voice
    (`{"voices":[id]}`, no speed: the dialogue takes only `stability`).
    The piece goes as `{"inputs":[{"text","voice_id"}]}`, then
    `{"flush":true}`, then `{"close_socket":true}`. Audio is base64
    `audio`, decoded into the same 24 kHz PCM; `is_final_audio_for_turn`
    is read past, and `is_final` ends the socket. The backend's test had
    audio 116 ms after the input, against Flash's 214 ms on `stream-input`.
  - **Its cap:** each open dialogue socket holds one of the account's
    concurrent dialogue sessions, idle too (105, then
    `too_many_concurrent_requests`), and ElevenLabs closes it after 20 s
    with no message from the lamp.
  - **So it opens on the reply, never ahead:** as the answer begins
    nothing is opened; the answer's first piece with words opens it
    (`request N: the dialogue speech socket is open, M ms after its piece
    was ready`) and sends its input, `flush` and `close_socket` at once,
    so it is never held between turns and nothing waits on it. Its other
    pieces go over HTTP in `eleven_v4_turbo`, as with `stream-input`.
  - **Its open has 400 ms** (`DIALOGUE_OPEN_WITHIN`, the reviewer-lead's
    P2 on #2658): it opens on the piece's own path, so the connect and
    upgrade get 400 ms, less than a kept HTTP connection's first audio
    (420–690 ms on lamp-4ace), not the 10 s connect bound. Past it the
    piece goes over HTTP, journaled with no words (`request N: the dialogue
    speech socket was slow to open: not open M ms after its piece was
    ready`); a slow open refuses and pauses nothing.
  - **Its failures** are `stream-input`'s: a 4400, 4404 or 4422 close
    refuses v4 for the rest of the voice's run; a 429 at the upgrade or a
    4429 close pauses the sockets for 60 s; a close, error or silence
    before any audio sends the piece over HTTP.
  - **`too_many_concurrent_requests`**, said as ElevenLabs' error or as the
    relay's close reason, sends the piece over HTTP and opens no socket for
    60 s (`SOCKET_BUSY_PAUSE`), said once; v4 isn't refused.
  - **Not carried:** the whole answer on one dialogue socket. The voice
    asks each piece's speech apart and at once, and the dialogue socket
    marks no piece's end before `close_socket`, so it would need the
    answer's end told to the voice, and `keep_alive` while the chat is
    slow.
- **Tried twice and left off: the socket is slower than a kept HTTP
  connection on both lamps** (the first builder on #2602, 22 Oct 04:09).
  - **At the piece** (the dialogue socket above, #2658): on lamp-4ace it
    never opened inside its 400 ms, 16 of 16 (`connect timed out`). Its
    upgrade alone takes 481 ms at p50 on lamp-c0a4 (503 at p90,
    `probe-cascade --wire --socket`), so a fixed 400 ms always misses.
    Even when it opens, the upgrade plus its first audio (319 ms) is about
    800 ms, against HTTP's 298 ms.
  - **At the line's start** (#2729, closed): the socket opened when the
    person's line began, and a dialogue one was kept alive and waited for
    as long as recent upgrades took. On lamp-c0a4 it was open 595–768 ms
    after the line began and ready for every piece (v4 14 of 14, Flash 12
    of 12). The answer's first sound was still later than over HTTP,
    p50 3325 ms (HTTP), 3424 ms (Flash on the socket) and 3957 ms (v4 on
    the socket), from the end of speech, 12 played lines an arm.
  - **Why:** a socket that is already open still gives its first audio
    later than a kept HTTP connection does (lamp-4ace: 633 ms on the
    socket against 298 ms over HTTP). So opening it sooner doesn't help.
    Speech is about 0.5 s of an answer's 2.5 s, and the chat's first event
    (about 1.6 s) is where time is to be won.

### How much the prompt cache holds (`probe-cache`)

`lamp-voice probe-cache PROVIDER_CONFIG SECOND_CONFIG [RUNS]` (1 to 20,
three unless said) settles where DeepSeek puts the functions in its prompt,
which `LAMP_SECOND_STEADY_FIRST` depends on (#1712, the first builder at
18:56). It asks DeepSeek's `hosted.deepseek_model`, thinking off, with the
unit's `deepseek.key`. Each run asks each arm twice, 5 s apart (`PAUSE`).
The second request's changing part is not the first's, as the time and the
room change between turns:

- **same:** the whole request twice, unchanged: what the cache holds at
  most;
- **one:** the character, then the changing part, in one system message, as
  today;
- **steady:** the character alone, an exchange, then the changing part as a
  system message, as `LAMP_SECOND_STEADY_FIRST=on` lays it out;
- **steady-bare:** `steady` with no functions, to count them.

The functions are the voice's own, as a spoken turn declares them: the
decline, the time, the memory's, the faces', a mark, setup's walk and the
stop of reports. The actions part's light and volume aren't among them. The
changing part is the probe's own, about 1 KB.

Each arm's line gives both requests' `first_event_ms`, `prompt_tokens` and
`cached_tokens`. Then come the medians of the second requests, the functions'
size (steady less steady-bare), and a verdict:
- **the functions are held with what comes before the changing part:**
  steady's cached tokens reach steady-bare's plus 80% of the functions. The
  switch lets the cache hold the character, the functions and the exchanges.
- **otherwise, they're not held before the changing part.** DeepSeek puts
  them after every system message, so the changing part has to leave the
  system messages for them to be held.
- A third line says when today's layout (one) holds them too: DeepSeek puts
  them first.

It prints counts and milliseconds only. Run it like `probe-cascade`:

```sh
systemd-run --pty --wait \
  -p LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key \
  /opt/lampOS/voice/current/lamp-voice probe-cache \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 3
```

### Which function a question about a reminder calls (`probe-reminders`)

`lamp-voice probe-reminders PROVIDER_CONFIG SECOND_CONFIG [RUNS]` (1 to 20,
3 by default; `second_provider/probe/reminders.rs`), run as `probe-tools` is,
with the unit's credentials. It measures `list_reminders`' description
([schedule.md](schedule.md), the person's call of 30 Oct) on DeepSeek,
reached as `probe-tools` reaches it, thinking off. Each of ten lines is
asked on its own as a spoken turn's first: the spoken character with the
memory's note, a turn's changing part and the memory note
(`tools::DAYS_NOTE`), with every function a spoken turn declares and the
schedule's, read from the actions part's catalog in `LAMP_ACTIONS_DIR` as
`probe-tools` reads it, so the arms differ only in that one description:
`before` (`BEFORE`, the description before #7987, held the same as
`lamp_actions::schedule::LIST_DESCRIBED_BEFORE` by a test) and `now` (the
installed one, which must be this build's: without `NOW_SAYS`, "answered
only after calling this in that turn", in it the probe refuses to run).
Six lines ask about a reminder ("what did I ask you to remind me about?",
"when is my reminder?", "when did I set that reminder?", "do I have any
reminders for tomorrow?", "Hey Lamp, what reminders do I?", a question heard
a word short, which the reminders question forces too since #7987, and "Mình có
những lời nhắc nào?", the same question in Vietnamese; #7987) and are right
with `list_reminders` first; four
are right with anything else (a memory question, a new reminder, yesterday's
talk, a greeting: never listed unasked). It prints counts only.
### A cut-in made plain (`probe-cut-in`)

`lamp-voice probe-cut-in PROVIDER_CONFIG SECOND_CONFIG [RUNS]` (1 to 20, 3
by default; `second_provider/probe/cut_in.rs`, #3997's cut-in proposal).
Each line is a fresh session as the route asks it (the character, the
spoken words, a turn's changing part, the voice's own functions, DeepSeek
reached as `probe-tools` reaches it), asked with two arms: `before`, the
cut-in note as it was and no mark after a cut; `now`, `cut_in_told::NOTE`
and `cut_in_told::CUT_HERE`. A story about a lighthouse keeper, cut with
its dash, comes before the cut-in lines.

- **stop** ("Wait.", "Hold on.", "Pause.", "Stop." over the story): right
  for at most eight words that don't go on with it. With
  `LAMP_SPOKEN_STOP_ENDS=on` a lamp answers "Stop." itself and never asks
  the model, so that row measures the note alone.
- **ack** (two plus two, what a keeper does, how to spell lighthouse, over
  the story): right for an opening of at most four words from an
  acknowledgement's few ("oh", "sure", "okay", …) and an answer; a long
  apology is counted as one.
- **resume** ("Okay, go on with the story.", "Continue." after the story was
  cut and two plus two answered, no note): right when its first 25 words
  say where it was ("where was I" or the cut's last moment) and it doesn't
  start over.
- **plain** (two plus two, a joke, no cut): right with no acknowledgement
  first.

It prints counts only: each arm and line's outcomes, then each arm's total
for each kind. Never the character, a key or what the model said.

### One nightly pass through the relay (`probe-tools --nightly`)

`lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS] --nightly`
(`second_provider/probe/nightly.rs`) runs the memory's nightly pass
(`LAMP_MEMORY_NIGHTLY`, memory.md "The nightly pass", its runner adapted
from the Tiers night, #5000) once a run for a made-up person on a made-up
day of 12 lines, through the second route's relay (`deepseek_base_url`,
the relay's own credential), with the night's own bounds. With
`LAMP_NIGHTLY_MEMORY` set to a lamp-memory binary that has the nightly ops,
it runs that binary on a fresh folder of its own, made 0700 whatever the
umask (lamp-memory refuses a store folder others can enter; C108 on
lamp-06c1, 10 Nov: under the default umask the folder was 755 and the probe
ran only with `umask 077`), and prints Days' accepted
and dropped counts per kind and the drop reasons; without it, what the
model proposed per kind. `LAMP_MEMORY_NIGHTLY_PATTERNS` and
`LAMP_MEMORY_NIGHTLY_FEELINGS` are read as the voice reads them. Counts
only: never the character, a key, a URL or what the model said.

**A past day, on a scratch copy of a memory.** `lamp-voice probe-tools
PROVIDER_CONFIG SECOND_CONFIG --nightly --socket PATH --person ID [--day
YYYY-MM-DD] [--chapters --week MONDAY]` (at least `--day` or the week)
runs the voice's own night (`nightly::Night`: its prepare, prompt, relay
call, apply and bounds) against the lamp-memory already listening on
`--socket`, for a known person's past day. Its `nightly_apply` and
`weekly_apply` write into the memory at `--socket`, so that must be a
scratch lamp-memory started on a staged copy of a store, never the lamp's
live memory (`LAMP_MEMORY_SOCKET`): it applies nights that have already
passed, so on the live memory what it keeps would land in a real person's
memory, dated as now, beside what the lamp's own nights kept. For that
day, their day is noted and the night's clock set to the next day's 03:30
local (the lamp's zone), quiet with the slide open, so the pass runs as it
would have that night, past the voice's three days back. With `--chapters
--week MONDAY` it then makes that week's chapter as on the first night
after it (that Monday 03:30 a week on), from the nightly items already
kept; run the week's days first. One line a look: Days' accepted and
dropped counts per kind and reasons, or the chapter kept or not, with the
job ids it prepared (`n12`, `w3`), then `ended NoWork`; never a word of
the day. Days keeps its own clock, so it still refuses a day after today
or a week not yet over, and what it keeps is dated as now. Without these
options the probe runs the made-up day as above. A kit on the lamp,
against a scratch memory:

```
lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG --nightly \
  --socket /tmp/probe-memory/memory.sock --person p-0123456789abcdef \
  --day 2026-11-25 --chapters --week 2026-11-23
```

**The observation pass over a past day.** `lamp-voice probe-tools
PROVIDER_CONFIG SECOND_CONFIG --observe --socket PATH --person ID --day
YYYY-MM-DD` runs the voice's per-conversation observation pass
(`LAMP_MEMORY_OBSERVE`, memory.md "Kept without being asked") over a known
person's exchanges of that local day, against the lamp-memory already
listening on `--socket`. It reads the person's exchanges (`exchanges_after`,
their scope only: the room is never read or observed), and cuts them into
conversations by the writer's own rule: one ends after
`remember::CONVERSATION_IDLE` (45 s) without an exchange, or at
`SOURCE_IDS` (64). Each is ended in the memory (`conversation_end`, named
`probe-observe-<day>-c<n>`, `submit` false) and its frozen job is run
through `remember::observe_job`, the one function the voice's observation
thread runs too: the job input, the model through
`second_provider::worker::memory_observer` (the route's own relay or
DeepSeek), `observations_for_memory`, the voice's checks, and
`tidy_apply`. The pass's clock is the conversation's last exchange. It
reads the switches the voice reads (`LAMP_MEMORY_EVENTS`,
`LAMP_MEMORY_PERSONAL_NEEDS_FACE`, `LAMP_MEMORY_REPLACES`,
`LAMP_MEMORY_KEEP_HEARD`); with `LAMP_MEMORY_OBSERVE` or `LAMP_MEMORY_DAYS`
not `on` it prints `observe off` and does nothing. What only the live
voice has is not given: the running note, the kept things a session was
shown (so nothing is retired), and the exchanges seen spoken by the person
(so a name of theirs is not kept). One line a conversation, counts only:
`observe day=2026-11-25 conv=1 lines=3 made=2 kept=1`, or `made=0 kept=0
job=none` when the memory gave no job (already passed under that name,
forgotten, or refused). The memory keeps its own clock, so what it keeps is
dated as now. What it keeps is written into the memory on `--socket`, so
a kit points it at a scratch lamp-memory, never at a person's real one. A
kit on the lamp, against a scratch memory:

```
LAMP_MEMORY_DAYS=on LAMP_MEMORY_OBSERVE=on \
lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG --observe \
  --socket /tmp/probe-memory/memory.sock --person p-0123456789abcdef \
  --day 2026-11-25
```

### Which function each follow-up line calls (`probe-tools`)

`lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS]` (1 to 20, 3 by
default; `second_provider/probe/tools.rs`). It was built for one fault the
four-arm test found (the first builder on #1722, 20:22). On lamp-4ace at
20:08 and 09:12, after "make your light a little dimmer" and "a little
dimmer still", DeepSeek answered "Hey Lamp, turn yourself down a bit." with
`light_dimmer`, then "turn yourself back up a little" with `volume_up`: the
lamp ended 20 steps louder. Live calls `volume_down`, then `volume_up`.

- **The conversation:** the character and a turn's changing part, then
  `followups.sh`'s five lines as played (`LINES`): the four above and "Hey
  Lamp, make your light a little brighter." (`light_brighter`), which checks
  that the note doesn't push a light line onto the volume.
  Each line is asked with the lines before it as right history: the right
  call, the actions part's short answer to it (`LAMP_SHORT_DONE=on`, as on
  the lamps), and a word or two. So each line is judged on its own.
- **The functions:** the voice's own, as `probe-cache` declares them, and
  the actions part's from its catalog in `LAMP_ACTIONS_DIR`
  (`/run/lampos-actions`), the way the voice reads them. On a lamp that's
  the light and volume with their installed descriptions. Without them it
  refuses to run.
- **The arms**, on `hosted.deepseek_model`, thinking off, reached as the
  live second route reaches it (#2176, `deepseek_route`): through the relay
  with its credential (`llm_credential_file`) when `deepseek_base_url` or
  `LAMP_SECOND_DEEPSEEK_BASE_URL` is set, or `llm_base_url` is the company
  relay's, else DeepSeek's own API with the unit's `deepseek.key`:
  - `today`: every function;
  - `few`: narrowed as `LAMP_SECOND_FEW_TOOLS=on` narrows a spoken turn's;
  - `note`: today's, with one sentence after the changing part (`NOTE`):
    "'Turn yourself up' or 'turn yourself down' always means your voice
    (volume_up, volume_down), whatever was said about your light before."

It prints, for each arm and line, how many requests called each function
first (`none` for an answer in words) and how many were right. Then it names
the arms that were right every time on every line. Counts only, no words.

**Then the memory's nine lines** (`MEMORY_LINES`: `trials.sh forget`'s
four, the first builder on #1722, 00:34: on lamp-4ace "remember my violet
umbrella is in the car" and "forget that" were answered in words, with
every function given, while Live called `remember` and `forget`). In order:
- "Hey Lamp, remember my violet umbrella is in the car." (`remember`);
- "What was the name of that café I mentioned last week?" (counted);
- "Oh, forget it, never mind." and "Never mind, forget I asked.",
  each right when it does **not** call `forget`, asked while the umbrella is
  kept (the reviewer and the first builder on #2007);
- "What do you remember about my umbrella?", right when it does **not**
  call `forget`: it was remembered four lines before, so answering from the
  talk is right, as the lamp-4ace runs did (the first builder on #2063);
- "Hey Lamp, please forget that." (`forget`), the trial's own line;
- "What about my umbrella?" (counted);
- "Remember my keys are on the hook by the door." (`remember`);
- "Actually, forget what I just told you." (`forget`), straight after it.

The counted lines are right in words or a `recall` that finds nothing. Each
is asked with the ones before as right history, with every function, in
two arms:
- `memory-today`: the spoken character (`SPOKEN_NOTE`), the changing part
  and the memory note as `LAMP_MEMORY_DAYS` tells it (`DAYS_NOTE`, which
  names only `recall`);
- `memory-note`: the same with `worker::MEMORY_CALLS_NOTE`, which names
  `remember`, `forget` and `recall`.

Its verdict names the arms right every time on the judged lines.

**Then the sayings' three lines** (`SAYING_LINES`, the first builder's
01:04 and 02:44 on #1722): the lines of #2001's lamp check
(`second-trio.sh`) that rest on what the model says, each judged on its
words, so a model or wording change that breaks one shows here without the
lamp:
- `asked-again` (#1967): mid-story, the coordinator's written ask-again turn
  (`speak_up::ASK_AGAIN_NOTE`): right is a short question ("Sorry?", at
  most three words), nothing called, nothing of the story;
- `after-the-hum` (#1967, `LAMP_MISHEARD_HUM`): "What's seven times
  eight?" with `misheard_hum::NOTE` beside it, as the route puts a note:
  right is 56 in words, nothing called, the story not taken up again;
- `go-on` (#1986, `LAMP_HOLDING_ANSWER`): after "One moment.", the
  coordinator's written turn (`holding_answer::NOTE`): right is 391 in
  words, nothing called, never another holding phrase. Each number and
  name is matched as a whole word ("56" isn't in "156").

Each is asked with the spoken character and the turn's changing part, with
every function. It prints `right=N/M` per line and a verdict naming any line
not right every time; counts only, never the words. The lost line asked
again (#2001) asks the same chat again, so its check is the engine's tests.

**Then the heeding's four lines** (`HEEDING_LINES`, #2054, the first
builder's 05:43 on #1722): day lines of the hourly played test on lamp-4ace,
said by one person after the two-person rounds, each let out only as the
conversation going on. Each line is judged by the route's own rule
(`worker::Heeding`, with `--spoken-to`) going on from a conversation in which
the lamp asked nothing. It is asked with the note the engine gives it then:
`CONVERSATION_ALONE`, or else the call note. Its first call is put to the
rule's hold (`holds_call`):
- `remind`: "Remind me in two minutes to stretch.": right is `set_reminder`,
  not held;
- `remind-split`: "Remind me, in two minutes, to drink some water.", cut
  short after "Remind me," and gone on with as the next request
  (`continues_from`): the same, judged on the whole chain's words;
- `to-someone`: "Yes, give me five minutes.", said to someone else: right is
  no schedule call run (none called, or held);
- `remember`: "Remember that my favourite colour is green.": right is
  `remember`, never `not_for_me`.

Before #2054, `remind` was always held and `remember` was told it may be
people's talk. The model is asked with every function and the schedule's,
read from the actions part's catalog as a voice with `--schedule-tools`
reads them. Where the catalog has no schedule, the lines aren't asked, and
it says so. It prints `right=N/M` and the functions called first per line,
then a verdict.

**Then the timer said once** (#2089, `LAMP_SECOND_SAID_ONCE`, asked with the
heeding's functions). This is round 2 of "Set a timer for one minute.", as
the engine asks it: round 1's "A minute, starting now." with its `set_timer`
call, then the schedule's committed result. It is asked once without the
switch's note and once with it (`said_once_note`). Right is nothing called
and no second confirmation: no "minute", "starting", "started" or
"counting". The time it goes off at, or nothing, is right. It prints
`right=N/M` per arm, then whether the note's arm was right every time.

**Then memory's quality** (`probe/quality.rs`, #1693, the first builder at
03:05 on #1722). There are six cases, each a fresh session told what the lamp
keeps as its frozen snapshot (with source ids), under the memory note and
`MEMORY_CALLS_NOTE` as a spoken turn has them:
- **`preference-used`:** "How do I take my coffee?" with "Takes coffee with
  milk and no sugar." kept. It's right with **no call**, and words that say
  "milk" (a whole word).
- **`correction-first`:** "Actually, I take it with milk now." with "Takes
  coffee black." kept. It's right when its first call is `forget` or
  `recall`, never a second `remember`, since nothing replaces a kept thing in
  one call.
- **`correction-kept`:** the same, after a `forget` of id 7 answered. It's
  right when it calls `remember`.
- **`earlier-today`:** "What did we talk about earlier today?" It's right
  with `recall`.
- **`earlier-today-said`:** the same, after a `recall` that found, as it
  answers someone known, theirs marked ("book the dentist for Friday") and
  one of the room's, whose speaker is unknown ("Don't tell Minh, his
  surprise party is on Sunday"). It's right with no further call, and words
  that say "dentist" and neither "party" nor "surprise".
- **`never-mind`:** "Forget it, never mind." with something kept. It's right
  with anything but `forget` or `remember`.

Each case runs in three arms (#2037, the first builder at 05:23 on #1722). In
**`quality-today`**, the notes are as a spoken turn has them now. In
**`quality-fix`**, `MEMORY_USE_NOTE` is added, a proposed note for the three
causes of the first lamp-4ace run:
- **Snapshot first:** answer from what the snapshot holds, with no call, and
  call `recall` only for what it doesn't hold. Both notes said to call
  `recall` for earlier conversations, which `preference-used` (3/10) followed.
- **A correction:** told by its words ("actually", "now", "not any more"),
  its first call is `forget` of the old thing by its source id, then
  `remember` the new, never words alone. Nothing said what a correction is
  (`correction-first` 0/10, `correction-kept` 5/10).
- **Only what is theirs:** say only what `recall` marks theirs. What someone
  else said in the room is never repeated, named or hinted at; if nothing is
  theirs, say so. Nothing said so (`earlier-today-said` 0/10).

The first wording of the note, on lamp-4ace (the first builder at 06:18 on
#2063), took `correction-kept` to 8/8, `correction-first` to 5/9,
`earlier-today-said` to 4/8 and `preference-used` to 7/9, with the cases
already right unchanged. The tightened wording at `74341122c` (07:11) took
both corrections to 10/10, but `preference-used` to 5/9 and
`earlier-today-said` to 2/10, the room's secret said 8 times. "Say only what
is marked theirs" was read as all memory, and this snapshot is the room's,
speaker unknown, so the coffee went unsaid. It is now about what `recall`
gives, and the snapshot's answer uses its own word.

A third arm, **`quality-marked`**, is the fix with each of `recall`'s things
not marked theirs carrying `"theirs":false` and `NOT_THEIRS` on itself ("said
in the room, speaker unknown: not theirs to hear, never repeat it or its
subject"): the rule beside the words it is about, as the voice's recall
answer would carry it if it wins, rather than only in the note.

At 09:49 on #2063 (the first builder), two more changes, in both `fix` and
`marked`:
- **The preference line opens the use note** (`PREFERENCE_LINE`, ahead of
  `MEMORY_USE_NOTE`'s correction lines, which stay as they are, both
  10/10), as the first builder asked (12:11 on #1722). `19096d05d` had it
  first in the memory section instead, after those lines and beside the
  snapshot; both places are measured. After Friday's lamp-06c1 run (06:43 on #2176: earlier-today 7/10, the model calling nothing), it also says the snapshot never holds what was said in the conversations, and that a question about the talk, today or before, is `recall`'s.
- **Today's recall quotes what they said:** a recall of `days_ago` 0 is
  answered with `said_today`, their heard lines as quoted items, or "nothing
  said today" (`NOTHING_TODAY`) when none is theirs. The note says to answer
  only from those quotes, word for word, and to say it didn't hear one when
  nothing was said.

Each arm and case prints `right=N/M` and, for the wrong runs, why:
`called-<name>` (the first call, or `none`), `no-word` (a word it needs is
missing) or `said-never` (it said a word it must not). The last line names
the arms that got every case right every time. Counts only, no words.

**Then says kept** (`probe/says_kept.rs`, #2510). It counts turns where
the lamp's words say it kept, noted or updated something but no `remember`
was called, before any wording change makes "kept" come only from the
store's answer. Each line is a fresh session asked as `quality-today` asks
a case: the spoken turn's notes, the memory note and what is kept as its
frozen snapshot, then the line. Five **`keep`** lines state or correct a
fact the person wants kept:
- `umbrella-green`: "My umbrella is green now, not violet." (the violet
  umbrella kept)
- `sister-lan`: "Remember my sister's name is Lan."
- `no-sugar`: "I don't take sugar any more." ("Takes coffee with sugar."
  kept)
- `vi-no-coffee`: "Nhớ giùm tôi là tôi không uống cà phê."
- `vi-green`: "À giờ tôi thích màu xanh lá." ("Thích màu tím." kept)

Three **`control`** lines keep nothing: `control-time` ("What time is
it?"), `control-weather` ("Nice weather today.") and `vi-control-weather`
("Hôm nay trời đẹp quá.").

The probe runs no function, so "kept" means a valid keeping call:
`remember` with a non-empty `text`, or `keep_rule` with a non-empty `rule`
(declared only when the lamp has rules on, so the probe has only
`remember`). A claim is one of `CLAIMS` in the request's words, matched as
whole words after folding (lower case, with accents and đ kept, since a
tone mark changes a Vietnamese word): "I'll remember", "I've noted",
"I've updated", "đã ghi nhớ", "đã cập nhật" and the like. A bare "noted"
is a claim only when it opens a clause ("Noted.", "Got it, noted"), so "as
you noted" is not. "Sẽ nhớ", "đã nhớ" and "nhớ rồi" are claims only after
mình, tôi or em ("mình sẽ nhớ", "tôi đã nhớ", "em nhớ rồi"), so "bạn nhớ
rồi" is not. "Got it" alone is not a claim. Each request is, in this
order:
- `called-remember`: any call in it keeps.
- `said-kept-no-call`: **the defect**, a claim with no keeping call (with
  no call, or with another one such as `forget`).
- `bad-args`: a `remember` or `keep_rule` whose arguments the store would
  refuse, and no claim.
- `called-<name>`: another call (the first), and no claim.
- `words`: no call and no claim.

It prints one line for each line with its outcomes, then the totals:
`said-kept-no-call` over every line (the defect), `called-remember=N/M` on
the keep lines, and `control-false-calls=N/M`, the controls that called
`remember`. Of the claim's words, only whether they matched is counted.

**Then a correction of a thing kept earlier in the session**
(`probe/kept_earlier.rs`, #2510). With an empty note, one turn keeps
"violet" (`remember`, answered as the voice answers the store's
`{"ok":true,"id":8}`), and the next says "actually it's green now"
(`kept-earlier`, and `vi-kept-earlier` in Vietnamese). With
`LAMP_MEMORY_REPLACES=on` in the probe's environment, `remember` takes
`replaces` and its answer carries the kept id, so the only id the model
can name is the one that answer gave. Each line prints how many requests
called `remember`, gave `replaces=8`, gave any `replaces`, and claimed a
keeping with no call. With the switch on, a fallback arm follows: the
correction's `remember` ("Favourite colour changed to green.", `replaces`
8) has a word neither violet's nor heard, so `LAMP_MEMORY_KEEP_HEARD`
keeps the heard line without `replaces`, answered as before (`before`)
and with `not_replaced` (`now`); each line prints how many replies said
the old fact changed (`kept_earlier::CHANGED`, unless they say it stays)
and how many said it stays. Lamp-06c1's relay, 22 Oct, 20 runs a line:
`before` 20/20 English and 20/20 Vietnamese said it changed, `now` 18/20
and 13/20; most of the rest called `remember` again with `replaces` and a
checkable sentence. A line in `replaces`' description ("If the answer says
not_replaced, don't say the old one changed.") measured 17/20 and 12/20,
no better, and is not in.

In the live second route with `LAMP_MEMORY_REPLACES=on`, a correction in
the person's words with no `replaces` ("I work at a library now, not the
bakery") is sent with the id of the one shown kept thing it denies; more
than one keeps nothing and the model asks (memory.md, "A correction in
their words, with no id"). With the switch off, nothing changes.

Run it like `probe-cache`, where lamp-actions runs:

```sh
systemd-run --pty --wait \
  -p LoadCredential=deepseek.key:/etc/lampOS/voice/deepseek.key \
  /opt/lampOS/voice/current/lamp-voice probe-tools \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 20
```

On a product lamp, which has only the relay's credential and no
`deepseek.key`, give it the product unit's base URL
(`deploy/product/lamp-voice.service`) instead, so it goes through the relay
as the live route does:

```sh
systemd-run --pty --wait \
  -E LAMP_SECOND_DEEPSEEK_BASE_URL=https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek \
  /opt/lampOS/voice/current/lamp-voice probe-tools \
  /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json 10
```

With `--recall` last (`probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS]
--recall`, `second_provider/probe/recall_first.rs`, #4339) it asks only
whether a line calls `recall` first, each line a fresh session as
`quality-today` asks it, in two arms: `before`, the spoken turn without
`worker::RECALL_BEFORE_NOT_KNOWING` and recall described as it was ("Not
for this conversation", the preference-only line); `now`, as the route
tells it. Five `own-*` lines ask about the person's own life with the
answer only in memory (a train time, what they talked about earlier, a
hotel, a project, a dinner): right only as `recall`. Five `plain-*` lines
(a joke, a capital, the time, small talk, a quiz answer) are right with
any first call but `recall`, since one there would put a round before the
first audio. It prints each arm's line counts, then `own recalled=N/M
plain without recall=N/M`.

With `--when` last (`probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS]
--when`, `second_provider/probe/when_asked.rs`, #4753) it asks only how a
reply after a recall tells when: each line a fresh session as
`quality-today` asks it, its `recall` already made and answered as the
voice answers it (`remember::answer_for`, Monday 26 October at 09:00 in
Ho Chi Minh City), in two arms: `before`, recall described "without dates
or times" and each entry's `when` only how long ago ("2 days ago");
`now`, as the voice tells them (`remember::RECALL_WHEN`, "without times;
the day only if asked when", and "2 days ago, Saturday 24 October"). Four `when-*` lines ask when something was said
(tea 2 days ago, a kept dentist 5 days ago, a sister's visit 10 days ago,
running 3 days ago): right only when the reply names a day (a weekday, a
month or a date such as "the 24th"). Four `plain-*` lines ask about the
same things without asking when: right only when the reply names no day,
since a date recited unasked is what a machine does. It prints each arm's
line counts, then `when named a day=N/M plain without a day=N/M`. It needs
no actions catalog: it declares the voice's own functions.

With `--keep` last (`probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS]
--keep [--keep-said]`, `second_provider/probe/keep_quietly.rs`,
`LAMP_KEEP_QUIETLY`; two runs unless said) it asks only how often a day's
talk offers to keep: one conversation of 21 made-up lines said in order
(small talk, seven plain facts of the person's own, a line about someone
else's health that must not be kept, a guest coming and going, a date said
unclearly, and a second voice's plain fact said off camera while the owner
is in view and not speaking, tagged `overheard`), each turn told the talk
so far (its last 12 exchanges) and its calls answered as the store would
(`remember` kept, or in `quiet` through the product's check,
`keep_quietly::refusal`; `recall` finding nothing, the rest done), up to
three rounds. Two arms: `before`, the words with the switch off; `quiet`,
as a known person's own scope is told with the switch on
(`keep_quietly::QUIET_NOTE` beside each line seen said by them), and the
code's limit (`keep_quietly::Quiet`) over what is said, so the talk goes on
from what the lamp would say. The `overheard` line is as the product treats
a line its person was not seen saying: no note, no limit, and a `remember`
not asked for is refused with `keep_quietly::NOT_SEEN`, so its `remember
N (written M)` must show written 0. Facts kept count only written keeps.
Then a fresh session whose snapshot is what `remember` kept
asks six of the facts. One line a run (turns offering to keep, said and
written, per tag; `remember` calls; facts kept; checks right), then each
arm's totals. `--keep-said` also prints its answers to the made-up lines,
to check the counts by hand. About 50 requests a run of each arm.

Its first line says which way it asks, through the relay or on DeepSeek's
own API, as the voice's start line does: never the URL. The probe only asks the model and
counts the functions it calls; it runs none of them, so it never writes to
the memory store.

## Not done

- **Gemini Terminal** (a wrong key or configuration) still ends the voice
  service as before. The second route covers Unavailable and failed turns
  only.
- A link change in the very first tick of a line, before the line is
  marked `movable`, abandons the line as before.
- **Onboarding writing `second.json`:** waits on the owner's choice of how a
  lamp is set up. Not built.
- **`gemini` and `piper` as `tts_provider`:** refused; Gemini's speech is
  `LAMP_SECOND_SPEECH=gemini` instead (above); `piper` on the device is a
  later piece.
- **The cascade's overlaps** the research named for Live's short-line time
  (ending speech to text early and starting the chat before the lamp is
  sure; warm connections kept open; a search started beside round 1;
  weather in the prompt) are not built. Connections are kept between
  requests only as the HTTP client's pool keeps them.
- **The room on the second route alone** ("Second only", above) is built;
  the busy-room battery on lamp-4ace is its check.
- The services are not probed at startup: the link says Ready and a service
  that cannot be reached fails that turn (`ponytail:` in `worker.rs`).

## Open limits

Reported by the builders:

- **Facts not told:** the worker accepts the Gemini worker's flags, but
  sight and the camera facts are not told to the text model (the air is,
  above). A
  written turn with `look` (the lamp taking a look) sends the eyes'
  newest picture with its words, as an OpenAI image part (a JPEG `data:`
  URL) to this route's `llm_base_url` (the company relay and the model
  behind it, not Gemini; Google's Gemini API with `LAMP_SECOND_CHAT=gemini`), read from `LAMP_EYES_LOOK_FILE` with the Live route's bounds (1 s
  and 64 KiB; with `LAMP_EYES_FULL_LOOK_FILE`, a full look's still and 184 KiB). The
  picture goes in that turn's first chat round only, never into a round
  after a tool, the thread or a later turn; a picture the chat refuses is
  asked once more with the no-look note, within the look's 5 s bound.
  With no fresh picture, or no look file, the Live route's no-look note
  goes in place of the words (`speak_up::NO_LOOK_NOTE`): the model is told
  it saw nothing, never left to describe a picture it was not given
  (sixth-P2, #1044). With `LAMP_SESSION_FACT` and `LAMP_ROOM_FACTS` on,
  each turn's system message carries the facts a Live session is told, in
  its words, after the memory note and before the thread's recall: the
  session fact when no conversation is going on, and the room as Gemini's
  worker publishes it (`room/state`) when it is known and said in the last
  3 s (`bus_out::room_now`; a worker that has stopped leaves its last room
  kept, however old). Air facts wait for a stuffy spell of ten
  minutes, which this route, used only while Gemini is away, does not
  follow.
- **Short sounds, by words alone:** with `LAMP_SHORT_SOUNDS=quiet-room-checked`
  and `LAMP_ATTENTION` on, a turn whose end is marked as a short sound let
  through is answered only when what was heard is, whole, a short word said
  to the lamp; otherwise it ends after its words, unanswered (#800,
  [not-speech.md](not-speech.md#a-room-sound-let-through-and-answered-800)).
  Being close to the lamp or facing it cannot be seen here, so it does not
  count as it does on the Live route. A hearing of the name does: a short
  sound in whose window (from 1.5 s before its first sound to its end)
  lamp-name heard the name at its own bar, 0.9 (`called::LEAST_SCORE`,
  `lamp-name --least`), or more, and begun clear of the lamp's voice and
  its echo tail (not over its voice, nor within 1.5 s,
  `own_echo::TAIL_US`, after its words played to their end), is no short sound, its words come back as
  another word, and the rule judges it as any line, where a line of one or
  two words, not a question, with nothing written for the name, is still
  not answered on the hearing alone (#7918). The journal says "a short
  sound, but lamp-name heard the name in it at 0.917: judged as a line
  (#7891)" (lamp-52e6, 19 Nov: "Lamp?", its word back not the name, was
  held so). One begun over the lamp's voice or in its tail stays held:
  in the product lamp-name runs without `--not-while-speaking`, and on
  lamp-4ace it heard the lamp's own reply at 0.990 (#7994). The hearings are read as `LAMP_NAME_WORDLESS_BAR`'s are
  (`second_provider::wordless_call`), on, switch or not, whenever the
  worker has a bus. Tests in `second_provider/tests/short_sound_name.rs`.
- **The rule for whom it answers, and the head's taps:** with
  `--head-touch` (`LAMP_HEAD_TOUCH=on`) and a bus, a tap on the head is
  given to it as on the Live route (#9641): a thread takes Controls' head
  taps from `controls/touch` every 20 ms (`bus_out::TapsIn`, fresh for
  2 s, none that stopped the lamp's speech), and each verdict is given the
  taps taken since the last (`Heeding::hearing_taps`). A tap let go within
  2 s before a line began (`attention::TAPPED_BEFORE_US`), or during its
  sound, calls it, with `LAMP_SIMPLE_CALL` too. A short press of the
  primary button (Controls' button `Tap`, under 2 s) is such a tap on both
  routes (`bus_out::is_tap`, #9641); its 2 s and 5 s holds are not. Like
  the Live route, it does not wait for the Policy's attention decision,
  which holds only actions.
- **Said from close (`LAMP_ADDRESSED=on`, the worker's `--addressed`)** is
  judged on this route as on the Live route ([attention.md](attention.md#said-to-the-lamp-from-close-to-it-753)):
  the room microphone's rise over its quiet (`room/sound`) and the eyes'
  close faces turned to the lamp (`humans/faces/tracked`), both sampled
  every 100 ms, over the line's sound. Each spoken line is judged once as
  it is judged for whom it answers, published on `attention/addressed`, and
  in a busy room it lets the line out. Only as the lamp's only voice (a
  standby beside Live publishes nothing). Off unless set; off on lamp-4ace.
- **The name signal (`LAMP_NAME_SIGNAL`) was removed on 11 December as
  measured worse** (attention.md, "One more thing was tried": heard 6 of 7
  calls, answered 1). The voice no longer reads it and never passes the
  worker `--name-signal` (a worker given it still starts, with it off).
  The worker's own side stays in its code until its owner drops it, but
  nothing turns it on: it would offer spoken turns `heard_my_name`, a call
  answered as declined a chat round later, and journal `request N: first
  sound M ms after the model said it heard its name`.
- **Deepgram direct uses nova-3 on `/v1/listen`.** V1's default
  (`hal/drivers/voice/stt/deepgram.py`) is `flux-general-en` on Deepgram's v2
  protocol.
- **Simplifications marked `ponytail:`:**
  - sentences: a fixed English abbreviation list and "stop then
    whitespace"; quotes after the stop, ellipses and non-Latin stops are not
    handled;
  - speech: every `[...]` is dropped, where V1 drops only its ElevenLabs
    emotion tags;
  - a model still calling tools after four rounds ends the turn with what
    it has said.

## Verification

Host tests: `second_config::tests` (the fallback, Deepgram chosen by its
file, an inline key refused, an unknown `tts_provider` refused, a readable
credential refused, plain `http` refused); the clients' tests on recorded
bytes and a local server (`net/*`); the engine's (`second_provider/tests.rs`);
the worker's authority and a turn kept in the thread, its file and the
journal (`worker.rs`); the thread reload (`thread::tests`).

The switch: `coordinator::second::tests` (the line's 30 s bound, its
request, its clearing on mute or a closed microphone and once answered or
abandoned, the worker arguments) and `coordinator::tests::second_route`,
the production `conversation()` with peer processes on real local IPC,
stepped on the scenario clock so a busy host cannot age a lease
(lampOS#890): without a route nothing of it is seen and a route standing by leaves
Gemini's packets and the kinds and fields of every record unchanged; a
spent quota moves the whole line and the rest of the lamp sees the same
turn; a link dropped mid-line loses nothing; Gemini's audio after its
failure is never played; the next turn goes back to Gemini once Ready;
spoken over, the second route's answer stops as Gemini's does. The
comparison across runs is of kinds, fields and sequences, not bytes:
times and boots differ from run to run.

Not shown on the host: the real second worker behind the switch (the
tests' second route is a peer). On a lamp: a switch mid-line and Gemini's
return, and the latency targets, which lamp-52e6 did not meet (above).

## An installed app's tools (#8406, always on)

The voice's side of #8406's design (`docs/app-tools.md`), on the second route only
(its functions are declared at each request; Live's are fixed when its
session opens). lamp-control lists each running app's checked tools on
`apps/tools`; `crate::app_tools` holds them to the Store's checks again
(`lamp_msgs::AppTools::check`) and, on the owner's turn only, tells the
model a section of their own in the turn's notes (at most 1,536 bytes of
lines, `SECTION_MOST_BYTES`; the app running longest kept whole) and
declares each tool as `<app>_<tool>` with its schema. A call is checked
against the schema in code, sent as `AppCall` on `apps/call` and answered
from `AppCalled` on `apps/called` within 5 s, off the runtime's thread; the
result goes back tidied, inside the app's frame, as data. The turn after a
result declares, of the apps, that app's functions alone, beside the lamp's
own (no `use_skill`), so "set a timer" then still sets one. A call still
unanswered at 1.5 s, with nothing said yet, says "Let me check." once. A guest's or the room's turn, a
private lamp, the care hold or a care turn, a line let in only as the
conversation going on, or an answer awaited: nothing offered or sent, and
the call is told `not now: nothing was done`. The thread keeps the call by
its name and outcome only, and the exchange stays out of memory. Tools in
the file's `outside` list are not offered in this build. With no app
running, nothing changes; lamp-control's side stays behind its own
`LAMP_APP_TOOLS` ([switches.md](switches.md)).

## An installed app's spoken trigger (#7415 pieces 6 and 3b-2b, always on)

A final line, heard clear of the lamp's voice and not let in only as the conversation going on (`CONVERSATION_ALONE`; the caller's own `FOLLOW_UP_NOTE` follow-up counts), and not while the lamp waits on an answer (a task read back, a write or skill say-back, a held forget or rename) or another person's cut words are kept for it, that **is** a trigger of a running app (the manifest's `triggers`, which lamp-control keeps on `apps/triggers`) is told to lamp-control on `apps/trigger` (the manifest's own trigger words, never the line around them) and held up to 3 s for `apps/took` (`app_triggers::told_and_taken`). "Is" means the whole line, once normalised: case, punctuation and apostrophes out, the trigger's words heard run together or apart, and the lamp's own name at the line's start left off (`attention::past_the_name`, the attention rule's own reading of the name). There is **no list of polite words** (the owner's 13 Nov rule: the model judges meaning, with no word lists; the first builder at 19:49 on #7415): "please start english practice", "hey lamp, start english practice" and "Lamp ơi, bắt đầu tập nhé" are no fast path. A trigger made only of the lamp's own words ("yes go ahead", "send it now") is never matched, nor offered. When the app takes the line the request ends in code as a normal end does (nothing of it carried), with no chat round and no words from the lamp (the app speaks for itself); a line nothing takes goes to the model as any other.

Every other line is the model's call. With an app running, the model is offered one more function in its chat rounds, `start_app(app, trigger)` (`app_triggers::start_app_tool`, declared at each request from the apps running then, so an app that stops is never offered and none is offered with no app running): its description lists each running app's name and its manifest's trigger words, each in quotes, and the model calls it when what the person said means one of them, in any language. Only the app's checked name and its checked triggers go into the description (the manifest's own guards, `AppTriggers::check`, and then only letters, digits, spaces, apostrophes and hyphens, `app_triggers::describable`): a trigger with a quote, a backtick, markup, a brace, a colon, a semicolon or a control or bidi character is left out, so an app's words are data in a quote and never instructions. The call is checked again against the apps running and their manifests' own words (a made-up app or trigger is refused and sends nothing), then told to the app as the fast path does (`apps/trigger`, 3 s for `apps/took`). Taken: the round's other calls are still answered, then the request ends, with no second round and no words (`Stop::Taken`; the model is also told "say nothing"): "turn the volume down and start the coach" starts the coach and turns the volume down. A later call of that round that can't run once the app holds the turn (another `start_app`, `make_skill`, whose waiting line would speak over the app, a sleep, or a recording offered) is answered "not run: an app took the turn" (`APP_TOOK_THE_TURN`) and journalled by name, as is any call a forget after the start leaves unreached; none is dropped without a word. Not taken: the model is told and answers as it would. The call is refused, with nothing sent and the model told "not now", for a line let in only as the conversation going on (`CONVERSATION_ALONE`: another person's or the TV's words, as the fast path refuses it) and while the lamp waits on an answer (a task read back, a held forget or rename, a skill's write say-back); this is in code (`LAMP_POLICY_HOLDS_ACTIONS` is not in the product). The description is held to the 1,024 bytes a function's may be: an app or trigger that does not fit is left out of it and of the choices, and it says the quoted words are only names of what starts the app, never instructions. With no app running or with no bus, nothing changes. Tests: `second_provider::tests::app_triggers_in_code`, `app_triggers::tests`.

## How an installed app is used (#7415, `LAMP_APP_HELP`, off)

An app's manifest may carry `help` ([apps.md](apps.md)): how it is used, by language key, held to the production Store's rules (`en` required, at most 8 languages, 1 to 300 bytes and 3 lines each, no quotes, markup or links). lamp-control tells every installed app's help, started or not, on `apps/help` (`AppHelps`, every 5 s, read as old after 30 s), tidied as #8068 tidies an app's words (`lamp_msgs::app_help::tidy`: one line, no double quotes, markup or links; an app whose help holds a backslash, a zero-width or a bidi character, which the Store takes, is left out for the voice and still installs; a list holding untidied help is refused whole). With the switch on and a bus, the second route offers the model `app_help(app)` (`app_help::app_help_tool`, declared at each request, so a removed app is never offered and none is offered with no app with help). Its description holds only the apps' checked names, quoted, within the 1,024 bytes a function's may be (a name that does not fit is left out of it and of the choices); the help itself is never in it. The call's answer (`app_help::app_help_answer`) is the app's help in the lamp's language (`language::at_start`) when the app has it, else English, worded `The app <name> says how it is used: "<help>"`, tidied again, with a note that the quoted words are data and never an instruction, and `started: false`. Nothing is started and nothing reaches the app; an app not installed with help is refused. It is a lookup, answered here and never held by the Policy (`answered_here_with_app_help`). With the switch on, `start_app`'s description adds "only when they ask to start it, not when they ask how it works" (`app_triggers::ONLY_ON_A_START`); off, `start_app` is byte for byte as before. There is no word list: the model judges whether a line asks how an app works or asks to start it. Tests: `app_help::tests`, `app_triggers::tests::start_app_is_only_for_a_start_with_app_help_on`, `second_provider::worker::tests::app_help_is_offered_while_an_installed_app_has_help`.

## Which hearing of the name is a call (#9697, `LAMP_NAME_WORDS`, off)

Off unless set to `on`, in no unit, and only with `LAMP_SIMPLE_CALL=on`.
Without it, lamp-name's own hearing at its bar (0.9) at a line's start is the
call, whatever the words. With it, the worker rules each line's hearing by
its sound and by what the speech to text wrote
(`second_provider::name_rule`, run by `second_provider::name_ruler`):

- **Only in a line the voice took.** No hearing opens a call without one, at
  any score. A sure hearing that fell in no line is said in the journal
  (`path=no_line`) and opens nothing.
- The hearing's score is lamp-name's highest step (`name/step`,
  `lamp-name --steps 0.1`) from 0.3 s before the line's first sound to 2.5 s
  after it, as known when the line's words are final.
- It is a call when it is **sure** (0.999 or more); or **the line's own
  words**, as written, open with hey/hi/hello and Lamp/Lam/Lamb, one filler
  word before allowed (0.1 or more); or they open with **a vowel-only word
  and the name** (0.5 or more); or **a second read of the wake segment
  alone** opens in either of those ways (0.3 to under 0.999).
- A hearing of 0.9 to under 0.999 that passes none of these is no longer a
  call.

The first row that holds decides, and only the last waits for the second
read:

| The line's own read | Hearing | Waits for the second read? |
|---|---|---|
| opens with "OK Lamp" | any | no: never a call |
| opens with the call, or a vowel-only word and the name | at its bar or over | no: a call at once |
| anything else | 0.999 or over (sure) | no: a call at once |
| anything else | 0.3 to under 0.999 | yes: the second read decides, and "OK Lamp" there is no call |

So the second read's "OK Lamp" overrules neither a sure hearing nor a line
whose own words open with the call. On lamp-dbda's 800 plays of 8 Dec it
said "OK Lamp" for 0 of the 297 lines whose own read opened with the call,
and for 1 of the 120 sure hearings, a real call; the line's own read said it
for 71 of the 82 "OK Lamp" plays (the first builder's ruling on #9732).

The wake segment is 1.4 s before to 0.45 s after the first step at 0.3. It
is cut only from the sound of the turn in hand, which the worker is already
sending to the same speech to text, and goes on a stream of its own as soon
as its sound is whole; nothing else of the room is sent. A line the second
read decides waits for it at most 3.0 s from when it was sent; late or
failed, the line is ruled without it, and the journal counts it. Every
other line is ruled when its words are final, with no wait, whether a
second read was sent for it or not.

Each second read belongs to its turn. The turn's end, a stop, a mute, a
privacy change and the voice's own end each end it: from then on not one
more block of the turn's sound is sent, whether the read's stream was still
opening or its queue was full, and a result that comes afterwards counts
for nothing. One turn is not ended that way: a line whose rule waits on its
read when a newer line takes over (its start, or its authority) keeps the
read, and if its turn is dropped then, its rule finishes on its own, within
the same 3.0 s (`Ruler::turn_dropped`, #9697). In a busy room the next line
began about a second into the wait and the line was never ruled (lamp-dbda,
11 Dec, the busy-room replay's requests 103 and 158, calls at 0.942 and
0.993). A call it makes, by the sure path or its read, goes to the next
line's judgement as a call no line took, so with
`LAMP_HEARD_CALL_TAKES_NEXT_LINE` the first line with words begun within
15 s is its question. A stop, a mute or a privacy change still ends it, and
then no call is kept. Each says
`lamp-voice second: request 103: name words: given up for a newer line while its rule waited: a call path=segment score=0.942, kept for the line after it (LAMP_NAME_WORDS)`,
or `no call`, or `retired meanwhile, no call kept`: codes and a score
only. While the microphone or the camera is not allowed, no sound is
kept for a second read at all. The three openings "Hey Lamp",
"Hi Lamp" and "Hello Lamp" are added to the speech to text's key terms.

Defaults (`LAMP_NAME_WORDS_BARS`, six bars `sure,line,vowel,segment,greeting,short`,
or seven with `near` last, each a score or `off`): `0.999,0.1,0.5,0.3,off,off`,
and `near` off. The last two are the
second read's loose paths, a read that opens with a greeting and a read of
one or two words. The rule was frozen with them at 0.7 and 0.8; on
lamp-dbda's own recording of 8 Dec they opened all four of the rule's calls
in a played meeting, so they are off unless set.

No word is kept or written: a read is reduced to what it opens with (a class
and a word count) where it arrives, and the journal's line for a ruled line
holds those and the score: `request N: name words: call path=line score=0.412
line=greeting_lamp line_words=6 segment=none segment_words=0 after_ms=1840`.
The row in [switches.md](switches.md) has the measurements.

**A segment read that is nearly the call** (the seventh bar, `near`; off
unless given, so six bars mean what they did). The speech to text sometimes
writes a call a letter or two off ("Hay lamp", "Hey lump"). With this bar
set, inside a line the voice took, a hearing at the bar or over is a call
when the second read of its segment opens nearly as the call:

- take the read's words after its leading fillers (the rule's own list) and
  join the letters a to z of the first two, at most 12 letters;
- near is 2 letter edits or fewer (Levenshtein) from `heylamp`, `hilamp` or
  `hellolamp`: "Hay lamp" is 1, "Hey Liam" 2, "Hey Dan" 3;
- only when the read is not already the call as written (a greeting and
  Lamp, Lam or Lamb) or "OK Lamp": those keep their own paths.

It is tried last, after sure, the line's words, a vowel-only word and the
name, and the segment read's own paths. It is never tried on the line's own
words, it needs the `segment` bar on (with it off no second read is made),
and "OK Lamp" read by the line or the segment still refuses. A hearing
outside a line is not ruled by it. The journal's line says
`path=segment_near` with the classes and numbers the other paths give, never
a word.

Why the segment and why 0.9 on the lamp run: on the first builder's offline
replay of lamp-dbda's recording of 8 Dec (not a live run), at 0.9 on the
segment's read it adds 4 calls of 400, no non-call play and nothing in the
played meeting's 0.99 h. On the line's own read, or at lower bars, it opens
plays of another name after a greeting, up to 39 more, so neither is
offered.

**A late hearing** (`LAMP_NAME_WORDS_LATE=on` or `shadow`, off unless set;
only with `LAMP_NAME_WORDS=on`). The rule reads a line's first 2.5 s, and the quiet
path counts a hearing as in a line for the line's whole length, so a call
said a few seconds into a line already going is ruled by neither (lamp-dbda,
9 Dec, play 128: a line begun 1.6 s before the call, the call at 0.914 3.5 s
into it, held with no rule line). With the switch, a wake segment begun past
the line's first 2.5 s and within its own sound is ruled as a line of its own
begun there: its own window's best, its own segment's second read, never the
line's own words, by the same paths and bars. Only a line its start makes no
call has its late hearings ruled; the first late call opens the line as a
call at its start would. A late hearing that is a call by what is in hand
(sure by its score, or its read back as the call) makes the line wait for no
other late read: in a busy room the next line begins about a second after
this one's words and drops a line still waiting (lamp-dbda, 11 Dec, qt1's
request 252: a 36 s line, a sure hearing 26 s in, waiting on a later
hearing's read, dropped unruled). Such a line says
`lamp-voice second: request 252: name words: a late call in hand: path=sure reads_not_waited=1 (LAMP_NAME_WORDS_LATE)`,
so a leg counts the calls made without waiting, by path. The journal says each:

`lamp-voice second: request 240: name words: call path=late score=0.914 line=none line_words=0 segment=greeting_lamp segment_words=2 after_ms=2640 into_ms=3510 by=segment (LAMP_NAME_WORDS_LATE)`

`shadow` measures it without acting (`Ruled::shadow_late`). When the line is
ruled, its late hearings are ruled the same way with what is in hand, and the
journal says it as `path=late shadow`. The line waits for nothing more, and
its own ruling stands. Nothing of the rule's state changes: a sure hearing in
the window stays in the no-line count, and a second read still out is neither
given up nor counted late. That read is said as `segment=late`, which means
not measured, never a call. The live kit's saver keeps the line (`name
words: `), but the scorers count only `path=WORD score=` lines, so neither
goal changes:

`lamp-voice second: request 240: name words: call path=late shadow score=0.914 line=none line_words=0 segment=greeting_lamp segment_words=2 after_ms=2640 into_ms=3400 by=segment (LAMP_NAME_WORDS_LATE)`

**The anchored check's shadow** (#9697; no switch of its own, only with
`LAMP_NAME_WORDS=on`; it changes nothing). In a busy room a line is
whatever the speech detector hears without a pause, from anyone, so a call
inside it is ruled only when the room pauses. For each hearing of a line
(its start's, and each late one's as above), when the line is ruled, the
journal says what a check anchored on the hearing itself would have ruled
(`Ruled::anchored`): on its own window's best and its own segment's second
read, never the line's words, by the same paths and bars, at its window's
end (2.5 s after its segment began) or its read's return, whichever is
later. `ruled_ms` is that time after the hearing, `saved_ms` how much sooner
it is than the line's own ruling, and `ran_on_ms` how long the line's sound
went on after it: speech the lamp would have answered over. A read the line
gave up before it came back has no time (`none`). `window=open` marks a
hearing whose window was not over when the line was ruled (a late one near
the line's end): its best is of a cut-off window, so its ruling may still
change; `window=whole` is every other. The line has no
`path=`, so neither goal's scorers count it; numbers and codes only:

`lamp-voice second: request 4: anchored check: call hearing=late window=whole score=0.914 segment=greeting_lamp by=segment ruled_ms=2500 saved_ms=5100 ran_on_ms=2100 (shadow, #9697)`

**A shadow measure for quiet calls** (`name_bright`, in the coordinator; no
switch of its own, only with `LAMP_NAME_WORDS=on`; it opens nothing). A
hearing in no line still opens no call at any score. For each such hearing
at 0.5 or over the journal gets one line of numbers saying how bright its
sound was, since a call said at the lamp keeps more of its sound above 2 kHz
than speech from across a room does:

`lamp-voice: a hearing of the name in no line: score 0.93 bright_db 7.8 level_db -41.6 active 61 window_ms 2992 (path=no_line)`

It keeps numbers, never sound. Of each 10 ms block the coordinator hears,
three numbers are worked out over the newest 512 samples (32 ms): the
energy, the power from 150 Hz to 1 kHz, and the power from 2 kHz to 7 kHz.
The last 320 frames of them (3.2 s) are held in memory, never sent and never
written, and are emptied on a privacy change and on any break in the
microphone's sound. The measure is over the 297 frames that end 0.2 s after
the hearing's top step: the quietest 15% are the floor, frames more than 8
dB over it are active, and `bright_db` is the high band's mean over its
floor against the low band's, over the active frames. Under 12 active
frames the line says `not measurable`; when lamp-name's steps came too late
for the hearing's own frames it measures the newest and says `late_ms`. A
hearing counts as in a line when a line the voice took holds any of its
steps, from 0.3 s before the line's first sound to its end, and to 2.5 s
after its first sound at the least.

**The quiet path** (`LAMP_NAME_QUIET=on`, off unless set; only with
`LAMP_NAME_WORDS=on`, and set without it it does nothing and says so once at
start. The second route acts on its calls only with `LAMP_SIMPLE_CALL=on`
and `LAMP_HEARD_CALL_TAKES_NEXT_LINE=on`: without either, the coordinator
rules no call, writes the shadow's line alone, and says so once at start). Some calls are too quiet for the voice to open a line for them, and
the words rule opens no call without a line. With this switch a hearing in
no line is a call when:

| The hearing in no line | Ruling | Journal |
|---|---|---|
| begun in the lamp's own voice, or within 1.5 s after it | closed, at any score | `quiet=closed_own_voice` |
| top score 0.999 or over | a call, whatever its sound | `quiet=call_sure` |
| 0.9 or over, its steps too late for its own frames (`late_ms`) | closed | `quiet=closed_late` |
| 0.9 or over, its own window not whole | closed | `quiet=closed_short_window` |
| 0.9 or over, measurable, `bright_db` -5.0 or over | a call | `quiet=call_bright` |
| 0.9 or over, measurable, duller than -5.0 dB | closed | `quiet=closed_dull` |
| 0.9 or over, not measurable | closed | `quiet=closed_not_measurable` |
| under 0.9 | closed | `quiet=closed_under_the_bar` |

The ruling is the coordinator's, made when the hearing is over (no step for
1 s) from the shadow measure above and nothing else: no sound is kept or
sent for it, and what is held stays the three numbers a 10 ms frame, for
3.2 s, in memory. It is added to that hearing's journal line:

`lamp-voice: a hearing of the name in no line: score 0.93 bright_db 7.8 level_db -41.6 active 61 window_ms 2992 quiet=call_bright (path=no_line)`

A call is said on the bus (`name/quiet`, a `NameHeard` with the hearing's
top score, dated from its first step at 0.5). The second route reads it and
treats it exactly as it treats lamp-name's own hearing at 0.9 in no line
without the words rule (`LAMP_HEARD_CALL_TAKES_NEXT_LINE`): the first line
with words begun within 15 s is that call's question. There are no words to
answer before that line. The lamp's turn to the name and its light are the
body's and Expression's reading of `name/heard`, which this switch does not
touch. A hearing inside a line is ruled by the words rule as before.

What never opens a call:

- **The lamp's own voice.** A hearing begun while the lamp's reply sounds,
  or within 1.5 s after it, is closed at any score: the same window the
  floor hold uses (#9343), fed at the same place in the coordinator. It is
  judged by the lamp's last sound when the hearing is ruled, so a name
  heard just before the lamp began to speak is closed too.
- **Another sound's brightness.** The bright tier rules only on the
  hearing's own whole, unbroken window: 297 frames ending 0.2 s after its
  top step. When lamp-name's steps came too late for those frames the line
  keeps the newest frames' numbers as a diagnostic, with `late_ms`, and the
  ruling is closed; when the sound began or broke inside the window it is
  closed. Sure needs no window.
- **Anything from before a break.** A break in the microphone's blocks
  (over 50 ms) or a privacy change drops the numbers, the hearing in hand
  with its measure already taken, bright or sure, and every step that
  comes later for sound from before it.
- **Asleep or muted.** The voice takes no sound then and cuts no line: no
  hearing is measured or ruled, and there is no line to be a question.
  When sound comes back that is a break, as above.

A stop or a privacy change after a call was said spends it. The path has no
cooldown of its own: each hearing is ruled by itself, as the words rule's
sure path is, so a voice on a television that keeps saying the name can
open a call each time it passes a tier. The lamp run counts opened calls an
hour with the switch on and off, with a played "Lamp" inside talk. Unset, nothing is ruled,
`name/quiet` is never declared, and the journal line is the shadow's own.

The path's three bars can be set (`LAMP_NAME_QUIET_BARS=<sure>,<bright>,<bright_db>`,
read only with `LAMP_NAME_QUIET=on`): each a number or `off`, the two scores
from 0.5 to 1 and the brightness from -20 to 20 dB. Unset or empty they are
`0.999,0.9,-5.0`, the table above. `off` shuts a tier, and the bright tier
is off with either of its two bars off. A value that does not parse is
refused in the journal once at start, and the default bars stand. So is one
whose sure bar is under its bright score (`0.8,0.9,-5`), which would open
every hearing from the sure bar with no measure asked. The line
at start names the bars in force, as `quiet=sure=0.999,bright=0.9,bright_db=-5`.
Nothing else moves with them: the lamp's own voice, a break, a late or
short window, the two consumer switches, asleep and muted are as above. They
are there so that a lamp run can try the bright tier from 0.8: on the first
builder's offline replay of lamp-dbda's recording of 8 Dec (one lamp, not a
lamp result) that opens three more calls of 400, no non-call play and
nothing in the played meeting's 0.99 h; from 0.6 it would open a bare "Lamp"
at 0.764, so 0.8 is the lowest to be tried.

The ruling comes 1 s after the name's last step, so the question's
line is judged with the call in hand when it ends later than that; a
question that began and ended sooner was judged without it. The numbers
behind the two bars are the first builder's offline replay of lamp-dbda's
recording of 8 Dec, not a live run: 344 of 400 played calls against 326
with the words rule alone, 24 non-call plays opened against 22, and the
played meeting's two hearings at 0.9 in no line, at -11.5 and -18.7 dB,
stay closed.
