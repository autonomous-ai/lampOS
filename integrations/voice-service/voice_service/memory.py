"""Memory: mem0 self-hosted: Qdrant on 127.0.0.1:6333, the multilingual MiniLM-L12 embedder on CPU via fastembed,
one collection for every language, scoped by user_id.
Vietnamese fix: for vi sessions, no entity boosts and Vietnamese function words out of the BM25
lemmas. The fix is chosen per call with a ContextVar, which asyncio.to_thread carries into the worker thread.
"""
import asyncio
import uuid
import contextvars
import os

# mem0 sends usage telemetry to PostHog by default: off (no data leaves the server).
os.environ.setdefault("MEM0_TELEMETRY", "False")
from dataclasses import dataclass

LANG = contextvars.ContextVar("memory_lang", default="en")

VI_STOP = set("""tôi là gì của có không và thì mà ở đã đang sẽ này đó nào nhỉ vậy rồi ạ nhé một những các cho
    với được bị khi ấy thế sao bao nhiêu mấy ai đâu nữa cũng lại ra vào rất hơi nên phải chưa bạn nó
    ta mình em anh chị à ơi đi hả kia""".split())


@dataclass
class Fact:
    text: str
    score: float = 0.0
    id: str = ""
    kind: str = ""          # "talk_note": the end-of-conversation note, left out of the per-turn prefetch
    created: str = ""       # ISO time it was stored


_patched = False


def _patch_mem0():
    global _patched
    if _patched:
        return
    import mem0.memory.main as mm
    orig_lem, orig_ent = mm.lemmatize_for_bm25, mm.extract_entities

    def lem(text):
        out = orig_lem(text)
        return " ".join(w for w in out.split() if w not in VI_STOP) if LANG.get() == "vi" else out

    def ent(text):
        return [] if LANG.get() == "vi" else orig_ent(text)

    mm.lemmatize_for_bm25 = lem
    mm.extract_entities = ent
    _patched = True


class Mem0Store:
    def __init__(self, cfg):
        from mem0 import Memory
        _patch_mem0()
        self.cfg = cfg
        conf = {
            "vector_store": {"provider": "qdrant", "config": {
                "host": cfg.qdrant_host, "port": cfg.qdrant_port, "collection_name": cfg.collection,
                "embedding_model_dims": cfg.dims, "on_disk": False}},
            "embedder": {"provider": "fastembed", "config": {"model": cfg.embedder, "embedding_dims": cfg.dims}},
            # Never called: search and add(infer=False) need no LLM. Set so Memory() needs no OpenAI key.
            "llm": {"provider": "openai", "config": {"model": "none", "api_key": "none",
                                                     "openai_base_url": "http://127.0.0.1:9/v1"}},
            "history_db_path": f"/tmp/voice-service-mem0-{cfg.collection}.db",
        }
        self.m = Memory.from_config(conf)
        self.m.search("warm up", filters={"user_id": "warmup"}, top_k=1)

    def _search(self, user_id, query, k):
        r = self.m.search(query, filters={"user_id": user_id}, top_k=k)
        items = r.get("results", r) if isinstance(r, dict) else r
        return [Fact(i.get("memory", ""), float(i.get("score") or 0), str(i.get("id") or ""),
                     str((i.get("metadata") or {}).get("kind") or ""), str(i.get("created_at") or ""))
                for i in items]

    def _by_date(self, user_id, start: str, end: str, k: int):
        from qdrant_client import models as M
        c = self.m.vector_store.client
        pts, _ = c.scroll(self.cfg.collection, limit=k, with_payload=True, scroll_filter=M.Filter(must=[
            M.FieldCondition(key="user_id", match=M.MatchValue(value=user_id)),
            M.FieldCondition(key="created_at", range=M.DatetimeRange(gte=start, lt=end))]))
        out = [Fact(str(p.payload.get("data") or ""), 1.0, str(p.id), str(p.payload.get("kind") or ""),
                    str(p.payload.get("created_at") or "")) for p in pts]
        return sorted(out, key=lambda f: f.created)

    async def by_date(self, user_id: str, start: str, end: str, k: int = 30) -> list[Fact]:
        """Everything stored for the person in [start, end) (ISO times), oldest first."""
        return await asyncio.to_thread(self._by_date, user_id, start, end, k)

    async def search(self, user_id: str, query: str, lang: str = "en", k: int | None = None) -> list[Fact]:
        LANG.set(lang)
        return await asyncio.to_thread(self._search, user_id, query, k or self.cfg.top_k)

    async def add(self, user_id: str, text: str, lang: str = "en", metadata: dict | None = None):
        LANG.set(lang)
        await asyncio.to_thread(self.m.add, text, user_id=user_id, infer=False, metadata=metadata or {})

    def _get(self, memory_id: str) -> dict:
        try:
            return self.m.get(memory_id) or {}
        except Exception:      # a malformed id: Qdrant refuses it
            return {}

    def _owner(self, memory_id: str) -> str | None:
        return self._get(memory_id).get("user_id")

    def _kind(self, memory_id: str) -> str:
        return str((self._get(memory_id).get("metadata") or {}).get("kind") or "")

    async def kind(self, memory_id: str) -> str:
        return await asyncio.to_thread(self._kind, memory_id)

    async def owner(self, memory_id: str) -> str | None:
        return await asyncio.to_thread(self._owner, memory_id)

    async def update(self, memory_id: str, text: str, lang: str = "en"):
        LANG.set(lang)
        await asyncio.to_thread(self.m.update, memory_id, text=text)

    async def delete(self, memory_id: str):
        await asyncio.to_thread(self.m.delete, memory_id)

    def drop_collection(self):
        c = self.m.vector_store.client
        for n in (self.cfg.collection, self.cfg.collection + "_entities"):
            if c.collection_exists(n):
                c.delete_collection(n)


