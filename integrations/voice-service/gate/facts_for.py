"""Usage: facts_for.py CONFIG QUESTIONS. Read-only: the top-k facts memory.prefetch would put in the prompt for each line (same store and search as the service)."""
import asyncio, json, os, sys
sys.path.insert(0, os.environ.get("RECALL_CODE", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")))  # voice-service checkout
from voice_service import config as C, memory as M
cfg = C.load(sys.argv[1]) if hasattr(C, "load") else None
async def main():
    store = M.Mem0Store(cfg.memory)
    for l in open(sys.argv[2]):
        q = json.loads(l)
        fs = await store.search("bench-gate", q["q"], q["lang"])
        print(json.dumps({"id": q["id"], "facts": [[round(f.score, 3), f.kind, f.text[:140]] for f in fs]}, ensure_ascii=False))
asyncio.run(main())
