"""Read #9914's numeric K-row fields beside an already joined answered-room ledger."""

import argparse
import csv
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path

HEADER = ["row", "session", "slot", "at_us", "wall", "kind", "fields"]
MARKS = (
    "stt_final_ready_us",
    "post_poll_us",
    "success_headers_us",
    "first_text_delta_us",
)
HTTP = MARKS[1:]
PARTS = ("dispatch_after_final_us", "headers_after_final_us", "text_after_final_us")
PREFIX = "provider_clocks."


def uint(s):
    if not isinstance(s, str) or re.fullmatch(r"[0-9]{1,20}", s) is None:
        raise ValueError("expected an unsigned clock or count")
    value = int(s)
    if value > 2**64 - 1:
        raise ValueError("clock or count exceeds u64")
    return value


def fields(raw):
    result = {}
    for token in raw.split():
        k, sep, v = token.partition("=")
        if not sep or k in result:
            raise ValueError("malformed or duplicate K field")
        result[k] = v
    return result


def snapshots(events):
    by_request = defaultdict(list)
    for event in events:
        if event["kind"] != "answer_stages" or event["row"] != "K":
            continue
        if re.fullmatch(r"[A-Za-z0-9_-]{8}", event["session"]) is None:
            continue
        f = fields(event["fields"])
        if "turn" not in f:
            continue
        req = uint(f["turn"])
        key = event["session"], req
        if any(uint(f[k]) != req for k in ("request", "owner.turn") if k in f):
            by_request[key].append(None)
            continue
        at = uint(event["at_us"])
        if "at_us" in f and uint(f["at_us"]) != at:
            by_request[key].append(None)
            continue
        by_request[key].append((at, f))
    return by_request


def clocks(at, f, decision):
    if (
        decision > at
        or "decided_at_us" not in f
        or uint(f["decided_at_us"]) != decision
    ):
        return {"reason": "unverified_decision"}
    raw = {
        k[len(PREFIX) :]: uint(v)
        for k, v in f.items()
        if k.startswith(PREFIX) and k[len(PREFIX) :] in (*MARKS, "http_posts")
    }
    if not raw:
        return {"reason": "missing_provider_clocks"}
    n = raw.get("http_posts")
    if n is None or n > 2**32 - 1:
        return {"reason": "invalid_attempt_count"}
    if any(t == 0 or t > at for k, t in raw.items() if k in MARKS):
        return {"reason": "clock_outside_summary"}
    final = raw.get(MARKS[0])
    if final is not None and final < decision:
        return {"reason": "final_before_decision"}
    post, headers, text = (raw.get(k) for k in HTTP)
    if n != 1 and any(t is not None for t in (post, headers, text)):
        return {"reason": "inconsistent_attempts"}
    if n == 1 and (
        post is None
        or (headers is not None and headers < post)
        or (text is not None and (headers is None or text < headers))
    ):
        return {"reason": "invalid_http_order"}
    result = {"reason": "observed", **raw}
    if n != 1:
        result["reason"] = "multiple_posts" if n else "no_observed_post"
    if final is not None:
        result["decision_to_final_us"] = final - decision
    if post is not None and headers is not None:
        result["post_to_headers_us"] = headers - post
    if headers is not None and text is not None:
        result["headers_to_text_us"] = text - headers
    if final is not None and post is not None:
        result["post_minus_final_us"] = post - final
    if final is not None and text is not None:
        result["text_minus_final_us"] = text - final
        result.update(
            zip(
                PARTS,
                (
                    max(0, post - final),
                    max(0, headers - max(final, post)),
                    max(0, text - max(final, headers)),
                ),
                strict=True,
            )
        )
        assert sum(result[k] for k in PARTS) == max(0, text - final)
    return result


def extract(events, ledger):
    if ledger.get("room_export_present") is not True:
        raise ValueError("expected an answered-room ledger")
    records = snapshots(events)
    rows = [r for r in ledger["replies"] if r.get("verdict_seq") is not None]
    owners = defaultdict(set)
    occurrences = Counter()
    unknown = set()
    for r in rows:
        req, session, boot = r["request"], r["session"], r["boot"]
        if not all(
            type(r[k]) is int and r[k] >= 0 for k in ("request", "play", "verdict_seq")
        ):
            raise ValueError("invalid ledger identity")
        if not session or not boot:
            unknown.add(req)
            continue
        owners[session[:8]].add((session, boot))
        occurrences[session[:8], req] += 1

    result = []
    for r in rows:
        out = {k: r[k] for k in ("play", "request", "verdict_seq")}
        result.append(out)
        session = r["session"]
        req = r["request"]
        if not session or not r["boot"] or req in unknown:
            out["reason"] = "unverified_identity"
            continue
        key = session[:8], req
        if (
            len(owners[key[0]]) != 1
            or occurrences[key] != 1
            or any(
                w == "ambiguous_identity" or w.startswith("conflicting_")
                for w in r["warnings"]
            )
        ):
            out["reason"] = "ambiguous_identity"
            continue
        entries = records.get(key, [])
        if len(entries) != 1 or entries[0] is None:
            out["reason"] = "ambiguous_snapshot" if entries else "missing_snapshot"
            continue
        decision = r["marks_us"]["endpoint"]
        if type(decision) is not int or decision <= 0:
            out["reason"] = "unverified_decision"
            continue
        at, f = entries[0]
        out.update(clocks(at, f, decision))
    stats = {}
    for k in (
        "decision_to_final_us",
        "post_minus_final_us",
        "post_to_headers_us",
        "headers_to_text_us",
        "text_minus_final_us",
        *PARTS,
    ):
        values = sorted(r[k] for r in result if k in r)
        stats[k] = {
            "n": len(values),
            "p50": values[(len(values) - 1) // 2] if values else None,
            "p90": values[math.ceil(0.9 * len(values)) - 1] if values else None,
        }
    return {
        "answered": len(result),
        "coverage": dict(Counter(r["reason"] for r in result)),
        "intervals_us": stats,
        "rows": result,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kinds_tsv", type=Path)
    parser.add_argument("joined_json", type=Path)
    args = parser.parse_args()
    with args.kinds_tsv.open() as src:
        events = csv.DictReader(
            (l for l in src if l.strip() and not l.startswith("#")), delimiter="\t"
        )
        if events.fieldnames != HEADER:
            raise ValueError("unexpected K TSV header")
        print(
            json.dumps(
                extract(events, json.loads(args.joined_json.read_text())),
                separators=(",", ":"),
            )
        )
