//! The local backend (#9388): a sentence-embedding model on the lamp
//! (all-MiniLM-L6-v2 class, English), its vectors in the Days database.
//!
//! `semantic_vectors` holds a kept thing's row id, the model's tag and its
//! vector, never its words or its person: whose it is is read from
//! `entries` by the row id at every find, so a moved row (`adopt`) is found
//! as its new owner's and nobody else's. Each vector row references its
//! entry `ON DELETE CASCADE`, so every removal of a kept thing (one item, a
//! person's, everything, the days kept running out, any later path) removes
//! its vector in the same transaction; a factory reset wipes the file both
//! live in.
use super::Semantic;
use crate::{
    days::{Error, Result},
    store::Person,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, channel, sync_channel},
    },
};
use tract_onnx::prelude::*;

const TABLE: &str = "CREATE TABLE IF NOT EXISTS semantic_vectors (
    rid INTEGER PRIMARY KEY REFERENCES entries(rid) ON DELETE CASCADE,
    model TEXT NOT NULL,
    vector BLOB NOT NULL
);";

/// The model's file and its tokenizer's, in the directory
/// `LAMP_MEMORY_SEMANTIC_MODEL` names.
pub const MODEL_FILE: &str = "model.onnx";
pub const TOKENIZER_FILE: &str = "tokenizer.json";

/// Tokens a line is padded or cut to.
// ponytail: one fixed length, so the plan is optimized once; a short line
// pays for 128 tokens. A symbolic length if the lamp's timings ask for it.
pub const TOKENS: usize = 128;

/// Turns a line into a vector. The model's own, or a test's.
pub type Embed = Box<dyn FnMut(&str) -> std::result::Result<Vec<f32>, String> + Send>;

/// Kept things waiting to be embedded off the write (#9388): a fuller
/// queue drops and counts, and the next find makes what was dropped.
// ponytail: one embedding thread; a query p90 was ~179 ms on a lamp (7 Dec).
pub const QUEUE: usize = 64;

/// The most rows without a vector one find queues for the embedding thread.
pub const FILL_PER_FIND: usize = 16;

/// A kept thing's row id and its words, and its vector if it was made.
type Made = (i64, String, Option<Vec<f32>>);

/// Questions' vectors kept with `LAMP_MEMORY_EMBED_CACHE` ([`Local::with_embed_cache`]).
// ponytail: 32 entries, LRU by a linear scan, 120 s: a turn's hits search
// and its recall searches ask within seconds. A map if it ever holds more.
pub const EMBED_CACHE_ENTRIES: usize = 32;
pub const EMBED_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(120);

/// Recent questions' vectors, oldest use first: never a kept thing's.
struct QueryCache {
    ttl: std::time::Duration,
    entries: Vec<(String, std::time::Instant, Vec<f32>)>,
}

impl QueryCache {
    /// The model's tokenizer is uncased and splits on white space, so the
    /// same words in another case or spacing are the same vector.
    fn key(text: &str) -> String {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }

    fn get(&mut self, key: &str) -> Option<Vec<f32>> {
        let ttl = self.ttl;
        self.entries.retain(|(_, made, _)| made.elapsed() < ttl);
        let at = self.entries.iter().position(|(k, _, _)| k == key)?;
        let hit = self.entries.remove(at);
        let vector = hit.2.clone();
        self.entries.push(hit);
        Some(vector)
    }

    fn put(&mut self, key: String, vector: Vec<f32>) {
        if self.entries.len() >= EMBED_CACHE_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push((key, std::time::Instant::now(), vector));
    }
}

