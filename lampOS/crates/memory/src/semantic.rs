//! Finding a known person's kept things by meaning (#9388, chunk 1), off
//! unless `LAMP_MEMORY_SEMANTIC=on`: "what am I allergic to?" finds
//! "allergic to peanuts" though they share few words.
//!
//! [`Semantic`] is the only thing the rest of memory calls. It takes ids,
//! words and a person, never vectors: a backend keeps its own. The backend
//! is chosen in one place, [`from_env`], by `LAMP_MEMORY_SEMANTIC_BACKEND`
//! (`local`, the default, or `cloud`): [`local::Local`] runs a model on the
//! lamp and keeps its vectors in the Days database; [`cloud::Cloud`] is the
//! place a relay-backed hosted memory goes, not connected yet.
//!
//! Days calls it at three points: each kept thing of a known person is
//! indexed as it is written ([`Days::add`](crate::days::Days)); every kept
//! thing removed, by any path, is told to [`Semantic::forget`] before the
//! request's answer ([`Days::semantic_forgotten`]); `{"op":"semantic"}`
//! asks [`Semantic::find`] ([`Days::semantic_find`]). Off, none of it runs,
//! nothing is written and `semantic` is an unknown op, as before.
pub mod cloud;
pub mod local;

use crate::{
    days::{Days, Error, Result},
    store::Person,
};
use rusqlite::Connection;
use std::path::Path;

/// `on` turns it on; unset, empty or `off` leaves it off.
pub const SWITCH: &str = "LAMP_MEMORY_SEMANTIC";
/// `local` (the default) or `cloud`; the app sets it later.
pub const BACKEND: &str = "LAMP_MEMORY_SEMANTIC_BACKEND";
/// `on` also finds a known person's exchanges by meaning: what they said
/// (`heard`, never the lamp's reply), local backend only. Needs [`SWITCH`].
pub const EXCHANGES: &str = "LAMP_MEMORY_SEMANTIC_EXCHANGES";
/// `on` keeps recent questions' vectors ([`local::EMBED_CACHE_ENTRIES`] for
/// [`local::EMBED_CACHE_TTL`]): the same words asked again, as a turn's hits
/// search and its recall may, are not embedded again. Local backend only.
pub const EMBED_CACHE: &str = "LAMP_MEMORY_EMBED_CACHE";
/// The local model's directory: [`local::MODEL_FILE`] and
/// [`local::TOKENIZER_FILE`].
pub const MODEL: &str = "LAMP_MEMORY_SEMANTIC_MODEL";
/// Their pinned SHA-256s, lower-case hex.
pub const MODEL_SHA256: &str = "LAMP_MEMORY_SEMANTIC_MODEL_SHA256";
pub const TOKENIZER_SHA256: &str = "LAMP_MEMORY_SEMANTIC_TOKENIZER_SHA256";

/// The most a `semantic` request answers.
pub const MOST_FOUND: usize = 20;

/// A meaning search's backend. A person is always a known person's own
/// scope: never the room's, a guest's or a rules scope.
pub trait Semantic: Send {
    /// `local` or `cloud`, for the start line.
    fn name(&self) -> &'static str;
    /// Made ready on the Days database once, as the switch is read.
    fn open(&mut self, _db: &Connection) -> Result<()> {
        Ok(())
    }
    /// `person`'s kept thing `id`, with its words, findable from now on.
    /// Called inside the transaction that writes it.
    fn index(&mut self, db: &Connection, person: &Person, id: u64, text: &str) -> Result<()>;
    /// `person`'s kept things `ids` are gone from Days: let them go too.
    fn forget(&mut self, db: &Connection, person: &Person, ids: &[u64]) -> Result<()>;
    /// At most `k` of `person`'s kept things by meaning, closest first,
    /// each with its score; with `exchanges`, their exchanges too when the
    /// backend indexes them ([`EXCHANGES`]).
    fn find(
        &mut self,
        db: &Connection,
        person: &Person,
        query: &str,
        k: usize,
        exchanges: bool,
    ) -> Result<Vec<(u64, f32)>>;
    /// [`Self::find`], its question waited on at most `within` (a turn's
    /// hits, `LAMP_MEMORY_HITS_MEANING`): none when it is not ready by
    /// then. A backend that can't cut answers whole.
    fn find_within(
        &mut self,
        db: &Connection,
        person: &Person,
        query: &str,
        k: usize,
        exchanges: bool,
        _within: std::time::Duration,
    ) -> Result<Option<Vec<(u64, f32)>>> {
        self.find(db, person, query, k, exchanges).map(Some)
    }
}

/// The backend the environment asks for, or none while the switch is off.
/// One that can't start is an error to say; memory serves on without it.
pub fn from_env(
    get: impl Fn(&str) -> Option<String>,
) -> std::result::Result<Option<Box<dyn Semantic>>, String> {
    match get(SWITCH).as_deref() {
        None | Some("" | "off") => return Ok(None),
        Some("on") => {}
        Some(_) => return Err(format!("{SWITCH} is not on or off")),
    }
    match get(BACKEND).as_deref() {
        None | Some("" | "local") => {
            let exchanges = match get(EXCHANGES).as_deref() {
                None | Some("" | "off") => false,
                Some("on") => true,
                Some(_) => return Err(format!("{EXCHANGES} is not on or off")),
            };
            let cache = match get(EMBED_CACHE).as_deref() {
                None | Some("" | "off") => None,
                Some("on") => Some(local::EMBED_CACHE_TTL),
                Some(_) => return Err(format!("{EMBED_CACHE} is not on or off")),
            };
            let (Some(dir), Some(model), Some(tokenizer)) =
                (get(MODEL), get(MODEL_SHA256), get(TOKENIZER_SHA256))
            else {
                return Err(format!(
                    "the local backend needs {MODEL}, {MODEL_SHA256} and {TOKENIZER_SHA256}"
                ));
            };
            Ok(Some(Box::new(
                local::Local::open(Path::new(&dir), &model, &tokenizer)?
                    .with_exchanges(exchanges)
                    .with_embed_cache(cache),
            )))
        }
        Some("cloud") => Ok(Some(Box::new(cloud::Cloud))),
        Some(_) => Err(format!("{BACKEND} is not local or cloud")),
    }
}

/// Each kept thing removed while the switch is on, by any path, in the
/// transaction that removes it; told to the backend after the request.
const GONE: &str = "CREATE TEMP TABLE IF NOT EXISTS semantic_gone(person TEXT NOT NULL, id INTEGER NOT NULL);
CREATE TEMP TRIGGER IF NOT EXISTS semantic_gone_kept AFTER DELETE ON main.entries WHEN old.kind='kept'
BEGIN INSERT INTO semantic_gone(person,id) VALUES(old.person,old.id); END;";

fn known(person: &Person) -> bool {
    lamp_msgs::known::is_person_id(person.as_str())
}

/// [`Days::add`](crate::days::Days)'s call: a known person's kept thing (or,
/// with [`EXCHANGES`], an exchange's `heard`) is indexed in its own write. A failure never costs the keep: a local
/// vector missing is made at the next find.
pub(crate) fn index(
    backend: &mut Option<Box<dyn Semantic>>,
    db: &Connection,
    person: &Person,
    id: u64,
    text: &str,
) {
    if let Some(backend) = backend
        && !text.is_empty()
        && known(person)
    {
        let _ = backend.index(db, person, id, text);
    }
}

impl Days {
    /// Switches meaning search on with `backend` ([`from_env`]).
    pub fn enable_semantic(&mut self, mut backend: Box<dyn Semantic>) -> Result<()> {
        backend.open(&self.db)?;
        self.db.execute_batch(GONE)?;
        self.semantic = Some(backend);
        Ok(())
    }

    pub fn semantic_on(&self) -> bool {
        self.semantic.is_some()
    }

    /// `person`'s own active kept things closest in meaning to `query`, at
    /// most `limit`: what `{"op":"semantic"}` answers, whose reader (the
    /// voice's recall, #9388 chunk 2) tells kept things only, so an exchange
    /// found by [`EXCHANGES`] never takes a kept thing's place. Whatever a
    /// backend gives, only ids that are still this person's own active kept
    /// things are answered.
    pub fn semantic_find(
        &mut self,
        person: &Person,
        query: &str,
        limit: usize,
    ) -> Result<Vec<(u64, f32)>> {
        self.semantic_find_in(person, query, limit, false)
    }

    /// [`Self::semantic_find`], with `exchanges` their own active exchanges
    /// too (with [`EXCHANGES`]): a fused search's meaning list, which ranks
    /// lines of every kind.
    pub(crate) fn semantic_find_in(
        &mut self,
        person: &Person,
        query: &str,
        limit: usize,
        exchanges: bool,
    ) -> Result<Vec<(u64, f32)>> {
        Ok(self
            .semantic_find_within(person, query, limit, exchanges, None)?
            .unwrap_or_default())
    }

