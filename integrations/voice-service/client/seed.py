"""Seed (or delete) bench memories: each task's facts under user_id bench-<lang>-<task id>, in the service's own
collection (one for every language). Synthetic facts only.

  python -m client.seed --config configs/demo.json --tasks tasks50.jsonl --lang en [--delete]
"""
import argparse
import asyncio
import json

from voice_service import config
from voice_service.memory import Mem0Store


async def main(a):
    cfg = config.load(a.config)
    store = Mem0Store(cfg.memory)
    tasks = [json.loads(l) for l in open(a.tasks)]
    n = 0
    for t in tasks:
        user = f"bench-{a.lang}-{t['id']}"
        if a.delete:
            await asyncio.to_thread(store.m.delete_all, user_id=user)
            continue
        for f in t.get("facts") or []:
            await store.add(user, f["text"], a.lang, {"fact_id": f.get("id", ""), "source": "bench_seed"})
            n += 1
    print(("deleted users: %d" % len(tasks)) if a.delete else ("seeded facts: %d" % n))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--config", required=True)
    ap.add_argument("--tasks", required=True)
    ap.add_argument("--lang", default="en")
    ap.add_argument("--delete", action="store_true")
    asyncio.run(main(ap.parse_args()))
