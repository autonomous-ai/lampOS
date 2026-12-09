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