    /// [`Self::semantic_find_in`]; with `within`, none when the backend's
    /// question is not ready by then ([`Semantic::find_within`]).
    pub fn semantic_find_within(
        &mut self,
        person: &Person,
        query: &str,
        limit: usize,
        exchanges: bool,
        within: Option<std::time::Duration>,
    ) -> Result<Option<Vec<(u64, f32)>>> {
        if !known(person) {
            return Err(Error::new(
                "bad_person",
                "only a known person's own kept things are found by meaning",
            ));
        }
        if query.trim().is_empty() {
            return Err(Error::new("bad_request", "a semantic search needs a query"));
        }
        let limit = limit.min(MOST_FOUND);
        let Some(backend) = self.semantic.as_mut() else {
            return Err(Error::new("unknown_op", "the memory operation is unknown"));
        };
        let found = match within {
            None => backend.find(&self.db, person, query, limit, exchanges)?,
            Some(within) => {
                match backend.find_within(&self.db, person, query, limit, exchanges, within)? {
                    Some(found) => found,
                    None => return Ok(None),
                }
            }
        };
        let mut own = self.db.prepare(
            "SELECT EXISTS(SELECT 1 FROM entries WHERE person=?1 AND id=?2 AND (kind='kept' OR (?3 AND kind='exchange')) AND active=1)",
        )?;
        let mut answer = Vec::new();
        for (id, score) in found {
            if answer.len() < limit
                && own.query_row(rusqlite::params![person.as_str(), id, exchanges], |r| {
                    r.get::<_, bool>(0)
                })?
            {
                answer.push((id, score));
            }
        }
        Ok(Some(answer))
    }