pub struct Local {
    /// Which model made a vector: one of another model is never compared,
    /// and is made again at the next find.
    model: String,
    /// Shared with the embedding thread; a find's question waits for it.
    embed: Arc<Mutex<Embed>>,
    /// A question is waiting for the model: the embedding thread starts no
    /// new line until it has had it, so it waits one line at most.
    asking: Arc<AtomicBool>,
    /// A [`Self::vector_within`] thread is running: a run of late embeds
    /// never piles up threads.
    within_running: Arc<AtomicBool>,
    /// To the embedding thread, bounded: `index` never waits on it.
    queue: SyncSender<(i64, String)>,
    /// Its vectors, written by the request's own thread ([`Self::settle`]).
    made: Receiver<Made>,
    /// Kept things dropped from a full queue since the start.
    dropped: u64,
    /// Rows queued and not yet back: a find never queues one twice.
    pending: std::collections::HashSet<i64>,
    /// `LAMP_MEMORY_SEMANTIC_EXCHANGES`: exchanges' `heard` are indexed and
    /// found too, not only kept things.
    exchanges: bool,
    /// With `exchanges`, vectors made and not yet written: a find reads
    /// them and the next keep or exchange writes them in its own
    /// transaction, so a find never commits (each commit is a full sync,
    /// and with exchanges a line is made every turn).
    held: Vec<Made>,
    /// `LAMP_MEMORY_EMBED_CACHE`: recent questions' vectors, so a question
    /// asked again within its time is not embedded again.
    cache: Option<QueryCache>,
}

impl Local {
    pub fn new(model: impl Into<String>, embed: Embed) -> Self {
        Self::with_queue(model, embed, QUEUE)
    }

