"""Check what two intact spans can establish on the ten synthetic room fixtures."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gap_fill_sensitivity import experiment

BLOCK = 320
FRAME_US = 20_000


def inspect(score, kit, play, group, origin, pcm, recognize, frozen):
    import numpy as np

    reason, anchor = score.attribution(group)
    if reason:
        raise ValueError("fixture needs a single attributed answer")
    stamp, texts, _, _ = anchor
    ref = kit / "clips" / (play["id"] + ".wav")

    def assess(samples, scheduled):
        result = score.score_audio(
            samples,
            origin,
            ref,
            scheduled,
            recognize,
            lambda words: score.answer_prefix(words, texts, play["script"]),
            direct=lambda words: score.direct_answer(play["script"], " ".join(words)),
        )
        if result["reason"] != "measured":
            return result["reason"], None
        heard = scheduled + round(1000 * result["playout_to_word_ms"])
        last = heard - round(1000 * result["latency_ms"])
        return "measured", (last, heard, result["direct"])

    reason, intact = assess(pcm, stamp)
    if reason != "measured" or intact[:2] != (frozen["last_input"], frozen["heard"]):
        raise ValueError("intact baseline disagrees with the original room ledger")
    last, heard, _ = intact

    def from_observed(left, right, pad):
        # Do not consult PCM in the missing interval. pad widens the omission
        # by removing one intact neighboring block from each span.
        left = left[: len(left) - pad * BLOCK]
        right = right[pad * BLOCK :]
        begin = origin + (len(left) // BLOCK) * FRAME_US
        omitted = (2 * pad + 1) * FRAME_US
        if begin + omitted + 120_000 >= stamp - 300_000:
            return "near_answer_search", None
        result, marks = assess(np.concatenate((left, right)), stamp - omitted)
        if marks is None:
            return result, None
        first, second, direct = marks
        if first + 350_000 >= begin or second <= begin:
            return "near_question_or_answer", None
        return "measured", (first, second + omitted, direct)

    placements = {
        "in_question": last - 300_000,
        "last_input": last,
        "between_early": last + (heard - last) // 3,
        "between_middle": (last + heard) // 2,
        "between_late": last + 2 * (heard - last) // 3,
        "answer_search_start": stamp - 300_000,
        "first_heard": heard,
    }
    for site, wall in placements.items():
        offset = (wall - origin) // FRAME_US * BLOCK
        assert BLOCK <= offset <= len(pcm) - 2 * BLOCK
        left, right = pcm[:offset], pcm[offset + BLOCK :]
        exact, wide = (from_observed(left, right, pad) for pad in (0, 1))
        agrees = exact[1] is not None and exact[1] == wide[1]
        row = {
            "play": play["n"],
            "site": site,
            "exact": exact[0],
            "wide": wide[0],
            "consistent": agrees,
        }
        if agrees:
            row.update(
                input_error_us=exact[1][0] - last,
                answer_error_us=exact[1][1] - heard,
                same_direct=exact[1][2] == intact[2],
            )
        if site == "between_middle":
            # Distinct complete recordings with byte-identical retained spans.
            changed = pcm.copy()
            changed[offset : offset + BLOCK] = np.iinfo(pcm.dtype).max
            assert np.array_equal(changed[:offset], left) and np.array_equal(
                changed[offset + BLOCK :], right
            )
            row["intact_completion"] = reason
            row["clipped_completion"] = assess(changed, stamp)[0]
        yield row


if __name__ == "__main__":
    for record in experiment(Path(sys.argv[1]).resolve(), inspect):
        print(json.dumps(record, separators=(",", ":")))