    /// Tells the backend the known people's kept things removed since the
    /// last time, after each request. One it can't take is told again
    /// after the next.
    pub fn semantic_forgotten(&mut self) {
        let Some(backend) = self.semantic.as_mut() else {
            return;
        };
        let Ok(gone) = self
            .db
            .prepare("SELECT DISTINCT person,id FROM semantic_gone ORDER BY person,id")
            .and_then(|mut rows| {
                rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
        else {
            return;
        };
        let mut people: std::collections::BTreeMap<String, Vec<u64>> = Default::default();
        for (person, id) in gone {
            people.entry(person).or_default().push(id);
        }
        for (person, ids) in people {
            let told = match Person::new(&person) {
                Some(person) if known(&person) => backend.forget(&self.db, &person, &ids).is_ok(),
                // The room's, a guest's or a rules scope: never indexed.
                _ => true,
            };
            if told {
                let _ = self
                    .db
                    .execute("DELETE FROM semantic_gone WHERE person=?1", [&person]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        local::{Embed, Local},
        *,
    };
    use crate::store::{Kind, LocalTime, Options};
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    const NOW: u64 = 1_791_892_800_000;
    const WIDTH: usize = 64;

    /// A deterministic stand-in for the model: a bag of words, each word
    /// first read as its meaning by a small table, so a question in other
    /// words lands on the same dimensions. No model file is needed.
    fn fake(text: &str) -> std::result::Result<Vec<f32>, String> {
        let mut vector = vec![0f32; WIDTH];
        for word in text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            let meaning = match word {
                "dessert" | "pudding" | "crumble" | "cake" | "sweet" => "sweet",
                "allergic" | "allergy" | "allergies" | "peanuts" | "nuts" => "allergy",
                "job" | "work" | "architect" | "engineer" => "work",
                "breakfast" | "porridge" | "eat" => "breakfast",
                "dish" | "meal" | "dinner" | "cooking" | "crab" | "salad" => "food",
                "what" | "which" | "do" | "i" | "my" | "am" | "is" | "to" | "a" | "the"
                | "like" | "love" => continue,
                other => other,
            };
            let at = meaning
                .bytes()
                .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize))
                % WIDTH;
            vector[at] += 1.0;
        }
        Ok(vector)
    }

    fn open(name: &str) -> (Days, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("lamp-semantic-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        (Days::open(options, NOW).unwrap(), dir)
    }

    fn on(store: &mut Days) {
        store
            .enable_semantic(Box::new(Local::new("fake", Box::new(fake))))
            .unwrap();
    }

    fn vectors(store: &Days) -> u64 {
        store
            .db
            .query_row("SELECT count(*) FROM semantic_vectors", [], |r| r.get(0))
            .unwrap()
    }

    /// Known people's active kept things with no vector yet.
    fn missing(store: &Days) -> Vec<String> {
        store
            .db
            .prepare("SELECT DISTINCT e.person FROM entries e WHERE e.kind='kept' AND e.active=1 AND e.person LIKE 'p-%' AND NOT EXISTS (SELECT 1 FROM semantic_vectors v WHERE v.rid=e.rid)")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Finds until the embedding thread has made every known person's
    /// vectors: a find never makes one itself.
    fn ready(store: &mut Days) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let people = missing(store);
            if people.is_empty() {
                return;
            }
            assert!(std::time::Instant::now() < until, "never made: {people:?}");
            for person in people {
                store
                    .semantic_find(&Person::new(&person).unwrap(), "anything", 1)
                    .unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn olivia() -> Person {
        Person::new("p-b2471d941bf88836").unwrap()
    }

    fn minh() -> Person {
        Person::new("p-0123456789abcdef").unwrap()
    }

    fn ids(found: Vec<(u64, f32)>) -> Vec<u64> {
        found.into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn a_question_in_other_words_finds_the_person_s_own_kept_thing() {
        let (mut store, dir) = open("meaning");
        on(&mut store);
        let crumble = store
            .remember(&olivia(), NOW, "I love apple crumble")
            .unwrap();
        store.remember(&olivia(), NOW, "My car is blue").unwrap();
        let peanuts = store
            .remember(&olivia(), NOW, "Allergic to peanuts")
            .unwrap();
        ready(&mut store);
        assert_eq!(
            ids(store
                .semantic_find(&olivia(), "which dessert do I like?", 1)
                .unwrap()),
            [crumble]
        );
        assert_eq!(vectors(&store), 3, "each made once");
        assert_eq!(
            ids(store
                .semantic_find(&olivia(), "what am I allergic to?", 1)
                .unwrap()),
            [peanuts]
        );
        // The words share none: whole-word search finds nothing.
        let ask = crate::store::Ask {
            query: Some("dessert"),
            day: None,
            limit: 6,
            max_bytes: 2400,
        };
        assert!(store.recall(&olivia(), &ask).unwrap().is_empty());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_person_s_own_scope_is_searched() {
        let (mut store, dir) = open("scope");
        on(&mut store);
        let room = Person::everyone();
        store
            .remember(&minh(), NOW, "pudding is my favourite")
            .unwrap();
        store.remember(&room, NOW, "the dessert is cake").unwrap();
        ready(&mut store);
        assert_eq!(vectors(&store), 1, "the room's is never indexed");
        let mine = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        let found = ids(store.semantic_find(&olivia(), "dessert", 5).unwrap());
        assert_eq!(found, [mine], "Minh's and the room's are never found");
        for scope in [
            room,
            Person::new("r-b2471d941bf88836").unwrap(),
            Person::new("guest").unwrap(),
        ] {
            let refused = store.semantic_find(&scope, "dessert", 5).unwrap_err();
            assert_eq!(refused.code, "bad_person", "{}", scope.as_str());
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_replaced_kept_thing_is_found_by_its_new_version_only() {
        let (mut store, dir) = open("replaced");
        on(&mut store);
        let old = store
            .remember(&olivia(), NOW, "I work as an engineer")
            .unwrap();
        let new = store
            .remember_replacing(&olivia(), NOW, "I work as an architect", &[], old, &[old])
            .unwrap();
        ready(&mut store);
        assert_eq!(
            ids(store.semantic_find(&olivia(), "my job", 5).unwrap()),
            [new]
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// `LAMP_MEMORY_SEMANTIC_EXCHANGES`: what a person said is found by
    /// meaning, their own only, and a find never writes; off, exchanges
    /// are never indexed.
    #[test]
    fn an_exchange_is_found_by_meaning_only_with_the_switch() {
        let breakfast = "what do I eat for breakfast";
        for exchanges in [true, false] {
            let (mut store, dir) = open(&format!("exchanges-{exchanges}"));
            store
                .enable_semantic(Box::new(
                    Local::new("fake", Box::new(fake)).with_exchanges(exchanges),
                ))
                .unwrap();
            let said = store
                .append(
                    &olivia(),
                    NOW,
                    "I have porridge every morning at seven",
                    "Okay.",
                    &[],
                )
                .unwrap();
            // Another person's, the room's, and one with none of the person's words.
            let minh_said = store
                .append(&minh(), NOW, "porridge for breakfast", "Okay.", &[])
                .unwrap();
            store
                .append(
                    &Person::everyone(),
                    NOW,
                    "porridge for breakfast",
                    "Okay.",
                    &[],
                )
                .unwrap();
            let lamp_only = store
                .append(&olivia(), NOW, "", "Breakfast is porridge.", &[])
                .unwrap();
            let car = store.remember(&olivia(), NOW, "My car is blue").unwrap();
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            let found = loop {
                let found = ids(store
                    .semantic_find_in(&olivia(), breakfast, 5, true)
                    .unwrap());
                if found.len() == if exchanges { 2 } else { 1 } {
                    break found;
                }
                assert!(std::time::Instant::now() < until, "never made: {found:?}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            if exchanges {
                assert_eq!(found, [said, car], "never the lamp's own words");
                assert!(!found.contains(&lamp_only));
                let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while ids(store.semantic_find_in(&minh(), breakfast, 5, true).unwrap())
                    != [minh_said]
                {
                    assert!(std::time::Instant::now() < until, "Minh's never made");
                }
                let written = vectors(&store);
                store
                    .semantic_find_in(&olivia(), breakfast, 5, true)
                    .unwrap();
                assert_eq!(vectors(&store), written, "a find never writes");
                store.remember(&olivia(), NOW, "My bike is red").unwrap();
                assert!(vectors(&store) >= 3, "the next write writes what was held");
            } else {
                assert_eq!(found, [car], "only kept things, as before");
                assert_eq!(vectors(&store), 1);
            }
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// `{"op":"semantic"}` (`semantic_find`), what the voice's recall asks
    /// without `LAMP_MEMORY_RECALL_FUSED` and reads for kept things only,
    /// answers kept things only with `LAMP_MEMORY_SEMANTIC_EXCHANGES` on:
    /// closer exchanges never push a kept thing out of its places.
    #[test]
    fn exchanges_never_crowd_kept_things_out_of_the_semantic_op() {
        let (mut store, dir) = open("exchanges-crowd");
        store
            .enable_semantic(Box::new(
                Local::new("fake", Box::new(fake)).with_exchanges(true),
            ))
            .unwrap();
        let mut said = vec![];
        for n in 0..6 {
            let heard = format!("porridge for breakfast, I eat porridge {n}");
            said.push(store.append(&olivia(), NOW, &heard, "Okay.", &[]).unwrap());
        }
        let kept = store
            .remember(&olivia(), NOW, "Breakfast is toast")
            .unwrap();
        let question = "what do I eat for breakfast";
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        // The fused search's list holds the exchanges, closer than the kept thing.
        let fused = loop {
            let found = ids(store
                .semantic_find_in(&olivia(), question, 3, true)
                .unwrap());
            if found.len() == 3 && found.iter().all(|id| said.contains(id)) {
                break found;
            }
            assert!(std::time::Instant::now() < until, "never made: {found:?}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(!fused.contains(&kept));
        // The op the voice's recall asks: the kept thing, never an exchange.
        loop {
            let found = ids(store.semantic_find(&olivia(), question, 3).unwrap());
            assert!(found.iter().all(|id| !said.contains(id)), "{found:?}");
            if found == [kept] {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "kept never made: {found:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A backend that records what it is told to forget, the seam a cloud
    /// backend takes.
    type Gone = Arc<Mutex<Vec<(String, Vec<u64>)>>>;
    struct Told(Gone);

    impl Semantic for Told {
        fn name(&self) -> &'static str {
            "told"
        }
        fn index(&mut self, _: &Connection, _: &Person, _: u64, _: &str) -> Result<()> {
            Ok(())
        }
        fn forget(&mut self, _: &Connection, person: &Person, ids: &[u64]) -> Result<()> {
            self.0
                .lock()
                .unwrap()
                .push((person.as_str().into(), ids.to_vec()));
            Ok(())
        }
        fn find(
            &mut self,
            _: &Connection,
            _: &Person,
            _: &str,
            _: usize,
            _: bool,
        ) -> Result<Vec<(u64, f32)>> {
            Ok(vec![])
        }
    }

    /// Every path that removes kept things removes their vectors in its own
    /// transaction (the cascade), and tells the backend after it.
    #[test]
    fn every_forget_removes_the_vectors_and_is_told() {
        type Forget = fn(&mut Days, &[u64]);
        let paths: [(&str, Forget); 6] = [
            ("forget one item", |s, ids| {
                s.forget(&olivia(), ids[0]).unwrap();
            }),
            ("forget the last kept", |s, _| {
                s.forget_last(&olivia(), Some(Kind::Kept)).unwrap();
            }),
            ("forget everything of a person", |s, _| {
                s.forget_all(Some(&olivia())).unwrap();
            }),
            ("forget everything", |s, _| {
                s.forget_all(None).unwrap();
            }),
            ("the app's removal of a person", |s, _| {
                s.forget_person(&olivia()).unwrap();
            }),
            ("any other delete of an entry", |s, _| {
                s.db.execute("DELETE FROM entries WHERE kind='kept'", [])
                    .unwrap();
            }),
        ];
        for (name, forget) in paths {
            let (mut store, dir) = open("forget");
            on(&mut store);
            let a = store
                .remember(&olivia(), NOW, "allergic to peanuts")
                .unwrap();
            let b = store
                .remember(&olivia(), NOW + 1, "I love apple crumble")
                .unwrap();
            ready(&mut store);
            assert_eq!(vectors(&store), 2, "{name}");
            forget(&mut store, &[a, b]);
            let left: u64 = store
                .db
                .query_row("SELECT count(*) FROM entries WHERE kind='kept'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(
                vectors(&store),
                left,
                "{name}: no vector outlives its kept thing"
            );
            assert!(left < 2, "{name}: something was forgotten");
            store.semantic_forgotten();
            // Told: the same path with a backend that keeps its own.
            let told = Arc::new(Mutex::new(Vec::new()));
            store.enable_semantic(Box::new(Told(told.clone()))).unwrap();
            let c = store
                .remember(&olivia(), NOW + 2, "my car is blue")
                .unwrap();
            forget(&mut store, &[c]);
            store.semantic_forgotten();
            let told = told.lock().unwrap().clone();
            assert!(
                told.iter()
                    .any(|(person, ids)| person == olivia().as_str() && !ids.is_empty()),
                "{name}: {told:?}"
            );
            store.semantic_forgotten();
            let again: u64 = store
                .db
                .query_row("SELECT count(*) FROM semantic_gone", [], |r| r.get(0))
                .unwrap();
            assert_eq!(again, 0, "{name}: told once");
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// A keep is never held by the model (#9388, the lead's call of 7 Dec):
    /// with the embedding thread stuck and its queue full, a keep still
    /// returns at once, the dropped ones are counted, and the next find
    /// makes them. A vector made for a row forgotten meanwhile is never
    /// written.
    #[test]
    fn a_full_index_queue_drops_and_never_blocks_the_keep() {
        let (gate, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let stuck = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let stuck_for_embed = stuck.clone();
        let embed = Box::new(move |text: &str| {
            if stuck_for_embed.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = held.lock().unwrap().recv();
            }
            fake(text)
        });
        let mut local = Local::with_queue("fake", embed, 2);
        let (mut store, dir) = open("queue");
        local.open(&store.db).unwrap();
        let person = olivia();
        let mut kept = vec![];
        // The keeps' own writes (a sync each) are not counted: only what
        // `index` adds to them.
        let mut indexing = std::time::Duration::ZERO;
        for n in 0..10u64 {
            let text = format!("kept thing {n}");
            let id = store.remember(&person, NOW + n, &text).unwrap();
            let started = std::time::Instant::now();
            local.index(&store.db, &person, id, &text).unwrap();
            indexing += started.elapsed();
            kept.push(id);
        }
        // `index` only tries the queue. A blocking send on the full queue
        // would hang this test until the gate opens below, which is never.
        // A send with a timeout of about 0.7 s or more per send (7 drops)
        // would trip this 5 s bound; build load would have to add 5 s to
        // ten calls that take about 1.5 ms (8075ed0d05, logged).
        eprintln!("ten index calls took {indexing:?}");
        assert!(indexing < std::time::Duration::from_secs(5), "{indexing:?}");
        // Two queued and at most one taken by the stuck thread.
        assert!(local.dropped() >= 7, "{}", local.dropped());
        assert_eq!(vectors(&store), 0, "nothing embedded on the keep");
        // One forgotten while queued: its late vector is never written.
        store.forget(&person, kept[0]).unwrap();
        stuck.store(false, std::sync::atomic::Ordering::SeqCst);
        drop(gate);
        // The dropped are queued again by later finds, and made off them.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while local
            .find(&store.db, &person, "kept thing", 20, false)
            .unwrap()
            .len()
            < 9
        {
            assert!(std::time::Instant::now() < until, "{}", vectors(&store));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        local.settle(&store.db).unwrap();
        assert_eq!(vectors(&store), 9, "no vector for the forgotten row");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A backlog is never embedded by a find (#9388): with BACKLOG kept
    /// before the switch was on, every find embeds its question alone on
    /// the caller's thread and answers from the vectors there are; the
    /// embedding thread fills the rest, each line once, and a later find
    /// answers all. Checked by which thread embedded what and by counts
    /// (a 400 ms bound per find failed under build load). The one clock is
    /// a hang guard. That the question goes ahead of the fill is tested in
    /// local.rs, by order alone.
    #[test]
    fn a_find_never_embeds_the_backlog_and_answers_once_it_is_filled() {
        // More than twice FILL_PER_FIND, so later finds ask while the fill
        // is still running.
        const BACKLOG: u64 = 40;
        let (mut store, dir) = open("backlog");
        for n in 0..BACKLOG {
            store
                .remember(&olivia(), NOW + n, &format!("kept thing {n}"))
                .unwrap();
        }
        type Calls = Arc<Mutex<Vec<(std::thread::ThreadId, String)>>>;
        let calls: Calls = Default::default();
        let told = calls.clone();
        // A slow model, so the fill is still running while later finds ask.
        let slow = Box::new(move |text: &str| {
            told.lock()
                .unwrap()
                .push((std::thread::current().id(), text.to_owned()));
            std::thread::sleep(std::time::Duration::from_millis(50));
            fake(text)
        });
        store
            .enable_semantic(Box::new(Local::new("fake", slow)))
            .unwrap();
        let caller = std::thread::current().id();
        // What one find embedded on the caller's thread: its question only,
        // and how many fill lines started between the find's start and it,
        // logged for every find. The question goes first (`asking`,
        // local.rs). This test used to bound that count at 4. CI tripped it
        // at 7 on two loaded ARM64 runners (#9674: runs 48601980724 and
        // 48605392856, 11 Dec), with the settle before `asking` stalled,
        // so it is dropped, as this note said it should be. The two local.rs
        // tests (`a_question_starts_before_the_next_queued_line`,
        // `a_queued_line_waits_while_a_question_is_asking`) catch the same
        // faults by order, without a clock.
        let find = |store: &mut Days| {
            let before = calls.lock().unwrap().len();
            let found = store
                .semantic_find(&olivia(), "kept thing", MOST_FOUND)
                .unwrap();
            let calls = calls.lock().unwrap();
            let inline: Vec<String> = calls[before..]
                .iter()
                .filter(|(thread, _)| *thread == caller)
                .map(|(_, text)| text.clone())
                .collect();
            assert_eq!(inline, ["kept thing"], "only the question, inline");
            let ahead = calls[before..]
                .iter()
                .take_while(|(thread, _)| *thread != caller)
                .count();
            eprintln!("{ahead} fill lines started before the question");
            found
        };
        let filling = std::time::Instant::now();
        let first = find(&mut store);
        // Nothing the embedding thread made is written before the next
        // find's settle: the first answers from no vectors at all.
        assert!(first.is_empty(), "{first:?}");
        assert_eq!(vectors(&store), 0, "nothing made inline");
        // A hang guard only: each line waits for a find's question, so the
        // fill moves about one line per find cycle, about 4 s here, logged
        // below.
        let until = filling + std::time::Duration::from_secs(60);
        loop {
            let found = find(&mut store);
            // A find settles before it searches: it answers from exactly
            // the vectors written by then.
            let made = vectors(&store);
            assert_eq!(found.len() as u64, made.min(MOST_FOUND as u64), "{made}");
            if made == BACKLOG {
                break;
            }
            assert!(std::time::Instant::now() < until, "{made}");
            // A pause between finds so the loop does not spin; its length
            // changes nothing checked.
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        eprintln!("the fill took {:?}", filling.elapsed());
        // Each backlog line embedded once, all off the caller's thread.
        let mut lines: Vec<String> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(thread, _)| *thread != caller)
            .map(|(_, text)| text.clone())
            .collect();
        lines.sort();
        let mut kept: Vec<String> = (0..BACKLOG).map(|n| format!("kept thing {n}")).collect();
        kept.sort();
        assert_eq!(lines, kept);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The embedding closure the cache tests count: [`fake`], and how often
    /// it was called for any text, so a question embedded again under a
    /// wrong cache key is counted too.
    fn counting() -> (Embed, Arc<Mutex<usize>>) {
        let asked = Arc::new(Mutex::new(0));
        let count = asked.clone();
        let embed: Embed = Box::new(move |text: &str| {
            *count.lock().unwrap() += 1;
            fake(text)
        });
        (embed, asked)
    }

    /// `LAMP_MEMORY_EMBED_CACHE`: the same question again within the time,
    /// in other case or spacing, is not embedded again and finds the same;
    /// off, it is embedded every time.
    #[test]
    fn a_repeated_question_is_embedded_once_with_the_cache() {
        const QUESTION: &str = "which dessert do I like?";
        for cached in [true, false] {
            let (mut store, dir) = open(&format!("cache-{cached}"));
            let (embed, asked) = counting();
            let ttl = cached.then_some(local::EMBED_CACHE_TTL);
            store
                .enable_semantic(Box::new(Local::new("fake", embed).with_embed_cache(ttl)))
                .unwrap();
            let crumble = store
                .remember(&olivia(), NOW, "I love apple crumble")
                .unwrap();
            ready(&mut store);
            *asked.lock().unwrap() = 0;
            let first = store.semantic_find(&olivia(), QUESTION, 1).unwrap();
            let again = store
                .semantic_find(&olivia(), "  WHICH dessert   do I like?", 1)
                .unwrap();
            assert_eq!(ids(first.clone()), [crumble]);
            assert_eq!(first, again);
            // Another person's find by the same words: the vector is the
            // question's, the lines are still only Minh's.
            assert!(
                store
                    .semantic_find(&minh(), QUESTION, 1)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(*asked.lock().unwrap(), if cached { 1 } else { 3 });
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// The cache key is the words lower-cased with their spacing collapsed:
    /// other case, leading, trailing and inner spaces, tabs and newlines hit
    /// (one embed); other words, or the same words in another order, miss.
    #[test]
    fn the_cache_key_ignores_case_and_spacing_only() {
        let (mut store, dir) = open("cache-key");
        let (embed, asked) = counting();
        store
            .enable_semantic(Box::new(
                Local::new("fake", embed).with_embed_cache(Some(local::EMBED_CACHE_TTL)),
            ))
            .unwrap();
        let mut find = |question: &str| {
            store.semantic_find(&olivia(), question, 1).unwrap();
            *asked.lock().unwrap()
        };
        assert_eq!(find("which dessert do I like?"), 1);
        for same in [
            "Which Dessert Do I Like?",
            "WHICH DESSERT DO I LIKE?",
            "  which dessert do I like?  ",
            "which   dessert do  I like?",
            "\twhich dessert\ndo I like?",
        ] {
            assert_eq!(find(same), 1, "{same:?} was embedded again");
        }
        assert_eq!(find("which pudding do I like?"), 2, "another question");
        assert_eq!(find("which dessert do I like"), 3, "no question mark");
        assert_eq!(find("dessert which do I like?"), 4, "another order");
        assert_eq!(find("WHICH PUDDING do i like?"), 4, "the second one again");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Past its time a question is embedded again; the product's time is
    /// 120 s, as the docs say.
    #[test]
    fn an_expired_question_is_embedded_again() {
        assert_eq!(local::EMBED_CACHE_TTL, std::time::Duration::from_secs(120));
        const QUESTION: &str = "what am I allergic to?";
        let (mut store, dir) = open("cache-expired");
        let (embed, asked) = counting();
        store
            .enable_semantic(Box::new(
                Local::new("fake", embed).with_embed_cache(Some(std::time::Duration::ZERO)),
            ))
            .unwrap();
        store.semantic_find(&olivia(), QUESTION, 1).unwrap();
        store.semantic_find(&olivia(), QUESTION, 1).unwrap();
        assert_eq!(*asked.lock().unwrap(), 2);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A forget with the cache on: the forgotten line's vector goes, every
    /// other kept line's stays, and a cached question never finds the
    /// forgotten line (the cache holds questions, never lines).
    #[test]
    fn a_forget_with_the_cache_keeps_the_other_lines_vectors() {
        const QUESTION: &str = "what am I allergic to?";
        let (mut store, dir) = open("cache-forget");
        let (embed, asked) = counting();
        store
            .enable_semantic(Box::new(
                Local::new("fake", embed).with_embed_cache(Some(local::EMBED_CACHE_TTL)),
            ))
            .unwrap();
        let peanuts = store
            .remember(&olivia(), NOW, "Allergic to peanuts")
            .unwrap();
        let nuts = store
            .remember(&olivia(), NOW + 1, "allergic to nuts in cake too")
            .unwrap();
        store
            .remember(&olivia(), NOW + 2, "My car is blue")
            .unwrap();
        ready(&mut store);
        *asked.lock().unwrap() = 0;
        let before = ids(store.semantic_find(&olivia(), QUESTION, 5).unwrap());
        assert!(
            before.contains(&peanuts) && before.contains(&nuts),
            "{before:?}"
        );
        store.forget(&olivia(), peanuts).unwrap();
        store.semantic_forgotten();
        assert_eq!(vectors(&store), 2, "only the forgotten line's vector went");
        let after = ids(store.semantic_find(&olivia(), QUESTION, 5).unwrap());
        assert!(!after.contains(&peanuts), "{after:?}");
        assert!(after.contains(&nuts), "{after:?}");
        assert_eq!(*asked.lock().unwrap(), 1, "the question's vector was kept");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Off: no table, no temporary table, no vector; `semantic` is the
    /// unknown op it always was, byte for byte.
    #[test]
    fn off_writes_nothing_and_the_op_is_unknown() {
        let (mut store, dir) = open("off");
        store
            .remember(&olivia(), NOW, "allergic to peanuts")
            .unwrap();
        store.forget_all(Some(&olivia())).unwrap();
        let tables: u64 = store
            .db
            .query_row(
                "SELECT (SELECT count(*) FROM sqlite_master WHERE name LIKE 'semantic%')+(SELECT count(*) FROM sqlite_temp_master WHERE name LIKE 'semantic%')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let line = |store: &mut Days, op: &str| {
            let request = format!(
                r#"{{"op":"{op}","person":"p-b2471d941bf88836","query":"dessert","limit":3}}"#
            );
            crate::days_protocol::answer(store, request.as_bytes(), NOW).line
        };
        let semantic = line(&mut store, "semantic");
        assert_eq!(semantic, line(&mut store, "no_such_op"));
        on(&mut store);
        let crumble = store.remember(&olivia(), NOW, "apple crumble").unwrap();
        ready(&mut store);
        let answer: serde_json::Value =
            serde_json::from_str(&line(&mut store, "semantic")).unwrap();
        assert_eq!(answer["ok"], true, "{answer}");
        assert_eq!(answer["found"][0]["id"], crumble, "{answer}");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_backend_is_chosen_in_one_place() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert!(from_env(env(&[])).unwrap().is_none());
        assert!(
            from_env(env(&[(SWITCH, "off"), (BACKEND, "cloud")]))
                .unwrap()
                .is_none()
        );
        assert!(from_env(env(&[(SWITCH, "yes")])).is_err());
        assert!(
            from_env(env(&[(SWITCH, "on")])).is_err(),
            "local needs its model"
        );
        assert!(from_env(env(&[(SWITCH, "on"), (BACKEND, "mem0")])).is_err());
        assert!(from_env(env(&[(SWITCH, "on"), (EMBED_CACHE, "yes")])).is_err());
        let cloud = from_env(env(&[(SWITCH, "on"), (BACKEND, "cloud")]))
            .unwrap()
            .unwrap();
        assert_eq!(cloud.name(), "cloud");
        let wrong = from_env(env(&[
            (SWITCH, "on"),
            (MODEL, "/nonexistent"),
            (MODEL_SHA256, "00"),
            (TOKENIZER_SHA256, "00"),
        ]));
        assert!(wrong.is_err());
        // Cloud is not connected: a find says so, a keep still keeps.
        let (mut store, dir) = open("cloud");
        store.enable_semantic(cloud).unwrap();
        store
            .remember(&olivia(), NOW, "allergic to peanuts")
            .unwrap();
        assert_eq!(
            store
                .semantic_find(&olivia(), "allergy", 3)
                .unwrap_err()
                .code,
            "unavailable"
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// With a real model at `LAMP_MEMORY_SEMANTIC_TEST_MODEL` (a directory
    /// of `model.onnx` and `tokenizer.json`, with their SHA-256s in
    /// `LAMP_MEMORY_SEMANTIC_TEST_MODEL_SHA256` and
    /// `LAMP_MEMORY_SEMANTIC_TEST_TOKENIZER_SHA256`); skipped without one.
    #[test]
    fn the_real_model_finds_by_meaning_when_present() {
        let get = |key: &str| std::env::var(key).ok();
        let (Some(model), Some(model_sha), Some(tokenizer_sha)) = (
            get("LAMP_MEMORY_SEMANTIC_TEST_MODEL"),
            get("LAMP_MEMORY_SEMANTIC_TEST_MODEL_SHA256"),
            get("LAMP_MEMORY_SEMANTIC_TEST_TOKENIZER_SHA256"),
        ) else {
            eprintln!("skipped: no LAMP_MEMORY_SEMANTIC_TEST_MODEL");
            return;
        };
        let (mut store, dir) = open("model");
        store
            .enable_semantic(Box::new(
                Local::open(Path::new(&model), &model_sha, &tokenizer_sha).unwrap(),
            ))
            .unwrap();
        let peanuts = store
            .remember(&olivia(), NOW, "I'm allergic to peanuts")
            .unwrap();
        let crumble = store
            .remember(&olivia(), NOW, "My favourite pudding is apple crumble")
            .unwrap();
        store.remember(&olivia(), NOW, "My car is blue").unwrap();
        ready(&mut store);
        assert_eq!(
            ids(store
                .semantic_find(&olivia(), "what can't I eat?", 1)
                .unwrap()),
            [peanuts]
        );
        assert_eq!(
            ids(store
                .semantic_find(&olivia(), "which dessert do I like?", 1)
                .unwrap()),
            [crumble]
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9681: what a recall asks, six words as an ask of a18's.
    fn searched(store: &mut Days, person: &Person, query: &str, limit: usize) -> Vec<String> {
        let ask = crate::store::Ask {
            query: Some(query),
            day: None,
            limit,
            max_bytes: 2400,
        };
        let recall = crate::days::Wider {
            fused: true,
            ..Default::default()
        };
        store
            .search_wider(person, &ask, false, recall)
            .unwrap()
            .into_iter()
            .map(|record| record.text)
            .collect()
    }

    const CRAB: &str = "the crab salad at the Gull and Lantern was lovely, I'd go again";
    const A18: &str = "best dish yesterday cooking dinner meal";

    /// #9681, the a18 shape: no word shared, so the keyword search alone
    /// finds nothing; fused, meaning search finds the line.
    #[test]
    fn fused_recall_finds_a_line_sharing_no_word_by_meaning() {
        let (mut store, dir) = open("fused-meaning");
        on(&mut store);
        store.remember(&olivia(), NOW, CRAB).unwrap();
        ready(&mut store);
        assert!(searched(&mut store, &olivia(), A18, 6).is_empty(), "off");
        store.enable_recall_fused();
        assert_eq!(searched(&mut store, &olivia(), A18, 6), [CRAB]);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9681: the lines naming a place asked about rank first, though
    /// other lines share its words in lower case.
    #[test]
    fn fused_recall_ranks_the_line_naming_the_place_first() {
        let (mut store, dir) = open("fused-names");
        store.enable_recall_fused();
        for line in [
            "a gull took my chips by the lantern",
            "the lantern gull lantern gull ornament",
        ] {
            store.remember(&olivia(), NOW, line).unwrap();
        }
        store.remember(&olivia(), NOW, CRAB).unwrap();
        assert_eq!(
            searched(&mut store, &olivia(), "the Gull and Lantern", 1),
            [CRAB]
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9681: another person's line that fits better, by words, meaning
    /// and names, is never given.
    #[test]
    fn fused_recall_never_gives_another_person_s_line() {
        let (mut store, dir) = open("fused-scope");
        on(&mut store);
        store.enable_recall_fused();
        store.remember(&minh(), NOW, CRAB).unwrap();
        store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        for query in [A18, "the Gull and Lantern crab salad"] {
            let found = searched(&mut store, &olivia(), query, 6);
            assert!(!found.iter().any(|text| text == CRAB), "{query}: {found:?}");
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Ranked by match count, ten lines sharing an asked word fill the answer
    /// and the lines only meaning finds go last, past it; with
    /// `LAMP_MEMORY_FUSED_INTERLEAVE` the best two take the 2nd and 4th
    /// places, and the line holding most of the asked words keeps the 1st.
    #[test]
    fn fused_interleave_puts_meaning_only_lines_in_the_top_five() {
        const SOAP: &str = "the dish soap is under the sink";
        const MEAL: &str = "crab salad for dinner, a lovely meal";
        const CLASS: &str = "a cooking class on Tuesday evening";
        for interleave in [false, true] {
            let (mut store, dir) = open(&format!("fused-interleave-{interleave}"));
            on(&mut store);
            store.enable_recall_fused();
            store.enable_rank_match_first();
            if interleave {
                store.enable_fused_interleave();
            }
            store.remember(&olivia(), NOW, SOAP).unwrap();
            for n in 0..12 {
                let line = format!("dish rack number {n} by the window needs a screw");
                store.remember(&olivia(), NOW, &line).unwrap();
            }
            store.remember(&olivia(), NOW, MEAL).unwrap();
            store.remember(&olivia(), NOW, CLASS).unwrap();
            ready(&mut store);
            let found = searched(&mut store, &olivia(), "dish soap", 10);
            assert_eq!(found.len(), 10);
            assert_eq!(found[0], SOAP, "{found:?}");
            if interleave {
                assert_eq!([&found[1], &found[3]], [MEAL, CLASS], "{found:?}");
            } else {
                assert!(
                    !found.iter().any(|text| text == MEAL || text == CLASS),
                    "{found:?}"
                );
            }
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #9773 (pre-review of #9923, P3-1): with the interleave, the fused
    /// re-rank counts an `also` word's matches as the query's, so a line only
    /// an `also` word found ranks by its count, above lines holding fewer of
    /// the words. Without `also` (LAMP_MEMORY_RECALL_ALSO off) it is not
    /// found, as before.
    #[test]
    fn fused_interleave_counts_also_words_like_the_query_s() {
        const SOAP: &str = "the dish soap is under the sink";
        const SPONGE: &str = "the green sponge is by the tap";
        const MEAL: &str = "crab salad for dinner, a lovely meal";
        const CLASS: &str = "a cooking class on Tuesday evening";
        for also in [vec![], vec!["sponge".to_owned(), "green".to_owned()]] {
            let (mut store, dir) = open(&format!("fused-also-{}", also.len()));
            on(&mut store);
            store.enable_recall_fused();
            store.enable_rank_match_first();
            store.enable_fused_interleave();
            store.remember(&olivia(), NOW, SOAP).unwrap();
            store.remember(&olivia(), NOW, SPONGE).unwrap();
            for n in 0..12 {
                let line = format!("dish rack number {n} by the window needs a screw");
                store.remember(&olivia(), NOW, &line).unwrap();
            }
            store.remember(&olivia(), NOW, MEAL).unwrap();
            store.remember(&olivia(), NOW, CLASS).unwrap();
            ready(&mut store);
            let ask = crate::store::Ask {
                query: Some("dish soap"),
                day: None,
                limit: 5,
                max_bytes: 2400,
            };
            let recall = crate::days::Wider {
                fused: true,
                ..Default::default()
            };
            let found: Vec<String> = store
                .search_wider_more(&olivia(), &ask, &also, false, recall)
                .unwrap()
                .0
                .into_iter()
                .map(|record| record.text)
                .collect();
            assert_eq!([&found[1], &found[3]], [MEAL, CLASS], "{found:?}");
            if also.is_empty() {
                assert_eq!(found[0], SOAP, "{found:?}");
                assert!(!found.iter().any(|text| text == SPONGE), "{found:?}");
            } else {
                let mut top = [found[0].as_str(), found[2].as_str()];
                top.sort();
                assert_eq!(top, [SOAP, SPONGE], "{found:?}");
            }
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #9773 (pre-review of #9923, P3-1): a query of only common words,
    /// searched for its `also` words, asks no meaning search (fusion reads
    /// the query alone and needs its own words); a query with a word of its
    /// own still does.
    #[test]
    fn a_common_words_query_with_also_asks_no_meaning_search() {
        const COMMON: &str = "what is it";
        assert!(crate::search::query_with(COMMON, true).is_none());
        let (mut store, dir) = open("also-common");
        let (embed, asked) = counting();
        store
            .enable_semantic(Box::new(Local::new("fake", embed)))
            .unwrap();
        store.enable_recall_fused();
        store
            .remember(&olivia(), NOW, "the green sponge is by the tap")
            .unwrap();
        ready(&mut store);
        let also = vec!["sponge".to_owned()];
        let wider = crate::days::Wider {
            fused: true,
            second: true,
            ..Default::default()
        };
        for (query, embeds) in [(COMMON, 0), ("green sponge", 1)] {
            *asked.lock().unwrap() = 0;
            let ask = crate::store::Ask {
                query: Some(query),
                day: None,
                limit: 5,
                max_bytes: 2400,
            };
            let found = store
                .search_wider_more(&olivia(), &ask, &also, false, wider)
                .unwrap()
                .0;
            assert_eq!(found.len(), 1, "{query}");
            assert_eq!(*asked.lock().unwrap(), embeds, "{query}");
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The product's pairing (pre-review of #9924, P2-3): with
    /// `LAMP_MEMORY_CORRECTION_PULL` on too, the pull runs after the
    /// interleave. The change goes just before its line, the lines after it
    /// (the 2nd and 4th meaning places included) move down by the pulled
    /// count, and the tail is cut back to the limit.
    #[test]
    fn a_correction_pull_after_the_interleave_moves_the_meaning_places_down() {
        const SOAP: &str = "the dish soap is under the sink";
        const CHANGE: &str = "I moved it from the sink to the cupboard instead";
        const MEAL: &str = "crab salad for dinner, a lovely meal";
        const CLASS: &str = "a cooking class on Tuesday evening";
        const DAY: u64 = 86_400_000;
        let (mut store, dir) = open("fused-interleave-pull");
        on(&mut store);
        store.enable_recall_fused();
        store.enable_rank_match_first();
        store.enable_fused_interleave();
        store.enable_correction_pull();
        store.remember(&olivia(), NOW - 2 * DAY, SOAP).unwrap();
        // An exchange: its words are `heard`, so `searched` gives its empty
        // `text`, "" below.
        store
            .append(&olivia(), NOW - DAY, CHANGE, "Noted.", &[])
            .unwrap();
        for n in 0..12 {
            let line = format!("dish rack number {n} by the window needs a screw");
            store.remember(&olivia(), NOW, &line).unwrap();
        }
        store.remember(&olivia(), NOW, MEAL).unwrap();
        store.remember(&olivia(), NOW, CLASS).unwrap();
        ready(&mut store);
        let found = searched(&mut store, &olivia(), "dish soap", 5);
        assert_eq!(found.len(), 5, "{found:?}");
        assert_eq!([&found[0], &found[1]], ["", SOAP], "{found:?}");
        assert_eq!([&found[2], &found[4]], [MEAL, CLASS], "{found:?}");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// RL's HOLD at cb2250e34e, P2 2: a recall fused on a name alone, with
    /// meaning search finding nothing above 0, keeps fusion's order with
    /// `LAMP_MEMORY_FUSED_INTERLEAVE` on as off. By match count alone the
    /// boat line (two asked words) would go first; fusion puts the line the
    /// name and a word both found first.
    #[test]
    fn a_names_only_fusion_keeps_its_order_with_the_interleave_on() {
        const BOAT: &str = "a long boat trip on the lake, the boat trip of the year";
        const ODILE: &str = "Odile came along with us";
        let mut orders = vec![];
        for interleave in [false, true] {
            let (mut store, dir) = open(&format!("names-only-{interleave}"));
            let boat = store.remember(&olivia(), NOW, BOAT).unwrap();
            store.remember(&olivia(), NOW, ODILE).unwrap();
            store.enable_semantic(Box::new(Unlike(boat))).unwrap();
            store.enable_recall_fused();
            store.enable_rank_match_first();
            if interleave {
                store.enable_fused_interleave();
            }
            orders.push(searched(
                &mut store,
                &olivia(),
                "Did Odile enjoy the boat trip",
                5,
            ));
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
        assert_eq!(orders[0], [ODILE, BOAT]);
        assert_eq!(orders[1], orders[0]);
    }

    /// A meaning search whose one line is no closer than unrelated (0).
    struct Unlike(u64);

    impl Semantic for Unlike {
        fn name(&self) -> &'static str {
            "unlike"
        }
        fn index(&mut self, _: &Connection, _: &Person, _: u64, _: &str) -> Result<()> {
            Ok(())
        }
        fn forget(&mut self, _: &Connection, _: &Person, _: &[u64]) -> Result<()> {
            Ok(())
        }
        fn find(
            &mut self,
            _: &Connection,
            _: &Person,
            _: &str,
            _: usize,
            _: bool,
        ) -> Result<Vec<(u64, f32)>> {
            Ok(vec![(self.0, 0.0)])
        }
    }

    /// A meaning search that fails.
    struct Broken;

    impl Semantic for Broken {
        fn name(&self) -> &'static str {
            "broken"
        }
        fn index(&mut self, _: &Connection, _: &Person, _: u64, _: &str) -> Result<()> {
            Ok(())
        }
        fn forget(&mut self, _: &Connection, _: &Person, _: &[u64]) -> Result<()> {
            Ok(())
        }
        fn find(
            &mut self,
            _: &Connection,
            _: &Person,
            _: &str,
            _: usize,
            _: bool,
        ) -> Result<Vec<(u64, f32)>> {
            Err(Error::new("broken", "no model"))
        }
    }

    /// #9681: with meaning search off or failing, a fused recall ranks
    /// keyword and names only, and never fails.
    #[test]
    fn fused_recall_without_meaning_search_keeps_words_and_names() {
        for broken in [false, true] {
            let (mut store, dir) = open(&format!("fused-without-{broken}"));
            if broken {
                store.enable_semantic(Box::new(Broken)).unwrap();
            }
            store.enable_recall_fused();
            store.remember(&olivia(), NOW, CRAB).unwrap();
            assert!(searched(&mut store, &olivia(), A18, 6).is_empty());
            assert_eq!(searched(&mut store, &olivia(), "Lantern", 6), [CRAB]);
            assert_eq!(searched(&mut store, &olivia(), "crab", 6), [CRAB]);
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// A meaning search that counts its finds and always finds `id`.
    struct Counted(Arc<std::sync::atomic::AtomicUsize>, u64);

    impl Semantic for Counted {
        fn name(&self) -> &'static str {
            "counted"
        }
        fn index(&mut self, _: &Connection, _: &Person, _: u64, _: &str) -> Result<()> {
            Ok(())
        }
        fn forget(&mut self, _: &Connection, _: &Person, _: &[u64]) -> Result<()> {
            Ok(())
        }
        fn find(
            &mut self,
            _: &Connection,
            _: &Person,
            _: &str,
            _: usize,
            _: bool,
        ) -> Result<Vec<(u64, f32)>> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(vec![(self.1, 1.0)])
        }
    }

    /// The ids a protocol line's answer gives, and its `more`.
    fn answered(store: &mut Days, request: &str) -> (Vec<u64>, serde_json::Value) {
        let line = crate::days_protocol::answer(store, request.as_bytes(), NOW).line;
        let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
        let ids = answer["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"))
            .iter()
            .map(|entry| entry["id"].as_u64().unwrap())
            .collect();
        (ids, answer["more"].clone())
    }

    /// #9681, Reviewer 1's P2-1: a turn's hits (`search` without `fused`)
    /// never ask meaning search nor rank by fusion, the switch on; only a
    /// recall's `"fused":true` does.
    #[test]
    fn a_turn_s_search_never_asks_meaning_search_or_fuses() {
        let (mut store, dir) = open("fused-turn");
        let crab = store.remember(&olivia(), NOW, CRAB).unwrap();
        let car = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        let finds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        store
            .enable_semantic(Box::new(Counted(finds.clone(), crab)))
            .unwrap();
        store.enable_recall_fused();
        let turn = r#"{"op":"search","person":"p-b2471d941bf88836","query":"blue","limit":6}"#;
        assert_eq!(answered(&mut store, turn).0, [car]);
        assert_eq!(finds.load(std::sync::atomic::Ordering::SeqCst), 0);
        let recall = r#"{"op":"search","person":"p-b2471d941bf88836","query":"blue","limit":6,"fused":true}"#;
        let (found, _) = answered(&mut store, recall);
        assert!(found.contains(&car) && found.contains(&crab), "{found:?}");
        assert_eq!(finds.load(std::sync::atomic::Ordering::SeqCst), 1);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9681 with #9390 F2: the conversation going on (`not_ids`) is never
    /// given by meaning or names either, as the keyword search never gives it.
    #[test]
    fn a_fused_recall_never_gives_the_conversation_going_on() {
        let (mut store, dir) = open("fused-not-ids");
        let crab = store.remember(&olivia(), NOW, CRAB).unwrap();
        let finds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        store
            .enable_semantic(Box::new(Counted(finds.clone(), crab)))
            .unwrap();
        store.enable_recall_fused();
        for query in ["blue", "Lantern"] {
            let recall = format!(
                r#"{{"op":"search","person":"p-b2471d941bf88836","query":"{query}","limit":6,"fused":true,"stem":true,"not_ids":[{crab}]}}"#
            );
            assert!(answered(&mut store, &recall).0.is_empty(), "{query}");
        }
        assert_eq!(finds.load(std::sync::atomic::Ordering::SeqCst), 2);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9681, Reviewer 1's P2-2: fused at the most a search gives (50), with
    /// nothing found by meaning or names, 51 matches of a span still say
    /// `more`, as unfused.
    #[test]
    fn a_fused_search_at_the_most_still_says_more() {
        let (mut store, dir) = open("fused-more");
        store.enable_recall_fused();
        for i in 0..51 {
            store
                .append(
                    &olivia(),
                    NOW - i * 1000,
                    &format!("an otter {i}"),
                    "ok",
                    &[],
                )
                .unwrap();
        }
        for fused in ["", r#","fused":true"#] {
            let request = format!(
                r#"{{"op":"search","person":"p-b2471d941bf88836","query":"otter","day_from":"2026-10-13","day_to":"2026-10-13","limit":50,"max_bytes":16384{fused}}}"#
            );
            let (found, more) = answered(&mut store, &request);
            assert_eq!(found.len(), 50, "{fused}");
            assert_eq!(more, true, "{fused}");
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A turn's hits with `LAMP_MEMORY_HITS_MEANING` (`meaning_within_ms`)
    /// for a store holding [`CRAB`] and "my car is blue", Olivia's own:
    /// `extra` is added to the request.
    fn hits(store: &mut Days, extra: &str) -> Vec<u64> {
        let request = format!(
            r#"{{"op":"search","person":"p-b2471d941bf88836","query":"{A18} blue","limit":6,"fused":true,"meaning_within_ms":250{extra}}}"#
        );
        answered(store, &request).0
    }

    /// #9771's hits switch: a meaning made within the bound adds the line
    /// that shares no word, beside the keyword hit; the conversation going
    /// on (`not_ids`) is still never given.
    #[test]
    fn hits_meaning_in_time_adds_the_line_sharing_no_word() {
        let (mut store, dir) = open("hits-meaning");
        on(&mut store);
        let crab = store.remember(&olivia(), NOW, CRAB).unwrap();
        let car = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        store.enable_recall_fused();
        let found = hits(&mut store, "");
        assert!(found.contains(&crab) && found.contains(&car), "{found:?}");
        let found = hits(&mut store, &format!(r#","stem":true,"not_ids":[{crab}]"#));
        assert_eq!(found, [car]);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9388's `meant` (the voice's `LAMP_MEMORY_TOLD_MEANING`): with it, a
    /// fused hits search marks the line only meaning found, never the
    /// keyword hit; without it, or unfused, no entry says `meant`.
    #[test]
    fn hits_meant_marks_only_the_line_meaning_alone_found() {
        let (mut store, dir) = open("hits-meant");
        on(&mut store);
        let crab = store.remember(&olivia(), NOW, CRAB).unwrap();
        let car = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        store.enable_recall_fused();
        let entries = |store: &mut Days, request: &str| -> Vec<(u64, serde_json::Value)> {
            let line = crate::days_protocol::answer(store, request.as_bytes(), NOW).line;
            let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
            answer["entries"]
                .as_array()
                .unwrap_or_else(|| panic!("{answer}"))
                .iter()
                .map(|entry| (entry["id"].as_u64().unwrap(), entry["meant"].clone()))
                .collect()
        };
        let fused = format!(
            r#"{{"op":"search","person":"p-b2471d941bf88836","query":"{A18} blue","limit":6,"fused":true,"meaning_within_ms":250"#
        );
        let mut marked = entries(&mut store, &format!(r#"{fused},"meant":true}}"#));
        marked.sort_by_key(|(id, _)| *id);
        let mut want = vec![
            (crab, serde_json::json!(true)),
            (car, serde_json::Value::Null),
        ];
        want.sort_by_key(|(id, _)| *id);
        assert_eq!(marked, want);
        for request in [
            format!("{fused}}}"),
            format!(
                r#"{{"op":"search","person":"p-b2471d941bf88836","query":"{A18} blue","limit":6,"meant":true}}"#
            ),
        ] {
            let found = entries(&mut store, &request);
            assert!(
                found.iter().all(|(_, meant)| meant.is_null()),
                "{request}: {found:?}"
            );
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The voice's `LAMP_MEMORY_HITS_MEANING_SENTENCE` (`meaning_query`):
    /// a fused hits search asks its meaning search with the line heard in
    /// place of its query, so a line only that line means is found (and
    /// marked); the keyword hit is found by the query as before. Absent or
    /// blank, or unfused, the query as before.
    #[test]
    fn hits_meaning_query_asks_meaning_with_the_line_heard() {
        let (mut store, dir) = open("hits-meaning-query");
        on(&mut store);
        let crab = store.remember(&olivia(), NOW, CRAB).unwrap();
        let car = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        store.enable_recall_fused();
        let asked = |store: &mut Days, query: &str, extra: &str| -> Vec<(u64, serde_json::Value)> {
            let request = format!(
                r#"{{"op":"search","person":"p-b2471d941bf88836","query":"{query}","limit":6,"fused":true,"meaning_within_ms":250,"meant":true{extra}}}"#
            );
            let line = crate::days_protocol::answer(store, request.as_bytes(), NOW).line;
            let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
            let mut found: Vec<_> = answer["entries"]
                .as_array()
                .unwrap_or_else(|| panic!("{answer}"))
                .iter()
                .map(|entry| (entry["id"].as_u64().unwrap(), entry["meant"].clone()))
                .collect();
            found.sort_by_key(|(id, _)| *id);
            found
        };
        let ids = |store: &mut Days, extra: &str| asked(store, "blue", extra);
        let before = vec![(car, serde_json::Value::Null)];
        assert_eq!(ids(&mut store, ""), before);
        assert_eq!(ids(&mut store, r#","meaning_query":"  ""#), before);
        let mut want = vec![
            (crab, serde_json::json!(true)),
            (car, serde_json::Value::Null),
        ];
        want.sort_by_key(|(id, _)| *id);
        assert_eq!(
            ids(
                &mut store,
                r#","meaning_query":"was the dinner a good meal?""#
            ),
            want
        );
        // A blank line heard asks meaning with the query: "meal" means the
        // crab salad line, which a blank question would not find.
        let meant = vec![(crab, serde_json::json!(true))];
        assert_eq!(asked(&mut store, "meal", ""), meant);
        assert_eq!(asked(&mut store, "meal", r#","meaning_query":"  ""#), meant);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    const SLOW_TEST: &str =
        "semantic::tests::hits_meaning_past_its_bound_tells_the_keywords_and_says_so";

    /// #9771's hits switch: a question's embedding past the bound is not
    /// waited on; the keyword hit is answered within it and the cut is
    /// journalled. The test runs itself again to read its own journal.
    #[test]
    fn hits_meaning_past_its_bound_tells_the_keywords_and_says_so() {
        if std::env::var("LAMP_TEST_HITS_MEANING_CHILD").is_err() {
            let ran = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", SLOW_TEST, "--nocapture", "--test-threads=1"])
                .env("LAMP_TEST_HITS_MEANING_CHILD", "1")
                .output()
                .unwrap();
            let (stdout, stderr) = (
                String::from_utf8_lossy(&ran.stdout),
                String::from_utf8_lossy(&ran.stderr),
            );
            assert!(ran.status.success(), "{}\n{stdout}{stderr}", ran.status);
            assert!(stdout.contains("1 passed"), "did not run\n{stdout}{stderr}");
            assert!(
                stderr.contains("lamp-memory: hits meaning cut at 250 ms, keywords told"),
                "{stderr}"
            );
            return;
        }
        // The question's embedding sleeps past the bound; the kept lines'
        // do not.
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = asked.clone();
        let slow = move |text: &str| {
            if text.contains("yesterday") {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            fake(text)
        };
        let (mut store, dir) = open("hits-meaning-slow");
        store
            .enable_semantic(Box::new(Local::new("slow", Box::new(slow))))
            .unwrap();
        store.remember(&olivia(), NOW, CRAB).unwrap();
        let car = store.remember(&olivia(), NOW, "my car is blue").unwrap();
        ready(&mut store);
        store.enable_recall_fused();
        let started = std::time::Instant::now();
        assert_eq!(hits(&mut store, ""), [car]);
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_millis(1000), "{took:?}");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9771, RL: a run of late embeds never piles up threads. While a cut
    /// question's embed still runs, the next bounded find starts none and
    /// answers none at once; once it ends, a bounded find embeds again.
    #[test]
    fn a_bounded_find_while_a_cut_embed_runs_starts_none() {
        use std::time::{Duration, Instant};
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = asked.clone();
        let slow = move |text: &str| {
            if text.contains("slow") {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = gate.recv_timeout(Duration::from_secs(10));
            }
            fake(text)
        };
        let (mut store, dir) = open("hits-meaning-busy");
        store
            .enable_semantic(Box::new(Local::new("slow", Box::new(slow))))
            .unwrap();
        let first = store.semantic_find_within(
            &olivia(),
            "slow one",
            5,
            false,
            Some(Duration::from_millis(20)),
        );
        assert!(first.unwrap().is_none());
        // Without the guard this one would spawn and wait its whole 5 s.
        let started = Instant::now();
        let second = store.semantic_find_within(
            &olivia(),
            "slow two",
            5,
            false,
            Some(Duration::from_secs(5)),
        );
        assert!(second.unwrap().is_none());
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
        release.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while store
            .semantic_find_within(&olivia(), "quick", 5, false, Some(Duration::from_secs(5)))
            .unwrap()
            .is_none()
        {
            assert!(Instant::now() < until, "the guard was never let go");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9771, RL: an embed that panics in a cut question's thread leaves
    /// nothing stuck. The next bounded find embeds again, and the embedding
    /// thread still makes a kept thing's vector (its backlog is not held by
    /// a stuck `asking` or a poisoned model).
    #[test]
    fn a_panicking_cut_embed_leaves_nothing_stuck() {
        use std::time::{Duration, Instant};
        let breaks = |text: &str| {
            if text.contains("breaks") {
                panic!("the model breaks");
            }
            fake(text)
        };
        let (mut store, dir) = open("hits-meaning-panic");
        store
            .enable_semantic(Box::new(Local::new("breaks", Box::new(breaks))))
            .unwrap();
        let broken = store.semantic_find_within(
            &olivia(),
            "this one breaks",
            5,
            false,
            Some(Duration::from_secs(5)),
        );
        assert!(broken.is_err(), "{broken:?}");
        let kept = store
            .remember(&olivia(), NOW, "allergic to peanuts")
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let found = store
                .semantic_find_within(
                    &olivia(),
                    "my allergies",
                    5,
                    false,
                    Some(Duration::from_secs(5)),
                )
                .unwrap();
            if found.is_some_and(|found| ids(found).contains(&kept)) {
                break;
            }
            assert!(
                Instant::now() < until,
                "stuck after the panic: {} vectors",
                vectors(&store)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9771, the Lead: an embed that panics on a backlog line skips that
    /// line and the embedding thread keeps going, so a later kept thing
    /// still gets its vector; a find whose own question panics answers an
    /// error instead of ending the server's thread.
    #[test]
    fn a_panicking_backlog_embed_skips_its_line_and_the_backlog_goes_on() {
        use std::time::{Duration, Instant};
        let panics = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = panics.clone();
        let breaks = move |text: &str| {
            if text.contains("breaks") {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                panic!("the model breaks");
            }
            fake(text)
        };
        let (mut store, dir) = open("backlog-panic");
        store
            .remember(&olivia(), NOW, "this kept line breaks the model")
            .unwrap();
        let kept = store
            .remember(&olivia(), NOW + 1, "allergic to peanuts")
            .unwrap();
        store
            .enable_semantic(Box::new(Local::new("breaks", Box::new(breaks))))
            .unwrap();
        assert!(store.semantic_find(&olivia(), "what breaks", 5).is_err());
        let until = Instant::now() + Duration::from_secs(10);
        while !ids(store.semantic_find(&olivia(), "my allergies", 5).unwrap()).contains(&kept) {
            assert!(
                Instant::now() < until,
                "the backlog stopped: {} vectors",
                vectors(&store)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(panics.load(std::sync::atomic::Ordering::SeqCst) >= 2);
        assert_eq!(vectors(&store), 1, "no vector for the line that panics");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}
