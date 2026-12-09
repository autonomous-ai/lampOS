"""Summarize the sealed #9658 off/on/off/on run, failing on incomplete pairs."""
from collections import Counter
from contextlib import ExitStack
import os
import subprocess
from math import ceil
from pathlib import Path
import re
import sys

OPTIONS = re.compile(r"Some\((\d+)\)")
HEAD = re.compile(r"chat request (\d+) bytes, (\d+) messages, (\d+) tools; its answer began in (\d+) ms")
ORDER = [(False, 0), (True, 0), (False, 25), (True, 25)]


def number(value):
    match = OPTIONS.fullmatch(value)
    if not match:
        raise ValueError("missing numeric measurement")
    return int(match[1])


def percentiles(values):
    values = sorted(values)
    return "/".join(str(values[ceil(len(values) * q) - 1]) for q in (0.5, 0.9))


def read_block(path, enabled, start):
    rows, connections, heads = [], [], []
    tails = Counter()
    for line in path.read_text().splitlines():
        if match := HEAD.search(line):
            heads.append(tuple(map(int, match.groups())))
        if "chat connection: " in line:
            connections.append(line.split("chat connection: ")[1].split(",")[0].split(";")[0])
        if "chat HTTP tail: " in line:
            tails[line.split("chat HTTP tail: ")[1].split(",")[0]] += 1
            if "server_close=true" in line:
                tails["server_close"] += 1
        if line.startswith("http_tail_row "):
            rows.append(dict(token.split("=", 1) for token in line.split()[1:]))
    expected = [50, *range(start, start + 25)]
    if len(rows) != 26 or len(heads) != 26 or len(connections) != 26:
        raise ValueError(f"{path.name}: incomplete request/header/connection records")
    measured = {}
    for index, (row, head, conn) in enumerate(zip(rows, heads, connections)):
        if (row["enabled"] != str(enabled).lower() or row["warm"] != str(index == 0).lower()
                or int(row["index"]) != expected[index] or row["text"] != "true" or row["tool"] != "false"
                or row.get("finish_reason") != "stop"
                or row["socket"] not in {"first", "kept", "changed", "unknown"}
                or (index > 0 and row["socket"] == "first") or conn not in {"new", "kept"} or head[1:3] != (3, 13)):
            raise ValueError(f"{path.name}: unexpected arm, order, response or request shape")
        first, content = number(row["event_ms"]), number(row["content_ms"])
        tokens, cached = number(row["prompt_tokens"]), number(row["cached_tokens"])
        opens = int(row["opens"])
        open_ms = None if row["open_ms"] == "None" else number(row["open_ms"])
        if opens != 1 and open_ms is not None:
            raise ValueError(f"{path.name}: duration not attributable to a single opening")
        if index:
            measured[expected[index]] = dict(head=head[3], event=first, content=content, end=int(row["end_ms"]),
                                              bytes=head[0], tokens=tokens, cached=cached, conn=conn, socket=row["socket"], opens=opens, open_ms=open_ms,
                                              after_head=content-head[3])
    return measured, tails


