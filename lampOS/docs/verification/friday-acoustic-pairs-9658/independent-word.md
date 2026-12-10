# Independent first-word estimate for the retained empty-room recordings

This reader estimates when the lamp's first word appears in mic1. It uses Vosk 0.3.44 with the small English 0.15 model to recognize a short recording without a supplied transcript. The opening must match the first two words recorded by the voice, or its one word for a one-word answer, with confidence at least 0.85. PocketSphinx 5.0.4 independently aligns the recognized words to the samples using its US English acoustic model and pronunciation dictionary. The two decoders share the microphone samples and the recognized word sequence. Their acoustic models differ. The old energy edge, its verified-word result and historical room timestamps are never inputs. [PocketSphinx word-alignment interface](https://pocketsphinx.readthedocs.io/en/latest/pocketsphinx.html#pocketsphinx.Decoder.set_align_text)

For each single, cue-free answered question, the first positive speaker interval centers a search. Both decoders run on windows starting 250 and 400 ms before the interval and ending 1,500 ms after it. All four first-word estimates must fall within 30 ms of each other. The reported estimate is their median on the microphone sample clock. The verdict must precede the speaker interval. A mark is rejected after cancellation or more than 150 ms beyond the first positive playout burst. Its two native boot halves are 32-bit integers, preserving the full identifier in JSON consumers. The first admitted word must fall between 10 ms before and 1,000 ms after the anchor. Unsupported openings, repeated recognized prefixes, conflicting requests and interrupted or incomplete evidence remain unresolved. Different publisher boots across voice topics are expected. Mic1 blocks must belong to the ears, share a publisher boot throughout the search window, have continuous header and sample sequences, and agree with the expected sample clock to 8 ms and the voice wall-clock mapping to 5 ms. The device timestamp is the block publication time. It includes uncalibrated acquisition and publication delay.

## Synthetic measurements

| Condition | Estimates / trials | Signed error on estimates |
|---|---:|---:|
| Original ten room tracks | 10/10 | −24.1 to −1.8 ms |
| Answer moved 400 ms later | 2/10 | −11.1 ms |
| 50 ms tone before intact speech, four distances | 0/40 | — |
| Broadband noise, same four distances | 0/40 | — |
| Harmonic buzz, same four distances | 2/40 | +13.2 ms |
| Muted or wrong expected words | 0/20 | — |
| Eight other scripted replies spoken in each of three voices, intact | 8/24 | −39.8 to −18.5 ms |
| Those replies with a different 40 ms tone | 0/24 | — |
| Those replies with a different 40 ms noise burst | 0/24 | — |
| Other replies muted or checked against different expected words | 0/48 | — |