class DictStore:
    """Test stand-in: word-overlap search over a dict."""

    def __init__(self, cfg=None):
        self.rows: dict[str, list[str]] = {}
        self.meta: dict[str, dict] = {}     # id -> {user, text, kind}
        self.n = 0

    async def search(self, user_id, query, lang="en", k=5):
        q = set(query.lower().split())
        ids = [i for i, m in self.meta.items() if m["user"] == user_id]
        scored = sorted(((len(q & set(self.meta[i]["text"].lower().split())) / (len(q) or 1), i) for i in ids),
                        reverse=True)
        return [Fact(self.meta[i]["text"], s, i, self.meta[i]["kind"], self.meta[i]["created"])
                for s, i in scored[:k] if s > 0]

    async def by_date(self, user_id, start, end, k=30):
        import datetime as dt
        s, e = dt.datetime.fromisoformat(start), dt.datetime.fromisoformat(end)
        hits = [(m["created"], i) for i, m in self.meta.items()
                if m["user"] == user_id and s <= dt.datetime.fromisoformat(m["created"]) < e]
        return [Fact(self.meta[i]["text"], 1.0, i, self.meta[i]["kind"], c) for c, i in sorted(hits)[:k]]

    def _sync(self):
        self.rows = {}
        for m in self.meta.values():
            self.rows.setdefault(m["user"], []).append(m["text"])

    async def add(self, user_id, text, lang="en", metadata=None):
        self.n += 1
        import datetime as dt
        created = (metadata or {}).get("created_at") or dt.datetime.now(dt.timezone.utc).isoformat()
        self.meta[str(uuid.uuid4())] = {"user": user_id, "text": text, "kind": (metadata or {}).get("kind", ""),
                                        "created": created}
        self._sync()

    async def owner(self, memory_id):
        m = self.meta.get(memory_id)
        return m["user"] if m else None

    async def kind(self, memory_id):
        m = self.meta.get(memory_id)
        return m["kind"] if m else ""

    async def update(self, memory_id, text, lang="en"):
        self.meta[memory_id]["text"] = text
        self._sync()

    async def delete(self, memory_id):
        self.meta.pop(memory_id, None)
        self._sync()


def make(cfg):
    if cfg.kind == "mem0":
        return Mem0Store(cfg)
    if cfg.kind == "dict":
        return DictStore(cfg)
    return None
