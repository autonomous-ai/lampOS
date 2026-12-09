# A short sound before the answer word

The original scorer times an energy rise and checks the answer's first
word with two local recognitions. A short unrelated sound close enough
to the word can receive the word's timestamp. The synthetic room fixture
has ten intact question/answer tracks and an established opening mark for
each. The unmodified scorer and offline decoder reproduced all ten marks.
For each challenge a 600 Hz, 50 ms tone was inserted before that mark.
The recorded word and all native timing, attribution and said events
remained identical. One condition changes only the spacing between the
tone and the following answer.

| Tone start before established word mark | Accepted as the word | Timing error on accepted tracks |
|---|---:|---:|
| Original, no tone | 10/10 | 0 ms |
| 75 ms | 8/10 | 75 ms early |
| 100 ms | 10/10 | 100 ms early |
| 125 ms | 8/10 | 125 ms early |
| 150 ms | 8/10 | 150 ms early |
| 200 ms | 0/10 | — |

An independent x86_64 Mac replay accepted 30/40 challenges at 75–150 ms
in each of two full runs (8, 8, 8 and 6 by spacing). The arm64 run in
the table accepted 34/40 (8, 10, 8 and 8). All three runs reproduced the
ten intact marks and refused all ten 200 ms challenges. The scorer,
fixture and model.bin hashes matched. Both environments used
faster-whisper 1.2.1. CTranslate2 was 4.9.2 on arm64 and 4.9.1 on x86_64.
The cause of the count difference is unresolved. [Independent replay and environment](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540530318)

The 34 accepted challenges at 75–150 ms are repeated variants of the same
ten tracks. This shows a failure mode of the word check, without estimating
its frequency in the room. The two retained s0 room measurements still
describe their original scorer's output. A raw speaker event or a positive
word decode alone cannot resolve whether an earlier sound was the first
word. Keep any future output-only timing separate from the previously
reported two-endpoint latencies.

Run with the original scorer directory at `5657c4f81`; the script verifies
all four reader files and the frozen fixture archive. Set `ANSWER_VENV` to
the existing decoder environment and `ANSWER_MODEL` to the local
faster-whisper-base.en directory. In the reproduced run the model file's
SHA-256 was `2a166925539a16005f14ff328359f9b9adb9dc4fb631bb3b227526862e93e2ef`.
The parent interpreter needs NumPy and SciPy. The decoder uses two CPU
threads. No speaker, device, network, retained kit or recognizer transcript
is needed in the report.

```sh
python3.12 -I verify_reply_edge.py ORIGINAL_SCORER_DIR
```

Một tiếng ngắn ngay trước từ đầu có thể bị chấm nhầm là phần đầu câu trả
lời. Phép thử dùng 10 bản ghi tổng hợp đã đóng băng, giữ nguyên từ và các
sự kiện gốc. Sai số trên những biến thể được chấp nhận là 75–150 ms. Chưa
có kết luận tiếng như vậy xuất hiện ở hai lượt s0 đã đo.

Máy arm64 chấp nhận nhầm 34/40 biến thể ở khoảng 75–150 ms. Hai lần
chạy độc lập trên máy x86_64 đều cho 30/40. Nguyên nhân chênh lệch
chưa xác định. Cả hai máy đều chấm đúng 10/10 bản gốc.

## Independent timestamp check on the same microphone samples

A second local recognizer reduced false early marks but still accepted five.
The original scorer proposed an onset. An unconstrained Vosk recognizer ran
twice on the same modified microphone track, starting 300 and 500 ms before the
answer packet and ending 1.5 s after it. Both decodes had to start with the
expected word, at confidence ≥0.8, within 45 ms of the original candidate and
within 40 ms of one another. These tolerances were fixed before testing the
new noise and buzz tracks. The known fixture mark was used to insert the
challenge and score its error. The recognizer received only samples.

| Tracks on the author’s arm64 host | Variants | Original accepted | After the second recognizer |
|---|---:|---:|---:|
| Intact answer | 10 | 10 at the fixture mark | 10 at the fixture mark |
| Muted track | 10 | 0 | 0 |
| 50 ms tone, starting 55 or 100 ms before the word | 20 | 18 early | 3 early |
| 50 ms seeded noise, starting 55, 85, 115 or 145 ms before the word | 40 | 35 early | 2 early |
| 50 ms harmonic buzz at the same four spacings | 40 | 34 early | 0 |

All five surviving false marks were 55 ms early. Both recognizers had a real
answer word immediately after the unrelated sound. Across the 100 edited
tracks, the original scorer accepted 87 early marks and the new condition
accepted five. The ten original tracks were reused in each condition.
The two decodes produced no words in any of the 20 muted contexts. This
check does not restore acoustic qualification for the s0, c or Friday exports.
The independent source review also withdrew clearance for the prior
exporters’ word onset. [Coverage update](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540738222)

Run `python3.12 verify_word_corroboration.py ORIGINAL_SCORER_DIR VOSK_MODEL_DIR`
from this directory, with the same Whisper environment and model as above and
Vosk 0.3.44 on the parent interpreter's import path. The small English 0.15
model archive SHA-256 is `30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498`.
The command writes one coded row per play and variant, with numeric word
agreement, confidence and timing errors. It needs no retained recordings.

Bộ nhận dạng thứ hai giữ đúng 10/10 mẫu gốc và giảm số mốc sớm từ 87 còn 5
trên 100 biến thể có âm chen vào. Cả năm mốc còn sai đều sớm 55 ms.
Phương pháp này chưa đủ để xác nhận thời điểm nói từ đầu trên đèn.

## Can a truncated recording confirm the word was audible by a cutoff?

A fresh, unconstrained Vosk decoder received only the microphone samples from 300 ms before the answer packet through one of seven cutoffs (100, 250, 400, 550, 700, 850 and 1,000 ms after the packet). At each cutoff the test checked the first two recognized words, or the single word for a one-word answer, against the attributed reply. Each had to have confidence of at least 0.85. The reported time is the first passing cutoff. Later samples never reach that decoder. Each condition reused the same ten tracks and five answer texts.

| Synthetic condition | Cutoff found | Cutoff relative to the fixture’s word mark |
|---|---:|---:|
| Original | 8/10 | 481–934 ms after |
| Tone / broadband noise 55 ms before word | 8/10 each | 481–934 ms after |
| Harmonic buzz 55 ms before word | 2/10 | 934 ms after |
| Answer delayed 400 ms | 6/10 | 384–533 ms after the delayed mark |
| Muted / noise without answer / wrong expected words | 0/10 each | Unresolved |
| An unrelated source supplies the same phrase before the delayed lamp answer | 8/10 | 266–719 ms before the delayed lamp mark |

The last row tests source ambiguity by assigning the original samples to an unrelated source and repeating the answer for the lamp 1.2 s later. It is a constructed counterexample. It makes no estimate of overlapping speech in the retained room. Even on the intact fixture, confirmation costs nearly half a second or more. This method alone cannot establish the lamp’s first-word time or recover a Friday goal row.

Run `python3.12 verify_prefix_cutoff.py ORIGINAL_SCORER_DIR VOSK_MODEL_DIR` with the same model and parent interpreter dependencies as above. The CLI emits only play, condition, cutoff and signed margin. The complete 90 cases reproduced all 80 shared rows from the preliminary run.

Trên 8/10 bản gốc, chỉ xác nhận được từ sau mốc bắt đầu 481–934 ms. Khi một nguồn khác phát đúng câu trước đèn, 8/10 lượt được nhận quá sớm. Chưa thể dùng phép thử này để tính độ trễ từ đầu tiên của đèn.