**A sound just before the first word is refused (10 Dec, Reviewer 1's 9 Dec point, c7540366295).** With dither off, a tone, noise or buzz ending 5–100 ms before the first word still pulled all four marks together, by up to 25 ms early or 35 ms late against the same track's intact mark, which the 30 ms agreement cannot catch. A first word starts out of quiet: on the ten frozen tracks the 100 ms before it is 29.9–53.9 dB below the word's first 100 ms. The reader now refuses a mark whose 100 ms before is within 20 dB of the word's (`sound_before_word`, `BEFORE_WITHIN_DB`).
- **Lead sounds:** 158 of 160 variants (Reviewer 1's 50 ms tone at 75, 100, 125 and 150 ms, and tone, noise and buzz at the kit's four distances) are now refused. The 2 kept are within 15 ms of their intact marks. `test_independent_word_lead.py` requires every intact track to keep its mark and any lead estimate to stay within 15 ms.
- **Unchanged:** intact tracks 10/10 and unseen voices 8/24 with the same errors, the answer moved 400 ms later 2/10, every muted and wrong-word control at 0, and the 54 similar-word controls (still 2/18 when another source said the same phrase first, a different failure).
- The table above is from this reader.

**Dither off (9 Dec, after Reviewer 1's HOLD).** Kaldi's default dither of 1.0 added pseudo-random noise to every frame, so the same samples could decode to marks one 30 ms frame apart, and a row could flip between an estimate and an abstention. The reader now verifies the pinned model and loads it through a private copy whose `mfcc.conf` adds `--dither=0`. That copy's SHA-256 is pinned in `independent_word.py` as `DITHER0_MFCC_SHA`.
- **The table above comes from dither-off runs.** The 160 fixture rows are byte-identical on arm64 and on x86_64 (SHA-256 of the rows `f9654dfa2cdc21ed…`), and match Reviewer 1's two runs on Intel Mac 2.
- **Rows that moved from the dither-on table:** "answer moved 400 ms later" goes from 7/10 to 2/10, the tone rows from 30/40 to 37/40 and the noise rows from 36/40 to 37/40. The unseen tone and noise rows each gain one estimate.
- **Unchanged:** the 54 similar-word and competing-voice controls (0/18 wrong word, 0/18 different phrase first, 2/18 when another source said the same phrase first).
- `test_independent_word_dither.py` decodes the four previously unstable tracks and one intact track three times each, in one process, and requires identical marks.

The first 160 variants reuse ten tracks and five answer texts. The other 120 reuse 24 utterances of eight other answers. In the latter set the waveform insertion time was known from construction, and search-anchor placement varied. Unchanged audio often gives a slightly early estimate. The error range describes these synthetic samples only. Low coverage can select easier utterances. An unrelated source speaking the expected words is intrinsically ambiguous on one microphone. The procedure is restricted to the holder's retained, empty-room test with one attributable output. A hypothesis about which source made an indistinguishable sound cannot establish a speaker’s identity.

## Source review and holder commands

Run the six bus/microphone test groups and the acoustic verification on synthetic data first. The verification script also runs the ordinary CLI on full-sized synthetic s0 and c play ledgers using the first frozen track's mic samples. It verifies numeric output and the question-to-word clock. The original archive SHA-256 is `476552d015f9fe1e5ca217a7e4c78deff2548b5f3fbd7ac0444fb29d9f5250bb`. [Frozen synthetic archive](https://github.com/autonomous-ai/lampOS/blob/916ccc8dd/lampOS/docs/verification/s0-room-export-9658/fixtures/synthetic-room.zip)

```sh
"$LOCAL_PYTHON" -m unittest test_retained_word test_event_questions test_event_playout
"$LOCAL_PYTHON" -I verify_independent_word.py "$SYNTHETIC_ROOM_ZIP" "$LOCAL_VOSK_MODEL"
```

For a cleared offline holder run, use a local Python 3.12 environment containing NumPy, Vosk 0.3.44 and PocketSphinx 5.0.4. The cp312 macOS universal2 PocketSphinx wheel used here has SHA-256 `833d0ba73affdec98883e0828dbacb69ab4932f4e739062076ed679e54878f21`. The reader verifies both package versions and the model files listed in `independent-word-models.json`. The code reads play ledgers, five native voice topics, mic1 and the committed numeric reference tables. The reader has no network, speaker, recording or transcription-export operation. Its output is one numeric JSON object. Raw recordings, piece text and recognized words stay local. The model paths must already be available to the operator.

```sh
"$LOCAL_PYTHON" -I retained_word.py "$RETAINED_KIT" s0 "$LOCAL_VOSK_MODEL"
"$LOCAL_PYTHON" -I retained_word.py "$RETAINED_KIT" c "$LOCAL_VOSK_MODEL"
```

Report all 80 or 400 plays, retaining unresolved reasons and out-of-window verdict coverage. Eligible questions number 35 on s0 and 163 on c. A successful row provides the native verdict identity and monotonic `mic_word_us`, `playout_us`, and `last_frame_to_mic_word_us`. The last interval begins at the known final voiced frame in the played file, converted by that play’s signed Mac-to-lamp offset. An independent physical room measurement of the question's end remains a separate endpoint. Keep synthetic, retained candidate and independently reviewed field results distinguishable when reporting any median or p90.

| Reason | Meaning |
|---:|---|
| 0 | Independent acoustic estimate |
| 1–3 | Ineligible question, partial playback, or no answered verdict |
| 4–6 | Unresolved native events, unverified words, or overlapping source/window |
| 7–9 | Missing microphone continuity, clock disagreement, or too little audio |
| 10–12 | Word recognition unconfirmed, phonetic times disagree, or estimate outside anchor |
| 13 | Missing or inconsistent played-question reference |

Chỉ chạy ngoại tuyến trên các bản ghi phòng trống đã được duyệt. Hai bộ nhận dạng đọc trực tiếp mic1 và phải thống nhất trong 30 ms qua hai cửa sổ. Dữ liệu gửi lại chỉ gồm số, thời điểm và mã lý do. Sai số và độ phủ trên dữ liệu tổng hợp chưa xác nhận độ chính xác trong phòng thật.