    /// [`Self::new`] with a queue of `capacity`.
    pub fn with_queue(model: impl Into<String>, embed: Embed, capacity: usize) -> Self {
        let embed = Arc::new(Mutex::new(embed));
        let (queue, waiting) = sync_channel::<(i64, String)>(capacity);
        let (done, made) = channel();
        let embedder = embed.clone();
        let asking = Arc::new(AtomicBool::new(false));
        let asked = asking.clone();
        // Ends when `Local` (the queue's only sender) is dropped.
        std::thread::spawn(move || {
            for (rid, text) in waiting {
                while asked.load(Ordering::Acquire) {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                // A panicking embed skips its line, never ends this thread:
                // its row stays pending until settled, then a later find
                // queues it again, as one whose embedding failed.
                let vector = match embed_caught(&embedder, &text) {
                    Some(made) => made.ok(),
                    None => {
                        eprintln!("lamp-memory: backlog embed panicked, item skipped");
                        None
                    }
                };
                if done.send((rid, text, vector)).is_err() {
                    return;
                }
            }
        });
        Self {
            model: model.into(),
            embed,
            asking,
            within_running: Arc::new(AtomicBool::new(false)),
            queue,
            made,
            dropped: 0,
            pending: Default::default(),
            exchanges: false,
            held: Vec::new(),
            cache: None,
        }
    }

    /// With `on`, a person's exchanges are found by their `heard` too.
    pub fn with_exchanges(mut self, on: bool) -> Self {
        self.exchanges = on;
        self
    }

    /// With `ttl`, a question's vector is kept that long
    /// ([`EMBED_CACHE_ENTRIES`] at most) and a question of the same words
    /// asked again meanwhile is not embedded again; none, every question is.
    pub fn with_embed_cache(mut self, ttl: Option<std::time::Duration>) -> Self {
        self.cache = ttl.map(|ttl| QueryCache {
            ttl,
            entries: Vec::new(),
        });
        self
    }

    /// Kept things dropped from a full queue since the start.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Writes the vectors the embedding thread made, each only while its
    /// row still holds the words it was made from: a row forgotten
    /// meanwhile, or its id taken again, gets none.
    pub(crate) fn settle(&mut self, db: &Connection) -> Result<()> {
        let mut made = std::mem::take(&mut self.held);
        made.extend(self.made.try_iter());
        if made.is_empty() {
            return Ok(());
        }
        // One write for them all: each commit is a sync on the lamp's
        // storage. A savepoint, so it also runs inside a keep's own
        // transaction.
        db.execute_batch("SAVEPOINT semantic_settle")?;
        let written = (|| -> Result<()> {
            for (rid, text, vector) in made {
                self.pending.remove(&rid);
                // One whose embedding failed is queued again by a later find.
                let Some(vector) = vector else {
                    continue;
                };
                let blob: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
                db.execute(
                    "INSERT OR REPLACE INTO semantic_vectors(rid,model,vector) SELECT ?1,?2,?3 WHERE EXISTS(SELECT 1 FROM entries WHERE rid=?1 AND (text=?4 OR (kind='exchange' AND heard=?4)))",
                    params![rid, self.model, blob, text],
                )?;
            }
            Ok(())
        })();
        if written.is_err() {
            let _ = db.execute_batch("ROLLBACK TO semantic_settle");
        }
        db.execute_batch("RELEASE semantic_settle")?;
        written
    }

    /// What the embedding thread made, held for the next write; one whose
    /// embedding failed is queued again by a later find.
    fn hold(&mut self) {
        for made in self.made.try_iter() {
            if made.2.is_some() {
                self.held.push(made);
            } else {
                self.pending.remove(&made.0);
            }
        }
    }

    /// The model in `dir`, refused unless both files have their pinned
    /// SHA-256.
    pub fn open(
        dir: &Path,
        model_sha256: &str,
        tokenizer_sha256: &str,
    ) -> std::result::Result<Self, String> {
        let model = Model::open(dir, model_sha256, tokenizer_sha256)?;
        Ok(Self::new(
            model_sha256.get(..16).unwrap_or(model_sha256),
            Box::new(move |text| model.embed(text)),
        ))
    }

    /// A find's question, before any line the embedding thread has queued.
    fn vector(&mut self, text: &str) -> Result<Vec<f32>> {
        let key = self.cache.as_ref().map(|_| QueryCache::key(text));
        if let (Some(cache), Some(key)) = (self.cache.as_mut(), key.as_deref())
            && let Some(vector) = cache.get(key)
        {
            return Ok(vector);
        }
        self.asking.store(true, Ordering::Release);
        let _asking = Lowered(self.asking.clone());
        // On the server's own thread: a panic here would end lamp-memory.
        let vector = embed_caught(&self.embed, text)
            .and_then(|made| made.ok())
            .ok_or_else(|| Error::new("semantic", "the words could not be embedded"));
        if let (Some(cache), Some(key), Ok(vector)) = (self.cache.as_mut(), key, &vector) {
            cache.put(key, vector.clone());
        }
        vector
    }

    /// [`Self::vector`] waited on at most `within` (a turn's hits): the
    /// question is embedded on its own thread, none when it is not done by
    /// then. One such thread at a time: while a cut one still runs, none
    /// is started and the answer is none at once, as a cut.
    /// ponytail: a cut one runs on to its end holding the model, so the
    /// next full find waits for it; a way to stop tract mid-run if that
    /// wait shows on a lamp. ponytail: a cut one's late vector is thrown
    /// away, never cached, so the recall after it embeds the same words
    /// again; keep it from the thread if that shows on a lamp.
    fn vector_within(
        &mut self,
        text: &str,
        within: std::time::Duration,
    ) -> Result<Option<Vec<f32>>> {
        // `LAMP_MEMORY_EMBED_CACHE`: the same words asked again are not
        // embedded again, bounded or not.
        let key = self.cache.as_ref().map(|_| QueryCache::key(text));
        if let (Some(cache), Some(key)) = (self.cache.as_mut(), key.as_deref())
            && let Some(vector) = cache.get(key)
        {
            return Ok(Some(vector));
        }
        if self.within_running.swap(true, Ordering::AcqRel) {
            eprintln!("lamp-memory: hits meaning embed busy, none started");
            return Ok(None);
        }
        let (embed, text) = (self.embed.clone(), text.to_owned());
        self.asking.store(true, Ordering::Release);
        // Owned by the thread, so both are let go when its embed ends or
        // panics (#9771, RL): a stuck `asking` would stall the embedding
        // thread's backlog, a stuck `within_running` every later cut find.
        let lowered = (
            Lowered(self.asking.clone()),
            Lowered(self.within_running.clone()),
        );
        let (done, vector) = sync_channel(1);
        std::thread::spawn(move || {
            let vector = (lock_model(&embed))(&text).map_err(|_| "the words could not be embedded");
            drop(lowered);
            let _ = done.send(vector);
        });
        match vector.recv_timeout(within) {
            Ok(vector) => {
                if let (Some(cache), Some(key), Ok(vector)) = (self.cache.as_mut(), key, &vector) {
                    cache.put(key, vector.clone());
                }
                vector.map(Some).map_err(|why| Error::new("semantic", why))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Err(Error::new("semantic", "the model is gone"))
            }
        }
    }

    /// `rid` for the embedding thread, never waited on: a full queue drops
    /// it, counted. False when dropped.
    fn enqueue(&mut self, rid: i64, text: &str) -> bool {
        if self.pending.contains(&rid) {
            return true;
        }
        if self.queue.try_send((rid, text.to_owned())).is_ok() {
            self.pending.insert(rid);
            return true;
        }
        self.dropped += 1;
        if self.dropped.is_power_of_two() {
            eprintln!(
                "lamp-memory: semantic index queue full: {} dropped, queued again by a later find",
                self.dropped
            );
        }
        false
    }
}

impl Semantic for Local {
    fn name(&self) -> &'static str {
        "local"
    }

