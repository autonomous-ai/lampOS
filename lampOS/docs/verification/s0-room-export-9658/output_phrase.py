"""Print numeric s0 output-phrase timings from the retained K TSV and joined JSON."""
import csv
import json
import re
import sys
from collections import Counter, defaultdict

COLUMNS = ["row", "session", "slot", "at_us", "wall", "kind", "fields"]


def integer(raw):
    return int(raw) if raw is not None and re.fullmatch(r"[0-9]+", raw) else None


def extract(events, report):
    if report["segment"] != "s0" or report["room_export_present"] is not True:
        raise ValueError("expected joined s0 room ledger")
    observed = defaultdict(list)
    raw_count = 0
    for event in events:
        if event["kind"] != "transcript" or event["row"] != "K":
            continue
        raw_count += 1
        session = event["session"]
        if not re.fullmatch(r"[a-zA-Z0-9_-]{8}", session):
            continue
        fields = {}
        for pair in event["fields"].split():
            key, sep, value = pair.partition("=")
            if not sep:
                continue
            if key in fields:
                raise ValueError("duplicate TSV field")
            fields[key] = value
        # The coordinator's unkeyed transcript is input. On the second
        # route the keyed finished terminator has empty text.
        if fields.get("finished", "").lower() != "false":
            continue
        ids = {integer(fields[k]) for k in ("turn", "owner.turn", "request") if k in fields}
        at = integer(event["at_us"])
        if len(ids) == 1 and None not in ids and at is not None:
            observed[(session, ids.pop())].append(at)

    ledger = report["replies"]
    sessions = defaultdict(set)
    by_request = Counter()
    missing_session = set()
    for row in ledger:
        session, req = row["session"], row["request"]
        if session:
            sessions[session[:8]].add((session, row["boot"]))
            by_request[(session[:8], req)] += 1
        else:
            missing_session.add(req)
    rows = []
    for row in ledger:
        out = {k: row[k] for k in ("play", "request", "verdict_seq")}
        if any(v is not None and type(v) is not int for v in out.values()):
            raise ValueError("invalid numeric ledger identity")
        rows.append(out)
        session = row["session"]
        req = row["request"]
        if not session or req in missing_session:
            out["reason"] = "missing_session"
            continue
        key = session[:8], req
        if (len(sessions[key[0]]) != 1 or by_request[key] != 1 or
                any(w == "ambiguous_identity" or w.startswith("conflicting_") for w in row["warnings"])):
            out["reason"] = "ambiguous_identity"
            continue
        decision = row["marks_us"]["endpoint"]
        packet = row["marks_us"]["answer_packet"]
        if decision is None or packet is None or packet < decision:
            out["reason"] = "missing_or_unordered_marks"
            continue
        times = observed[key]
        if not times:
            out["reason"] = "missing_keyed_output_phrase"
            continue
        first = min(times)
        if not decision <= first <= packet:
            out["reason"] = "phrase_outside_interval"
            continue
        out.update(reason="observed", first_output_phrase_us=first,
                   decision_to_phrase_us=first-decision, phrase_to_packet_us=packet-first)
    return {"segment": "s0", "transcript_rows": raw_count, "rows": rows}


if __name__ == "__main__":
    with open(sys.argv[1]) as source, open(sys.argv[2]) as ledger:
        events = csv.DictReader((line for line in source if line.strip() and not line.startswith("#")),
                                delimiter="\t")
        if events.fieldnames != COLUMNS:
            raise ValueError("unexpected K TSV header")
        print(json.dumps(extract(events, json.load(ledger)), separators=(",", ":")))