def run_pairs(binary, config, folder):
    # Each arm has its own connection pool. Keep the native diagnostics and
    # Python's acknowledged rows in separate files while either writer is live.
    for offset, half in ((0, "first"), (25, "second")):
        with ExitStack() as stack:
            clients = []
            for arm, setting in enumerate(("off", "on")):
                number = 1 + 2 * (offset // 25) + arm
                diagnostics = stack.enter_context((folder / f"{number}.stderr").open("x"))
                log = stack.enter_context((folder / f"{number}.rows").open("x", buffering=1))
                env = dict(os.environ, LAMP_RELAY_ROUTES="off", LAMP_HTTP_TAIL_PROBE_PAIRED="on",
                           LAMP_SECOND_CHAT_HTTP_TAIL=setting)
                child = stack.enter_context(subprocess.Popen(
                    [binary, "probe-cascade", "--http-tail", config, half], env=env,
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=diagnostics, text=True))
                stack.callback(child.kill)
                clients.append((child, log))
            for index in [50, *range(offset, offset + 25)]:
                for arm, (child, log) in enumerate(clients):
                    print(index, file=child.stdin, flush=True)
                    for line in child.stdout:
                        log.write(line)
                        if line.startswith("http_tail_row "):
                            fields = dict(token.split("=", 1) for token in line.split()[1:])
                            if fields.get("finish_reason") != "stop":
                                raise ValueError("probe acknowledged a response without a normal stop")
                            if int(fields["index"]) != index or fields["enabled"] != str(bool(arm)).lower():
                                raise ValueError("probe acknowledged the wrong arm or index")
                            break
                    else:
                        raise ValueError(f"probe ended before confirming index {index}")
            for child, log in clients:
                child.stdin.close()
                for line in child.stdout:
                    log.write(line)
                if child.wait() != 0:
                    raise ValueError("probe failed after its last reported row")
        # Both clients have exited and their files are closed. Rebuild the old
        # four-block format for the original strict reader and archived tools.
        for number in (1 + 2 * (offset // 25), 2 + 2 * (offset // 25)):
            diagnostic = (folder / f"{number}.stderr").read_bytes()
            rows = (folder / f"{number}.rows").read_bytes()
            if not rows.endswith(b"\n") or (diagnostic and not diagnostic.endswith(b"\n")):
                raise ValueError("incomplete block output")
            with (folder / f"{number}.log").open("xb") as output:
                output.write(diagnostic)
                output.write(rows)


def report(folder):
    arms = [{}, {}]
    for block, (enabled, start) in enumerate(ORDER, 1):
        measured, tails = read_block(folder / f"{block}.log", enabled, start)
        arms[enabled].update(measured)
        print(f"block={block} tail_diagnostics_including_warmup={dict(tails)}")
    if any(set(arm) != set(range(50)) for arm in arms):
        raise ValueError("incomplete paired request set")
    for i in range(50):
        if any(arms[0][i][key] != arms[1][i][key] for key in ("bytes", "tokens")):
            raise ValueError(f"request shape/token count differs for pair {i}")
    for enabled, arm in enumerate(arms):
        print(f"enabled={enabled} scored={len(arm)} journal_open_starts={sum(r['conn']=='new' for r in arm.values())}")
        print(f"  response_sockets={dict(Counter(row['socket'] for row in arm.values()))}")
        opened = [row["open_ms"] for row in arm.values() if row["open_ms"] is not None]
        print(f"  timed_single_open_attempts={len(opened)} open_ms_p50_p90={percentiles(opened) if opened else 'n/a'}")
        print(f"  connector_attempts={sum(row['opens'] for row in arm.values())} without_open={sum(row['opens']==0 for row in arm.values())}")
        for key in ("head", "after_head", "event", "content", "end", "bytes", "tokens", "cached"):
            print(f"  {key}_p50_p90={percentiles(r[key] for r in arm.values())}")
    for start in (0, 25):
        pairs = [(arms[0][i], arms[1][i]) for i in range(start, start + 25)]
        equal = [(off, on) for off, on in pairs if off["cached"] == on["cached"]]
        for arm in (0, 1):
            print(f"half_start={start} enabled={arm} cached_tokens_p50_p90="
                  f"{percentiles(p[arm]['cached'] for p in pairs)}")
        print(f"half_start={start} equal_cache_pairs={len(equal)} "
              f"more_cached_on={sum(on['cached'] > off['cached'] for off, on in pairs)} "
              f"more_cached_off={sum(on['cached'] < off['cached'] for off, on in pairs)}")
        for group, sample in (("all", pairs), ("equal_cache", equal)):
            for key in ("event", "content"):
                delta = percentiles(on[key] - off[key] for off, on in sample) if sample else "n/a"
                print(f"half_start={start} group={group} on_minus_off_{key}_ms_p50_p90={delta}")
    for key in ("head", "event", "content", "end"):
        print(f"paired_on_minus_off_{key}_ms_p50_p90={percentiles(arms[1][i][key]-arms[0][i][key] for i in range(50))}")


if __name__ == "__main__":
    if len(sys.argv) == 5 and sys.argv[1] == "--run":
        run_pairs(sys.argv[2], sys.argv[3], Path(sys.argv[4]))
    else:
        report(Path(sys.argv[1]))