    fn open(&mut self, db: &Connection) -> Result<()> {
        db.execute_batch(TABLE)?;
        Ok(())
    }

    /// Queued for the embedding thread, never embedded here: a keep is
    /// never held by the model. A full queue drops it, counted; the next
    /// find makes it.
    fn index(&mut self, db: &Connection, person: &Person, id: u64, text: &str) -> Result<()> {
        self.settle(db)?;
        let rid: Option<i64> = db
            .query_row(
                "SELECT rid FROM entries WHERE person=?1 AND id=?2 AND (kind='kept' OR (?3 AND kind='exchange'))",
                params![person.as_str(), id, self.exchanges],
                |r| r.get(0),
            )
            .optional()?;
        let Some(rid) = rid else {
            return Ok(());
        };
        self.enqueue(rid, text);
        Ok(())
    }

    /// Nothing left to do: the vectors went with their entries, by the
    /// cascade, in the transaction that removed them.
    fn forget(&mut self, _: &Connection, _: &Person, _: &[u64]) -> Result<()> {
        Ok(())
    }

    fn find(
        &mut self,
        db: &Connection,
        person: &Person,
        query: &str,
        k: usize,
        exchanges: bool,
    ) -> Result<Vec<(u64, f32)>> {
        Ok(self
            .found(db, person, query, k, exchanges, None)?
            .unwrap_or_default())
    }

    fn find_within(
        &mut self,
        db: &Connection,
        person: &Person,
        query: &str,
        k: usize,
        exchanges: bool,
        within: std::time::Duration,
    ) -> Result<Option<Vec<(u64, f32)>>> {
        self.found(db, person, query, k, exchanges, Some(within))
    }
}

impl Local {
    /// [`Semantic::find`]; with `within`, none when the question's vector
    /// is not made by then ([`Self::vector_within`]).
    fn found(
        &mut self,
        db: &Connection,
        person: &Person,
        query: &str,
        k: usize,
        exchanges: bool,
        within: Option<std::time::Duration>,
    ) -> Result<Option<Vec<(u64, f32)>>> {
        // Exchanges are compared only when indexed and asked for.
        let exchanges = self.exchanges && exchanges;
        if self.exchanges {
            self.hold();
        } else {
            self.settle(db)?;
        }
        // What has no vector of this model yet: kept before the switch was
        // on, moved to this person, dropped from a full queue or still in
        // it, or one whose embedding failed. Never embedded here: at most
        // FILL_PER_FIND are queued for the embedding thread, and this find
        // answers from the vectors there are (a backlog of 200 at ~179 ms
        // each on a lamp, 7 Dec, would hold memory half a minute).
        let missing: Vec<(i64, String)> = db
            .prepare("SELECT e.rid,CASE WHEN e.kind='kept' THEN e.text ELSE e.heard END FROM entries e WHERE e.person=?1 AND (e.kind='kept' OR (?3 AND e.kind='exchange' AND e.heard!='')) AND e.active=1 AND NOT EXISTS (SELECT 1 FROM semantic_vectors v WHERE v.rid=e.rid AND v.model=?2)")?
            .query_map(params![person.as_str(), self.model, self.exchanges], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if !missing.is_empty() {
            let queued = missing
                .iter()
                .filter(|(rid, _)| !self.pending.contains(rid))
                .take(FILL_PER_FIND)
                .map(|(rid, text)| (*rid, text.clone()))
                .collect::<Vec<_>>()
                .into_iter()
                .filter(|(rid, text)| self.enqueue(*rid, text))
                .count();
            // Counts only, never a line's words.
            eprintln!(
                "lamp-memory: semantic_missing={} queued={queued} pending={}",
                missing.len(),
                self.pending.len()
            );
        }
        let asked = match within {
            None => self.vector(query)?,
            Some(within) => match self.vector_within(query, within)? {
                Some(asked) => asked,
                None => return Ok(None),
            },
        };
        // ponytail: brute-force cosine over one person's active kept things
        // (at most store::KEPT_ENTRIES, 200, so thousands at most with old
        // versions) and, with exchanges, their days-kept exchanges (a few
        // thousand); an ANN index only if a scope ever holds far more.
        let mut found: Vec<(u64, f32)> = db
            .prepare("SELECT e.id,v.vector FROM semantic_vectors v JOIN entries e ON e.rid=v.rid WHERE e.person=?1 AND (e.kind='kept' OR (?3 AND e.kind='exchange')) AND e.active=1 AND v.model=?2")?
            .query_map(params![person.as_str(), self.model, exchanges], |r| {
                Ok((r.get::<_, u64>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?
            .map(|row| {
                row.map(|(id, blob)| {
                    let vector: Vec<f32> = blob
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect();
                    (id, cosine(&asked, &vector))
                })
            })
            .collect::<rusqlite::Result<_>>()?;
        // ponytail: one lookup per held vector, a turn's line or a find's
        // fill (at most QUEUE) until the next write.
        let mut held = db.prepare("SELECT id FROM entries WHERE rid=?1 AND person=?2 AND active=1 AND (kind='kept' OR (?4 AND kind='exchange')) AND (text=?3 OR (kind='exchange' AND heard=?3))")?;
        for (rid, text, vector) in &self.held {
            if let (Some(vector), Some(id)) = (
                vector,
                held.query_row(params![rid, person.as_str(), text, exchanges], |r| {
                    r.get::<_, u64>(0)
                })
                .optional()?,
            ) {
                found.push((id, cosine(&asked, vector)));
            }
        }
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        found.truncate(k);
        Ok(Some(found))
    }
}

/// Lowers its flag when dropped, on a panic too.
struct Lowered(Arc<AtomicBool>);

impl Drop for Lowered {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The model, also after an embed panicked holding it: the panic poisons
/// the lock, and refusing it then would end the embedding thread and fail
/// every later find. An embed keeps no state a panic can leave half-done.
fn lock_model(embed: &Mutex<Embed>) -> std::sync::MutexGuard<'_, Embed> {
    embed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One embed on a thread that must outlive it; none when it panicked.
fn embed_caught(embed: &Mutex<Embed>, text: &str) -> Option<std::result::Result<Vec<f32>, String>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (lock_model(embed))(text))).ok()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let both = norm(a) * norm(b);
    if a.len() != b.len() || both == 0.0 {
        0.0
    } else {
        dot / both
    }
}

/// The on-lamp model: a BERT-style sentence encoder in ONNX, run by tract,
/// with its Hugging Face tokenizer. A line's vector is the mean of its
/// tokens' last hidden states (or the model's own pooled output, when it
/// gives one), unit length.
pub struct Model {
    plan: Arc<TypedRunnableModel>,
    /// The model's inputs by name, in order: `input_ids`,
    /// `attention_mask`, `token_type_ids`, as the export has them.
    inputs: Vec<String>,
    tokenizer: tokenizers::Tokenizer,
}

/// Whether `bytes` have the SHA-256 `expected` (lower-case hex), as the
/// other model crates check theirs.
fn has_sha256(bytes: &[u8], expected: &str, whose: &str) -> std::result::Result<(), String> {
    use sha2::{Digest, Sha256};
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest == expected {
        Ok(())
    } else {
        Err(format!(
            "{whose}: SHA-256 {digest}, not the pinned {expected}"
        ))
    }
}

impl Model {
    /// `dir`'s [`MODEL_FILE`] and [`TOKENIZER_FILE`], each refused unless
    /// it has its pinned SHA-256, and run from the bytes that were hashed.
    pub fn open(
        dir: &Path,
        model_sha256: &str,
        tokenizer_sha256: &str,
    ) -> std::result::Result<Self, String> {
        let read = |name: &str| {
            let path = dir.join(name);
            std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
        };
        let bytes = read(MODEL_FILE)?;
        has_sha256(&bytes, model_sha256, MODEL_FILE)?;
        let words = read(TOKENIZER_FILE)?;
        has_sha256(&words, tokenizer_sha256, TOKENIZER_FILE)?;
        let tokenizer = tokenizers::Tokenizer::from_bytes(&words)
            .map_err(|error| format!("{TOKENIZER_FILE}: {error}"))?;
        let said = |error: TractError| format!("{MODEL_FILE}: {error}");
        let mut model = tract_onnx::onnx()
            .with_ignore_output_shapes(true)
            .model_for_read(&mut &bytes[..])
            .map_err(said)?;
        let inputs: Vec<String> = model
            .input_outlets()
            .map_err(said)?
            .iter()
            .map(|outlet| model.node(outlet.node).name.clone())
            .collect();
        let shape: &[usize] = &[1, TOKENS];
        for input in 0..inputs.len() {
            model
                .set_input_fact(input, i64::fact(shape).into())
                .map_err(said)?;
        }
        let plan = model
            .into_optimized()
            .map_err(said)?
            .into_runnable()
            .map_err(said)?;
        let this = Self {
            plan,
            inputs,
            tokenizer,
        };
        // A model that gives no vector is refused at the start, not at the
        // first kept thing.
        this.embed("ready")?;
        Ok(this)
    }

    /// `text`'s vector, unit length.
    pub fn embed(&self, text: &str) -> std::result::Result<Vec<f32>, String> {
        let encoding = self
            .tokenizer
            .encode(text, true)
            .map_err(|error| format!("{TOKENIZER_FILE}: {error}"))?;
        let mut ids = [0i64; TOKENS];
        let mut mask = [0i64; TOKENS];
        for (at, (id, on)) in encoding
            .get_ids()
            .iter()
            .zip(encoding.get_attention_mask())
            .take(TOKENS)
            .enumerate()
        {
            ids[at] = i64::from(*id);
            mask[at] = i64::from(*on);
        }
        let types = [0i64; TOKENS];
        let said = |error: TractError| format!("{MODEL_FILE}: {error}");
        let shape: &[usize] = &[1, TOKENS];
        let inputs: TVec<TValue> = self
            .inputs
            .iter()
            .map(|name| {
                let values = match name.as_str() {
                    "attention_mask" => &mask,
                    "token_type_ids" => &types,
                    _ => &ids,
                };
                Tensor::from_shape(shape, &values[..]).map(TValue::from)
            })
            .collect::<TractResult<_>>()
            .map_err(said)?;
        let output = self.plan.run(inputs).map_err(said)?;
        let first = output
            .first()
            .ok_or_else(|| format!("{MODEL_FILE}: no output"))?;
        let view = first.to_plain_array_view::<f32>().map_err(said)?;
        let mut vector = match view.shape() {
            // Hidden states, [1, tokens, width]: the mean of the real tokens'.
            [1, tokens, width] if *tokens == TOKENS => {
                let mut sum = vec![0f32; *width];
                let mut count = 0f32;
                for (at, row) in view
                    .as_slice()
                    .unwrap_or_default()
                    .chunks_exact(*width)
                    .enumerate()
                {
                    if mask[at] == 1 {
                        sum.iter_mut().zip(row).for_each(|(s, x)| *s += x);
                        count += 1.0;
                    }
                }
                sum.iter_mut().for_each(|s| *s /= count.max(1.0));
                sum
            }
            // Already pooled, [1, width].
            [1, _] => view.iter().copied().collect(),
            _ => return Err(format!("{MODEL_FILE}: an output of an unknown shape")),
        };
        let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
        if !norm.is_finite() || norm == 0.0 {
            return Err(format!("{MODEL_FILE}: an empty vector"));
        }
        vector.iter_mut().for_each(|x| *x /= norm);
        Ok(vector)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Hang guards only: a working build passes these waits in ms.
    const HANG: Duration = Duration::from_secs(10);

    /// Waits until `done` holds, failing instead of hanging.
    fn wait_for(what: &str, done: impl Fn() -> bool) {
        let until = Instant::now() + HANG;
        while !done() {
            assert!(Instant::now() < until, "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A find's question goes ahead of the queued fill (#9388), by order
    /// alone: with fill line 1 held in the model and line 2 queued,
    /// `vector` raises `asking` before it waits for the model, and once
    /// line 1 ends the question runs before line 2 starts.
    #[test]
    fn a_question_starts_before_the_next_queued_line() {
        let started: Arc<Mutex<Vec<String>>> = Default::default();
        let log = started.clone();
        let (gate, held) = channel::<()>();
        let mut local = Local::new(
            "fake",
            Box::new(move |text: &str| {
                log.lock().unwrap().push(text.to_owned());
                if text != "question" {
                    // Fill lines wait for the gate; dropping it opens it.
                    let _ = held.recv();
                }
                Ok(vec![1.0])
            }),
        );
        assert!(local.enqueue(1, "line 1"));
        assert!(local.enqueue(2, "line 2"));
        let order = || started.lock().unwrap().clone();
        wait_for("line 1 started", || order() == ["line 1"]);
        let asking = local.asking.clone();
        // Not scoped: a broken build may never return from `vector`, and
        // the test must fail rather than wait for it.
        let (asked, answered) = channel();
        std::thread::spawn(move || {
            let _ = asked.send(local.vector("question").is_ok());
        });
        wait_for("the question raised asking", || {
            asking.load(Ordering::Acquire)
        });
        drop(gate);
        wait_for("all three started", || order().len() == 3);
        assert_eq!(order(), ["line 1", "question", "line 2"]);
        assert!(answered.recv_timeout(HANG).unwrap());
    }

    /// While `asking` is set the embedding thread starts no queued line,
    /// and it starts the line once the flag is cleared. This covers the
    /// embedding thread's wait. In the test above, the lock may go to the
    /// question even without the wait. A working build never starts the
    /// line in the 300 ms window, so load cannot fail this test. A build
    /// without the wait starts it within microseconds, and only a thread
    /// stalled for 300 ms could hide that.
    #[test]
    fn a_queued_line_waits_while_a_question_is_asking() {
        let (started, starts) = channel();
        let mut local = Local::new(
            "fake",
            Box::new(move |text: &str| {
                let _ = started.send(text.to_owned());
                Ok(vec![1.0])
            }),
        );
        local.asking.store(true, Ordering::Release);
        assert!(local.enqueue(1, "kept thing"));
        assert!(
            starts.recv_timeout(Duration::from_millis(300)).is_err(),
            "a line started while a question was asking"
        );
        local.asking.store(false, Ordering::Release);
        assert_eq!(starts.recv_timeout(HANG).unwrap(), "kept thing");
    }
}
